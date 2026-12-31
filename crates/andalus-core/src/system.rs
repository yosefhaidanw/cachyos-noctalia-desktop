//! Read-only probe of the running system. No root, nothing written.
//!
//! Packages come straight from pacman's local database (`/var/lib/pacman/local/*/desc`: name,
//! version, install reason) and `pacman -Sl` (what the enabled repos offer). That avoids linking
//! libalpm, whose ABI changes with pacman releases. Flatpaks from `flatpak list`, services from
//! `systemctl list-unit-files`.
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Default, Serialize)]
pub struct LocalPkg {
    pub version: String,
    /// installed explicitly (not only as a dependency)
    pub explicit: bool,
    /// names it depends on (version constraints dropped)
    #[serde(skip)]
    pub depends: Vec<String>,
    /// names it provides (version constraints dropped)
    #[serde(skip)]
    pub provides: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct System {
    pub os_id: String,
    pub os_like: Vec<String>,
    pub os_name: String,
    pub kernel: String,
    pub desktop: String,
    pub packages: BTreeMap<String, LocalPkg>,
    /// package -> repo, for everything the enabled repos offer
    pub repo_of: BTreeMap<String, String>,
    /// virtual names (`provides`) of installed packages -> the packages providing them
    pub provides: BTreeMap<String, Vec<String>>,
    pub flatpaks: BTreeSet<String>,
    /// those of them that only this account has
    pub flatpaks_own: BTreeSet<String>,
    pub services: BTreeSet<String>,
    pub user_services: BTreeSet<String>,
    pub groups: BTreeSet<String>,
    pub has_paru: bool,
    pub has_flatpak: bool,
    /// Off (None) unless a caller turns it on for one pass over the checks: see [`Memo`].
    #[serde(skip)]
    pub memo: Option<std::sync::Arc<Memo>>,
}

/// Answers shared by the checks of one pass over all tweaks: a task script or GSettings key that
/// several tweaks ask about is read once (Center's start-up asks some task checks five times).
/// Only for a pass that ends before anything is changed; a new probe starts without one.
#[derive(Default)]
pub struct Memo {
    pub tasks: Cells<Option<i32>>,
    pub gsettings: Cells<Option<String>>,
    pub gsettings_has: Cells<bool>,
}

impl std::fmt::Debug for Memo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Memo")
    }
}

/// One answer per key, computed once even when several threads ask at the same time.
pub struct Cells<V>(std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<std::sync::OnceLock<V>>>>);

impl<V> Default for Cells<V> {
    fn default() -> Self {
        Cells(Default::default())
    }
}

impl<V: Clone> Cells<V> {
    pub fn get(&self, key: &str, f: impl FnOnce() -> V) -> V {
        let cell = self.0.lock().unwrap_or_else(|e| e.into_inner()).entry(key.to_string()).or_default().clone();
        cell.get_or_init(f).clone()
    }
}

impl System {
    /// `f()`, or the answer this pass already has for `key` (see [`Memo`]).
    pub fn task_memo(&self, key: &str, f: impl FnOnce() -> Option<i32>) -> Option<i32> {
        match &self.memo {
            Some(m) => m.tasks.get(key, f),
            None => f(),
        }
    }

    pub fn gsettings_get(&self, schema: &str, key: &str) -> Option<String> {
        let f = || crate::settings::gsettings_get(schema, key);
        match &self.memo {
            Some(m) => m.gsettings.get(&format!("{schema} {key}"), f),
            None => f(),
        }
    }

    pub fn gsettings_has(&self, schema: &str, key: &str) -> bool {
        let f = || crate::settings::gsettings_has(schema, key);
        match &self.memo {
            Some(m) => m.gsettings_has.get(&format!("{schema} {key}"), f),
            None => f(),
        }
    }
}

/// Run a command with a deadline; stdout on success.
pub fn output(prog: &str, args: &[&str], secs: u64) -> Option<String> {
    run_output(Command::new(prog).args(args), secs)
}

