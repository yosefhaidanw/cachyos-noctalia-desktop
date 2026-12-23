//! What the Dashboard reads about this PC: pending updates (checkupdates, paru -Qua), the last
//! snapshot, failed services, disk space, whether a restart is due. Everything here is read-only
//! and runs on a worker thread; the results are cached for the session (see dashboard.rs).
//!
//! ANDALUS_CENTER_FAKE_DASH=1 stands in sample results (updates, an old snapshot, a failed
//! service, a restart due) for screenshots, without running anything.
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn fake() -> bool {
    std::env::var("ANDALUS_CENTER_FAKE_DASH").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// One pending update: name, installed version, new version.
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub name: String,
    pub old: String,
    pub new: String,
}

/// Why an update matters more than most: what it touches if something goes wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// linux, linux-cachyos, linux-cachyos-lts, … and their headers and modules
    Kernel,
    /// mesa, vulkan-*, nvidia*
    Graphics,
    /// systemd, glibc, pacman, the keyrings
    Core,
    /// openssl, openssh, sudo, polkit, …
    Security,
    /// linux-firmware*, processor microcode
    Firmware,
    /// the Plasma desktop's core (plasma-workspace, kwin, …)
    Desktop,
}

const CORE: &[&str] = &["systemd", "systemd-libs", "systemd-sysvcompat", "glibc", "lib32-glibc", "pacman", "filesystem", "mkinitcpio", "dracut", "grub", "limine", "systemd-boot", "refind"];
const SECURITY: &[&str] = &["openssl", "openssh", "sudo", "polkit", "gnupg", "pam", "shadow", "ca-certificates", "ca-certificates-mozilla", "nss", "gnutls", "cryptsetup"];
const DESKTOP: &[&str] = &["plasma-workspace", "plasma-desktop", "kwin", "plasma-login", "plasmalogin", "sddm", "xorg-xwayland", "wayland"];

/// The kind of an important update, or None for an ordinary one.
pub fn importance(name: &str) -> Option<Kind> {
    let n = name.strip_prefix("lib32-").unwrap_or(name);
    if n.starts_with("linux-firmware") || n == "amd-ucode" || n == "intel-ucode" {
        Some(Kind::Firmware)
    } else if n == "linux" || (n.starts_with("linux-") && !["linux-api-headers", "linux-tools", "linux-docs", "linux-atm"].iter().any(|x| n.starts_with(x))) {
        Some(Kind::Kernel)
    } else if n == "mesa" || n.starts_with("mesa-") || n.starts_with("vulkan-") || n.starts_with("nvidia") || n == "opencl-nvidia" {
        Some(Kind::Graphics)
    } else if n.ends_with("-keyring") || CORE.contains(&n) {
        Some(Kind::Core)
    } else if SECURITY.contains(&n) {
        Some(Kind::Security)
    } else if DESKTOP.contains(&n) {
        Some(Kind::Desktop)
    } else {
        None
    }
}

/// The repository updates split: (important ones, with their kind, sorted by kind; the rest).
pub fn split_updates(repo: &[Update]) -> (Vec<(Kind, Update)>, Vec<Update>) {
    let mut imp = vec![];
    let mut rest = vec![];
    for u in repo {
        match importance(&u.name) {
            Some(k) => imp.push((k, u.clone())),
            None => rest.push(u.clone()),
        }
    }
    imp.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.name.len().cmp(&b.1.name.len())).then(a.1.name.cmp(&b.1.name)));
    (imp, rest)
}

/// "6.18.3-1" → "6.18.3"; "1:25.3.2-1" → "25.3.2" (no epoch, no package release).
pub fn short_version(v: &str) -> String {
    let v = v.split_once(':').map_or(v, |(_, r)| r);
    v.rsplit_once('-').map_or(v, |(l, _)| l).to_string()
}

