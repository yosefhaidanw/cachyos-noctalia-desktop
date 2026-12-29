//! Whether this is a good moment for a change that must not be cut off half-way: a full update, a
//! driver, a new boot image. A laptop that runs flat, a full disk or an unmounted /boot in the
//! middle of one can leave a PC that does not start.
use std::path::{Path, PathBuf};

/// The PC's own battery (a mouse's or headset's has scope "Device").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Power {
    pub mains: bool,
    /// charge in percent; None: no battery, or it does not say
    pub percent: Option<u8>,
    pub battery: bool,
}

pub fn power(root: &Path) -> Power {
    let mut p = Power { mains: false, percent: None, battery: false };
    let Ok(rd) = std::fs::read_dir(root.join("sys/class/power_supply")) else { return p };
    for d in rd.flatten().map(|e| e.path()) {
        let get = |f: &str| std::fs::read_to_string(d.join(f)).map(|v| v.trim().to_string()).unwrap_or_default();
        match get("type").as_str() {
            "Battery" if get("scope") != "Device" => {
                p.battery = true;
                let c = get("capacity").parse().ok();
                p.percent = p.percent.max(c);
                // a charger that shows up nowhere else
                p.mains |= matches!(get("status").as_str(), "Charging" | "Full" | "Not charging");
            }
            "Mains" | "USB" => p.mains |= get("online") == "1",
            _ => {}
        }
    }
    p
}

/// Mount points from fstab that hold what the PC starts from, and are not mounted.
fn unmounted_boot(fstab: &str, mounts: &str) -> Option<String> {
    let mounted: Vec<&str> = mounts.lines().filter_map(|l| l.split_whitespace().nth(1)).collect();
    fstab
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            // kernels go to /boot: it counts even when it is mounted by hand
            (f.len() >= 4 && (f[1] == "/boot" || !f[3].split(',').any(|o| o == "noauto"))).then(|| f[1])
        })
        .find(|m| ["/boot", "/boot/efi", "/efi"].contains(m) && !mounted.contains(m))
        .map(str::to_string)
}

/// The largest boot image in `dir`.
fn largest_image(dir: &Path) -> u64 {
    let mut stack: Vec<(PathBuf, u8)> = vec![(dir.into(), 0)];
    let mut max = 0;
    while let Some((d, depth)) = stack.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            let n = e.file_name().to_string_lossy().to_lowercase();
            if m.is_dir() && depth < 3 {
                stack.push((e.path(), depth + 1));
            } else if n.starts_with("initramfs") || n.starts_with("initrd") || n.starts_with("booster-") || n.ends_with(".efi") && n.contains("linux") {
                max = max.max(m.len());
            }
        }
    }
    max
}

const GIB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;

/// Why a long system change should not begin now.
#[derive(Debug, Clone, PartialEq)]
pub enum Stop {
    /// on battery, at so many percent
    Battery(u8),
    /// what the PC starts from is not mounted
    NotMounted(String),
    /// so many bytes are free on the system disk
    Disk(u64),
    /// the same of /boot, and what a new image needs
    Boot { free: u64, need: u64 },
}

impl std::fmt::Display for Stop {
    fn fmt(&self, o: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Stop::Battery(c) => write!(o, "the battery is at {c} %: plug in the charger first (a PC that switches off in the middle of this may not start again)"),
            Stop::NotMounted(m) => write!(o, "{m} is not mounted, so a new kernel or boot image would go to the wrong place: mount it first (sudo mount {m})"),
            Stop::Disk(f) => write!(o, "only {:.1} GiB are free on the system disk: free up space first (Troubleshooting > Disk space)", *f as f64 / GIB as f64),
            Stop::Boot { free, need } => write!(o, "only {} MiB are free on /boot and a new boot image needs {}: remove a kernel you do not use first", free / MIB, need / MIB),
        }
    }
}

/// Err(why, in English): do not start a long system change now. `free` gives the free bytes of a
/// path's file system (None: unknown, then it does not count).
pub fn long_change(root: &Path, free: &dyn Fn(&str) -> Option<u64>) -> Result<(), String> {
    what_stops(root, free).map_or(Ok(()), |s| Err(s.to_string()))
}

/// The same, to be said in the window's own words.
pub fn what_stops(root: &Path, free: &dyn Fn(&str) -> Option<u64>) -> Option<Stop> {
    let p = power(root);
    if let (true, false, Some(c)) = (p.battery, p.mains, p.percent) {
        if c < 40 {
            return Some(Stop::Battery(c));
        }
    }
    let text = |f: &str| std::fs::read_to_string(root.join(f)).unwrap_or_default();
    let mounts = text("proc/self/mounts");
    if let Some(m) = unmounted_boot(&text("etc/fstab"), &mounts) {
        return Some(Stop::NotMounted(m));
    }
    if let Some(f) = free("/").filter(|f| *f < 3 * GIB) {
        return Some(Stop::Disk(f));
    }
    if mounts.lines().any(|l| l.split_whitespace().nth(1) == Some("/boot")) {
        // the least a new image needs: with no room for a second one mkinitcpio writes over the old
        let need = largest_image(&root.join("boot")) / 4 + 16 * MIB;
        if let Some(free) = free("/boot").filter(|f| *f < need) {
            return Some(Stop::Boot { free, need });
        }
    }
    None
}