/// [`output`] in the C locale, for output that is parsed: tools such as chwd translate their table
/// headers (Arabic "الاسم" for "Name"), and chwd reads `LANGUAGE` and `LC_MESSAGES` even when
/// `LC_ALL=C` is set, so every locale variable is cleared first.
pub fn output_c(prog: &str, args: &[&str], secs: u64) -> Option<String> {
    let mut c = Command::new(prog);
    c.args(args);
    for (k, _) in std::env::vars_os() {
        if k.to_str().is_some_and(|k| k.starts_with("LC_") || k == "LANGUAGE" || k == "LANG") {
            c.env_remove(&k);
        }
    }
    c.env("LANG", "C").env("LC_ALL", "C");
    run_output(&mut c, secs)
}

fn run_output(cmd: &mut Command, secs: u64) -> Option<String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut out, &mut s);
        let _ = tx.send(());
        s
    });
    let start = std::time::Instant::now();
    let limit = std::time::Duration::from_secs(secs);
    // the output ends when the program does (no polling meanwhile); then the exit status below
    let _ = rx.recv_timeout(limit);
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                let s = reader.join().ok()?;
                return st.success().then_some(s);
            }
            Ok(None) if start.elapsed().as_secs() < secs => std::thread::sleep(std::time::Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

pub fn have(prog: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
        .unwrap_or(false)
}

fn os_release() -> (String, Vec<String>, String) {
    let t = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let get = |k: &str| {
        t.lines()
            .find_map(|l| l.strip_prefix(&format!("{k}=")))
            .map(|v| v.trim_matches('"').to_string())
            .unwrap_or_default()
    };
    (get("ID"), get("ID_LIKE").split_whitespace().map(String::from).collect(), get("PRETTY_NAME"))
}

/// One `desc` file of the local database.
struct Desc {
    name: String,
    version: String,
    explicit: bool,
    provides: Vec<String>,
    depends: Vec<String>,
}

fn bare(l: &str) -> String {
    l.split(['=', '<', '>', ':']).next().unwrap_or(l).trim().to_string()
}

/// Parse one `desc` file of the local database.
fn parse_desc(t: &str) -> Desc {
    let (mut name, mut ver, mut explicit, mut provides, mut depends) = (String::new(), String::new(), true, vec![], vec![]);
    let mut field = "";
    for l in t.lines() {
        if l.starts_with('%') && l.ends_with('%') {
            field = l;
            continue;
        }
        if l.is_empty() {
            continue;
        }
        match field {
            "%NAME%" => name = l.to_string(),
            "%VERSION%" => ver = l.to_string(),
            "%REASON%" => explicit = l.trim() != "1",
            "%PROVIDES%" => provides.push(bare(l)),
            "%DEPENDS%" => depends.push(bare(l)),
            _ => {}
        }
    }
    Desc { name, version: ver, explicit, provides, depends }
}

fn local_packages(db: &Path) -> (BTreeMap<String, LocalPkg>, BTreeMap<String, Vec<String>>) {
    let mut pkgs = BTreeMap::new();
    let mut prov: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Ok(rd) = std::fs::read_dir(db) {
        for e in rd.flatten() {
            let Ok(t) = std::fs::read_to_string(e.path().join("desc")) else { continue };
            let d = parse_desc(&t);
            if !d.name.is_empty() {
                for v in &d.provides {
                    prov.entry(v.clone()).or_default().push(d.name.clone());
                }
                pkgs.insert(d.name, LocalPkg { version: d.version, explicit: d.explicit, depends: d.depends, provides: d.provides });
            }
        }
    }
    (pkgs, prov)
}

/// `flatpak list --app --columns=application,installation`: all, and those of this account alone.
fn flatpak_list(t: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let all: Vec<(&str, &str)> = t.lines().map(|l| l.split_once('\t').unwrap_or((l, ""))).map(|(a, i)| (a.trim(), i.trim())).filter(|(a, _)| !a.is_empty()).collect();
    let of = |own: bool| all.iter().filter(|(_, i)| (*i == "user") == own).map(|(a, _)| a.to_string()).collect::<BTreeSet<String>>();
    let own = of(true).difference(&of(false)).cloned().collect();
    (all.iter().map(|(a, _)| a.to_string()).collect(), own)
}

fn unit_files(user: bool) -> BTreeSet<String> {
    let mut args = vec!["list-unit-files", "--state=enabled", "--no-legend", "--no-pager"];
    if user {
        args.insert(0, "--user");
    }
    output("systemctl", &args, 10)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_whitespace().next().map(String::from))
        .collect()
}