/// The names to show for the important updates, most important first, one per thing a person
/// knows: ("Kernel 6.18.3", "Mesa", "NVIDIA driver", "systemd", …). The kernel's version is the
/// main kernel package's (the shortest name: linux-cachyos, not linux-cachyos-headers).
pub fn important_names(imp: &[(Kind, Update)]) -> Vec<Name> {
    let mut v: Vec<Name> = vec![];
    let mut push = |n: Name| {
        if !v.contains(&n) {
            v.push(n);
        }
    };
    for (k, u) in imp {
        let n = u.name.strip_prefix("lib32-").unwrap_or(&u.name);
        match k {
            Kind::Kernel => push(Name::Kernel(short_version(&u.new))),
            Kind::Graphics if n.starts_with("nvidia") || n == "opencl-nvidia" => push(Name::Nvidia),
            Kind::Graphics if n.starts_with("vulkan-") => push(Name::Vulkan),
            Kind::Graphics => push(Name::Plain("Mesa".into())),
            Kind::Core if n.ends_with("-keyring") => push(Name::Keyrings),
            Kind::Core if n.starts_with("systemd") => push(Name::Plain("systemd".into())),
            Kind::Firmware if n.ends_with("-ucode") => push(Name::Microcode),
            Kind::Firmware => push(Name::Firmware),
            Kind::Desktop if n == "kwin" || n.starts_with("plasma") => push(Name::Plain("Plasma".into())),
            Kind::Core | Kind::Security | Kind::Desktop => push(Name::Plain(n.to_string())),
        }
    }
    // the kernel once (its headers and modules have the same version)
    let mut seen_kernel = false;
    v.retain(|n| !matches!(n, Name::Kernel(_)) || !std::mem::replace(&mut seen_kernel, true));
    v
}

/// A name in [`important_names`]: plain (a product name, the same in every language) or one the
/// page words.
#[derive(Debug, Clone, PartialEq)]
pub enum Name {
    Kernel(String),
    Nvidia,
    Vulkan,
    Keyrings,
    Firmware,
    Microcode,
    Plain(String),
}

#[derive(Debug, Clone, Default)]
pub struct Updates {
    pub repo: Vec<Update>,
    pub aur: Vec<Update>,
    /// the repositories could not be checked (offline, no checkupdates)
    pub failed: bool,
}

impl Updates {
    pub fn total(&self) -> usize {
        self.repo.len() + self.aur.len()
    }
}

/// The newest snapshot as far as an unprivileged user can tell.
#[derive(Debug, Clone, PartialEq)]
pub enum Snap {
    /// (local time "YYYY-MM-DD HH:MM:SS", description)
    Last(String, String),
    /// snapper is set up for / but its list is not readable here
    On,
    /// no snapper configuration for /
    Off,
}

#[derive(Debug, Clone)]
pub struct Disk {
    pub mount: String,
    pub size: u64,
    pub used: u64,
    pub avail: u64,
}

#[derive(Debug, Clone)]
pub struct Health {
    pub snap: Snap,
    pub failed_units: Vec<String>,
    pub disks: Vec<Disk>,
    /// useless temporary files that can be deleted, when temporary files fill the memory ("13.3 GiB")
    pub temp: Option<String>,
    /// the running kernel when its modules are gone (a newer kernel was installed)
    pub restart: Option<String>,
    /// when the last full system update started ("YYYY-MM-DD HH:MM", from pacman's log)
    pub last_update: Option<String>,
}

/// The last "starting full system upgrade" in pacman's log: its date ("2026-12-20T09:14:03+0100"
/// → "2026-12-20 09:14:03"). Read-only; the log is read from its end.
pub fn parse_last_upgrade(log: &str) -> Option<String> {
    let line = log.lines().rev().find(|l| l.contains("starting full system upgrade"))?;
    let stamp = line.strip_prefix('[')?.split(']').next()?;
    let (date, rest) = stamp.split_once('T').or_else(|| stamp.split_once(' '))?;
    let time: String = rest.chars().take(8).collect();
    Some(format!("{date} {time}"))
}

fn last_update() -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open("/var/log/pacman.log").ok()?;
    // the last 2 MB hold months of updates
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(2 << 20))).ok()?;
    let mut buf = vec![];
    f.read_to_end(&mut buf).ok()?;
    parse_last_upgrade(&String::from_utf8_lossy(&buf))
}