/// The free bytes where `path` lives, for [`what_stops`] (df: it needs no unsafe code).
pub fn free(path: &str) -> Option<u64> {
    parse_df(&crate::system::output_c("df", &["-B1", "--output=avail", path], 5)?)
}

/// One rule of `/etc/ufw/user.rules`, from the line ufw itself reads them back from:
/// `### tuple ### allow tcp 1714:1764 0.0.0.0/0 any 192.168.1.0/24 in comment=…`
pub(crate) struct Rule<'a> {
    pub action: &'a str,
    pub proto: &'a str,
    pub ports: &'a str,
    pub to: &'a str,
    pub from: &'a str,
    /// only on this network device ("in_eth0")
    pub on: Option<&'a str>,
}

pub(crate) fn ufw_rules(text: &str) -> impl Iterator<Item = Rule<'_>> {
    text.lines().filter_map(|l| l.strip_prefix("### tuple ### ")).filter_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        // a rule made from an app's profile names the profiles before the direction
        let way = f.iter().skip(6).step_by(2).take(2).find(|w| ["in", "out"].iter().any(|d| *w == d || w.starts_with(&format!("{d}_"))))?;
        way.starts_with("in").then(|| Rule { action: f[0], proto: f[1], ports: f[2], to: f[3], from: f[5], on: way.strip_prefix("in_") })
    })
}

/// The person's own rule for exactly these ports from there, if any: "allow", "deny", …
pub fn ufw_has<'a>(text: &'a str, ports: &str, proto: &str, from: &str) -> Option<&'a str> {
    ufw_rules(text).find(|r| r.ports == ports && r.from == from && (r.proto == proto || r.proto == "any")).map(|r| r.action.split('_').next().unwrap_or(r.action))
}

/// Does some rule let connections to this TCP port in (from anywhere, or only from some network)?
pub fn ufw_lets_in(text: &str, port: u16) -> bool {
    let within = |spec: &str| {
        spec == "any"
            || spec.split(',').any(|p| match p.split_once(':') {
                Some((a, b)) => a.parse().is_ok_and(|a: u16| a <= port) && b.parse().is_ok_and(|b: u16| port <= b),
                None => p.parse() == Ok(port),
            })
    };
    ufw_rules(text).any(|r| (r.action.starts_with("allow") || r.action.starts_with("limit")) && ["tcp", "any"].contains(&r.proto) && within(r.ports))
}

/// The ports in `sshd -T`'s output (22 when it does not say).
pub fn ssh_ports(sshd_t: &str) -> Vec<u16> {
    let v: Vec<u16> = sshd_t.lines().filter_map(|l| l.split_once(' ')).filter(|(k, _)| k.eq_ignore_ascii_case("port")).filter_map(|(_, p)| p.trim().parse().ok()).collect();
    if v.is_empty() { vec![22] } else { v }
}

/// The ports of a systemd socket, from `systemctl show -p Listen` ("Listen=[::]:2222 (Stream)").
pub fn socket_ports(show: &str) -> Vec<u16> {
    show.lines().filter_map(|l| l.strip_prefix("Listen=")).filter_map(|l| l.split_whitespace().next()?.rsplit(':').next()?.parse().ok()).collect()
}

/// Free bytes from `df -B1 --output=avail <path>`.
pub fn parse_df(out: &str) -> Option<u64> {
    out.lines().nth(1)?.trim().parse().ok()
}

/// Secure Boot is on (the firmware's own variable: four attribute bytes, then the value).
pub fn secure_boot(root: &Path) -> bool {
    std::fs::read(root.join("sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c")).is_ok_and(|b| b.last() == Some(&1))
}