/// package -> repo: `pacman -Sl`, or the copy saved after the last run while pacman's
/// configuration and sync databases are unchanged (the list only changes with them: -Sl reads
/// nothing else; ~170 ms and 25k lines otherwise).
fn repo_list() -> BTreeMap<String, String> {
    let key = sync_key();
    let cache = crate::state::dir().join("repo-of.cache");
    if let Some(k) = &key {
        if let Ok(t) = std::fs::read_to_string(&cache) {
            if let Some(body) = t.strip_prefix(k.as_str()).and_then(|r| r.strip_prefix('\n')) {
                return body.lines().filter_map(|l| l.split_once(' ')).map(|(n, r)| (n.to_string(), r.to_string())).collect();
            }
        }
    }
    let Some(out) = output("pacman", &["-Sl"], 30) else { return BTreeMap::new() };
    let m: BTreeMap<String, String> = out
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let repo = it.next()?;
            let name = it.next()?;
            Some((name.to_string(), repo.to_string()))
        })
        .collect();
    // the key again: a database synced meanwhile makes this copy stale at once
    if let Some(k) = key.filter(|k| sync_key().as_ref() == Some(k)) {
        let mut t = String::with_capacity(m.len() * 24 + k.len() + 1);
        t.push_str(&k);
        t.push('\n');
        for (n, r) in &m {
            t.push_str(n);
            t.push(' ');
            t.push_str(r);
            t.push('\n');
        }
        let tmp = cache.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::create_dir_all(crate::state::dir()).is_ok() && std::fs::write(&tmp, t).is_ok() && std::fs::rename(&tmp, &cache).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    m
}

