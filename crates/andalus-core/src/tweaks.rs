//! Tweaks: named system or desktop settings made of typed actions (`data/tweaks/*.toml`).
//!
//! Every action can be *checked* without root and without changing anything; the plan lists the
//! actions whose check fails. There is deliberately no "run this shell snippet" action: the root
//! helper (phase 3) only executes these types, with their arguments validated.
use crate::l10n::{Arg, Text};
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
    /// make an app the default for its role (data/catalog/roles.toml): the role's MIME types that
    /// its .desktop files list, plus KDE's browser / terminal setting. The .desktop files are
    /// looked up when the step runs, after the app is installed. Made by the plan, not by data.
    RoleDefault {
        role: crate::roles::Role,
        /// the app's name (shown)
        app: String,
        #[serde(default)]
        desktop: String,
        #[serde(default)]
        packages: Vec<String>,
        #[serde(default)]
        flatpak: String,
    },
    /// turn the ufw firewall on (default policy: deny incoming, allow outgoing)
    UfwEnable,
    /// CachyOS driver profiles for the detected hardware (`chwd --autoconfigure`)
    Drivers,
    /// remove orphaned packages (installed as dependencies, no longer needed; never protected ones)
    RemoveOrphans,
    /// a desktop task: `data/tasks/<script>` run once as the user (again when the script changes).
    /// Tasks get `ANDALUS_FILES` (the data root with dotfiles/, system/, ...) in their environment.
    Task { script: String },
    /// ufw: allow `ports` (e.g. "53317", "1714:1764") from the local network or a CIDR
    UfwAllow {
        ports: String,
        #[serde(default = "any")]
        proto: String,
        #[serde(default = "lan")]
        from: String,
        #[serde(default)]
        comment: String,
        /// only when one of these packages or Flatpak ids is installed (or about to be): the
        /// port of an app nobody uses stays closed
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        if_installed: Vec<String>,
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
    /// catalog apps this tweak needs (AUR theme apps, ...): the plan adds them whenever the tweak
    /// still has something to do
    #[serde(default)]
    pub requires_apps: Vec<String>,
    /// conditions ([`CONDITIONS`]) that must all hold here, else the tweak is unavailable (never
    /// planned): "not-laptop", "bluetooth-adapter", "no-ananicy"
    #[serde(default)]
    pub only_if: Vec<String>,
    /// conditions of which one holding means the tweak is already in effect another way
    /// ("ntsync-module": CachyOS loads ntsync itself, the package is for plain Arch)
    #[serde(default)]
    pub done_if: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(rename = "action", default)]
    pub actions: Vec<Action>,
}

/// A whole tweak's state on this PC (`Tweak::state`).
#[derive(Debug, Clone, PartialEq)]
pub enum TweakState {
    /// every action already in the wanted state (or a `done_if` holds)
    Applied,
    /// these changes are needed
    Needed(Vec<Text>),
    /// some checks cannot be made without root
    Unknown(Vec<Text>),
    /// needs these packages first (`when_installed`)
    NotApplicable(Vec<String>),
    /// this PC cannot do it (an `only_if` fails, e.g. no "performance" power profile)
    Unavailable(Vec<Text>),
}

/// The result of one action's check.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum Check {
    /// already in the wanted state
    Ok,
    /// needs this change
    Needed(Text),
    /// cannot tell without root (or the tool is missing)
    Unknown(Text),
    /// this hardware cannot do it (e.g. no "performance" power profile): skipped, never planned
    Unavailable(Text),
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
        if let Some(c) = t.only_if.iter().chain(&t.done_if).find(|c| !CONDITIONS.contains(&c.as_str())) {
            return Err(format!("tweak '{}': unknown condition '{c}'", t.id));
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
            requires_apps: vec![],
            only_if: vec![],
            done_if: vec![],
            notes: String::new(),
            actions: a.setup.clone(),
        });
    }
    tweaks
}

/// The tables of `chwd --list` / `--list-installed`: one entry per `>` heading (a device, or
/// "Installed profiles") with the profile names of its table, in chwd's order (highest priority
/// first). The header row is skipped by its position (the rows before the `╞` line), not by its
/// text, so a translated header ("الاسم") is never taken for a profile.
pub fn chwd_tables(t: &str) -> Vec<(String, Vec<String>)> {
    let mut v: Vec<(String, Vec<String>)> = vec![];
    let mut header = false;
    for l in t.lines() {
        let l = l.trim_end();
        if let Some(h) = l.strip_prefix('>') {
            v.push((h.trim().trim_end_matches(':').to_string(), vec![]));
        } else if l.starts_with('╭') {
            header = true;
        } else if l.starts_with('╞') {
            header = false;
        } else if let Some(row) = l.strip_prefix('│') {
            if header {
                continue;
            }
            let name = row.split('┆').next().unwrap_or("").trim().trim_end_matches('│').trim().to_string();
            if name.is_empty() {
                continue;
            }
            if v.is_empty() {
                v.push((String::new(), vec![]));
            }
            if let Some(last) = v.last_mut() {
                last.1.push(name);
            }
        }
    }
    v
}

