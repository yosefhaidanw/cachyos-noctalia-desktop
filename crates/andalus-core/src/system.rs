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

#[derive(Debug, Default, Serialize)]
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
    pub services: BTreeSet<String>,
    pub user_services: BTreeSet<String>,
    pub groups: BTreeSet<String>,
    pub has_paru: bool,
    pub has_flatpak: bool,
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

impl System {
    pub fn probe() -> System {
        let (os_id, os_like, os_name) = os_release();
        let (packages, provides) = local_packages(Path::new("/var/lib/pacman/local"));
        let repo_of = output("pacman", &["-Sl"], 30)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let mut it = l.split_whitespace();
                let repo = it.next()?;
                let name = it.next()?;
                Some((name.to_string(), repo.to_string()))
            })
            .collect();
        let has_flatpak = have("flatpak");
        let flatpaks = if has_flatpak {
            output("flatpak", &["list", "--app", "--columns=application"], 15)
                .unwrap_or_default()
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        } else {
            BTreeSet::new()
        };
        // the group database (`id -nG <user>`), not this session's groups: a group added since the
        // login counts (the session only gets it at the next login)
        let user = output("id", &["-un"], 5).unwrap_or_default().trim().to_string();
        let groups = if user.is_empty() { output("id", &["-nG"], 5) } else { output("id", &["-nG", &user], 5) };
        let groups = groups.unwrap_or_default().split_whitespace().map(String::from).collect();
        System {
            os_id,
            os_like,
            os_name,
            kernel: std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_string(),
            desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
            packages,
            repo_of,
            provides,
            flatpaks,
            services: unit_files(false),
            user_services: unit_files(true),
            groups,
            has_paru: have("paru"),
            has_flatpak,
        }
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
    fn desc_parsing() {
        let t = "%NAME%\nfoo\n\n%VERSION%\n1.2-3\n\n%REASON%\n1\n\n%PROVIDES%\nlibfoo.so=1-64\nbar\n\n%DEPENDS%\nglibc>=2.40\nqt6-base\n\n";
        let d = parse_desc(t);
        assert_eq!((d.name.as_str(), d.version.as_str(), d.explicit), ("foo", "1.2-3", false));
        assert_eq!(d.provides, vec!["libfoo.so", "bar"]);
        assert_eq!(d.depends, vec!["glibc", "qt6-base"]);
        assert!(parse_desc("%NAME%\nx\n\n%VERSION%\n1\n").explicit, "no %REASON% = explicit");
    }
}
