//! What the Dashboard reads about this PC: the safety net (snapshots), failed services, disk space, whether a restart is due. Everything here is read-only
//! and runs on a worker thread; the results are cached for the session (see dashboard.rs).
//!
//! ANDALUS_CENTER_FAKE_DASH=1 stands in sample results (an old snapshot, a failed
//! service, a restart due) for screenshots, without running anything; =one only the restart.
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn fake() -> bool {
    std::env::var("ANDALUS_CENTER_FAKE_DASH").is_ok_and(|v| !v.is_empty() && v != "0")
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
    pub nets: andalus_core::safetynet::Report,
    /// the unit and what it says about itself
    pub failed_units: Vec<(String, String)>,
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

/// Failed units, system and user (`systemctl --failed`).
pub fn parse_failed(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.split_whitespace().find(|w| *w != "●" && *w != "*").map(str::to_string)).collect()
}

/// A program the user started, or its crash report: Plasma runs each as a unit of the user's own manager
/// (`app-<id>@<random>.service`, systemd's names for desktop programs), a terminal does with
/// `systemd-run` (`run-…`). One that crashed or was closed by force stays "failed" until the session
/// ends, though nothing is broken: that is no fault of the PC.
fn is_program(unit: &str) -> bool {
    ["app-", "drkonqi", "run-"].iter().any(|p| unit.starts_with(p))
}

/// What a unit says about itself; its name without the ending when that is all it has.
fn describe(unit: &str, user: bool) -> String {
    let mut a = vec!["show", "-p", "Description", "--value", "--", unit];
    if user {
        a.insert(0, "--user");
    }
    let said = run("systemctl", &a, 5).map(|r| r.1.trim().to_string()).filter(|d| !d.is_empty() && d != unit);
    said.unwrap_or_else(|| unit.rsplit_once('.').map_or(unit, |u| u.0).to_string())
}

fn failed_units() -> Vec<(String, String)> {
    let mut v = vec![];
    for user in [false, true] {
        let mut a = vec!["--failed", "--no-legend", "--plain", "--no-pager"];
        if user {
            a.insert(0, "--user");
        }
        if let Some((_, o)) = run("systemctl", &a, 5) {
            v.extend(parse_failed(&o).into_iter().filter(|u| !(user && is_program(u))).map(|u| {
                let d = describe(&u, user);
                (u, d)
            }));
        }
    }
    v.dedup();
    v
}

/// / and /home (once when they share a filesystem, as on btrfs).
/// Bytes in use on the system's disk.
pub fn system_used() -> Option<u64> {
    disks().into_iter().find(|d| d.mount == "/").map(|d| d.used)
}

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
        // 1: all of it; one: only the restart; service: only that; none
        let what = std::env::var("ANDALUS_CENTER_FAKE_DASH").unwrap_or_default();
        let is = |k: &str| what == k || !["one", "service", "none"].contains(&what.as_str());
        return Health {
            nets: if is("nets") { super::safety::read() } else { Default::default() },
            failed_units: if is("service") { vec![("bluetooth.service".into(), "Bluetooth service".into())] } else { vec![] },
            disks: disks(),
            temp: None,
            restart: is("one").then(|| "7.3.10-1-cachyos".into()),
            last_update: gtk::glib::DateTime::now_local().and_then(|d| d.add_days(-9)).ok().and_then(|d| d.format("%Y-%m-%d %H:%M:%S").ok()).map(|s| s.to_string()),
        };
    }
    let (nets, failed) = std::thread::scope(|s| {
        let a = s.spawn(super::safety::read);
        let b = s.spawn(failed_units);
        (a.join().unwrap_or_default(), b.join().unwrap_or_default())
    });
    Health { nets, failed_units: failed, disks: disks(), temp: temp_in_ram(), restart: restart_due(), last_update: last_update() }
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
    fn a_program_that_was_closed_is_no_failed_service() {
        for u in ["app-org.example.Player@8bf3a1.service", "app-steam-4242.scope", "drkonqi-coredump-pickup.service", "run-r5c1.service"] {
            assert!(is_program(u), "{u}");
        }
        for u in ["pipewire.service", "plasma-plasmashell.service", "xdg-desktop-portal-kde.service", "bluetooth.service", "application.service"] {
            assert!(!is_program(u), "{u}");
        }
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
