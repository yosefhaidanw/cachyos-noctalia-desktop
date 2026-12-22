//! `kreadconfig6` without the process: the same answer read from the files here, for the common
//! case (plain entries, the XDG cascade incl. Plasma's `~/.config/kdedefaults`, nested groups,
//! escapes, `[$e]` expansion). The checks read a few hundred keys at every start; each
//! `kreadconfig6` is a Qt process (~2 ms and 4 forks). Anything this reader does not follow exactly
//! (kiosk `[$i]`, `[$d]`, localized keys, `\x` escapes, odd headers, unusual paths) is left to
//! `kreadconfig6` itself, so the answer is always what it would print.
//!
//! The rules (KConfigIniBackend::parseConfig, KConfigPrivate::expandString in KConfig 6, checked
//! against kreadconfig6 by the tests below): the files are `<dir>/<file>` for every
//! `$XDG_CONFIG_DIRS` entry (default /etc/xdg) from the last to the first, then
//! `$XDG_CONFIG_HOME/<file>` (default ~/.config); an absolute `<file>` is read alone. Later files
//! and later lines win. A line is trimmed; empty lines and `#` lines are skipped; `[a][b]` starts
//! group a/b (a last `[$i]` marks it immutable); `key=value` with key and value trimmed, then the
//! value unescaped (`\s \t \n \r \\`; `\;` and `\,` stay as they are); `key[$e]=` expands `$VAR`,
//! `${VAR}` and `$$` when read.
use std::path::PathBuf;

/// What the files say about a key.
#[derive(Debug, PartialEq)]
enum Found {
    Value(String),
    Absent,
    /// something only KConfig itself should decide
    Ask,
}

/// `output("kreadconfig6", args, 5)` (the value and a newline; None: no kreadconfig6), read here
/// when the files allow it.
pub fn kreadconfig6(args: &[&str]) -> Option<String> {
    if !crate::system::have("kreadconfig6") {
        return None;
    }
    if let Some((file, groups, key, default)) = parse_args(args) {
        let env = |k: &str| match std::env::var(k) {
            Ok(v) => Ok(Some(v)),
            Err(std::env::VarError::NotPresent) => Ok(None),
            Err(std::env::VarError::NotUnicode(_)) => Err(()),
        };
        match lookup(&env, file, &groups, key) {
            Found::Value(v) => return Some(format!("{v}\n")),
            Found::Absent => return Some(format!("{}\n", default.unwrap_or(""))),
            Found::Ask => {}
        }
    }
    crate::system::output("kreadconfig6", args, 5)
}

/// `--file F (--group G)… --key K [--default D]`; None for anything else.
fn parse_args<'a>(args: &[&'a str]) -> Option<(&'a str, Vec<&'a str>, &'a str, Option<&'a str>)> {
    let (mut file, mut groups, mut key, mut default) = (None, vec![], None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let v = *it.next()?;
        match *a {
            "--file" if file.is_none() => file = Some(v),
            "--group" => groups.push(v),
            "--key" if key.is_none() => key = Some(v),
            "--default" if default.is_none() => default = Some(v),
            _ => return None,
        }
    }
    Some((file?, groups, key?, default))
}

type Env<'e> = dyn Fn(&str) -> Result<Option<String>, ()> + 'e;

/// The files to read, lowest priority first.
fn cascade(env: &Env, file: &str) -> Option<Vec<PathBuf>> {
    if file.is_empty() || file.split('/').any(|p| p == "..") {
        return None;
    }
    if file.starts_with('/') {
        return Some(vec![PathBuf::from(file)]);
    }
    let home = env("HOME").ok()?.filter(|h| h.starts_with('/'))?;
    let config_home = match env("XDG_CONFIG_HOME").ok()? {
        Some(d) if d.is_empty() => format!("{home}/.config"),
        Some(d) if d.starts_with('/') => d,
        Some(_) => return None,
        None => format!("{home}/.config"),
    };
    let dirs = env("XDG_CONFIG_DIRS").ok()?.unwrap_or_default();
    let mut dirs: Vec<&str> = dirs.split(':').filter(|d| !d.is_empty()).collect();
    if dirs.iter().any(|d| !d.starts_with('/')) {
        return None;
    }
    if dirs.is_empty() {
        dirs.push("/etc/xdg");
    }
    let mut v: Vec<PathBuf> = dirs.iter().rev().map(|d| PathBuf::from(d).join(file)).collect();
    v.push(PathBuf::from(config_home).join(file));
    Some(v)
}