/// Every profile name in a chwd table (`chwd --list-installed`).
pub fn chwd_names(t: &str) -> Vec<String> {
    chwd_tables(t).into_iter().flat_map(|(_, rows)| rows).collect()
}

/// The devices of `chwd --list` that have no driver profile installed: for each, its best profile
/// (the first row). A device counts as served when *any* of its profiles is installed (a hybrid
/// laptop's NVIDIA GPU may run the open or the proprietary profile; both are fine). The generic
/// `fallback` profile never counts, either way.
pub fn chwd_missing(list: &str, installed: &[String]) -> Vec<String> {
    let mut v = vec![];
    for (_, rows) in chwd_tables(list) {
        let real: Vec<&String> = rows.iter().filter(|r| r.as_str() != "fallback").collect();
        let Some(best) = real.first() else { continue };
        if !real.iter().any(|r| installed.contains(r)) && !v.contains(*best) {
            v.push((*best).clone());
        }
    }
    v
}

/// Installed chwd profiles (None: chwd is missing or failed). Always in the C locale.
pub fn chwd_installed() -> Option<Vec<String>> {
    crate::system::output_c("chwd", &["--list-installed"], 15).map(|t| chwd_names(&t))
}

/// Conditions a tweak can name in `only_if` (else it is Unavailable here) and `done_if` (when one
/// holds, the tweak counts as applied whatever its actions say).
pub const CONDITIONS: &[&str] = &["not-laptop", "bluetooth-adapter", "no-ananicy", "ntsync-module", "andalus-studio"];

/// Desktop tasks that only work when a condition holds: their action is Unavailable (with the
/// condition's reason) instead of failing at apply time.
const TASK_NEEDS: &[(&str, &str)] = &[("andalus-desktop.sh", "andalus-studio")];

/// The Andalus Studio app (`andalus-desktop`, from the andalus-studio package, or a build of the
/// repository in ~/.local/bin) is installed. `ANDALUS_CENTER_FAKE_NO_STUDIO=1` pretends it is not
/// (screenshots and UI tests).
pub fn studio_installed() -> bool {
    if std::env::var_os("ANDALUS_CENTER_FAKE_NO_STUDIO").is_some_and(|v| !v.is_empty() && v != "0") {
        return false;
    }
    data::home().join(".local/bin/andalus-desktop").is_file() || crate::system::have("andalus-desktop")
}

/// DMI chassis types of portable machines (SMBIOS: portable, laptop, notebook, hand held, sub
/// notebook, tablet, convertible, detachable).
fn laptop_chassis(t: &str) -> bool {
    matches!(t.trim(), "8" | "9" | "10" | "11" | "14" | "30" | "31" | "32")
}

fn dir_has_entries(p: &str) -> bool {
    std::fs::read_dir(p).is_ok_and(|mut rd| rd.next().is_some())
}

/// A modules-load.d file anywhere systemd reads them names the module.
fn module_autoloaded(m: &str) -> bool {
    ["/etc/modules-load.d", "/run/modules-load.d", "/usr/lib/modules-load.d"].iter().any(|d| {
        std::fs::read_dir(d).is_ok_and(|rd| {
            rd.flatten().any(|e| std::fs::read_to_string(e.path()).is_ok_and(|t| t.lines().any(|l| l.split('#').next().unwrap_or("").trim() == m)))
        })
    })
}

/// `Err(why)` when the condition does not hold.
pub fn condition(name: &str, sys: &System) -> std::result::Result<(), Text> {
    match name {
        "not-laptop" => match std::fs::read_to_string("/sys/class/dmi/id/chassis_type") {
            Ok(t) if laptop_chassis(&t) => Err(t!("cond_laptop", "this is a laptop: the performance profile would drain the battery and heat it up")),
            _ => Ok(()),
        },
        "bluetooth-adapter" => {
            if dir_has_entries("/sys/class/bluetooth") { Ok(()) } else { Err(t!("cond_no_bluetooth", "no Bluetooth adapter found")) }
        }
        "no-ananicy" => {
            if sys.service_enabled("ananicy-cpp.service", false) {
                Err(t!("cond_ananicy", "ananicy-cpp is on: CachyOS advises against GameMode with it (both change process priorities); use game-performance instead"))
            } else {
                Ok(())
            }
        }
        "ntsync-module" => {
            if std::path::Path::new("/dev/ntsync").exists() || module_autoloaded("ntsync") { Ok(()) } else { Err(t!("cond_ntsync", "the ntsync module is not loaded at boot")) }
        }
        "andalus-studio" => {
            if studio_installed() {
                Ok(())
            } else {
                Err(t!(
                    "cond_no_studio",
                    "needs the Andalus Studio app, which is not installed: get the andalus-studio package from the Andalus releases on GitHub, or build it with makepkg in packaging/arch"
                ))
            }
        }
        other => Err(t!("cond_unknown", "unknown condition {}", format!("{other:?}"))),
    }
}

/// Any of these packages (or Flatpak ids) installed, or about to be.
pub fn any_installed(sys: &System, list: &[String], incoming: &std::collections::BTreeSet<String>) -> bool {
    list.is_empty() || list.iter().any(|p| sys.installed(p) || sys.flatpaks.contains(p) || incoming.contains(p))
}