/// A unit's `systemctl status` (read-only), for the failed-service details.
pub fn unit_status(unit: &str) -> String {
    if fake() {
        return format!("× {unit} - Bluetooth service\n     Loaded: loaded\n     Active: failed (Result: exit-code)\n\n(simulated)");
    }
    if !unit.chars().all(|c| c.is_ascii_alphanumeric() || "-_.@:\\".contains(c)) {
        return String::new();
    }
    // the failed list holds system and user units: a user unit is unknown to the system manager
    // (nothing on stdout), so it is asked for in the user's own manager then
    let status = |user: bool| {
        let mut a = vec!["status", "--no-pager", "--lines=12", "--", unit];
        if user {
            a.insert(0, "--user");
        }
        run("systemctl", &a, 5).map(|(_, o)| o).unwrap_or_default()
    };
    let s = status(false);
    if s.trim().is_empty() {
        status(true)
    } else {
        s
    }
}

/// A command with a deadline: (exit code, stdout). None when it could not run or took too long.
fn run(prog: &str, args: &[&str], secs: u64) -> Option<(i32, String)> {
    let mut child = Command::new(prog).args(args).env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut out, &mut s);
        s
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => return Some((st.code().unwrap_or(-1), reader.join().ok()?)),
            Ok(None) if start.elapsed() < Duration::from_secs(secs) => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// `name old -> new` lines (checkupdates, paru -Qua; paru may add "[ignored]").
pub fn parse_updates(text: &str) -> Vec<Update> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            match f.as_slice() {
                [name, old, "->", new, ..] => Some(Update { name: name.to_string(), old: old.to_string(), new: new.to_string() }),
                _ => None,
            }
        })
        .collect()
}

/// checkupdates (a private copy of the sync databases: the system's are not touched) and, with
/// paru, the AUR. Both run side by side.
pub fn updates() -> Updates {
    if fake() {
        let u = |n: &str, o: &str, w: &str| Update { name: n.into(), old: o.into(), new: w.into() };
        return Updates {
            repo: vec![
                u("linux-cachyos", "7.3.10-1", "7.3.11-1"),
                u("linux-cachyos-headers", "7.3.10-1", "7.3.11-1"),
                u("mesa", "1:26.0.1-1", "1:26.0.2-1"),
                u("lib32-mesa", "1:26.0.1-1", "1:26.0.2-1"),
                u("firefox", "146.0-1", "146.0.1-1"),
                u("vlc", "3.0.21-15", "3.0.21-16"),
                u("python", "3.14.2-1", "3.14.3-1"),
                u("noto-fonts", "1:2025.12.01-1", "1:2026.01.01-1"),
                u("libreoffice-fresh", "25.8.3-1", "25.8.4-1"),
                u("gtk4", "1:4.20.3-1", "1:4.20.4-1"),
                u("ffmpeg", "2:8.0.1-2", "2:8.0.1-3"),
                u("kio", "6.21.0-1", "6.22.0-1"),
            ],
            aur: vec![u("localsend-bin", "1.18.2-2", "1.19.1-1")],
            failed: false,
        };
    }
    let aur = std::thread::spawn(|| if andalus_core::system::have("paru") { run("paru", &["-Qua"], 60).map(|(_, o)| parse_updates(&o)).unwrap_or_default() } else { vec![] });
    // checkupdates: 0 = updates, 2 = none, anything else = could not check
    let (repo, failed) = match run("checkupdates", &[], 90) {
        Some((0, o)) => (parse_updates(&o), false),
        Some((2, _)) => (vec![], false),
        _ => (vec![], true),
    };
    Updates { repo, aur: aur.join().unwrap_or_default(), failed }
}

/// The newest "YYYY-MM-DD HH:MM:SS" in a grub-btrfs menu (`submenu '| date | snapshot | type |
/// description |'`), with its description.
pub fn parse_grub_btrfs(text: &str) -> Option<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let rest = l.strip_prefix("submenu '|")?;
            let f: Vec<&str> = rest.split('|').map(str::trim).collect();
            let date = *f.first()?;
            is_datetime(date).then(|| (date.to_string(), f.get(3).map(|s| s.trim_end_matches('\'').trim().to_string()).unwrap_or_default()))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
}

/// snapper's CSV list (`--csvout list --columns date,description`, ISO dates): the newest row.
pub fn parse_snapper_csv(text: &str) -> Option<(String, String)> {
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let (date, desc) = l.split_once(',').unwrap_or((l, ""));
            is_datetime(date).then(|| (date.to_string(), desc.trim_matches('"').to_string()))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
}

fn is_datetime(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 19 && b.iter().enumerate().all(|(i, c)| match i {
        4 | 7 => *c == b'-',
        10 => *c == b' ',
        13 | 16 => *c == b':',
        _ => c.is_ascii_digit(),
    })
}