/// `pacman -Qdtq`: what was installed for another package and is needed by none now; None where there
/// are none. The answer is kept: it changes only with what is installed (names, versions, and which
/// of it is wanted for itself), and `sys` has just read that. (~110 ms of processor time otherwise, at
/// every start of the window.)
pub fn unneeded(sys: &System) -> Option<String> {
    let ask = || output("pacman", &["-Qdtq"], 15);
    // (a system made up in a test says nothing about this PC)
    if sys.packages.is_empty() {
        return ask();
    }
    let mut h = 0xcbf29ce484222325u64;
    for (n, p) in &sys.packages {
        for b in n.bytes().chain([0]).chain(p.version.bytes()).chain([p.explicit as u8, 0]) {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    let key = format!("unneeded 1 {h:016x} {}", sys.packages.len());
    let keep = crate::state::dir().join("unneeded.cache");
    if let Some(body) = std::fs::read_to_string(&keep).ok().and_then(|t| Some(t.strip_prefix(&key)?.strip_prefix('\n')?.to_string())) {
        return (!body.is_empty()).then_some(body);
    }
    let said = ask();
    // (None is also "no answer": only kept when pacman itself is well)
    if said.is_some() || output("pacman", &["-Q", "pacman"], 15).is_some() {
        let tmp = keep.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::create_dir_all(crate::state::dir()).is_ok() && std::fs::write(&tmp, format!("{key}\n{}", said.as_deref().unwrap_or_default())).is_ok() && std::fs::rename(&tmp, &keep).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    said
}

/// What `pacman -Sl` depends on: pacman.conf and the files it may include (/etc/pacman.d), and the
/// sync databases (name, size, modification time each). None when pacman.conf moves the
/// databases (DBPath) or cannot be read: then no copy is used.
fn sync_key() -> Option<String> {
    let conf = std::fs::read_to_string("/etc/pacman.conf").ok()?;
    if conf.lines().any(|l| l.trim_start().starts_with("DBPath")) {
        return None;
    }
    let stamp = |p: &Path| -> Option<String> {
        let m = std::fs::metadata(p).ok()?;
        let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(format!("{}:{}:{}.{}", p.display(), m.len(), t.as_secs(), t.subsec_nanos()))
    };
    let mut parts = vec!["repo-of 1".to_string(), stamp(Path::new("/etc/pacman.conf"))?];
    for dir in ["/etc/pacman.d", "/var/lib/pacman/sync"] {
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        files.sort();
        for f in files {
            parts.push(stamp(&f)?);
        }
    }
    Some(parts.join("|"))
}

impl System {
    pub fn probe() -> System {
        // the commands (pacman -Sl ~170 ms, flatpak, id, systemctl) side by side, the local
        // database meanwhile
        std::thread::scope(|s| {
            let repo_of = s.spawn(repo_list);
            let has_flatpak = have("flatpak");
            let flatpaks = s.spawn(move || {
                if has_flatpak {
                    flatpak_list(&output_c("flatpak", &["list", "--app", "--columns=application,installation"], 15).unwrap_or_default())
                } else {
                    Default::default()
                }
            });
            // the group database (`id -nG <user>`), not this session's groups: a group added since
            // the login counts (the session only gets it at the next login)
            let groups = s.spawn(|| {
                let user = output("id", &["-un"], 5).unwrap_or_default().trim().to_string();
                let groups = if user.is_empty() { output("id", &["-nG"], 5) } else { output("id", &["-nG", &user], 5) };
                groups.unwrap_or_default().split_whitespace().map(String::from).collect::<BTreeSet<String>>()
            });
            let services = s.spawn(|| unit_files(false));
            let user_services = s.spawn(|| unit_files(true));
            let (os_id, os_like, os_name) = os_release();
            let (packages, provides) = local_packages(Path::new("/var/lib/pacman/local"));
            let (flatpaks, flatpaks_own) = flatpaks.join().unwrap_or_default();
            System {
                os_id,
                os_like,
                os_name,
                kernel: std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_string(),
                desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
                packages,
                repo_of: repo_of.join().unwrap_or_default(),
                provides,
                flatpaks,
                flatpaks_own,
                services: services.join().unwrap_or_default(),
                user_services: user_services.join().unwrap_or_default(),
                groups: groups.join().unwrap_or_default(),
                has_paru: have("paru"),
                has_flatpak,
                memo: None,
            }
        })
    }

    pub fn installed(&self, pkg: &str) -> bool {
        self.packages.contains_key(pkg) || self.provides.contains_key(pkg)
    }

    /// The installed package(s) that satisfy `pkg`: itself, or what provides it.
    pub fn satisfied_by(&self, pkg: &str) -> Vec<String> {
        if self.packages.contains_key(pkg) {
            return vec![pkg.to_string()];
        }
        self.provides.get(pkg).cloned().unwrap_or_default()
    }

    /// Installed packages that depend on `pkg` (on its name or on something it provides), other
    /// than those in `except`: `pacman -R pkg` would refuse while any of them stays.
    pub fn required_by(&self, pkg: &str, except: &[String]) -> Vec<String> {
        let Some(me) = self.packages.get(pkg) else { return vec![] };
        let names: Vec<&str> = std::iter::once(pkg).chain(me.provides.iter().map(String::as_str)).collect();
        self.packages
            .iter()
            .filter(|(n, p)| n.as_str() != pkg && !except.contains(n) && p.depends.iter().any(|d| names.contains(&d.as_str())))
            .map(|(n, _)| n.clone())
            .collect()
    }

    /// Which of `going` pacman would not remove, as something that stays needs them, with what that
    /// is. They are taken out of `going`; what these need in turn stays, too.
    pub fn held_back(&self, going: &mut Vec<String>) -> Vec<(String, Vec<String>)> {
        let mut held = vec![];
        loop {
            let stays = |p: &String| self.packages.contains_key(p) && !going.contains(p);
            let mut now: Vec<(String, Vec<String>)> = vec![];
            for g in going.iter() {
                let Some(me) = self.packages.get(g) else { continue };
                let names: Vec<&String> = std::iter::once(g).chain(&me.provides).collect();
                // another one that stays may provide the same
                let only = |d: &String| names.contains(&d) && !stays(d) && !self.provides.get(d).is_some_and(|v| v.iter().any(stays));
                let by: Vec<String> = self.packages.iter().filter(|(n, p)| stays(n) && p.depends.iter().any(only)).map(|(n, _)| n.clone()).collect();
                if !by.is_empty() {
                    now.push((g.clone(), by));
                }
            }
            if now.is_empty() {
                return held;
            }
            going.retain(|g| !now.iter().any(|(p, _)| p == g));
            held.extend(now);
        }
    }

    /// Arch or a derivative (the only family with a backend so far).
    pub fn is_arch(&self) -> bool {
        self.os_id == "arch" || self.os_like.iter().any(|l| l == "arch")
    }

    /// Installed packages that no enabled repo offers (AUR and local builds).
    pub fn foreign(&self) -> Vec<&str> {
        self.packages.keys().filter(|p| !self.repo_of.contains_key(*p)).map(String::as_str).collect()
    }

    /// Enabled unit, system (`user = false`) or user.
    pub fn service_enabled(&self, unit: &str, user: bool) -> bool {
        let set = if user { &self.user_services } else { &self.services };
        set.contains(unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatpaks_of_one_account() {
        let (all, own) = flatpak_list("org.a.B\tsystem\norg.c.D\tuser\norg.e.F\tuser\norg.e.F\tsystem\n\n");
        assert_eq!(all.len(), 3);
        assert_eq!(own.into_iter().collect::<Vec<_>>(), ["org.c.D"], "one that is there twice can be removed for the PC");
    }

    #[test]
    fn what_is_needed_is_held_back() {
        let mut s = System::default();
        let mut add = |n: &str, dep: &[&str], prov: &[&str]| {
            let v = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
            for p in prov {
                s.provides.entry(p.to_string()).or_default().push(n.to_string());
            }
            s.packages.insert(n.into(), LocalPkg { depends: v(dep), provides: v(prov), ..Default::default() });
        };
        add("player", &["codec", "ui"], &[]);
        add("codec", &["bits"], &[]);
        add("bits", &[], &[]);
        add("ui", &[], &[]);
        add("jack-a", &[], &["jack"]);
        add("jack-b", &[], &["jack"]);
        add("synth", &["jack"], &[]);
        let held = |l: &[&str]| {
            let mut g: Vec<String> = l.iter().map(|x| x.to_string()).collect();
            let h = s.held_back(&mut g);
            (g, h.into_iter().map(|(p, by)| format!("{p}<{}", by.join(","))).collect::<Vec<_>>())
        };
        assert_eq!(held(&["player", "codec", "bits"]).0.len(), 3, "all of them together");
        assert_eq!(held(&["codec"]), (vec![], vec!["codec<player".to_string()]));
        // what a held one needs is held, too
        assert_eq!(held(&["bits", "codec"]).1, ["codec<player", "bits<codec"]);
        assert_eq!(held(&["jack-a"]).0, ["jack-a"], "the other one does");
        assert_eq!(held(&["jack-a", "jack-b"]).1.len(), 2);
        assert!(held(&["not-here"]).1.is_empty());
    }

    #[test]
    fn desc_parsing() {
        let t = "%NAME%\nfoo\n\n%VERSION%\n1.2-3\n\n%REASON%\n1\n\n%PROVIDES%\nlibfoo.so=1-64\nbar\n\n%DEPENDS%\nglibc>=2.40\nqt6-base\n\n";
        let d = parse_desc(t);
        assert_eq!((d.name.as_str(), d.version.as_str(), d.explicit), ("foo", "1.2-3", false));
        assert_eq!(d.provides, vec!["libfoo.so", "bar"]);
        assert_eq!(d.depends, vec!["glibc", "qt6-base"]);
        assert!(parse_desc("%NAME%\nx\n\n%VERSION%\n1\n").explicit, "no %REASON% = explicit");
    }
}