/// `bash <task> --check` with a 30 s limit; the exit code.
fn task_check(p: &std::path::Path) -> Option<i32> {
    let mut c = std::process::Command::new("bash")
        .arg(p)
        .arg("--check")
        .env("ANDALUS_FILES", data::files_root())
        .env("ANDALUS_DATA", data::dir())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let start = std::time::Instant::now();
    loop {
        match c.try_wait() {
            Ok(Some(st)) => return st.code(),
            Ok(None) if start.elapsed().as_secs() < 30 => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                return None;
            }
        }
    }
}

pub fn task_hash(b: &[u8]) -> String {
    format!("{:016x}", b.iter().fold(0xcbf29ce484222325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100000001b3)))
}

pub fn task_marker(script: &str) -> PathBuf {
    crate::state::dir().join("tasks").join(format!("{script}.done"))
}

/// Task scripts: a plain file name in data/tasks (no path).
pub fn valid_task(script: &str) -> bool {
    !script.is_empty() && script.len() <= 64 && script.ends_with(".sh") && script.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) && !script.starts_with('.')
}

pub fn source_path(source: &str) -> PathBuf {
    data::files_root().join(source)
}

fn private_net(cidr: &str) -> bool {
    let ip = cidr.split('/').next().unwrap_or("");
    let o: Vec<u8> = ip.split('.').filter_map(|x| x.parse().ok()).collect();
    o.len() == 4 && (o[0] == 10 || (o[0] == 172 && (16..32).contains(&o[1])) || (o[0] == 192 && o[1] == 168))
}

/// power-profiles-daemon's saved state (world-readable): the profile chosen last, which it
/// restores at boot.
pub const PPD_STATE: &str = "/var/lib/power-profiles-daemon/state.ini";

/// `Profile=` of the `[State]` group of [`PPD_STATE`].
pub fn saved_power_profile(ini: &str) -> Option<String> {
    let mut in_state = false;
    for l in ini.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            in_state = l == "[State]";
        } else if in_state {
            if let Some(v) = l.strip_prefix("Profile=") {
                let v = v.trim();
                return (!v.is_empty() && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then(|| v.to_string());
            }
        }
    }
    None
}

/// Profile names in `powerprofilesctl list` ("* performance:" / "  balanced:"; the indented
/// "CpuDriver: …" lines below each are details).
pub fn power_profiles(list: &str) -> Vec<String> {
    list.lines()
        .map(|l| l.strip_prefix('*').unwrap_or(l))
        .filter(|l| l.len() - l.trim_start().len() <= 2)
        .filter_map(|l| l.trim().strip_suffix(':'))
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .map(str::to_string)
        .collect()
}

/// `xdg-mime default <desktop> <mime>`, the way that works on every desktop. On KDE Plasma 6 the
/// command takes its KDE branch, which calls `qtpaths`, and a fresh install may not have it
/// ("qtpaths: command not found"); the generic branch writes the same file,
/// `~/.config/mimeapps.list` ([Default Applications], which KDE reads too).
pub fn xdg_mime_default(desktop: &str, mime: &str) -> std::process::Command {
    let mut c = std::process::Command::new("xdg-mime");
    c.args(["default", desktop, mime]).env_remove("KDE_SESSION_VERSION").env_remove("KDE_FULL_SESSION").env("XDG_CURRENT_DESKTOP", "X-Generic");
    c
}

