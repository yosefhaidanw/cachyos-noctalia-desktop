//! The contract between the user side (`andalus`, the Studio GUI) and the root helper
//! (`andalus-helper`, started through pkexec): a [`Job`] of typed [`RootOp`]s in, JSON-line
//! [`Event`]s out.
//!
//! The helper trusts nothing in a job. [`RootOp::validate`] runs on both sides. It checks names
//! against strict character sets, keeps a list of packages that are never removed, and only
//! accepts private networks for firewall rules. File writes name a *tweak id and action index*:
//! the helper looks the tweak up in its own root-owned data (`/usr/share/andalus`), so the content
//! and the target path come from there, never from the caller. The target must also be in an
//! allow-listed directory. There is no op that runs a command line or a script.
use crate::tweaks::{Action, Tweak, UnitState};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};

/// Where the helper keeps copies of files it replaced (for undo). Root-owned.
pub const BACKUP_DIR: &str = "/var/lib/andalus/backups";
/// The only place the installed helper may live (polkit's exec.path points here).
pub const HELPER_PATH: &str = "/usr/lib/andalus/andalus-helper";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RootOp {
    /// snapper snapshot of the root config (skipped when snapper or its config is missing)
    Snapshot { description: String },
    /// full system upgrade: `pacman -Syu` (never `-Sy` alone)
    Upgrade,
    /// `pacman -S --needed` from the enabled repositories
    Install { packages: Vec<String> },
    /// `pacman -Rns` (never a protected package)
    Remove { packages: Vec<String> },
    /// [`RootOp::Remove`] of what a question named: `packages`, and `along`, what goes with them
    /// because nothing else needs it. Refused when more than these would go, or when something that
    /// stays needs one of them (pacman may have changed since the question was shown).
    RemoveNamed {
        packages: Vec<String>,
        #[serde(default)]
        along: Vec<String>,
    },
    /// system-wide Flatpak apps from Flathub
    Flatpak { apps: Vec<String> },
    /// take system-wide Flatpak apps out. What they keep in `~/.var/app` always stays.
    FlatpakRemove { apps: Vec<String> },
    /// `chwd --autoconfigure` (CachyOS driver profiles for the detected hardware)
    Drivers,
    /// enable/disable/mask a system unit (and start/stop it)
    Service { unit: String, state: UnitState },
    /// undo: a unit back to how the journal says it was, switched on and running each on its own
    /// (`before` as `systemctl is-enabled` names it; `active` None: not recorded)
    RestoreService {
        unit: String,
        before: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        active: Option<bool>,
    },
    /// write the file of tweak `tweak`, action number `index` (both looked up by the helper)
    TweakFile { tweak: String, index: usize },
    /// put back the copy saved in run `run` before `path` was replaced (`None` = it did not exist: remove)
    RestoreFile { run: String, path: String, existed: bool },
    /// power-profiles-daemon profile
    PowerProfile { profile: String },
    /// `ufw allow` from a private network
    UfwAllow { ports: String, proto: String, from: String, comment: String },
    /// `ufw --force enable`
    UfwEnable,
    /// `ufw disable` (undo of [`RootOp::UfwEnable`], only planned when the journal says the firewall
    /// was off before that run)
    UfwDisable,
    /// Names in the network (`printer.local`) can be looked up: two fixed words in one fixed file
    /// ([`crate::hosts`]).
    PrinterNames,
    /// These two words out again, when they are still as we wrote them (undo).
    PrinterNamesBack,
    /// `ufw delete allow` (undo of the above)
    UfwDelete { ports: String, proto: String, from: String },
    /// add the *calling* user (pkexec's PKEXEC_UID, not a name from the job) to a group
    GroupAdd { group: String },
    /// the login screen ([`crate::login`]): SDDM's theme keys and the greeter's own appearance
    /// files, from allow-listed keys only; `reset` takes back what Andalus set. Every file is
    /// backed up first (undo: [`RootOp::RestoreFile`]).
    LoginScreen {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        theme: String,
        #[serde(default)]
        sync: bool,
        #[serde(default)]
        reset: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        keys: Vec<crate::login::LoginKey>,
    },
    /// `plymouth-set-default-theme -R <theme>`: an installed theme, only where Plymouth is in the
    /// boot image (rebuilds the initramfs)
    PlymouthTheme { theme: String },
    /// a troubleshooting fix: `bash <data>/troubleshoot/<tool>.sh <action>`, only an action the
    /// (root-owned) manifest marks `root` ([`crate::trouble`]); the script finds what to fix itself
    Troubleshoot { tool: String, action: String },
    /// Easy Anti-Cheat: take out what `eac-setup` put on this PC ([`crate::eac::removal`]: its
    /// packages, its files on the EFI system partition, its app-menu entry, the GRUB menu). The
    /// helper finds all of it itself; it never touches firmware variables and refuses while the
    /// "CachyOS EAC" firmware boot entry still exists.
    EacRemove,
    /// Easy Anti-Cheat: `eac-status` (cachyos-settings), a read-only check, its output as log lines
    EacStatus,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Job {
    /// run id (`<unix-time>`), names the backup directory
    pub run: String,
    pub ops: Vec<RootOp>,
}

/// Helper → caller, one JSON object per line on stdout.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Start { index: usize, total: usize, what: String },
    Log { index: usize, line: String },
    /// the state before a change, for undo (in the helper's own journal already; the caller writes
    /// it to the user's)
    Before {
        index: usize,
        kind: String,
        key: String,
        value: Option<String>,
        /// services: whether it was running
        #[serde(default, skip_serializing_if = "Option::is_none")]
        active: Option<bool>,
    },
    Done { index: usize, ok: bool, skipped: bool, error: Option<String> },
    Finished { ok: usize, failed: usize, skipped: usize },
}