fn lookup(env: &Env, file: &str, groups: &[&str], key: &str) -> Found {
    if groups.is_empty() || groups.iter().any(|g| g.is_empty()) || key.is_empty() {
        return Found::Ask;
    }
    let Some(files) = cascade(env, file) else { return Found::Ask };
    let mut got: Option<(String, bool)> = None;
    let mut any_expand = false;
    for p in files {
        if !p.is_file() {
            continue;
        }
        let Ok(bytes) = std::fs::read(&p) else { return Found::Ask };
        let Ok(text) = String::from_utf8(bytes) else { return Found::Ask };
        match scan(&text, groups, key) {
            Scan::Ask => return Found::Ask,
            Scan::Entries(es) => {
                for (v, e) in es {
                    any_expand |= e;
                    got = Some((v, e));
                }
            }
        }
    }
    match got {
        None => Found::Absent,
        // KConfig keeps or drops the expansion flag of an overridden entry: not followed here
        Some((_, false)) if any_expand => Found::Ask,
        Some((v, false)) => Found::Value(v),
        Some((v, true)) => match expand(env, &v) {
            Some(v) => Found::Value(v),
            None => Found::Ask,
        },
    }
}

enum Scan {
    /// the key's assignments in this file, in order: (value, `[$e]`)
    Entries(Vec<(String, bool)>),
    Ask,
}

fn trim(s: &str) -> &str {
    // QByteArray::trimmed: ASCII whitespace
    s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r'))
}

fn scan(text: &str, groups: &[&str], key: &str) -> Scan {
    if text.starts_with('\u{feff}') {
        return Scan::Ask;
    }
    let mut out = vec![];
    let want = groups.join("\x1d");
    let mut here = false;
    for raw in text.split('\n') {
        let line = trim(raw);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            let Some((group, immutable)) = header(line) else { return Scan::Ask };
            if group.is_empty() && immutable {
                // a file-wide [$i]: kiosk
                return Scan::Ask;
            }
            here = group == want;
            if here && immutable {
                return Scan::Ask;
            }
            continue;
        }
        if !here {
            continue;
        }
        let (kpart, value) = match line.find('=') {
            Some(eq) => (trim(&line[..eq]), Some(&line[eq + 1..])),
            None => (line, None),
        };
        let (name, flags) = match kpart.find('[') {
            Some(b) => (&kpart[..b], Some(&kpart[b..])),
            None => (kpart, None),
        };
        let name = if name.contains('\\') {
            match unescape(name) {
                Some(n) => n,
                None => return Scan::Ask,
            }
        } else {
            name.to_string()
        };
        if name != key {
            continue;
        }
        let expand = match flags {
            None => false,
            Some("[$e]") => true,
            // [$i], [$d], a locale, several
            Some(_) => return Scan::Ask,
        };
        // a line without "=" is ignored by KConfig
        let Some(value) = value else { continue };
        match unescape(trim(value)) {
            Some(v) => out.push((v, expand)),
            None => return Scan::Ask,
        }
    }
    Scan::Entries(out)
}

/// `[a][b]` → ("a\x1db", immutable), the way KConfig names nested groups (an empty part adds
/// nothing but the separator, and nothing at all at the start); a last `[$i]` marks the group
/// immutable, or the whole file when no name came before it. None: a header KConfig would reject,
/// or one that needs unescaping.
fn header(line: &str) -> Option<(String, bool)> {
    let b = line.as_bytes();
    let mut group = String::new();
    let mut immutable = false;
    let mut start = 1;
    loop {
        let end = start + line[start..].find(']')?;
        let part = &line[start..end];
        if end + 1 == b.len() && part == "$i" {
            immutable = true;
        } else {
            if part.contains('\\') {
                return None;
            }
            if !group.is_empty() {
                group.push('\x1d');
            }
            group.push_str(part);
        }
        // another [..] right after this one?
        if end + 2 <= b.len() && b.get(end + 1) == Some(&b'[') {
            start = end + 2;
        } else {
            break;
        }
    }
    Some((group, immutable))
}

/// KConfig's printableToString for the escapes it maps; None for `\x`, a trailing `\` and unknown
/// escapes.
fn unescape(s: &str) -> Option<String> {
    if !s.contains('\\') {
        return Some(s.to_string());
    }
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next()? {
            's' => out.push(' '),
            't' => out.push('\t'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            '\\' => out.push('\\'),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            _ => return None,
        }
    }
    Some(out)
}