/// The user's default app for a MIME type ("" = none); None when xdg-mime is missing. Queries keep
/// the real desktop: on Plasma 6 they already use the generic lookup, and they must still see the
/// desktop's own list (kde-mimeapps.list).
pub fn xdg_mime_query(mime: &str) -> Option<String> {
    let o = std::process::Command::new("xdg-mime").args(["query", "default", mime]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// "any" in words, "tcp"/"udp" as they are.
pub fn proto_arg(proto: &str) -> Arg {
    if proto == "any" { Arg::Text(t!("proto_any", "any")) } else { Arg::from(proto) }
}

fn j(v: &[impl AsRef<str>]) -> String {
    v.iter().map(AsRef::as_ref).collect::<Vec<&str>>().join(" ")
}

/// "install a b; remove c" (either part may be missing).
pub fn packages_text(install: &[impl AsRef<str>], remove: &[impl AsRef<str>]) -> Text {
    match (install.is_empty(), remove.is_empty()) {
        (false, false) => t!("pkg_install_remove", "install {}; remove {}", j(install), j(remove)),
        (false, true) => t!("pkg_install", "install {}", j(install)),
        (true, false) => t!("pkg_remove", "remove {}", j(remove)),
        (true, true) => t!("pkg_none", ""),
    }
}

impl Action {
    /// Identity for de-duplication: two selected tweaks (or an app's setup) with the same action
    /// do it once. A firewall rule is the same rule whatever its comment says.
    pub fn dedup_key(&self) -> String {
        match self {
            Action::UfwAllow { ports, proto, from, .. } => format!("ufw_allow|{ports}|{proto}|{from}"),
            other => serde_json::to_string(other).unwrap_or_else(|_| other.describe()),
        }
    }

    /// True when the action needs root to apply.
    pub fn needs_root(&self) -> bool {
        match self {
            Action::Packages { .. } | Action::PowerProfile { .. } | Action::UfwAllow { .. } | Action::GroupAdd { .. } | Action::UfwEnable => true,
            Action::DefaultApp { .. } | Action::RoleDefault { .. } | Action::Task { .. } => false,
            Action::Drivers | Action::RemoveOrphans => true,
            Action::Service { user, .. } => !user,
            Action::File { path, .. } => !path.starts_with("~/"),
            Action::Kconfig { .. } => false,
        }
    }

    /// One line for the plan (English).
    pub fn describe(&self) -> String {
        self.text().to_string()
    }

    /// One line for the plan, translatable.
    pub fn text(&self) -> Text {
        match self {
            Action::Packages { install, remove } => packages_text(install, remove),
            Action::Service { unit, state, user } => match (state, user) {
                (UnitState::Enabled, false) => t!("svc_enable", "systemctl enable --now {}", unit),
                (UnitState::Disabled, false) => t!("svc_disable", "systemctl disable --now {}", unit),
                (UnitState::Masked, false) => t!("svc_mask", "systemctl mask --now {}", unit),
                (UnitState::Enabled, true) => t!("svc_user_enable", "systemctl --user enable --now {}", unit),
                (UnitState::Disabled, true) => t!("svc_user_disable", "systemctl --user disable --now {}", unit),
                (UnitState::Masked, true) => t!("svc_user_mask", "systemctl --user mask --now {}", unit),
            },
            Action::File { path, source, .. } => t!("file_write", "write {} (from {})", path, source),
            Action::Kconfig { file, group, key, value } => {
                t!("kconfig", "{}", format!("{file} [{}] {key}={value}", group.list().join("][")))
            }
            Action::PowerProfile { profile } => t!("power_profile", "power profile: {} (also after reboot)", profile),
            Action::GroupAdd { group } => t!("group_add", "add you to the '{}' group (takes effect at the next login)", group),
            Action::DefaultApp { desktop, mime } => t!("default_app", "default app for {}: {}", mime, desktop),
            Action::RoleDefault { role, app, .. } => t!("role_default", "{}: {} becomes the default", role.arg(), app),
            Action::UfwEnable => t!("ufw_enable", "firewall on (deny incoming by default)"),
            Action::Drivers => t!("drivers", "drivers: chwd --autoconfigure"),
            Action::RemoveOrphans => t!("remove_orphans", "remove orphaned packages"),
            Action::Task { script } => t!("task", "desktop task {}", script),
            Action::UfwAllow { ports, proto, from, comment, .. } => {
                let from = if from == "lan" { Arg::Text(t!("lan", "lan")) } else { Arg::from(from) };
                let proto = proto_arg(proto);
                if comment.is_empty() {
                    t!("ufw_allow", "firewall: allow {} {} from {}", proto, ports, from)
                } else {
                    t!("ufw_allow_c", "firewall: allow {} {} from {}  ({})", proto, ports, from, comment)
                }
            }
        }
    }

    /// [`Action::check`], with packages about to be installed counted for `if_installed` (a firewall
    /// rule for an app this run installs is needed even though the app is not here yet).
    pub fn check_in(&self, sys: &System, incoming: &std::collections::BTreeSet<String>) -> Check {
        match self {
            Action::UfwAllow { ports, proto, from, comment, if_installed } if !if_installed.is_empty() => {
                if !any_installed(sys, if_installed, incoming) {
                    return Check::Ok;
                }
                Action::UfwAllow { ports: ports.clone(), proto: proto.clone(), from: from.clone(), comment: comment.clone(), if_installed: vec![] }.check(sys)
            }
            _ => self.check(sys),
        }
    }

    /// Read-only check against the probed system.
    pub fn check(&self, sys: &System) -> Check {
        match self {
            Action::Packages { install, remove } => {
                let missing: Vec<&str> = install.iter().filter(|p| !sys.installed(p)).map(String::as_str).collect();
                let present: Vec<&str> = remove.iter().filter(|p| sys.packages.contains_key(*p)).map(String::as_str).collect();
                if missing.is_empty() && present.is_empty() { Check::Ok } else { Check::Needed(packages_text(&missing, &present)) }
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
                if ok { Check::Ok } else { Check::Needed(if got.is_empty() { t!("now_unknown", "{} (now: unknown)", self.text()) } else { t!("now", "{} (now: {})", self.text(), got) }) }
            }
            Action::File { path, source, .. } => {
                let want = match std::fs::read(source_path(source)) {
                    Ok(b) => b,
                    Err(e) => return Check::Unknown(t!("source_err", "source {}: {}", source, e.to_string())),
                };
                match std::fs::read(data::expand(path)) {
                    Ok(have) if have == want => Check::Ok,
                    Ok(_) => Check::Needed(t!("file_differs", "{} differs from {}", path, source)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Check::Needed(t!("file_missing", "{} is missing", path)),
                    Err(e) => Check::Unknown(t!("path_err", "{}: {}", path, e.to_string())),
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
                    Some(v) => Check::Needed(t!("now_quoted", "{} (now: '{}')", self.text(), v.trim())),
                    None => Check::Unknown(t!("tool_missing", "{} is not available", "kreadconfig6")),
                }
            }
            Action::PowerProfile { profile } => {
                // the daemon keeps the last choice across reboots in its state file: that is the
                // setting (GameMode or the desktop may hold another profile for a while, which
                // `powerprofilesctl get` would show); the live value only when there is no file
                let saved = std::fs::read_to_string(PPD_STATE).ok().and_then(|t| saved_power_profile(&t));
                match saved.or_else(|| output("powerprofilesctl", &["get"], 5)) {
                    Some(v) if v.trim() == profile => Check::Ok,
                    Some(v) => {
                        // a VM or a "placeholder" platform driver offers only balanced + power-saver
                        let offered = power_profiles(&output("powerprofilesctl", &["list"], 5).unwrap_or_default());
                        if !offered.is_empty() && !offered.iter().any(|p| p == profile) {
                            Check::Unavailable(t!("power_unavailable", "power profile '{}' is not available on this hardware (offered: {})", profile, offered.join(", ")))
                        } else {
                            Check::Needed(t!("power_change", "power profile {} -> {}", v.trim(), profile))
                        }
                    }
                    None => Check::Unknown(t!("tool_missing", "{} is not available", "powerprofilesctl")),
                }
            }
            Action::GroupAdd { group } => {
                if sys.groups.iter().any(|g| g == group) { Check::Ok } else { Check::Needed(self.text()) }
            }
            Action::DefaultApp { desktop, mime } => match xdg_mime_query(mime) {
                Some(v) if v == *desktop => Check::Ok,
                Some(v) if v.is_empty() => Check::Needed(t!("now_none", "{} (now: none)", self.text())),
                Some(v) => Check::Needed(t!("now", "{} (now: {})", self.text(), v)),
                None => Check::Unknown(t!("tool_missing", "{} is not available", "xdg-mime")),
            },
            Action::RoleDefault { role, desktop, packages, flatpak, .. } => {
                let files = crate::roles::app_desktops(role, desktop, packages, flatpak);
                if files.is_empty() {
                    return Check::Needed(t!("once_installed", "{} (once it is installed)", self.text()));
                }
                let mut wrong: Vec<String> = crate::roles::mime_map(role, &files)
                    .into_iter()
                    .filter(|(m, d)| crate::roles::current_default(m).as_deref() != Some(d.as_str()))
                    .map(|(m, _)| m)
                    .collect();
                let main = crate::roles::main_file(role, &files);
                let kde_key = match role.kde.as_str() {
                    "browser" => Some("BrowserApplication"),
                    "terminal" => Some("TerminalService"),
                    _ => None,
                };
                if let Some(k) = kde_key {
                    if output("kreadconfig6", &["--file", "kdeglobals", "--group", "General", "--key", k], 5).map(|v| v.trim().to_string()).as_deref() != Some(main.id.as_str()) {
                        wrong.push(format!("kdeglobals {k}"));
                    }
                }
                if wrong.is_empty() { Check::Ok } else { Check::Needed(t!("role_default_wrong", "{} ({} to change)", self.text(), wrong.len())) }
            }
            Action::Drivers => {
                if !crate::system::have("chwd") {
                    return Check::Unavailable(t!("cachyos_only", "CachyOS only (chwd)"));
                }
                match (crate::system::output_c("chwd", &["--list"], 15), chwd_installed()) {
                    (Some(avail), Some(installed)) => {
                        let missing = chwd_missing(&avail, &installed);
                        if missing.is_empty() { Check::Ok } else { Check::Needed(t!("chwd_missing", "missing chwd profiles: {}", missing.join(", "))) }
                    }
                    _ => Check::Unknown(t!("chwd_no_answer", "chwd did not answer")),
                }
            }
            Action::RemoveOrphans => match output("pacman", &["-Qdtq"], 15) {
                Some(o) => {
                    let v: Vec<&str> = o.split_whitespace().filter(|p| !crate::job::protected(p)).collect();
                    if v.is_empty() { Check::Ok } else { Check::Needed(t!("orphans", "remove orphaned packages ({}): {}", v.len(), v.join(" "))) }
                }
                // pacman -Qdtq exits 1 when there are none
                None => Check::Ok,
            },
            Action::Task { script } => {
                if !valid_task(script) {
                    return Check::Unknown(t!("task_invalid", "invalid task name {}", format!("{script:?}")));
                }
                if let Some((_, c)) = TASK_NEEDS.iter().find(|(t, _)| t == script) {
                    if let Err(why) = condition(c, sys) {
                        return Check::Unavailable(why);
                    }
                }
                let p = data::dir().join("tasks").join(script);
                // the script's own read-only `--check` decides (0 = already so, 1 = changes needed); the
                // marker of a successful run only counts when the check cannot tell
                match std::fs::read(&p) {
                    Ok(b) => match task_check(&p) {
                        Some(0) => Check::Ok,
                        Some(1) => Check::Needed(self.text()),
                        _ if std::fs::read_to_string(task_marker(script)).is_ok_and(|h| h.trim() == task_hash(&b)) => Check::Ok,
                        _ => Check::Unknown(t!("task_unknown", "{}: --check could not tell", script)),
                    },
                    Err(e) => Check::Unknown(t!("path_err", "{}: {}", p.display().to_string(), e.to_string())),
                }
            }
            Action::UfwEnable => match std::fs::read_to_string("/etc/ufw/ufw.conf") {
                Ok(t) if t.lines().any(|l| l.trim() == "ENABLED=yes") => Check::Ok,
                Ok(_) => Check::Needed(self.text()),
                Err(e) => Check::Unknown(t!("path_err", "{}: {}", "/etc/ufw/ufw.conf", e.to_string())),
            },
            Action::UfwAllow { ports, proto, from, if_installed, .. } => {
                if !any_installed(sys, if_installed, &Default::default()) {
                    return Check::Ok;
                }
                // "lan" = the network this PC is on now (what apply would open), not any private one
                let lan = if from == "lan" { crate::job::lan_cidr() } else { None };
                let src_ok = |s: &str| if from == "lan" { lan.as_deref().map_or_else(|| private_net(s), |l| s == l) } else { s == from };
                let rules = match std::fs::read_to_string("/etc/ufw/user.rules") {
                    Ok(t) => t,
                    Err(e) => return Check::Unknown(t!("path_err", "{}: {}", "/etc/ufw/user.rules", e.to_string())),
                };
                // "### tuple ### allow <proto> <ports> <dst> <dport-app> <src> [app] in"
                let found = rules.lines().filter_map(|l| l.strip_prefix("### tuple ### ")).any(|t| {
                    let f: Vec<&str> = t.split_whitespace().collect();
                    f.len() >= 6
                        && f[0] == "allow"
                        && (f[1] == proto || proto == "any" && f[1] == "any")
                        && f[2] == ports
                        && src_ok(f[5])
                });
                // "any" may also be stored as separate tcp + udp rules
                let both = proto == "any"
                    && ["tcp", "udp"].iter().all(|p| {
                        rules.lines().filter_map(|l| l.strip_prefix("### tuple ### ")).any(|t| {
                            let f: Vec<&str> = t.split_whitespace().collect();
                            f.len() >= 6 && f[0] == "allow" && f[1] == *p && f[2] == ports && src_ok(f[5])
                        })
                    });
                if found || both { Check::Ok } else { Check::Needed(self.text()) }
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

    /// The tweak's own conditions, before any action is checked: `Unavailable` when an `only_if`
    /// fails, `Ok` when a `done_if` holds, None = check the actions.
    pub fn precheck(&self, sys: &System) -> Option<Check> {
        for c in &self.only_if {
            if let Err(why) = condition(c, sys) {
                return Some(Check::Unavailable(why));
            }
        }
        if self.done_if.iter().any(|c| condition(c, sys).is_ok()) {
            return Some(Check::Ok);
        }
        None
    }

    /// The tweak's state on this PC, the same for Andalus Center and the `andalus` CLI: packages
    /// it needs (`when_installed`), then its own conditions (`only_if`, `done_if`), then every
    /// action's check.
    pub fn state(&self, sys: &System) -> TweakState {
        if !self.applicable(sys, &std::collections::BTreeSet::new()) {
            return TweakState::NotApplicable(self.when_installed.iter().filter(|p| !sys.installed(p)).cloned().collect());
        }
        match self.precheck(sys) {
            Some(Check::Unavailable(why)) => return TweakState::Unavailable(vec![why]),
            Some(_) => return TweakState::Applied,
            None => {}
        }
        let (mut needed, mut unknown, mut unavailable) = (vec![], vec![], vec![]);
        for a in &self.actions {
            match a.check(sys) {
                Check::Ok => {}
                Check::Needed(d) => needed.push(d),
                Check::Unknown(d) => unknown.push(d),
                Check::Unavailable(d) => unavailable.push(d),
            }
        }
        if !needed.is_empty() {
            TweakState::Needed(needed)
        } else if !unknown.is_empty() {
            TweakState::Unknown(unknown)
        } else if !unavailable.is_empty() {
            TweakState::Unavailable(unavailable)
        } else {
            TweakState::Applied
        }
    }

    /// Does this tweak already do everything `other` does (a bundle and one of its single steps)?
    /// Package actions count by name: `other`'s packages must all be among this tweak's.
    pub fn includes(&self, other: &Tweak) -> bool {
        if self.id == other.id || other.actions.is_empty() {
            return false;
        }
        let (mut inst, mut rem) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
        let mut keys = std::collections::BTreeSet::new();
        for a in &self.actions {
            match a {
                Action::Packages { install, remove } => {
                    inst.extend(install.iter());
                    rem.extend(remove.iter());
                }
                _ => {
                    keys.insert(a.dedup_key());
                }
            }
        }
        let mut real = 0;
        for a in &other.actions {
            match a {
                Action::Packages { install, remove } => {
                    if !install.iter().all(|p| inst.contains(p)) || !remove.iter().all(|p| rem.contains(p)) {
                        return false;
                    }
                }
                _ => {
                    real += 1;
                    if !keys.contains(&a.dedup_key()) {
                        return false;
                    }
                }
            }
        }
        real > 0 && other.requires_apps.iter().all(|a| self.requires_apps.contains(a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_power_profile_is_read_from_the_state_file() {
        let ini = "[State]\nbattery_aware=true\nCpuDriver=amd_pstate\nPlatformDriver=placeholder\nProfile=performance\n\n[Actions]\ntrickle_charge=true\n";
        assert_eq!(saved_power_profile(ini).as_deref(), Some("performance"));
        assert_eq!(saved_power_profile("[Actions]\nProfile=balanced\n"), None, "only [State]");
        assert_eq!(saved_power_profile("[State]\nProfile=\n"), None);
        assert_eq!(saved_power_profile(""), None);
    }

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
    fn every_task_exists_and_is_valid() {
        let t = load().expect("tweaks load");
        for tw in &t {
            for a in &tw.actions {
                if let Action::Task { script } = a {
                    assert!(valid_task(script), "{}: bad task name {script}", tw.id);
                    assert!(data::dir().join("tasks").join(script).is_file(), "{}: missing data/tasks/{script}", tw.id);
                }
            }
        }
    }

    #[test]
    fn chwd_tables_english_and_arabic() {
        let list = "> 0000:03:00.0 (0300:1002:7550) VGA compatible controller AMD:\n\n╭──────────┬──────────╮\n│ Name     ┆ Priority │\n╞══════════╪══════════╡\n│ amd      ┆ 4        │\n├╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌╌┤\n│ fallback ┆ 3        │\n╰──────────┴──────────╯\n";
        assert_eq!(chwd_tables(list), vec![("0000:03:00.0 (0300:1002:7550) VGA compatible controller AMD".to_string(), vec!["amd".to_string(), "fallback".to_string()])]);
        assert_eq!(chwd_missing(list, &[]), vec!["amd"]);
        assert!(chwd_missing(list, &["amd".into()]).is_empty());
        assert_eq!(chwd_missing(list, &["fallback".into()]), vec!["amd"], "fallback alone does not serve the GPU");
        let inst = "> Installed profiles:\n\n╭──────┬──────────╮\n│ Name ┆ Priority │\n╞══════╪══════════╡\n│ amd  ┆ 4        │\n╰──────┴──────────╯\n";
        assert_eq!(chwd_names(inst), vec!["amd"]);
        // chwd 1.25 under an Arabic locale (verbatim): the translated header is not a profile
        let ar = "> الملفات التعريفية المُثبَّتة:\n\n╭──────┬─────────╮\n│ الاسم ┆ الأولوية │\n╞══════╪═════════╡\n│ amd  ┆ 4       │\n╰──────┴─────────╯\n";
        assert_eq!(chwd_names(ar), vec!["amd"]);
        let ar_list = "> 0000:03:00.0 (0300:1002:7550) VGA compatible controller AMD:\n\n╭──────────┬─────────╮\n│ الاسم     ┆ الأولوية │\n╞══════════╪═════════╡\n│ amd      ┆ 4       │\n├╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌┤\n│ fallback ┆ 3       │\n╰──────────┴─────────╯\n";
        assert_eq!(chwd_missing(ar_list, &chwd_names(ar)), Vec::<String>::new());
        assert_eq!(chwd_missing(ar_list, &[]), vec!["amd"]);
        // a hybrid laptop: Intel + NVIDIA; any profile of the NVIDIA list serves it
        let hybrid = "> 0000:00:02.0 (0300:8086:a7a0) VGA compatible controller Intel:\n\n╭──────────┬──────────╮\n│ Name     ┆ Priority │\n╞══════════╪══════════╡\n│ intel    ┆ 4        │\n├╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌╌┤\n│ fallback ┆ 3        │\n╰──────────┴──────────╯\n\n> 0000:01:00.0 (0302:10de:28e0) 3D controller NVIDIA:\n\n╭─────────────────────┬──────────╮\n│ Name                ┆ Priority │\n╞═════════════════════╪══════════╡\n│ nvidia-open-prime   ┆ 10       │\n├╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌╌┤\n│ nvidia-dkms-prime   ┆ 9        │\n├╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌╌┤\n│ fallback            ┆ 3        │\n╰─────────────────────┴──────────╯\n";
        assert_eq!(chwd_missing(hybrid, &["intel".into(), "nvidia-dkms-prime".into()]), Vec::<String>::new());
        assert_eq!(chwd_missing(hybrid, &["intel".into()]), vec!["nvidia-open-prime"]);
        assert_eq!(chwd_missing(hybrid, &[]), vec!["intel", "nvidia-open-prime"]);
        assert!(valid_task("restore-dotfiles.sh") && !valid_task("../x.sh") && !valid_task("a/b.sh") && !valid_task("x") && !valid_task(".x.sh"));
    }

    #[test]
    fn power_profile_list() {
        let vm = "  balanced:\n    CpuDriver:\tintel_pstate\n    PlatformDriver:\tplaceholder\n\n* power-saver:\n    CpuDriver:\tintel_pstate\n    PlatformDriver:\tplaceholder\n";
        assert_eq!(power_profiles(vm), vec!["balanced", "power-saver"]);
        let pc = "* performance:\n    CpuDriver:\tamd_pstate\n    Degraded:   no\n\n  balanced:\n    CpuDriver:\tamd_pstate\n";
        assert_eq!(power_profiles(pc), vec!["performance", "balanced"]);
        assert!(power_profiles("").is_empty());
        // trimmed output (the helper's capture) still parses
        assert_eq!(power_profiles(vm.trim()), vec!["balanced", "power-saver"]);
    }

    #[test]
    fn bundle_includes_its_single_steps() {
        let t = load().expect("tweaks load");
        let get = |id: &str| t.iter().find(|x| x.id == id).unwrap_or_else(|| panic!("tweak {id}"));
        let bundle = get("andalus-desktop");
        for id in ["noctalia-shell", "desktop-dotfiles", "kde-settings", "win11-icons", "icon-overrides", "windows-shortcuts", "desktop-menu", "launcher-cleanup", "default-apps", "andalus-desktop-app", "keyd-win-search"] {
            assert!(bundle.includes(get(id)), "andalus-desktop should include {id}");
        }
        for id in ["andalus-wallpapers", "brave-user", "kde-look", "andalus-desktop"] {
            assert!(!bundle.includes(get(id)), "andalus-desktop should not include {id}");
        }
    }

    #[test]
    fn required_apps_exist() {
        let t = load().expect("tweaks load");
        let cat = crate::catalog::Catalog::load().expect("catalog");
        for tw in &t {
            for a in &tw.requires_apps {
                assert!(cat.app(a).is_some(), "{}: unknown app {a} in requires_apps", tw.id);
            }
        }
    }

    #[test]
    fn firewall_rule_identity_ignores_the_comment() {
        let a = Action::UfwAllow { ports: "53317".into(), proto: "any".into(), from: "lan".into(), comment: "LocalSend".into(), if_installed: vec!["localsend".into()] };
        let b = Action::UfwAllow { ports: "53317".into(), proto: "any".into(), from: "lan".into(), comment: String::new(), if_installed: vec![] };
        assert_eq!(a.dedup_key(), b.dedup_key());
    }

    #[test]
    fn lan_ranges() {
        assert!(private_net("192.168.100.0/24") && private_net("10.0.0.0/8") && private_net("172.20.0.0/16"));
        assert!(!private_net("0.0.0.0/0") && !private_net("8.8.8.0/24") && !private_net("172.40.0.0/16"));
    }
}

#[cfg(test)]
mod condition_tests {
    use super::*;

    #[test]
    fn laptops_by_chassis() {
        for t in ["8", "9", "10", "14", "31", "32\n"] {
            assert!(laptop_chassis(t), "{t}");
        }
        for t in ["3", "4", "6", "7", "13", "35", ""] {
            assert!(!laptop_chassis(t), "{t}");
        }
    }

    #[test]
    fn conditions_are_known() {
        let sys = System::default();
        assert!(condition("bogus", &sys).is_err());
        let t: Tweak = toml::from_str("id = \"x\"\nname = \"X\"\ndescription = \"d\"\ncategory = \"c\"\nonly_if = [\"no-ananicy\"]\n[[action]]\ntype = \"group_add\"\ngroup = \"gamemode\"\n").unwrap();
        let mut sys = System::default();
        assert_eq!(t.precheck(&sys), None, "ananicy-cpp off: check the actions");
        sys.services.insert("ananicy-cpp.service".into());
        assert!(matches!(t.precheck(&sys), Some(Check::Unavailable(_))));
    }

    #[test]
    fn the_state_honours_only_if_and_done_if() {
        // a package that is not installed: Needed, unless a condition says otherwise
        let tw = |extra: &str| -> Tweak {
            toml::from_str(&format!("id = \"x\"\nname = \"X\"\ndescription = \"d\"\ncategory = \"c\"\n{extra}\n[[action]]\ntype = \"packages\"\ninstall = [\"zzz-not-there\"]\n")).unwrap()
        };
        let mut sys = System::default();
        assert!(matches!(tw("").state(&sys), TweakState::Needed(_)));
        assert_eq!(tw("done_if = [\"no-ananicy\"]").state(&sys), TweakState::Applied);
        sys.services.insert("ananicy-cpp.service".into());
        assert!(matches!(tw("only_if = [\"no-ananicy\"]").state(&sys), TweakState::Unavailable(_)));
        assert!(matches!(tw("when_installed = [\"steam\"]").state(&sys), TweakState::NotApplicable(p) if p == ["steam"]));
    }

    #[test]
    fn the_studio_task_is_unavailable_without_andalus_studio() {
        // (the only test that reads this variable)
        std::env::set_var("ANDALUS_CENTER_FAKE_NO_STUDIO", "1");
        let sys = System::default();
        assert!(!studio_installed());
        let why = match (Action::Task { script: "andalus-desktop.sh".into() }).check(&sys) {
            Check::Unavailable(w) => w.to_string(),
            other => panic!("{other:?}"),
        };
        assert!(why.contains("andalus-studio") && why.contains("makepkg"), "{why}");
        assert!(condition("andalus-studio", &sys).is_err());
        std::env::remove_var("ANDALUS_CENTER_FAKE_NO_STUDIO");
    }
}
