//! Where the data files live: `$ANDALUS_DATA`, else `/usr/share/andalus` (installed), else the
//! repository's `data/` (development builds), plus the repository root for files that tweaks
//! compare against (`system/`, `brave/`, `dotfiles/`).
use std::path::{Path, PathBuf};

#[cfg(not(andalus_packaged))]
fn repo_data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

/// The package (`RUSTFLAGS=--cfg andalus_packaged`, packaging/arch/PKGBUILD) has no repository to
/// fall back to, and no build path in its binaries.
#[cfg(andalus_packaged)]
fn repo_data() -> PathBuf {
    PathBuf::from("/usr/share/andalus")
}

static FORCED: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Pin the data directory (the root helper uses `/usr/share/andalus`, whatever the environment says).
pub fn force_dir(p: PathBuf) {
    let _ = FORCED.set(p);
}

pub fn dir() -> PathBuf {
    if let Some(p) = FORCED.get() {
        return p.clone();
    }
    if let Some(v) = std::env::var_os("ANDALUS_DATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(v);
    }
    // the unit tests check the repository's data, not an installed (older) copy
    #[cfg(all(test, not(andalus_packaged)))]
    return repo_data();
    #[allow(unreachable_code)]
    let sys = PathBuf::from("/usr/share/andalus");
    if sys.join("catalog/apps.toml").exists() {
        return sys;
    }
    repo_data()
}

/// Root that relative `source` paths of tweaks resolve against: the data dir's parent in the
/// repository (so `system/etc/keyd/default.conf` works), or the data dir itself when installed.
pub fn files_root() -> PathBuf {
    let d = dir();
    if d.join("system").is_dir() {
        return d;
    }
    match d.parent() {
        Some(p) if p.join("system").is_dir() => p.to_path_buf(),
        _ => d,
    }
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// Leave a folder that was deleted under us (an installer's download folder, for example), or any
/// folder with `always`: what we start inherits it, and a program without a folder may not work
/// (Ghostty 1.4 then drops all its settings and runs nothing).
pub fn settle_folder(always: bool) {
    let gone = std::env::current_dir().map_or(true, |d| !d.exists());
    if gone || always {
        let _ = std::env::set_current_dir(home()).or_else(|_| std::env::set_current_dir("/"));
    }
}

/// `~/x` → `$HOME/x`. A `~/` path that would leave the home directory (`..`) becomes an
/// impossible path, so it can never be written.
pub fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) if Path::new(rest).components().all(|c| matches!(c, std::path::Component::Normal(_))) => home().join(rest),
        Some(_) => PathBuf::from("/nonexistent/andalus-refused"),
        None => PathBuf::from(p),
    }
}

/// Every `*.toml` in a directory, sorted (missing directory = none).
pub fn tomls(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

pub fn read(p: &Path) -> crate::Result<String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

/// The format of the data files this Andalus writes and reads: `schema = 1` before a file's first
/// table. It goes up when an older Andalus would read a file wrongly; a new field alone is not
/// that (docs/16-data.md).
pub const SCHEMA: u32 = 1;

/// The `schema = N` line before the first table: (its place in the text, N).
fn schema_line(text: &str) -> Option<(std::ops::Range<usize>, &str)> {
    let mut at = 0;
    for l in text.split_inclusive('\n') {
        let t = l.trim_start();
        if t.starts_with('[') {
            return None;
        }
        if let Some(v) = t.strip_prefix("schema").and_then(|r| r.trim_start().strip_prefix('=')) {
            return Some((at..at + l.trim_end_matches('\n').len(), v.split('#').next().unwrap_or("").trim()));
        }
        at += l.len();
    }
    None
}

/// Which format a file is in (None: it does not say, so it is from before 0.11 and reads as 1).
/// One made for a newer Andalus is refused, in words for the person who has it.
pub fn schema(text: &str, name: &str) -> crate::Result<Option<u32>> {
    let Some((_, v)) = schema_line(text) else { return Ok(None) };
    match v.parse::<u32>() {
        Ok(n) if n > SCHEMA => Err(t!("data_newer", "{} was made for a newer Andalus: update Andalus Center and Andalus Studio, then try again", name).render(crate::l10n::session_lang())),
        Ok(n) if n > 0 => Ok(Some(n)),
        _ => Err(format!("{name}: schema = {v} is not a number from 1 on")),
    }
}

/// A data file's text as `T`. `T` says what it knows (`deny_unknown_fields`): a slip in a field's
/// name is an error, not a setting that silently does nothing.
pub fn parse_toml<T: serde::de::DeserializeOwned>(text: &str, name: &str) -> crate::Result<T> {
    schema(text, name)?;
    // (the line is about the file, not a field of `T`; blanks keep the line numbers of errors)
    let own = schema_line(text).map(|(at, _)| format!("{}{}", &text[..at.start], &text[at.end..]));
    toml::from_str(own.as_deref().unwrap_or(text)).map_err(|e| format!("{name}: {e}"))
}

/// Read a data file ([`parse_toml`]).
pub fn read_toml<T: serde::de::DeserializeOwned>(p: &Path) -> crate::Result<T> {
    parse_toml(&read(p)?, &p.display().to_string())
}

/// kind → (old id → the id of now, "" = nothing took its place): data/renamed.toml.
pub type Renamed = std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>;

pub fn renamed() -> &'static Renamed {
    static R: std::sync::OnceLock<Renamed> = std::sync::OnceLock::new();
    R.get_or_init(|| read_toml(&dir().join("renamed.toml")).unwrap_or_default())
}