/// KConfigPrivate::expandString: `$VAR` (letters, digits, `_`), `${VAR}`, `$$` → `$`; an unset
/// variable is empty. None where KConfig's handling is not followed here (non-ASCII after `$`, an
/// unclosed `${`, a variable that is not UTF-8).
fn expand(env: &Env, s: &str) -> Option<String> {
    let mut v: Vec<char> = s.chars().collect();
    let find = |v: &[char], from: usize| v.iter().skip(from).position(|&c| c == '$').map(|p| p + from);
    let mut pos = find(&v, 0);
    while let Some(p) = pos {
        if p + 1 >= v.len() {
            break;
        }
        let next;
        if v[p + 1] != '$' {
            let mut end = p + 1;
            let name: String;
            if v[end] == '{' {
                while end < v.len() && v[end] != '}' {
                    end += 1;
                }
                if end == v.len() {
                    return None;
                }
                end += 1;
                name = v[p + 2..end - 1].iter().collect();
            } else {
                while end < v.len() && (v[end].is_ascii_alphanumeric() || v[end] == '_') {
                    end += 1;
                }
                if end < v.len() && !v[end].is_ascii() {
                    return None;
                }
                name = v[p + 1..end].iter().collect();
            }
            let val = if name.is_empty() { String::new() } else { env(&name).ok()?.unwrap_or_default() };
            let val: Vec<char> = val.chars().collect();
            next = p + val.len();
            v.splice(p..end, val);
        } else {
            v.remove(p);
            next = p + 1;
        }
        pos = find(&v, next);
    }
    Some(v.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::Path;

    fn env_of(m: &BTreeMap<String, String>) -> impl Fn(&str) -> Result<Option<String>, ()> + '_ {
        move |k: &str| Ok(m.get(k).cloned())
    }

    /// kreadconfig6 itself with exactly these variables (None: not installed)
    fn real(vars: &BTreeMap<String, String>, file: &str, groups: &[&str], key: &str) -> Option<String> {
        let mut c = std::process::Command::new("kreadconfig6");
        c.env_clear().envs(vars).env("PATH", "/usr/bin:/bin").env("LANG", "C.UTF-8").env("QT_QPA_PLATFORM", "offscreen");
        c.args(["--file", file]);
        for g in groups {
            c.args(["--group", g]);
        }
        c.args(["--key", key, "--default", "\u{1}unset"]);
        let o = c.stderr(std::process::Stdio::null()).output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim_end_matches('\n').to_string())
    }

    fn put(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    /// Every group/key named in the files (and some that are not), this reader vs kreadconfig6.
    fn compare(vars: &BTreeMap<String, String>, files: &[&str], roots: &[PathBuf]) -> (usize, usize) {
        let (mut same, mut asked) = (0, 0);
        for f in files {
            let mut keys: Vec<(Vec<String>, String)> = vec![(vec!["G".into()], "missing".into()), (vec!["Nope".into()], "k".into())];
            for r in roots {
                let Ok(t) = std::fs::read_to_string(r.join(f)) else { continue };
                let mut g: Vec<String> = vec![];
                for l in t.lines() {
                    let l = trim(l);
                    if l.starts_with('[') {
                        if let Some((p, _)) = header(l) {
                            g = p.split('\x1d').map(String::from).collect();
                            if g.iter().any(String::is_empty) {
                                g.clear();
                            }
                        }
                    } else if let Some(eq) = l.find('=') {
                        let k = trim(&l[..eq]);
                        let k = k.split('[').next().unwrap_or(k);
                        if !g.is_empty() && !k.is_empty() && !k.contains('\\') {
                            keys.push((g.clone(), k.to_string()));
                        }
                    }
                }
            }
            keys.sort();
            keys.dedup();
            for (g, k) in keys {
                let gs: Vec<&str> = g.iter().map(String::as_str).collect();
                let env = env_of(vars);
                let mine = match lookup(&env, f, &gs, &k) {
                    Found::Value(v) => v.trim_end_matches('\n').to_string(),
                    Found::Absent => "\u{1}unset".to_string(),
                    Found::Ask => {
                        asked += 1;
                        continue;
                    }
                };
                let Some(theirs) = real(vars, f, &gs, &k) else { return (same, asked) };
                assert_eq!(mine, theirs, "{f} {g:?} {k}");
                same += 1;
            }
        }
        (same, asked)
    }

    #[test]
    fn same_as_kreadconfig6() {
        if !crate::system::have("kreadconfig6") {
            return;
        }
        let t = std::env::temp_dir().join(format!("andalus-kconfig-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (home, kd, etc, other) = (t.join("home"), t.join("home/.config/kdedefaults"), t.join("etc"), t.join("other"));
        let cfg = home.join(".config");
        put(&etc.join("trc"), "[G]\netconly=e\nkdonly=etc\nover=etc\n[G2]\nx=etcx\n[Group With Space]\nk=etc\n");
        put(&kd.join("trc"), "[G]\nkdonly=kd\nover=kd\nexp[$e]=$HOME/kd\n[G][Sub]\nn=kdn\n");
        put(
            &cfg.join("trc"),
            "# comment\n\n[G]\nempty=\nsp =  a b  \nesc=x\\sy\\tz\\\\w\\n\nesc2=\\s lead\nesc3=trail\\s\nsemi=a\\;b\\,c\n\
             dup=1\ndup=2\nover=home\nnoeq\nexp2[$e]=$HOME/x ${HOME}/y $$z $NOPE|${NOPE}x|$XDG_CONFIG_HOME ~/w $\n\
             exp3[$e]=$(echo hi)\neq==v\neq2=v=w\n  [G]  \ndup=3\n[G][Sub]\nn=homen\n[G][Sub][Deep]\nd=deep\n\
             [ Spaced ]\nk=sp\n[G11]]\nk=x\n[][E1]\nk=e1\n[E2][]\nk=e2\n[E3][]\nk=e3\n[G2]\nx=homex\n[Group With Space]\nk=home\n",
        );
        put(&cfg.join("sub/src"), "[G]\ny=homey\n");
        put(&kd.join("sub/src"), "[G]\nx=kdx\n");
        // kiosk and friends: these are left to kreadconfig6
        put(&cfg.join("kiosk"), "[G][$i]\nk=v\n[H]\nk[$i]=v\nd[$d]\nl[de]=x\nl=y\nx=\\x41\n");
        put(&other.join("trc"), "[G]\nover=other\n");
        let vars: BTreeMap<String, String> = [
            ("HOME", home.to_str().unwrap()),
            ("XDG_CONFIG_HOME", cfg.to_str().unwrap()),
            ("XDG_CONFIG_DIRS", &format!("{}:{}", kd.display(), etc.display())),
            ("USER", "tester"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let roots = [cfg.clone(), kd.clone(), etc.clone()];
        let (same, asked) = compare(&vars, &["trc", "sub/src", "kiosk", "absent"], &roots);
        eprintln!("{same} compared, {asked} left to kreadconfig6");
        assert!(same >= 30, "{same} compared");
        assert!(asked >= 4, "{asked} left to kreadconfig6");
        // default XDG_CONFIG_DIRS (/etc/xdg) and XDG_CONFIG_HOME (~/.config)
        let mut v2 = vars.clone();
        v2.remove("XDG_CONFIG_DIRS");
        v2.remove("XDG_CONFIG_HOME");
        compare(&v2, &["trc"], &roots);
        // absolute file: that file alone
        let abs = other.join("trc");
        let env = env_of(&vars);
        assert_eq!(lookup(&env, abs.to_str().unwrap(), &["G"], "over"), Found::Value("other".into()));
        assert_eq!(real(&vars, abs.to_str().unwrap(), &["G"], "over").as_deref(), Some("other"));
        let _ = std::fs::remove_dir_all(&t);
    }

    /// Every key of a real setup: ANDALUS_KCONFIG_CORPUS=<a HOME copy> cargo test -- --ignored
    #[test]
    #[ignore]
    fn same_as_kreadconfig6_corpus() {
        let Ok(h) = std::env::var("ANDALUS_KCONFIG_CORPUS") else { return };
        let home = PathBuf::from(&h);
        let cfg = home.join(".config");
        let dirs = format!("{}:/etc/xdg:/usr/share/cachyos-kde-settings/xdg", cfg.join("kdedefaults").display());
        let vars: BTreeMap<String, String> = [("HOME", h.clone()), ("XDG_CONFIG_HOME", cfg.display().to_string()), ("XDG_CONFIG_DIRS", dirs.clone())]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b))
            .collect();
        let roots: Vec<PathBuf> = std::iter::once(cfg.clone()).chain(dirs.split(':').map(PathBuf::from)).collect();
        let mut files = std::collections::BTreeSet::new();
        for r in &roots {
            for e in std::fs::read_dir(r).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if e.path().is_file() && (n.ends_with("rc") || n == "kdeglobals") {
                    files.insert(n);
                }
            }
        }
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        let (same, asked) = compare(&vars, &files, &roots);
        eprintln!("{} files, {same} keys the same, {asked} left to kreadconfig6", files.len());
    }
}
