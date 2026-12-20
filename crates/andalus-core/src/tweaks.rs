//! Tweaks: named system or desktop settings made of typed actions (`data/tweaks/*.toml`).
//!
//! Every action can be *checked* without root and without changing anything; the plan lists the
//! actions whose check fails. There is deliberately no "run this shell snippet" action: the root
//! helper (phase 3) only executes these types, with their arguments validated.
use crate::system::{output, System};
use crate::{data, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    pub fn list(&self) -> Vec<String> {
        match self {
            OneOrMany::One(s) => vec![s.clone()],
            OneOrMany::Many(v) => v.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitState {
    Enabled,
    Disabled,
    Masked,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    /// install / remove packages (pacman; AUR names go through paru)
    Packages {
        #[serde(default)]
        install: Vec<String>,
        #[serde(default)]
        remove: Vec<String>,
    },
    /// systemd unit state; `user = true` for user units
    Service {
        unit: String,
        state: UnitState,
        #[serde(default)]
        user: bool,
    },
    /// a whole file with the content of `source` (relative to the repository / data root)
    File {
        path: String,
        source: String,
        #[serde(default)]
        mode: Option<String>,
    },
    /// one KDE config key (kwriteconfig6)
    Kconfig {
        file: String,
        group: OneOrMany,
        key: String,
        value: String,
    },
    /// power-profiles-daemon default profile
    PowerProfile { profile: String },
    /// add the user to a group (gamemode, docker, libvirt, ...)
    GroupAdd { group: String },
    /// default application for a MIME type (xdg-mime, user)
    DefaultApp { desktop: String, mime: String },
    /// turn the ufw firewall on (default policy: deny incoming, allow outgoing)
    UfwEnable,
    /// ufw: allow `ports` (e.g. "53317", "1714:1764") from the local network or a CIDR
    UfwAllow {
        ports: String,
        #[serde(default = "any")]
        proto: String,
        #[serde(default = "lan")]
        from: String,
        #[serde(default)]
        comment: String,
    },
}

fn any() -> String {
    "any".into()
}
fn lan() -> String {
    "lan".into()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Tweak {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    /// linutil-style flags shown as badges: root, package, removal, service, file, firewall,
    /// desktop, kernel, boot
    #[serde(default)]
    pub risk: Vec<String>,
    /// only applies when these packages are installed (or about to be)
    #[serde(default)]
    pub when_installed: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(rename = "action", default)]
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum Check {
    /// already in the wanted state
    Ok,
    /// needs this change
    Needed(String),
    /// cannot tell without root (or the tool is missing)
    Unknown(String),
}

#[derive(Debug, Deserialize)]
struct TweakFile {
    #[serde(default)]
    tweak: Vec<Tweak>,
}

pub fn load() -> Result<Vec<Tweak>> {
    let mut v = vec![];
    for p in data::tomls(&data::dir().join("tweaks")) {
        let f: TweakFile = toml::from_str(&data::read(&p)?).map_err(|e| format!("{}: {e}", p.display()))?;
        v.extend(f.tweak);
    }
    let mut ids = std::collections::BTreeSet::new();
    for t in &v {
        if !ids.insert(t.id.clone()) {
            return Err(format!("duplicate tweak id '{}'", t.id));
        }
        if t.actions.is_empty() {
            return Err(format!("tweak '{}' has no action", t.id));
        }
    }
    Ok(v)
}

/// Tweaks plus one synthetic tweak `app:<id>` per catalog app with `setup` actions (applied when
/// the app is installed), so the helper can validate file actions of both the same way.
pub fn with_apps(mut tweaks: Vec<Tweak>, cat: &crate::catalog::Catalog) -> Vec<Tweak> {
    for a in cat.apps.iter().filter(|a| !a.setup.is_empty()) {
        tweaks.push(Tweak {
            id: format!("app:{}", a.id),
            name: format!("{}: setup", a.name),
            description: format!("Set up {} after installing it", a.name),
            category: "apps".into(),
            risk: vec![],
            when_installed: vec![],
            notes: String::new(),
            actions: a.setup.clone(),
        });
    }
    tweaks
}

pub fn source_path(source: &str) -> PathBuf {
    data::files_root().join(source)
}

fn private_net(cidr: &str) -> bool {
    let ip = cidr.split('/').next().unwrap_or("");
    let o: Vec<u8> = ip.split('.').filter_map(|x| x.parse().ok()).collect();
    o.len() == 4 && (o[0] == 10 || (o[0] == 172 && (16..32).contains(&o[1])) || (o[0] == 192 && o[1] == 168))
}

impl Action {
    /// True when the action needs root to apply.
    pub fn needs_root(&self) -> bool {
        match self {
            Action::Packages { .. } | Action::PowerProfile { .. } | Action::UfwAllow { .. } | Action::GroupAdd { .. } | Action::UfwEnable => true,
            Action::DefaultApp { .. } => false,
            Action::Service { user, .. } => !user,
            Action::File { path, .. } => !path.starts_with("~/"),
            Action::Kconfig { .. } => false,
        }
    }

    /// One line for the plan.
    pub fn describe(&self) -> String {
        match self {
            Action::Packages { install, remove } => {
                let mut s = vec![];
                if !install.is_empty() {
                    s.push(format!("install {}", install.join(" ")));
                }
                if !remove.is_empty() {
                    s.push(format!("remove {}", remove.join(" ")));
                }
                s.join("; ")
            }
            Action::Service { unit, state, user } => {
                let verb = match state {
                    UnitState::Enabled => "enable --now",
                    UnitState::Disabled => "disable --now",
                    UnitState::Masked => "mask --now",
                };
                format!("systemctl{} {verb} {unit}", if *user { " --user" } else { "" })
            }
            Action::File { path, source, .. } => format!("write {path} (from {source})"),
            Action::Kconfig { file, group, key, value } => {
                format!("{file} [{}] {key}={value}", group.list().join("]["))
            }
            Action::PowerProfile { profile } => format!("power profile: {profile} (also after reboot)"),
            Action::GroupAdd { group } => format!("add you to the '{group}' group (takes effect at the next login)"),
            Action::DefaultApp { desktop, mime } => format!("default app for {mime}: {desktop}"),
            Action::UfwEnable => "firewall on (deny incoming by default)".into(),
            Action::UfwAllow { ports, proto, from, comment } => {
                let c = if comment.is_empty() { String::new() } else { format!("  ({comment})") };
                format!("firewall: allow {proto} {ports} from {from}{c}")
            }
        }
    }

    /// Read-only check against the probed system.
    pub fn check(&self, sys: &System) -> Check {
        match self {
            Action::Packages { install, remove } => {
                let missing: Vec<&str> = install.iter().filter(|p| !sys.installed(p)).map(String::as_str).collect();
                let present: Vec<&str> = remove.iter().filter(|p| sys.packages.contains_key(*p)).map(String::as_str).collect();
                let mut s = vec![];
                if !missing.is_empty() {
                    s.push(format!("install {}", missing.join(" ")));
                }
                if !present.is_empty() {
                    s.push(format!("remove {}", present.join(" ")));
                }
                if s.is_empty() { Check::Ok } else { Check::Needed(s.join("; ")) }
            }
            Action::Service { unit, state, user } => {
                let args: Vec<&str> = if *user { vec!["--user", "is-enabled", unit] } else { vec!["is-enabled", unit] };
                // `is-enabled` prints the state and exits non-zero for disabled/masked: read it anyway
                let got = std::process::Command::new("systemctl")
                    .args(&args)
                    .stderr(std::process::Stdio::null())
                    .output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                    .unwrap_or_default();
                let ok = match state {
                    UnitState::Enabled => matches!(got.as_str(), "enabled" | "enabled-runtime" | "static" | "alias"),
                    UnitState::Disabled => matches!(got.as_str(), "disabled" | "" | "not-found"),
                    UnitState::Masked => got.starts_with("masked"),
                };
                if ok { Check::Ok } else { Check::Needed(format!("{} (now: {})", self.describe(), if got.is_empty() { "unknown" } else { &got })) }
            }
            Action::File { path, source, .. } => {
                let want = match std::fs::read(source_path(source)) {
                    Ok(b) => b,
                    Err(e) => return Check::Unknown(format!("source {source}: {e}")),
                };
                match std::fs::read(data::expand(path)) {
                    Ok(have) if have == want => Check::Ok,
                    Ok(_) => Check::Needed(format!("{path} differs from {source}")),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Check::Needed(format!("{path} is missing")),
                    Err(e) => Check::Unknown(format!("{path}: {e}")),
                }
            }
            Action::Kconfig { file, group, key, value } => {
                let mut args = vec!["--file".to_string(), file.clone()];
                for g in group.list() {
                    args.push("--group".into());
                    args.push(g);
                }
                args.push("--key".into());
                args.push(key.clone());
                let a: Vec<&str> = args.iter().map(String::as_str).collect();
                match output("kreadconfig6", &a, 5) {
                    Some(v) if v.trim_end_matches('\n') == value => Check::Ok,
                    Some(v) => Check::Needed(format!("{} (now: '{}')", self.describe(), v.trim())),
                    None => Check::Unknown("kreadconfig6 is not available".into()),
                }
            }
            Action::PowerProfile { profile } => {
                // the daemon keeps the last choice across reboots in its state file
                match output("powerprofilesctl", &["get"], 5) {
                    Some(v) if v.trim() == profile => Check::Ok,
                    Some(v) => Check::Needed(format!("power profile {} -> {profile}", v.trim())),
                    None => Check::Unknown("powerprofilesctl is not available".into()),
                }
            }
            Action::GroupAdd { group } => {
                if sys.groups.iter().any(|g| g == group) { Check::Ok } else { Check::Needed(self.describe()) }
            }
            Action::DefaultApp { desktop, mime } => match output("xdg-mime", &["query", "default", mime], 5) {
                Some(v) if v.trim() == desktop => Check::Ok,
                Some(v) => Check::Needed(format!("{} (now: {})", self.describe(), if v.trim().is_empty() { "none" } else { v.trim() })),
                None => Check::Unknown("xdg-mime is not available".into()),
            },
            Action::UfwEnable => match std::fs::read_to_string("/etc/ufw/ufw.conf") {
                Ok(t) if t.lines().any(|l| l.trim() == "ENABLED=yes") => Check::Ok,
                Ok(_) => Check::Needed(self.describe()),
                Err(e) => Check::Unknown(format!("/etc/ufw/ufw.conf: {e}")),
            },
            Action::UfwAllow { ports, proto, from, .. } => {
                let rules = match std::fs::read_to_string("/etc/ufw/user.rules") {
                    Ok(t) => t,
                    Err(e) => return Check::Unknown(format!("/etc/ufw/user.rules: {e}")),
                };
                // "### tuple ### allow <proto> <ports> <dst> <dport-app> <src> [app] in"
                let found = rules.lines().filter_map(|l| l.strip_prefix("### tuple ### ")).any(|t| {
                    let f: Vec<&str> = t.split_whitespace().collect();
                    f.len() >= 6
                        && f[0] == "allow"
                        && (f[1] == proto || proto == "any" && f[1] == "any")
                        && f[2] == ports
                        && (if from == "lan" { private_net(f[5]) } else { f[5] == from })
                });
                // "any" may also be stored as separate tcp + udp rules
                let both = proto == "any"
                    && ["tcp", "udp"].iter().all(|p| {
                        rules.lines().filter_map(|l| l.strip_prefix("### tuple ### ")).any(|t| {
                            let f: Vec<&str> = t.split_whitespace().collect();
                            f.len() >= 6 && f[0] == "allow" && f[1] == *p && f[2] == ports && (if from == "lan" { private_net(f[5]) } else { f[5] == from })
                        })
                    });
                if found || both { Check::Ok } else { Check::Needed(self.describe()) }
            }
        }
    }
}

impl Tweak {
    /// Applies here? (`when_installed` packages present now or in `incoming`)
    pub fn applicable(&self, sys: &System, incoming: &std::collections::BTreeSet<String>) -> bool {
        self.when_installed.iter().all(|p| sys.installed(p) || incoming.contains(p))
    }

    pub fn needs_root(&self) -> bool {
        self.actions.iter().any(Action::needs_root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_tweaks_parse() {
        let t = load().expect("tweaks load");
        assert!(!t.is_empty());
        for tw in &t {
            for a in &tw.actions {
                if let Action::File { source, .. } = a {
                    assert!(source_path(source).exists(), "{}: missing source {source}", tw.id);
                }
            }
        }
    }

    #[test]
    fn lan_ranges() {
        assert!(private_net("192.168.100.0/24") && private_net("10.0.0.0/8") && private_net("172.20.0.0/16"));
        assert!(!private_net("0.0.0.0/0") && !private_net("8.8.8.0/24") && !private_net("172.40.0.0/16"));
    }
}