/// The installed kernels, by version ("7.4.0-1-cachyos"): those pacman put there whole.
pub fn kernels(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(root.join("usr/lib/modules"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("vmlinuz").is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    v.sort();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(tag: &str, files: &[(&str, &str)]) -> crate::scratch::Scratch {
        let d = crate::scratch::Scratch::new(tag);
        for (f, c) in files {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, c).unwrap();
        }
        d
    }
    const PLENTY: &dyn Fn(&str) -> Option<u64> = &|_| Some(100 * GIB);

    #[test]
    fn a_persons_firewall_rules_are_seen() {
        let t = "*filter\n### tuple ### allow tcp 1714:1764 0.0.0.0/0 any 192.168.1.0/24 in comment=4b44\n-A ufw-user-input -p tcp\n### tuple ### deny any 53317 0.0.0.0/0 any 192.168.1.0/24 in\n### tuple ### allow tcp 2222,8000:8010 0.0.0.0/0 any 0.0.0.0/0 in\n### tuple ### allow tcp 443 0.0.0.0/0 any 0.0.0.0/0 out\n### tuple ### limit_log any 5900 0.0.0.0/0 any 10.0.0.0/8 in_eth0\n";
        assert_eq!(ufw_has(t, "1714:1764", "tcp", "192.168.1.0/24"), Some("allow"));
        assert_eq!(ufw_has(t, "1714:1764", "udp", "192.168.1.0/24"), None);
        let app = "### tuple ### allow udp 1714:1764 0.0.0.0/0 any 0.0.0.0/0 KDE%20Connect - in\n### tuple ### allow tcp 22 0.0.0.0/0 any 0.0.0.0/0 OpenSSH - in comment=61\n### tuple ### allow tcp 80 0.0.0.0/0 any 0.0.0.0/0 WWW - out\n";
        assert_eq!(ufw_has(app, "1714:1764", "udp", "0.0.0.0/0"), Some("allow"));
        assert!(ufw_lets_in(app, 22) && !ufw_lets_in(app, 80));
        assert_eq!(ufw_has(t, "1714:1764", "tcp", "10.0.0.0/8"), None);
        assert_eq!(ufw_has(t, "53317", "tcp", "192.168.1.0/24"), Some("deny"));
        assert!(ufw_lets_in(t, 2222) && ufw_lets_in(t, 8005) && ufw_lets_in(t, 5900));
        assert!(!ufw_lets_in(t, 22) && !ufw_lets_in(t, 443) && !ufw_lets_in(t, 53317));
        assert_eq!(ssh_ports("port 2222\naddressfamily any\nport 22\n"), [2222, 22]);
        assert_eq!(ssh_ports("Port 2200\nAddressFamily any\nPortForwarding x\n"), [2200], "newer OpenSSH writes the names in capitals");
        assert_eq!(ssh_ports(""), [22]);
        assert_eq!(socket_ports("Listen=[::]:2222 (Stream)\nListen=2200 (Stream)\nListen=/run/ssh.sock (Stream)\n"), [2222, 2200]);
    }

    #[test]
    fn a_low_battery_stops_a_long_change() {
        let bat = |status: &str, pct: &str, online: &str| {
            tree(&format!("bat{status}{pct}{online}"), &[
                ("sys/class/power_supply/BAT0/type", "Battery\n"),
                ("sys/class/power_supply/BAT0/status", status),
                ("sys/class/power_supply/BAT0/capacity", pct),
                ("sys/class/power_supply/AC/type", "Mains"),
                ("sys/class/power_supply/AC/online", online),
            ])
        };
        for (s, p, o, ok) in [("Discharging", "20", "0", false), ("Discharging", "80", "0", true), ("Charging", "5", "1", true), ("Discharging", "39", "1", true)] {
            let d = bat(s, p, o);
            assert_eq!(long_change(&d, PLENTY).is_ok(), ok, "{s} {p} {o}");
            std::fs::remove_dir_all(d).unwrap();
        }
        // a mouse at 5 % is no reason
        let d = tree("mouse", &[("sys/class/power_supply/hid/type", "Battery"), ("sys/class/power_supply/hid/scope", "Device"), ("sys/class/power_supply/hid/capacity", "5"), ("sys/class/power_supply/hid/status", "Discharging")]);
        assert!(long_change(&d, PLENTY).is_ok());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn space_and_a_missing_boot_stop_it() {
        assert_eq!(unmounted_boot("# x\nUUID=1 / btrfs defaults 0 0\nUUID=2 /boot vfat defaults 0 2\n", "/dev/a / btrfs rw 0 0\n").as_deref(), Some("/boot"));
        assert_eq!(unmounted_boot("UUID=2 /boot vfat defaults 0 2\n", "/dev/b /boot vfat rw 0 0\n"), None);
        assert_eq!(unmounted_boot("UUID=2 /efi vfat noauto,x 0 2\n", ""), None);
        assert_eq!(unmounted_boot("UUID=2 /boot vfat noauto 0 2\n", "").as_deref(), Some("/boot"));
        assert_eq!(unmounted_boot("UUID=2 /mnt/games ntfs3 nofail 0 0\n", ""), None);
        let image = "x".repeat(3 << 20);
        let d = tree("boot", &[("proc/self/mounts", "/dev/b /boot vfat rw 0 0\n"), ("boot/initramfs-linux.img", &image)]);
        let free = |boot: u64| move |p: &str| Some(if p == "/boot" { boot } else { 50 * GIB });
        assert!(long_change(&d, &free(16 * MIB)).unwrap_err().contains("/boot"));
        assert!(long_change(&d, &free(18 * MIB)).is_ok());
        assert!(long_change(&d, &|_| Some(GIB)).unwrap_err().contains("1.0 GiB"));
        assert!(long_change(&d, &|_| None).is_ok(), "unknown is not a reason");
        std::fs::remove_dir_all(d).unwrap();
        assert_eq!(parse_df("      Avail\n123456\n"), Some(123456));
    }
}