fn snapshot() -> Snap {
    if !Path::new("/etc/snapper/configs/root").exists() {
        return Snap::Off;
    }
    // snapper itself when the user may list snapshots, else the boot menu's copy of the list
    let from_snapper = run("snapper", &["--iso", "--csvout", "-c", "root", "list", "--columns", "date,description"], 10).and_then(|(c, o)| (c == 0).then_some(o)).and_then(|o| parse_snapper_csv(&o));
    let from_grub = || std::fs::read_to_string("/boot/grub/grub-btrfs.cfg").ok().and_then(|t| parse_grub_btrfs(&t));
    match from_snapper.or_else(from_grub) {
        Some((d, desc)) => Snap::Last(d, desc),
        None => Snap::On,
    }
}

/// Failed units, system and user (`systemctl --failed`).
pub fn parse_failed(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.split_whitespace().find(|w| *w != "●" && *w != "*").map(str::to_string)).collect()
}

fn failed_units() -> Vec<String> {
    let mut v = vec![];
    for user in [false, true] {
        let mut a = vec!["--failed", "--no-legend", "--plain", "--no-pager"];
        if user {
            a.insert(0, "--user");
        }
        if let Some((_, o)) = run("systemctl", &a, 5) {
            v.extend(parse_failed(&o));
        }
    }
    v.dedup();
    v
}

/// / and /home (once when they share a filesystem, as on btrfs).
fn disks() -> Vec<Disk> {
    let Some((_, o)) = run("df", &["-B1", "--output=source,target,size,used,avail", "/", "/home"], 5) else { return vec![] };
    let mut seen = vec![];
    let mut v = vec![];
    for l in o.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        let [src, target, size, used, avail] = f.as_slice() else { continue };
        if seen.contains(src) {
            continue;
        }
        seen.push(*src);
        if let (Ok(size), Ok(used), Ok(avail)) = (size.parse(), used.parse(), avail.parse()) {
            v.push(Disk { mount: target.to_string(), size, used, avail });
        }
    }
    v
}

/// Temporary files in memory (/tmp as a tmpfs), when they are a lot of it or the space for them is
/// nearly full (the same limits as the tool data/troubleshoot/temp-files.sh): how much of them that
/// tool finds useless. Files in use are nobody's task, so they are not mentioned.
fn temp_in_ram() -> Option<String> {
    let mounts = std::fs::read_to_string("/proc/self/mounts").ok()?;
    if mounts.lines().rfind(|l| l.split(' ').nth(1) == Some("/tmp"))?.split(' ').nth(2) != Some("tmpfs") {
        return None;
    }
    let (_, o) = run("df", &["-B1", "--output=size,used", "/tmp"], 5)?;
    let mut n = o.lines().nth(1)?.split_whitespace().filter_map(|x| x.parse::<u64>().ok());
    let (size, used) = (n.next()?, n.next()?);
    let memory = std::fs::read_to_string("/proc/meminfo").ok()?.lines().find_map(|l| l.strip_prefix("MemTotal:")?.split_whitespace().next()?.parse::<u64>().ok())? * 1024;
    if !temp_much(used, size, memory) {
        return None;
    }
    let (_, report) = andalus_core::trouble::run_user("temp-files", "check").ok()?;
    temp_useless(&report)
}

fn temp_useless(r: &andalus_core::trouble::Report) -> Option<String> {
    r.statuses.iter().find(|s| s.key == "temp_useless")?.args.first().filter(|n| n.contains("GiB") || n.contains("TiB")).cloned()
}

fn temp_much(used: u64, size: u64, memory: u64) -> bool {
    (used >= 4 << 30 && used >= memory / 10) || (size > 0 && used >= size / 10 * 9)
}

fn restart_due() -> Option<String> {
    let running = std::fs::read_to_string("/proc/sys/kernel/osrelease").ok()?.trim().to_string();
    let modules = Path::new("/usr/lib/modules");
    (modules.is_dir() && !running.is_empty() && !modules.join(&running).is_dir()).then_some(running)
}