/// Packages that a plan may never remove, whatever the profile says.
const PROTECTED: &[&str] = &[
    "base", "base-devel", "filesystem", "glibc", "bash", "coreutils", "systemd", "systemd-libs", "pacman",
    "pacman-mirrorlist", "archlinux-keyring", "cachyos-keyring", "cachyos-mirrorlist", "cachyos-v3-mirrorlist",
    "cachyos-v4-mirrorlist", "sudo", "polkit", "linux-firmware", "mkinitcpio", "dracut", "grub", "systemd-boot",
    "limine", "refind", "efibootmgr", "btrfs-progs", "snapper", "networkmanager", "plasma-workspace",
    "plasma-desktop", "kwin", "sddm", "plasma-login", "plasmalogin", "chwd", "mesa", "andalus-center", "andalus-studio",
    "lvm2", "mdadm", "cryptsetup", "device-mapper", "zfs-utils", "e2fsprogs", "xfsprogs", "dosfstools", "util-linux",
    "shadow", "pam", "iproute2", "openssl", "ca-certificates", "gnupg", "wayland", "xorg-xwayland", "dbus", "dbus-broker",
    // the login screen, under the names its packages really have
    "plasma-login-manager", "greetd", "gdm", "lightdm", "ly", "lxdm",
    // what builds and starts the kernel, its drivers and Secure Boot's signatures
    "dkms", "booster", "cachyos-settings", "cachyos-hooks", "limine-mkinitcpio-hook", "sdboot-manage", "sbctl", "shim", "shim-signed",
    "cachyos-grub-theme", "grub-btrfs",
    // the network and sound
    "iwd", "wpa_supplicant", "pipewire", "wireplumber", "vulkan-radeon", "vulkan-intel", "vulkan-icd-loader",
];

pub fn protected(pkg: &str) -> bool {
    PROTECTED.contains(&pkg) || pkg == "linux" || (pkg.starts_with("linux-") && !pkg.starts_with("linux-tools"))
        || pkg.contains("nvidia") || pkg.starts_with("amd-ucode") || pkg.starts_with("intel-ucode")
}

/// Arch package names: lowercase letters, digits and `@._+-`, not starting with `-` or `.`.
pub fn valid_package(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 128
        && !p.starts_with(['-', '.'])
        && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"@._+-".contains(&b))
}