/// The id of now for one that a history, a profile or an exported look names. `kind` as in the
/// translations: app, preset, tweak, task, look_preset, …
pub fn current_id<'a>(kind: &str, id: &'a str) -> &'a str {
    renamed().get(kind).and_then(|m| m.get(id)).map_or(id, String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize, Debug, PartialEq)]
    #[serde(deny_unknown_fields)]
    struct F {
        a: u32,
    }

    #[test]
    fn the_schema_line() {
        let p = |t: &str| parse_toml::<F>(t, "x.toml");
        assert_eq!(p("a = 1\n"), Ok(F { a: 1 }), "from before the line existed");
        assert_eq!(p("# about it\n\nschema = 1   # the format\na = 1\n"), Ok(F { a: 1 }));
        let e = p("schema = 99\nwhat = \"ever\"\n").unwrap_err();
        assert!(e.contains("x.toml") && (e.contains("newer Andalus") || e.contains("أحدث")), "{e}");
        assert!(p("schema = \"one\"\na = 1\n").is_err());
        // a slip in a name is an error that says where
        let e = p("schema = 1\na = 1\nb = 2\n").unwrap_err();
        assert!(e.contains("line 3") && e.contains('b'), "{e}");
        // a field called schema inside a table is that table's
        assert_eq!(schema("[x]\nschema = 9\n", "x"), Ok(None));
    }

    #[test]
    fn old_ids_are_known() {
        assert_eq!(current_id("tweak", "look-buttons-macos"), "look-buttons-windows-plain");
        assert_eq!(current_id("preset", "reference"), "andalus");
        assert_eq!(current_id("app", "firefox"), "firefox");
    }

    /// Every directory under `data/` goes into the package's /usr/share/andalus: v0.7.0 shipped
    /// without `data/appearance`, and every page of Andalus Center then failed to load its data.
    #[test]
    fn package_ships_every_data_dir() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(pkgbuild) = std::fs::read_to_string(root.join("packaging/arch/PKGBUILD")) else { return };
        let Ok(dirs) = std::fs::read_dir(root.join("data")) else { return };
        let line = pkgbuild.lines().find(|l| l.contains("cp -r") && l.contains("data/catalog")).expect("the PKGBUILD copies data/");
        for d in dirs.flatten().filter(|d| d.path().is_dir()) {
            let name = format!("data/{}", d.file_name().to_string_lossy());
            assert!(line.split_whitespace().any(|w| w == name), "packaging/arch/PKGBUILD does not install {name}");
        }
        for f in ["data/renamed.toml", "data/ids.txt"] {
            assert!(pkgbuild.split_whitespace().any(|w| w == f), "packaging/arch/PKGBUILD does not install {f}");
        }
    }
}