pub fn health() -> Health {
    if fake() {
        return Health {
            // three weeks ago: old enough to be pointed out
            snap: Snap::Last(
                gtk::glib::DateTime::now_local().and_then(|d| d.add_days(-21)).ok().and_then(|d| d.format("%Y-%m-%d %H:%M:%S").ok()).map(|s| s.to_string()).unwrap_or_default(),
                "andalus: before Tweaks".into(),
            ),
            failed_units: vec!["bluetooth.service".into()],
            disks: disks(),
            temp: None,
            restart: Some("7.3.10-1-cachyos".into()),
            last_update: gtk::glib::DateTime::now_local().and_then(|d| d.add_days(-9)).ok().and_then(|d| d.format("%Y-%m-%d %H:%M:%S").ok()).map(|s| s.to_string()),
        };
    }
    let (snap, failed) = std::thread::scope(|s| {
        let a = s.spawn(snapshot);
        let b = s.spawn(failed_units);
        (a.join().unwrap_or(Snap::On), b.join().unwrap_or_default())
    });
    Health { snap, failed_units: failed, disks: disks(), temp: temp_in_ram(), restart: restart_due(), last_update: last_update() }
}

/// Seconds since boot.
pub fn uptime() -> u64 {
    std::fs::read_to_string("/proc/uptime").ok().and_then(|s| s.split('.').next()?.parse().ok()).unwrap_or(0)
}

/// A graphics card's lspci name, short: "AMD Radeon RX 9070/9070 XT/9070 GRE" for "Advanced
/// Micro Devices, Inc. [AMD/ATI] Navi 48 [Radeon RX 9070/9070 XT/9070 GRE]".
pub fn short_gpu(s: &str) -> String {
    let vendor = if s.contains("AMD") || s.starts_with("Advanced Micro Devices") {
        "AMD"
    } else if s.contains("NVIDIA") {
        "NVIDIA"
    } else if s.starts_with("Intel") {
        "Intel"
    } else {
        ""
    };
    // the model is the last [bracket] (lspci's marketing name) unless that is the vendor tag
    let model = match (s.rfind('['), s.rfind(']')) {
        (Some(a), Some(b)) if b > a + 1 && &s[a + 1..b] != "AMD/ATI" => s[a + 1..b].to_string(),
        (Some(_), Some(b)) => s[b + 1..].trim().to_string(),
        _ => s.to_string(),
    };
    if vendor.is_empty() || model.starts_with(vendor) {
        model
    } else {
        format!("{vendor} {model}")
    }
}