/// Flatpak application ids: reverse-DNS, at least three parts.
pub fn valid_flatpak(id: &str) -> bool {
    let parts: Vec<&str> = id.split('.').collect();
    id.len() <= 255
        && parts.len() >= 3
        && parts.iter().all(|s| !s.is_empty() && !s.starts_with('-') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
}

/// systemd unit names with a known suffix.
pub fn valid_unit(u: &str) -> bool {
    let ok_suffix = [".service", ".timer", ".socket", ".path", ".target", ".mount"].iter().any(|s| u.ends_with(s));
    ok_suffix
        && u.len() <= 200
        && !u.starts_with(['-', '.'])
        && u.bytes().all(|b| b.is_ascii_alphanumeric() || b"@_.:-\\".contains(&b))
}

/// Group names (useradd rules) from a short allow-list of groups that make sense for apps.
pub fn valid_group(g: &str) -> bool {
    ["gamemode", "libvirt", "vboxusers"].contains(&g)
}

/// "53317", "1714:1764"
pub fn valid_ports(p: &str) -> bool {
    let nums: Vec<&str> = p.split(':').collect();
    let parsed: Vec<u32> = nums.iter().filter_map(|n| (n.len() <= 5 && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then(|| n.parse().ok()).flatten()).collect();
    parsed.len() == nums.len() && (1..=2).contains(&parsed.len()) && parsed.iter().all(|&n| (1..=65535).contains(&n)) && (parsed.len() == 1 || parsed[0] < parsed[1])
}

/// A private IPv4 network in CIDR form: 10/8, 172.16/12, 192.168/16, prefix 8..32.
pub fn private_cidr(c: &str) -> bool {
    let Some((ip, len)) = c.split_once('/') else { return false };
    let Ok(len) = len.parse::<u8>() else { return false };
    let o: Vec<u8> = ip.split('.').filter_map(|x| (!x.is_empty() && x.len() <= 3).then(|| x.parse().ok()).flatten()).collect();
    if o.len() != 4 || ip.split('.').count() != 4 || !(8..=32).contains(&len) {
        return false;
    }
    let (min, ok) = match (o[0], o[1]) {
        (10, _) => (8, true),
        (172, b) if (16..32).contains(&b) => (12, true),
        (192, 168) => (16, true),
        _ => (0, false),
    };
    ok && len >= min
}

/// Units an earlier version switched on and this one no longer does: undo may still put them back.
const PAST_UNITS: &[&str] = &["coolercontrold.service"];

/// Directories the helper may write files into (tweak files only, never anything else).
///
/// Kernel, driver and memory settings (`/etc/sysctl.d`, `/etc/modprobe.d`, udev rules, zram) are not
/// among them on purpose: Andalus changes none, and a new one has to be decided here first.
const WRITABLE: &[&str] = &["/etc/keyd/", "/etc/brave/policies/managed/"];

/// Written by an earlier version: undo may still put these back.
const PAST_FILES: &[&str] = &["/etc/modules-load.d/i2c-dev.conf"];

/// Single files it may write outside those: NumLock at the login screen (the KDE default every
/// account and Plasma's greeter start from, and SDDM's own setting).
const WRITABLE_FILES: &[&str] = &["/etc/xdg/kcminputrc", "/etc/sddm.conf.d/andalus-numlock.conf"];

/// A path [`RootOp::RestoreFile`] may put back: a tweak file's directory, or one of the login
/// screen's files ([`crate::login::managed_paths`]).
pub fn restorable_path(p: &str) -> bool {
    writable_path(p) || PAST_FILES.contains(&p) || crate::login::managed_paths().iter().any(|m| m == p)
}

/// An absolute, normalised path inside an allow-listed directory (no `..`, no `//`, not the dir
/// itself), or one of the allow-listed files.
pub fn writable_path(p: &str) -> bool {
    if WRITABLE_FILES.contains(&p) {
        return true;
    }
    let path = Path::new(p);
    path.is_absolute()
        && !p.contains("//")
        && path.components().all(|c| matches!(c, Component::RootDir | Component::Normal(_)))
        && WRITABLE.iter().any(|d| p.starts_with(d) && p.len() > d.len())
}

/// A `source` inside the data root (relative, no `..`).
pub fn safe_source(s: &str) -> bool {
    let p = Path::new(s);
    !s.is_empty() && p.is_relative() && p.components().all(|c| matches!(c, Component::Normal(_)))
}

/// "0644": four octal digits with a leading 0 (so no setuid/setgid/sticky), not world-writable.
pub fn valid_mode(m: &str) -> bool {
    m.len() == 4 && m.starts_with('0') && m.bytes().all(|b| (b'0'..=b'7').contains(&b)) && (m.as_bytes()[3] - b'0') & 2 == 0
}

/// A run id is a unix time (digits only), so it can name a directory.
pub fn valid_run(r: &str) -> bool {
    !r.is_empty() && r.len() <= 20 && r.bytes().all(|b| b.is_ascii_digit())
}

fn printable(s: &str, max: usize) -> bool {
    s.len() <= max && s.chars().all(|c| !c.is_control())
}

/// System units named by a (non-user) service action in the data, with the states the data asks for.
fn data_units(tweaks: &[Tweak]) -> Vec<(&str, UnitState)> {
    tweaks
        .iter()
        .flat_map(|t| &t.actions)
        .filter_map(|a| match a {
            Action::Service { unit, state, user: false } => Some((unit.as_str(), *state)),
            _ => None,
        })
        .collect()
}

fn data_ufw(tweaks: &[Tweak]) -> Vec<(&str, &str)> {
    tweaks
        .iter()
        .flat_map(|t| &t.actions)
        .filter_map(|a| match a {
            Action::UfwAllow { ports, proto, .. } => Some((ports.as_str(), proto.as_str())),
            _ => None,
        })
        .collect()
}

fn data_groups(tweaks: &[Tweak]) -> Vec<&str> {
    tweaks
        .iter()
        .flat_map(|t| &t.actions)
        .filter_map(|a| match a {
            Action::GroupAdd { group } => Some(group.as_str()),
            _ => None,
        })
        .collect()
}

impl RootOp {
    /// Check an op; `tweaks` is the helper's own (root-owned) tweak data. Units, firewall ports
    /// and groups must be ones the data names (a job cannot pick arbitrary ones).
    pub fn validate(&self, tweaks: &[Tweak]) -> Result<()> {
        let bad = |what: &str, v: &str| Err(format!("invalid {what}: {v:?}"));
        match self {
            RootOp::Snapshot { description } => {
                if !printable(description, 120) {
                    return bad("snapshot description", description);
                }
            }
            RootOp::Upgrade | RootOp::Drivers | RootOp::UfwEnable | RootOp::UfwDisable | RootOp::PrinterNames | RootOp::PrinterNamesBack | RootOp::EacRemove | RootOp::EacStatus => {}
            RootOp::RemoveNamed { packages, along } => {
                RootOp::Remove { packages: packages.clone() }.validate(tweaks)?;
                if !along.is_empty() {
                    RootOp::Remove { packages: along.clone() }.validate(tweaks)?;
                }
            }
            RootOp::Install { packages } | RootOp::Remove { packages } => {
                if packages.is_empty() || packages.len() > 500 {
                    return Err("package list is empty or too long".into());
                }
                for p in packages {
                    if !valid_package(p) {
                        return bad("package name", p);
                    }
                    if matches!(self, RootOp::Remove { .. }) && protected(p) {
                        return Err(format!("'{p}' is a protected system package and is never removed"));
                    }
                }
            }
            RootOp::Flatpak { apps } | RootOp::FlatpakRemove { apps } => {
                if apps.is_empty() || apps.len() > 200 {
                    return Err("flatpak list is empty or too long".into());
                }
                for a in apps {
                    if !valid_flatpak(a) {
                        return bad("flatpak id", a);
                    }
                }
            }
            RootOp::Service { unit, state } => {
                if !valid_unit(unit) {
                    return bad("unit", unit);
                }
                let known = data_units(tweaks);
                if !known.iter().any(|(u, _)| u == unit) {
                    return Err(format!("unit {unit} is not one Andalus manages"));
                }
                // masking only where the data itself masks (undo may enable/disable either way)
                if *state == UnitState::Masked && !known.iter().any(|(u, s)| u == unit && *s == UnitState::Masked) {
                    return Err(format!("unit {unit} may not be masked"));
                }
            }
            RootOp::RestoreService { unit, before, .. } => {
                if !valid_unit(unit) {
                    return bad("unit", unit);
                }
                if !data_units(tweaks).iter().any(|(u, _)| u == unit) && !PAST_UNITS.contains(&unit.as_str()) {
                    return Err(format!("unit {unit} is not one Andalus manages"));
                }
                if before.len() > 40 || !before.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
                    return bad("unit state", before);
                }
            }
            RootOp::TweakFile { tweak, index } => {
                let t = tweaks.iter().find(|t| &t.id == tweak).ok_or_else(|| format!("unknown tweak '{tweak}'"))?;
                match t.actions.get(*index) {
                    Some(Action::File { path, source, mode, .. }) => {
                        if !writable_path(path) {
                            return Err(format!("tweak '{tweak}': {path} is not in a directory the helper may write"));
                        }
                        if !safe_source(source) {
                            return bad("source", source);
                        }
                        if let Some(m) = mode {
                            // plain modes such as 0644 / 0600 / 0755 only: no setuid/setgid/sticky bits
                            if !valid_mode(m) {
                                return bad("mode", m);
                            }
                        }
                    }
                    _ => return Err(format!("tweak '{tweak}' has no file action number {index}")),
                }
            }
            RootOp::RestoreFile { run, path, .. } => {
                if !valid_run(run) {
                    return bad("run id", run);
                }
                if !restorable_path(path) {
                    return Err(format!("{path} is not in a directory the helper may write"));
                }
            }
            RootOp::LoginScreen { theme, sync, reset, keys } => {
                if !theme.is_empty() && !crate::settings::valid_theme_name(theme) {
                    return bad("login screen theme", theme);
                }
                if *reset && (*sync || !theme.is_empty() || !keys.is_empty()) {
                    return Err("a login screen reset takes nothing else".into());
                }
                if !*reset && !*sync && theme.is_empty() {
                    return Err("a login screen change needs a theme or sync".into());
                }
                if !*sync && !keys.is_empty() {
                    return Err("login screen keys only with sync".into());
                }
                if keys.len() > 500 {
                    return Err("too many login screen keys".into());
                }
                if let Some(k) = keys.iter().find(|k| !crate::login::valid_key(k)) {
                    return Err(format!("login screen key not allowed: {} [{}] {}", k.file, k.group, k.key));
                }
            }
            RootOp::PlymouthTheme { theme } => {
                if !crate::settings::valid_theme_name(theme) {
                    return bad("boot splash theme", theme);
                }
            }
            RootOp::PowerProfile { profile } => {
                if !["power-saver", "balanced", "performance"].contains(&profile.as_str()) {
                    return bad("power profile", profile);
                }
            }
            RootOp::UfwAllow { ports, proto, from, comment } => {
                if !valid_ports(ports) {
                    return bad("ports", ports);
                }
                if !["any", "tcp", "udp"].contains(&proto.as_str()) {
                    return bad("protocol", proto);
                }
                if !private_cidr(from) {
                    return Err(format!("firewall rules only open ports to a private network, not {from:?}"));
                }
                if !printable(comment, 60) || comment.contains('\'') || comment.contains('"') {
                    return bad("comment", comment);
                }
                if !data_ufw(tweaks).contains(&(ports.as_str(), proto.as_str())) {
                    return Err(format!("firewall rule {proto} {ports} is not one Andalus manages"));
                }
            }
            RootOp::UfwDelete { ports, proto, from } => {
                if !valid_ports(ports) || !["any", "tcp", "udp"].contains(&proto.as_str()) || !private_cidr(from) {
                    return Err("invalid firewall rule".into());
                }
                // one protocol of an "any" rule too: each is noted on its own (0.7.13's data did the same)
                if !data_ufw(tweaks).iter().any(|(p, pr)| *p == ports && (*pr == proto || *pr == "any")) {
                    return Err(format!("firewall rule {proto} {ports} is not one Andalus manages"));
                }
            }
            RootOp::GroupAdd { group } => {
                if !valid_group(group) || !data_groups(tweaks).contains(&group.as_str()) {
                    return bad("group (not on the allow-list)", group);
                }
            }
            RootOp::Troubleshoot { tool, action } => {
                if !crate::trouble::valid_id(tool) || !crate::trouble::valid_id(action) {
                    return bad("troubleshooting tool", &format!("{tool} {action}"));
                }
                let m = crate::trouble::Manifest::load()?;
                let ok = m.tool(tool).and_then(|t| t.action(action)).is_some_and(|a| a.root && a.kind == crate::trouble::Kind::Script);
                if !ok {
                    return Err(format!("{tool} {action} is not a root troubleshooting action"));
                }
            }
        }
        Ok(())
    }

    /// One line for progress output (English).
    pub fn describe(&self) -> String {
        self.text().to_string()
    }

    /// One line for progress output, translatable.
    pub fn text(&self) -> crate::l10n::Text {
        match self {
            RootOp::Snapshot { description } => t!("op_snapshot", "snapshot: {}", description),
            RootOp::Upgrade => t!("op_upgrade", "update the system (pacman -Syu)"),
            RootOp::Install { packages } => t!("op_install", "install packages ({}): {}", packages.len(), packages.join(" ")),
            RootOp::Remove { packages } => t!("op_remove", "remove {}", packages.join(" ")),
            RootOp::RemoveNamed { packages, along } => t!("op_remove", "remove {}", packages.iter().chain(along).map(String::as_str).collect::<Vec<_>>().join(" ")),
            RootOp::Flatpak { apps } => t!("op_flatpak", "flatpak install {}", apps.join(" ")),
            RootOp::FlatpakRemove { apps } => t!("op_flatpak_remove", "flatpak uninstall {}", apps.join(" ")),
            RootOp::Drivers => t!("drivers", "drivers: chwd --autoconfigure"),
            RootOp::Service { unit, state } => match state {
                UnitState::Enabled => t!("op_svc_enabled", "{}: enabled", unit.to_lowercase()),
                UnitState::Disabled => t!("op_svc_disabled", "{}: disabled", unit.to_lowercase()),
                UnitState::Masked => t!("op_svc_masked", "{}: masked", unit.to_lowercase()),
            },
            RootOp::RestoreService { unit, before, active } => {
                let b = before.as_str();
                match (b.starts_with("masked"), b.starts_with("enabled") || b == "static", active) {
                    (true, ..) => t!("op_svc_masked", "{}: masked", unit.to_lowercase()),
                    (_, true, Some(false)) => t!("op_svc_enabled_stopped", "{}: enabled, not running (as before)", unit.to_lowercase()),
                    (_, true, _) => t!("op_svc_enabled", "{}: enabled", unit.to_lowercase()),
                    (_, false, Some(true)) => t!("op_svc_disabled_running", "{}: disabled, but it keeps running (as before)", unit.to_lowercase()),
                    _ => t!("op_svc_disabled", "{}: disabled", unit.to_lowercase()),
                }
            }
            RootOp::TweakFile { tweak, index } => t!("op_tweak_file", "file of tweak {} (#{})", crate::l10n::Arg::data("tweak", tweak, "name", tweak), *index),
            RootOp::RestoreFile { path, .. } => t!("op_restore", "restore {}", path),
            RootOp::PowerProfile { profile } => t!("op_power", "power profile {}", profile),
            RootOp::UfwAllow { ports, proto, from, .. } => t!("op_ufw_allow", "firewall: allow {} {} from {}", crate::tweaks::proto_arg(proto), ports, from),
            RootOp::UfwDelete { ports, proto, from } => t!("op_ufw_delete", "firewall: delete allow {} {} from {}", crate::tweaks::proto_arg(proto), ports, from),
            RootOp::GroupAdd { group } => t!("op_group", "add you to the '{}' group", group),
            RootOp::UfwEnable => t!("op_ufw_enable", "firewall on"),
            RootOp::PrinterNames => t!("printer_names", "find devices by their name in the network ({}: mdns_minimal)", crate::hosts::FILE),
            RootOp::PrinterNamesBack => t!("printer_names_back", "names in the network: {} as it was before", crate::hosts::FILE),
            RootOp::UfwDisable => t!("op_ufw_disable", "firewall off (as it was before)"),
            RootOp::LoginScreen { theme, sync, reset, .. } => match (*reset, *sync) {
                (true, _) => t!("login_reset", "login screen: back to the system's own settings"),
                (false, true) if theme.is_empty() => t!("login_sync", "login screen: your pointer, fonts, colours and icons"),
                (false, true) => t!("login_sync_theme", "login screen: theme {} with your pointer, fonts, colours and icons", theme),
                (false, false) => t!("login_theme", "login screen: theme {}", theme),
            },
            RootOp::Troubleshoot { tool, action } => t!("op_troubleshoot", "troubleshoot {}: {}", tool, action),
            RootOp::EacRemove => t!("op_eac_remove", "Easy Anti-Cheat: remove the EAC setup"),
            RootOp::EacStatus => t!("op_eac_status", "Easy Anti-Cheat: check the setup (eac-status)"),
            RootOp::PlymouthTheme { theme } => t!("plymouth_theme", "boot splash: {} (rebuilds the boot image; takes a minute)", theme),
        }
    }
}

impl Job {
    pub fn validate(&self, tweaks: &[Tweak]) -> Result<()> {
        if !valid_run(&self.run) {
            return Err(format!("invalid run id {:?}", self.run));
        }
        if self.ops.len() > 200 {
            return Err("too many operations".into());
        }
        let mut upgraded = false;
        for (i, op) in self.ops.iter().enumerate() {
            op.validate(tweaks).map_err(|e| format!("op {}: {e}", i + 1))?;
            match op {
                // one snapshot, first: a flood of snapshots would push real ones out of snapper's limit
                RootOp::Snapshot { .. } if i != 0 => return Err(format!("op {}: a snapshot may only be the first op", i + 1)),
                RootOp::Upgrade => upgraded = true,
                // (an installation without it: the helper looks itself whether the lists fit the system)
                RootOp::Drivers if !upgraded => {
                    return Err(format!("op {}: needs the system update (upgrade) before it", i + 1))
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// What a removal would take, from what `pacman -Rs --print --print-format %n` said (its output, or
/// why it refused). `Err`: it is not done. `named`: what the person was shown, when it was named.
pub fn removal_ok(printed: std::result::Result<&str, &str>, named: Option<&[&str]>, login: Option<&str>) -> Result<Vec<String>> {
    let set: Vec<String> = match printed {
        Ok(t) => t.split_whitespace().map(str::to_string).collect(),
        Err(why) => {
            // ":: removing gst-libs breaks dependency 'gst-libs' required by showtime"
            let by: std::collections::BTreeSet<&str> = why.lines().filter(|l| l.contains("breaks dependency")).filter_map(|l| l.rsplit_once(" required by ")).map(|(_, p)| p.trim()).collect();
            return Err(if by.is_empty() {
                format!("pacman refuses: {}", why.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("; "))
            } else {
                format!("still needed by {}: refused", by.into_iter().collect::<Vec<_>>().join(", "))
            });
        }
    };
    if set.is_empty() {
        return Err("pacman does not say what this would remove: refused".into());
    }
    if let Some(p) = set.iter().find(|p| protected(p) || login == Some(p.as_str())) {
        return Err(format!("removing these would also remove the protected package '{p}': refused"));
    }
    if let Some(n) = named {
        let more: Vec<&str> = set.iter().map(String::as_str).filter(|p| !n.contains(p)).collect();
        if !more.is_empty() {
            return Err(format!("this would also remove {}, which was not named: refused", more.join(", ")));
        }
    }
    Ok(set)
}

/// What the helper skips after a failure, op by op (pure, so it is tested here):
///
/// - after a failed `pacman -Syu`: installs and drivers (that would be a partial upgrade);
/// - after a failed (or skipped) update, install or Flatpak install: removals. A removal is planned
///   for an app that a new one replaces (Konsole when Ghostty is chosen), so it must never happen
///   while the replacement may be missing; plain removals follow the same rule.
#[derive(Debug, Default, Clone)]
pub struct Guard {
    upgrade_failed: bool,
    install_failed: bool,
}

impl Guard {
    /// `Some(why)` when `op` must be skipped (reported as failed, nothing runs).
    pub fn skip(&self, op: &RootOp) -> Option<&'static str> {
        match op {
            RootOp::Install { .. } | RootOp::Drivers if self.upgrade_failed => Some("skipped: the system update before it failed"),
            RootOp::Remove { .. } | RootOp::RemoveNamed { .. } | RootOp::FlatpakRemove { .. } if self.upgrade_failed || self.install_failed => {
                Some("skipped: an installation before it failed, so nothing is removed (the apps it would replace may be missing)")
            }
            _ => None,
        }
    }

    /// Record how `op` ended (`ok` = done or nothing to do; a skipped op counts as failed).
    pub fn done(&mut self, op: &RootOp, ok: bool) {
        if ok {
            return;
        }
        match op {
            RootOp::Upgrade => self.upgrade_failed = true,
            RootOp::Install { .. } | RootOp::Flatpak { .. } => self.install_failed = true,
            _ => {}
        }
    }
}

/// The current LAN as a private CIDR (`ip -4 route`, the network of the default interface),
/// used for "from = lan" firewall rules.
pub fn lan_cidr() -> Option<String> {
    lan_of(&crate::system::output("ip", &["-4", "-o", "route", "show"], 5)?)
}

/// The network on the device of the default route: never a container's, a virtual machine's or a
/// VPN's (Docker's 172.17.0.0/16 may be listed first).
fn lan_of(routes: &str) -> Option<String> {
    lan_line(routes).map(|(l, _)| l.split_whitespace().next().unwrap_or("").to_string())
}

/// That network's line of `ip -4 -o route show`, and its device.
pub(crate) fn lan_line(routes: &str) -> Option<(&str, String)> {
    let dev = |l: &str| l.split_whitespace().skip_while(|w| *w != "dev").nth(1).map(str::to_string);
    let virt = |d: &str| ["docker", "br-", "virbr", "veth", "tun", "tap", "wg", "tailscale", "podman", "ppp"].iter().any(|p| d.starts_with(p));
    let metric = |l: &str| l.split_whitespace().skip_while(|w| *w != "metric").nth(1).and_then(|m| m.parse::<u32>().ok()).unwrap_or(0);
    let main = routes.lines().filter(|l| l.starts_with("default ")).filter(|l| dev(l).is_some_and(|d| !virt(&d))).min_by_key(|l| metric(l)).and_then(dev)?;
    routes
        .lines()
        .filter(|l| l.contains("scope link") && !l.contains("linkdown") && dev(l).as_deref() == Some(main.as_str()))
        .find(|l| l.split_whitespace().next().is_some_and(private_cidr))
        .map(|l| (l, main.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tweak(path: &str, source: &str) -> Tweak {
        toml::from_str(&format!(
            "id = \"t\"\nname = \"T\"\ndescription = \"d\"\ncategory = \"c\"\n[[action]]\ntype = \"file\"\npath = \"{path}\"\nsource = \"{source}\"\n[[action]]\ntype = \"power_profile\"\nprofile = \"performance\"\n"
        ))
        .unwrap()
    }

    /// 0.7.13 noted these for its firewall app; one refused step would refuse the whole undo.
    #[test]
    fn what_0_7_13_changed_can_still_be_undone() {
        let tw = crate::tweaks::with_apps(crate::tweaks::load().unwrap(), &crate::catalog::Catalog::load().unwrap());
        let del = |proto: &str| RootOp::UfwDelete { ports: "1714:1764".into(), proto: proto.into(), from: "192.168.1.0/24".into() };
        let ops = vec![
            del("tcp"),
            del("udp"),
            del("any"),
            RootOp::RestoreService { unit: "coolercontrold.service".into(), before: "disabled".into(), active: None },
            RootOp::RestoreFile { run: "1797000000".into(), path: "/etc/modules-load.d/i2c-dev.conf".into(), existed: false },
        ];
        Job { run: "1797000001".into(), ops }.validate(&tw).unwrap();
        let other = RootOp::UfwDelete { ports: "22".into(), proto: "tcp".into(), from: "192.168.1.0/24".into() };
        assert!(Job { run: "1797000001".into(), ops: vec![other] }.validate(&tw).is_err(), "never a rule of someone else's");
    }

    #[test]
    fn the_lan_is_the_default_routes_network() {
        let r = "default via 192.168.1.1 dev wlan0 proto dhcp metric 600\n172.17.0.0/16 dev docker0 proto kernel scope link src 172.17.0.1\n192.168.122.0/24 dev virbr0 proto kernel scope link src 192.168.122.1 linkdown\n192.168.1.0/24 dev wlan0 proto kernel scope link src 192.168.1.5 metric 600\n";
        assert_eq!(lan_of(r).as_deref(), Some("192.168.1.0/24"));
        // everything goes through a VPN: the real card's network still counts, the VPN's never
        let v = "default via 10.8.0.1 dev tun0 metric 50\ndefault via 192.168.1.1 dev eth0 metric 100\n10.8.0.0/24 dev tun0 proto kernel scope link src 10.8.0.2\n192.168.1.0/24 dev eth0 proto kernel scope link src 192.168.1.5\n";
        assert_eq!(lan_of(v).as_deref(), Some("192.168.1.0/24"));
        assert_eq!(lan_of("10.8.0.0/24 dev tun0 scope link\n"), None);
    }

    #[test]
    fn package_names() {
        for ok in ["steam", "lib32-mesa", "gtk4", "noto-fonts-cjk", "python-pip", "libc++", "ttf-ms-fonts", "foo@bar"] {
            assert!(valid_package(ok), "{ok}");
        }
        for bad in ["", "-Syu", "--overwrite=*", "Steam", "foo bar", "foo;rm", "a/b", "../x", ".hidden", "pkg$(id)", "é"] {
            assert!(!valid_package(bad), "{bad}");
        }
    }

    #[test]
    fn protected_packages_are_never_removed() {
        for p in ["linux-cachyos", "linux", "glibc", "pacman", "sudo", "nvidia-open-dkms", "systemd", "linux-firmware"] {
            let e = RootOp::Remove { packages: vec!["vlc".into(), p.into()] }.validate(&[]);
            assert!(e.is_err(), "{p}");
        }
        assert!(RootOp::Remove { packages: vec!["dolphin".into(), "konsole".into(), "linux-tools-meta".into()] }.validate(&[]).is_ok());
    }

    #[test]
    fn units_flatpaks_groups() {
        assert!(valid_unit("keyd.service") && valid_unit("fstrim.timer") && valid_unit("getty@tty1.service"));
        assert!(!valid_unit("keyd") && !valid_unit("x.service; reboot") && !valid_unit("../x.service") && !valid_unit("-x.service"));
        assert!(valid_flatpak("com.usebottles.bottles") && valid_flatpak("no.mifi.losslesscut"));
        assert!(!valid_flatpak("bottles") && !valid_flatpak("com..x") && !valid_flatpak("com.x.y --system") && !valid_flatpak("-com.x.y"));
        assert!(valid_group("gamemode") && !valid_group("wheel") && !valid_group("root") && !valid_group("sudo"));
    }

    #[test]
    fn firewall_only_private_networks() {
        assert!(valid_ports("53317") && valid_ports("1714:1764"));
        assert!(!valid_ports("0") && !valid_ports("70000") && !valid_ports("1764:1714") && !valid_ports("22,80") && !valid_ports("") && !valid_ports("1:2:3"));
        assert!(private_cidr("192.168.100.0/24") && private_cidr("10.0.0.0/8") && private_cidr("172.16.0.0/12"));
        for bad in ["0.0.0.0/0", "192.168.0.0/8", "8.8.8.0/24", "172.32.0.0/16", "192.168.1.1", "any", "10.0.0.0/4", "192.168.1.0/24 to any port 22"] {
            assert!(!private_cidr(bad), "{bad}");
        }
        let data: Vec<Tweak> = vec![toml::from_str("id = \"f\"\nname = \"F\"\ndescription = \"d\"\ncategory = \"c\"\n[[action]]\ntype = \"ufw_allow\"\nports = \"53317\"\n[[action]]\ntype = \"service\"\nunit = \"ufw.service\"\nstate = \"enabled\"\n[[action]]\ntype = \"group_add\"\ngroup = \"gamemode\"\n").unwrap()];
        let op = |from: &str, comment: &str| RootOp::UfwAllow { ports: "53317".into(), proto: "any".into(), from: from.into(), comment: comment.into() };
        assert!(op("192.168.1.0/24", "LocalSend").validate(&data).is_ok());
        assert!(op("192.168.1.0/24", "LocalSend").validate(&[]).is_err(), "only rules the data names");
        assert!(op("0.0.0.0/0", "x").validate(&data).is_err());
        assert!(op("192.168.1.0/24", "x' ; reboot").validate(&data).is_err());
        let ssh = RootOp::UfwAllow { ports: "22".into(), proto: "tcp".into(), from: "10.0.0.0/8".into(), comment: String::new() };
        assert!(ssh.validate(&data).is_err());
        // services: only units the data names; masking only where the data masks
        assert!(RootOp::Service { unit: "ufw.service".into(), state: UnitState::Disabled }.validate(&data).is_ok());
        assert!(RootOp::Service { unit: "ufw.service".into(), state: UnitState::Masked }.validate(&data).is_err());
        assert!(RootOp::Service { unit: "debug-shell.service".into(), state: UnitState::Enabled }.validate(&data).is_err());
        assert!(RootOp::GroupAdd { group: "gamemode".into() }.validate(&data).is_ok());
        assert!(RootOp::GroupAdd { group: "docker".into() }.validate(&data).is_err(), "allow-listed but not in this data");
    }

    #[test]
    fn files_only_from_tweaks_into_allowed_dirs() {
        let good = [tweak("/etc/keyd/default.conf", "system/etc/keyd/default.conf")];
        assert!(RootOp::TweakFile { tweak: "t".into(), index: 0 }.validate(&good).is_ok());
        // not a file action / unknown tweak / out of range
        assert!(RootOp::TweakFile { tweak: "t".into(), index: 1 }.validate(&good).is_err());
        assert!(RootOp::TweakFile { tweak: "nope".into(), index: 0 }.validate(&good).is_err());
        assert!(RootOp::TweakFile { tweak: "t".into(), index: 9 }.validate(&good).is_err());
        for (path, source) in [
            ("/etc/sudoers.d/andalus", "x"),
            ("/etc/passwd", "x"),
            ("/etc/keyd/../sudoers", "x"),
            ("/etc/keyd/", "x"),
            ("/etc/xdg/kcminputrc2", "x"),
            ("/etc/xdg/kdeglobals", "x"),
            ("/etc/sddm.conf.d/x.conf", "x"),
            ("/usr/bin/pacman", "x"),
            ("etc/keyd/x.conf", "x"),
            ("/etc/keyd/x.conf", "../../etc/shadow"),
            ("/etc/keyd/x.conf", "/etc/shadow"),
        ] {
            assert!(RootOp::TweakFile { tweak: "t".into(), index: 0 }.validate(&[tweak(path, source)]).is_err(), "{path} {source}");
        }
        assert!(RootOp::RestoreFile { run: "1700000000".into(), path: "/etc/keyd/default.conf".into(), existed: true }.validate(&[]).is_ok());
        assert!(RootOp::RestoreFile { run: "../x".into(), path: "/etc/keyd/default.conf".into(), existed: true }.validate(&[]).is_err());
        assert!(RootOp::RestoreFile { run: "1".into(), path: "/etc/shadow".into(), existed: true }.validate(&[]).is_err());
    }

    #[test]
    fn login_screen_and_boot_splash_ops() {
        use crate::login::LoginKey;
        let ok = |keys: Vec<LoginKey>| RootOp::LoginScreen { theme: "breeze".into(), sync: true, reset: false, keys };
        assert!(ok(vec![LoginKey::new("kcminputrc", "Mouse", "cursorTheme", "Bibata-Modern-Classic")]).validate(&[]).is_ok());
        for bad in [
            LoginKey::new("kdeglobals", "General", "TerminalApplication", "sh -c id"),
            LoginKey::new("kwinrc", "Plugins", "blurEnabled", "true"),
            LoginKey::new("kcminputrc", "Mouse", "cursorTheme", "x\n[General]"),
            LoginKey::new("../../etc/shadow", "Mouse", "cursorTheme", "x"),
        ] {
            assert!(ok(vec![bad.clone()]).validate(&[]).is_err(), "{bad:?}");
        }
        assert!(RootOp::LoginScreen { theme: "../x".into(), sync: false, reset: false, keys: vec![] }.validate(&[]).is_err());
        assert!(RootOp::LoginScreen { theme: String::new(), sync: false, reset: true, keys: vec![] }.validate(&[]).is_ok());
        assert!(RootOp::LoginScreen { theme: "breeze".into(), sync: false, reset: true, keys: vec![] }.validate(&[]).is_err());
        assert!(RootOp::LoginScreen { theme: String::new(), sync: false, reset: false, keys: vec![] }.validate(&[]).is_err());
        assert!(RootOp::PlymouthTheme { theme: "cachyos".into() }.validate(&[]).is_ok());
        // troubleshooting: only root actions the manifest lists
        let ts = |t: &str, a: &str| RootOp::Troubleshoot { tool: t.into(), action: a.into() }.validate(&[]);
        assert!(ts("network", "restart").is_ok());
        assert!(ts("disk-space", "clean-packages").is_ok());
        assert!(ts("audio", "restart").is_err(), "a user action");
        assert!(ts("disk-space", "remove-orphans").is_err(), "a package action goes through Remove");
        assert!(ts("network", "check").is_err());
        assert!(ts("../network", "restart").is_err());
        assert!(ts("network", "restart; rm").is_err());
        // the shared library, script verbs, option-like or odd ids, a script-run package action
        for (t, a) in [("lib", "restart"), ("network", "detect"), ("network", "-x"), ("network", "--help"), ("Network", "restart"), ("network", "restart\n"), ("network", ""), ("", "restart"), ("network/../wifi", "reload"), ("steam", "install-32bit"), ("thumbnails", "clear")] {
            assert!(ts(t, a).is_err(), "{t} {a}");
        }
        assert!(ts("wifi", "reload").is_ok());
        assert!(RootOp::PlymouthTheme { theme: "-R".into() }.validate(&[]).is_err());
        // restore: the login screen's own files, nothing else
        assert!(RootOp::RestoreFile { run: "1".into(), path: "/var/lib/plasmalogin/.config/kdeglobals".into(), existed: true }.validate(&[]).is_ok());
        assert!(RootOp::RestoreFile { run: "1".into(), path: "/etc/sddm.conf.d/kde_settings.conf".into(), existed: true }.validate(&[]).is_ok());
        assert!(RootOp::RestoreFile { run: "1".into(), path: "/var/lib/plasmalogin/.bashrc".into(), existed: true }.validate(&[]).is_err());
        assert!(RootOp::RestoreFile { run: "1".into(), path: "/etc/sddm.conf".into(), existed: true }.validate(&[]).is_err());
    }

    #[test]
    fn removals_are_skipped_after_a_failed_installation() {
        let rm = RootOp::Remove { packages: vec!["konsole".into()] };
        let inst = RootOp::Install { packages: vec!["ghostty".into()] };
        let fp = RootOp::Flatpak { apps: vec!["com.usebottles.bottles".into()] };
        let svc = RootOp::Service { unit: "ufw.service".into(), state: UnitState::Enabled };
        // all fine: nothing skipped
        let mut g = Guard::default();
        for op in [&RootOp::Upgrade, &inst, &fp] {
            assert!(g.skip(op).is_none());
            g.done(op, true);
        }
        assert!(g.skip(&rm).is_none());
        // the update failed: the install and the removal are skipped, settings still run
        let mut g = Guard::default();
        g.done(&RootOp::Upgrade, false);
        assert!(g.skip(&inst).is_some() && g.skip(&RootOp::Drivers).is_some());
        assert!(g.skip(&rm).is_some());
        assert!(g.skip(&svc).is_none());
        // the install failed (or a Flatpak): no removal
        for failed in [&inst, &fp] {
            let mut g = Guard::default();
            g.done(&RootOp::Upgrade, true);
            g.done(failed, false);
            assert!(g.skip(&rm).is_some(), "{failed:?}");
            assert!(g.skip(&svc).is_none());
        }
        // a failed setting does not stop removals
        let mut g = Guard::default();
        g.done(&svc, false);
        assert!(g.skip(&rm).is_none());
    }

    #[test]
    fn job_roundtrip_and_unknown_ops_rejected() {
        let j = Job { run: "1766300000".into(), ops: vec![RootOp::Upgrade, RootOp::Install { packages: vec!["vlc".into()] }] };
        let s = serde_json::to_string(&j).unwrap();
        let back: Job = serde_json::from_str(&s).unwrap();
        assert_eq!(back.ops, j.ops);
        assert!(serde_json::from_str::<Job>(r#"{"run":"1","ops":[{"op":"shell","cmd":"id"}]}"#).is_err());
        assert!(Job { run: "x;y".into(), ops: vec![] }.validate(&[]).is_err());
        assert!(RootOp::PowerProfile { profile: "turbo".into() }.validate(&[]).is_err());
        assert!(RootOp::Snapshot { description: "a\nb".into() }.validate(&[]).is_err());
        let snap = || RootOp::Snapshot { description: "x".into() };
        assert!(Job { run: "1".into(), ops: vec![snap(), snap()] }.validate(&[]).is_err(), "one snapshot only");
        assert!(Job { run: "1".into(), ops: vec![RootOp::Install { packages: vec!["vlc".into()] }] }.validate(&[]).is_ok(), "the update is a choice");
        assert!(Job { run: "1".into(), ops: vec![RootOp::Drivers] }.validate(&[]).is_err(), "drivers need upgrade first");
        assert!(Job { run: "1".into(), ops: vec![snap(), RootOp::Upgrade, RootOp::Install { packages: vec!["vlc".into()] }] }.validate(&[]).is_ok());
        assert!(RootOp::Remove { packages: vec!["lvm2".into()] }.validate(&[]).is_err());
        assert!(serde_json::from_str::<Job>(r#"{"run":"1","ops":[{"op":"ufw_disable"}]}"#).is_ok_and(|j| j.validate(&[]).is_ok()));
    }

    #[test]
    fn removals_name_what_they_take() {
        let v = |t: &str| serde_json::from_str::<RootOp>(t).unwrap().validate(&[]);
        assert!(v(r#"{"op":"remove_named","packages":["vlc"],"along":["libdvbpsi"]}"#).is_ok());
        assert!(v(r#"{"op":"remove_named","packages":["vlc"]}"#).is_ok());
        for bad in [r#""packages":[]"#, r#""packages":["-x"]"#, r#""packages":["vlc"],"along":["glibc"]"#, r#""packages":["vlc"],"along":["../x"]"#] {
            assert!(v(&format!(r#"{{"op":"remove_named",{bad}}}"#)).is_err(), "{bad}");
        }
        assert!(v(r#"{"op":"flatpak_remove","apps":["org.gnome.Loupe"]}"#).is_ok());
        for bad in ["--all", "--delete-data", "org.gnome", "org.gnome.Loupe/x86_64", "org.x.*", ""] {
            assert!(RootOp::FlatpakRemove { apps: vec![bad.into()] }.validate(&[]).is_err(), "{bad:?}");
        }
        assert!(RootOp::FlatpakRemove { apps: vec![] }.validate(&[]).is_err());

        let ok = |t, n: Option<&[&str]>| removal_ok(Ok(t), n, Some("my-login"));
        assert_eq!(ok("vlc\nlibdvbpsi\n", Some(&["vlc", "libdvbpsi"])).unwrap(), ["vlc", "libdvbpsi"]);
        assert_eq!(ok("vlc\nlibdvbpsi\n", None).unwrap().len(), 2, "only a question names them");
        assert!(ok("vlc\nlibdvbpsi\n", Some(&["vlc"])).unwrap_err().contains("also remove libdvbpsi"));
        assert!(ok("vlc\nmesa\n", Some(&["vlc", "mesa"])).unwrap_err().contains("'mesa'"));
        assert!(ok("vlc\nmy-login\n", None).unwrap_err().contains("'my-login'"));
        assert!(ok("", None).is_err(), "no answer is no leave");
        let e = removal_ok(Err("error: failed to prepare transaction (could not satisfy dependencies)\n:: removing a breaks dependency 'a' required by c\n:: removing a breaks dependency 'a>=2' required by b\n"), None, None).unwrap_err();
        assert_eq!(e, "still needed by b, c: refused");
        assert!(removal_ok(Err("error: could not open database\n"), None, None).unwrap_err().contains("could not open"));
        // like any removal, not after a failed installation
        let mut g = Guard::default();
        g.done(&RootOp::Install { packages: vec!["x".into()] }, false);
        assert!(g.skip(&RootOp::FlatpakRemove { apps: vec!["a.b.c".into()] }).is_some() && g.skip(&RootOp::RemoveNamed { packages: vec!["x".into()], along: vec![] }).is_some());
    }
}