/// "AMD Ryzen 7 9800X3D 8-Core Processor" → "AMD Ryzen 7 9800X3D".
pub fn short_cpu(s: &str) -> String {
    let mut t = s.replace("(R)", "").replace("(TM)", "");
    if let Some(p) = t.find(" @ ") {
        t.truncate(p);
    }
    for suffix in [" Processor", " CPU"] {
        if let Some(x) = t.strip_suffix(suffix) {
            t = x.to_string();
        }
    }
    // "… 8-Core" at the end
    if let Some((head, last)) = t.rsplit_once(' ') {
        if last.ends_with("-Core") {
            t = head.to_string();
        }
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_full_upgrade_from_the_log() {
        let log = "[2026-12-01T10:00:00+0100] [PACMAN] starting full system upgrade\n[2026-12-01T10:01:00+0100] [ALPM] upgraded vlc (1-1 -> 1-2)\n[2026-12-20T09:14:03+0100] [PACMAN] starting full system upgrade\n[2026-12-21T08:00:00+0100] [PACMAN] Running 'pacman -S vlc'\n";
        assert_eq!(parse_last_upgrade(log).as_deref(), Some("2026-12-20 09:14:03"));
        assert_eq!(parse_last_upgrade("[2026-12-21T08:00:00+0100] [PACMAN] Running 'pacman -S vlc'"), None);
    }

    #[test]
    fn important_updates_are_told_apart() {
        for n in ["linux", "linux-cachyos", "linux-cachyos-lts", "linux-cachyos-headers", "linux-cachyos-nvidia-open", "linux-zen"] {
            assert_eq!(importance(n), Some(Kind::Kernel), "{n}");
        }
        for n in ["mesa", "lib32-mesa", "vulkan-radeon", "lib32-vulkan-intel", "nvidia-utils", "nvidia-open-dkms", "lib32-nvidia-utils"] {
            assert_eq!(importance(n), Some(Kind::Graphics), "{n}");
        }
        for n in ["systemd", "systemd-libs", "glibc", "lib32-glibc", "archlinux-keyring", "cachyos-keyring", "pacman"] {
            assert_eq!(importance(n), Some(Kind::Core), "{n}");
        }
        for n in ["openssl", "openssh", "sudo", "polkit"] {
            assert_eq!(importance(n), Some(Kind::Security), "{n}");
        }
        for n in ["linux-firmware", "linux-firmware-amdgpu", "amd-ucode"] {
            assert_eq!(importance(n), Some(Kind::Firmware), "{n}");
        }
        for n in ["plasma-workspace", "kwin"] {
            assert_eq!(importance(n), Some(Kind::Desktop), "{n}");
        }
        // ordinary ones, also those that only look like the above
        for n in ["firefox", "linux-api-headers", "linux-tools-meta", "python-systemd", "openssl-1.1", "plasma-browser-integration", "libsystemd-ish", "kio"] {
            assert_eq!(importance(n), None, "{n}");
        }
    }

    #[test]
    fn importance_edge_cases() {
        // every CachyOS kernel flavour, its headers and the 32-bit / module packages
        for n in ["linux-cachyos-bore", "linux-cachyos-lts-headers", "linux-cachyos-rc", "linux-headers", "linux-lts", "linux-cachyos-zfs"] {
            assert_eq!(importance(n), Some(Kind::Kernel), "{n}");
        }
        for n in ["lib32-vulkan-radeon", "vulkan-icd-loader", "opencl-nvidia", "lib32-opencl-nvidia", "nvidia-dkms"] {
            assert_eq!(importance(n), Some(Kind::Graphics), "{n}");
        }
        for n in ["lib32-systemd", "systemd-sysvcompat", "mkinitcpio", "limine", "filesystem"] {
            assert_eq!(importance(n), Some(Kind::Core), "{n}");
        }
        // firmware before kernel: linux-firmware-* is not a kernel
        for n in ["intel-ucode", "linux-firmware-nvidia", "linux-firmware-whence"] {
            assert_eq!(importance(n), Some(Kind::Firmware), "{n}");
        }
        // minor libraries and look-alikes stay ordinary: a kernel line must not say "Kernel 2.5.2"
        for n in ["linux-atm", "linux-docs", "lib32-libdrm", "libdrm", "glib2", "glibmm", "libsystemd-compat", "zlib"] {
            assert_eq!(importance(n), None, "{n}");
        }
        let u = |n: &str, w: &str| Update { name: n.into(), old: "1".into(), new: w.into() };
        let (imp, rest) = split_updates(&[u("linux-atm", "2.5.2-9"), u("linux-cachyos", "7.3.11-1"), u("libdrm", "2.4.130-1")]);
        assert_eq!(important_names(&imp), [Name::Kernel("7.3.11".into())]);
        assert_eq!(rest.len(), 2);
        // nothing important: an empty list, every update ordinary
        let (imp, rest) = split_updates(&[u("zlib", "1"), u("glib2", "2")]);
        assert!(imp.is_empty() && important_names(&imp).is_empty() && rest.len() == 2);
    }

    #[test]
    fn important_updates_are_named_once() {
        let u = |n: &str, w: &str| Update { name: n.into(), old: "1".into(), new: w.into() };
        let repo = [u("firefox", "146.0.1-1"), u("linux-cachyos-headers", "7.3.11-1"), u("lib32-mesa", "1:26.0.2-1"), u("mesa", "1:26.0.2-1"), u("linux-cachyos", "7.3.11-1"), u("cachyos-keyring", "3-1"), u("archlinux-keyring", "2026-1")];
        let (imp, rest) = split_updates(&repo);
        assert_eq!(rest.len(), 1);
        assert_eq!(imp.first().map(|(_, u)| u.name.as_str()), Some("linux-cachyos"));
        assert_eq!(important_names(&imp), [Name::Kernel("7.3.11".into()), Name::Plain("Mesa".into()), Name::Keyrings]);
        assert_eq!(short_version("1:25.3.2-1"), "25.3.2");
        let (imp, _) = split_updates(&[u("nvidia-utils", "1"), u("vulkan-radeon", "1"), u("openssh", "1"), u("kwin", "1"), u("plasma-workspace", "1"), u("linux-firmware", "1")]);
        assert_eq!(important_names(&imp), [Name::Nvidia, Name::Vulkan, Name::Plain("openssh".into()), Name::Firmware, Name::Plain("Plasma".into())]);
    }

    #[test]
    fn update_lines_are_parsed() {
        let u = parse_updates("zsh 5.9.2-2 -> 5.9.3-2\nbottles 2:67.7-1 -> 2:67.12-1 [ignored]\n:: noise\n");
        assert_eq!(u.len(), 2);
        assert_eq!(u[1], Update { name: "bottles".into(), old: "2:67.7-1".into(), new: "2:67.12-1".into() });
    }

    #[test]
    fn the_newest_grub_btrfs_entry_wins() {
        let t = "menuentry '|         Date        |  Snapshot  |  Type  |  Description  |' { echo }\n\
                 submenu '| 2026-12-20 10:00:00 | @/.snapshots/280/snapshot | pre | pacman -Syu |' {\n\
                 submenu '| 2026-12-22 00:11:05 | @/.snapshots/284/snapshot | single | andalus: before Tweaks                     |' {\n\
                 \x20   submenu '| 2026-12-22 00:11:05 | @/.snapshots/284/snapshot | single | andalus: before Tweaks |' { echo }\n";
        assert_eq!(parse_grub_btrfs(t), Some(("2026-12-22 00:11:05".into(), "andalus: before Tweaks".into())));
        assert_eq!(parse_grub_btrfs("nothing here"), None);
    }

    #[test]
    fn snapper_csv_newest_row() {
        let t = "date,description\n,current\n2026-12-01 08:00:00,first\n2026-12-21 19:30:02,\"pacman -Syu\"\n";
        assert_eq!(parse_snapper_csv(t), Some(("2026-12-21 19:30:02".into(), "pacman -Syu".into())));
    }

    #[test]
    fn temporary_files_are_mentioned_when_they_are_many() {
        const G: u64 = 1 << 30;
        assert!(temp_much(19 * G, 24 * G, 48 * G));
        assert!(!temp_much(3 * G, 24 * G, 48 * G), "ordinary");
        assert!(!temp_much(5 * G, 64 * G, 128 * G), "little of this memory");
        assert!(temp_much(2 * G - 1, 2 * G, 4 * G), "nearly no room left");
        let r = |s: &str| temp_useless(&andalus_core::trouble::parse(s));
        assert_eq!(r("@status\twarn\ttemp_heavy\t16.7 GiB\n@status\tinfo\ttemp_useless\t13.3 GiB").as_deref(), Some("13.3 GiB"));
        assert_eq!(r("@status\twarn\ttemp_heavy\t16.7 GiB\n@status\tinfo\ttemp_useless\t3.0 MiB"), None, "not worth a word");
        assert_eq!(r("@status\twarn\ttemp_heavy\t16.7 GiB\n@status\tok\ttemp_nothing"), None, "all of it in use");
    }

    #[test]
    fn failed_units_skip_the_bullet() {
        assert_eq!(parse_failed("● bluetooth.service loaded failed failed Bluetooth\nfoo.timer loaded failed failed Foo\n"), ["bluetooth.service", "foo.timer"]);
        assert!(parse_failed("").is_empty());
    }

    #[test]
    fn gpu_and_cpu_names_are_short() {
        assert_eq!(short_gpu("Advanced Micro Devices, Inc. [AMD/ATI] Navi 48 [Radeon RX 9070/9070 XT/9070 GRE]"), "AMD Radeon RX 9070/9070 XT/9070 GRE");
        assert_eq!(short_gpu("NVIDIA Corporation AD104 [GeForce RTX 4070]"), "NVIDIA GeForce RTX 4070");
        assert_eq!(short_gpu("Intel Corporation Alder Lake-P GT2 [Iris Xe Graphics]"), "Intel Iris Xe Graphics");
        assert_eq!(short_gpu("Red Hat, Inc. Virtio 1.0 GPU"), "Red Hat, Inc. Virtio 1.0 GPU");
        assert_eq!(short_cpu("AMD Ryzen 7 9800X3D 8-Core Processor"), "AMD Ryzen 7 9800X3D");
        assert_eq!(short_cpu("Intel(R) Core(TM) i7-12700H CPU @ 2.30GHz"), "Intel Core i7-12700H");
        assert_eq!(short_cpu("QEMU Virtual CPU version 2.5+"), "QEMU Virtual CPU version 2.5+");
    }
}
