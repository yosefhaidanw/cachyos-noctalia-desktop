//! A small, read-only system sampler for the layouts' cards (visual.rs, card.rs): CPU and GPU
//! load, memory in use, CPU and GPU temperature and the uptime; the drives (Vantage's storage
//! card: statvfs of the mounted disks) and the network rate (/proc/net/dev). Read from /proc and
//! sysfs; nothing is run, stored or sent; one sample costs a few file reads (every 2 s while a
//! card is shown).
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    /// 0..1
    pub cpu: f64,
    pub ram: f64,
    pub gpu: Option<f64>,
    /// °C
    pub cpu_temp: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub uptime_s: u64,
    /// GiB used / total
    pub ram_used_gib: f64,
    pub ram_total_gib: f64,
}

/// Keeps the previous CPU counters (load is a difference between two samples).
#[derive(Default)]
pub struct Sampler {
    prev: Option<(u64, u64)>,
    hwmon: Option<(Option<PathBuf>, Option<PathBuf>)>,
    /// samples since the sensors were looked for
    looked: u32,
    gpu: Option<f64>,
}

fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok()
}

/// (busy, total) jiffies from the first line of /proc/stat.
pub fn cpu_counters(stat: &str) -> Option<(u64, u64)> {
    let l = stat.lines().next()?;
    let v: Vec<u64> = l.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 4 {
        return None;
    }
    let idle = v[3] + v.get(4).copied().unwrap_or(0);
    let total: u64 = v.iter().take(8).sum();
    Some((total - idle, total))
}

/// (used fraction, used GiB, total GiB) from /proc/meminfo.
pub fn mem(meminfo: &str) -> Option<(f64, f64, f64)> {
    let kb = |k: &str| {
        meminfo.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|x| x.parse::<f64>().ok())
    };
    let total = kb("MemTotal:")?;
    let avail = kb("MemAvailable:")?;
    let g = 1024.0 * 1024.0;
    Some((((total - avail) / total).clamp(0.0, 1.0), (total - avail) / g, total / g))
}

/// (used, total) bytes of memory now.
pub fn memory() -> (u64, u64) {
    let g = 1024.0 * 1024.0 * 1024.0;
    read(Path::new("/proc/meminfo")).as_deref().and_then(mem).map_or((0, 0), |(_, u, t)| ((u * g) as u64, (t * g) as u64))
}

/// The CPU and GPU temperature inputs among the hwmon sensors (k10temp/zenpower/coretemp, amdgpu).
fn find_hwmon() -> (Option<PathBuf>, Option<PathBuf>) {
    let (mut cpu, mut gpu) = (None, None);
    let Ok(rd) = fs::read_dir("/sys/class/hwmon") else { return (None, None) };
    for e in rd.flatten() {
        let Ok(d) = fs::canonicalize(e.path()) else { continue };
        let name = read(&d.join("name")).unwrap_or_default();
        let name = name.trim();
        // the input whose label names the package/die, else temp1
        let pick = |want: &[&str]| -> Option<PathBuf> {
            for i in 1..10 {
                let label = read(&d.join(format!("temp{i}_label"))).unwrap_or_default();
                if want.iter().any(|w| label.trim() == *w) {
                    return Some(d.join(format!("temp{i}_input")));
                }
            }
            let t1 = d.join("temp1_input");
            t1.exists().then_some(t1)
        };
        match name {
            "k10temp" | "zenpower" if cpu.is_none() => cpu = pick(&["Tctl", "Tdie"]),
            "coretemp" if cpu.is_none() => cpu = pick(&["Package id 0"]),
            // the card that drives the screen, not a laptop's sleeping second one
            "amdgpu" | "nouveau" | "nvidia" if gpu.is_none() && andalus_core::sensors::free_to_read(&d.join("device")) => gpu = pick(&["edge"]),
            _ => {}
        }
    }
    (cpu, gpu)
}

fn gpu_busy() -> Option<f64> {
    let rd = fs::read_dir("/sys/class/drm").ok()?;
    let mut best: Option<f64> = None;
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if !n.starts_with("card") || n.contains('-') {
            continue;
        }
        // a laptop's second card: reading would wake it, or keep it awake
        if !andalus_core::sensors::free_to_read(&e.path().join("device")) {
            continue;
        }
        if let Some(v) = read(&e.path().join("device/gpu_busy_percent")).and_then(|s| s.trim().parse::<f64>().ok()) {
            best = Some(best.map_or(v, |b: f64| b.max(v)));
        }
    }
    best.map(|v| (v / 100.0).clamp(0.0, 1.0))
}

fn temp(p: &Option<PathBuf>) -> Option<f64> {
    read(p.as_ref()?).and_then(|s| s.trim().parse::<f64>().ok()).map(|m| m / 1000.0)
}

impl Sampler {
    /// `gpu`: read the GPU load (reading it wakes a discrete GPU that runtime power management put
    /// to sleep); else the last reading is kept, so whatever shows it keeps its rows.
    pub fn sample_with(&mut self, gpu: bool) -> Stats {
        let mut s = Stats::default();
        if let Some(c) = read(Path::new("/proc/stat")).as_deref().and_then(cpu_counters) {
            if let Some(p) = self.prev {
                let (db, dt) = (c.0.saturating_sub(p.0), c.1.saturating_sub(p.1));
                s.cpu = if dt > 0 { db as f64 / dt as f64 } else { 0.0 };
            }
            self.prev = Some(c);
        }
        if let Some((f, used, total)) = read(Path::new("/proc/meminfo")).as_deref().and_then(mem) {
            (s.ram, s.ram_used_gib, s.ram_total_gib) = (f, used, total);
        }
        if gpu {
            self.gpu = gpu_busy();
        }
        s.gpu = self.gpu;
        // look again now and then: a card that slept at first, a screen plugged in, another place
        // after sleep (the paths are the devices' real ones, so a stale one just does not exist)
        self.looked += 1;
        let gone = |p: &Option<PathBuf>| p.as_ref().is_none_or(|p| !p.exists());
        if self.looked >= 30 && self.hwmon.as_ref().is_some_and(|(c, g)| gone(c) || gone(g)) {
            self.hwmon = None;
        }
        if self.hwmon.is_none() {
            self.looked = 0;
        }
        let (c, g) = self.hwmon.get_or_insert_with(find_hwmon).clone();
        s.cpu_temp = temp(&c);
        s.gpu_temp = g.as_ref().filter(|g| g.parent().is_some_and(|d| andalus_core::sensors::free_to_read(&d.join("device")))).and_then(|g| temp(&Some(g.clone())));
        s.uptime_s = read(Path::new("/proc/uptime"))
            .and_then(|u| u.split_whitespace().next().and_then(|x| x.parse::<f64>().ok()))
            .map(|x| x as u64)
            .unwrap_or(0);
        s
    }
}

/// A mounted drive for the storage card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Disk {
    /// "System", "Home" or the mount point's last part ("Shared", "Games")
    pub name: String,
    /// where it is mounted
    pub path: String,
    pub used: u64,
    pub total: u64,
}

/// The network the default route goes through, and its rate (bytes/s).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    /// "Wi-Fi", "Ethernet", or "" when offline
    pub kind: String,
    pub down: f64,
    pub up: f64,
}

/// Filesystems that are drives the user fills (not the EFI partition, snaps or RAM disks).
fn is_drive(dev: &str, mnt: &str, fs: &str) -> bool {
    dev.starts_with("/dev/")
        && !dev.starts_with("/dev/loop")
        && !["vfat", "squashfs", "iso9660", "udf", "erofs"].contains(&fs)
        && !(mnt.starts_with("/boot") || mnt.starts_with("/efi") || mnt.starts_with("/snap") || mnt.starts_with("/var/") || mnt.starts_with("/proc") || mnt.starts_with("/sys"))
}

fn drive_name(mnt: &str) -> String {
    match mnt {
        "/" => "System".into(),
        "/home" => "Home".into(),
        _ => {
            let last = mnt.trim_end_matches('/').rsplit('/').next().unwrap_or(mnt);
            // octal escapes of /proc/mounts (\040 = space)
            let last = last.replace("\\040", " ");
            let mut c = last.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => mnt.to_string(),
            }
        }
    }
}

/// (device, mount point, name) of the drives in /proc/mounts: one per device (btrfs subvolumes
/// share one), "/" first, then "/home", then the others in mount order; at most `max`.
pub fn drive_mounts(mounts: &str, max: usize) -> Vec<(String, String, String)> {
    let mut v: Vec<(String, String, String)> = vec![];
    for l in mounts.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 3 || !is_drive(f[0], f[1], f[2]) {
            continue;
        }
        let rank = |m: &str| match m { "/" => 0, "/home" => 1, _ => 2 };
        match v.iter().position(|d| d.0 == f[0]) {
            // the same device again (a subvolume): keep the better-known mount point
            Some(i) if rank(f[1]) < rank(&v[i].1) => v[i] = (f[0].into(), f[1].into(), drive_name(f[1])),
            Some(_) => {}
            None => v.push((f[0].into(), f[1].into(), drive_name(f[1]))),
        }
    }
    v.sort_by_key(|d| match d.1.as_str() { "/" => 0, "/home" => 1, _ => 2 });
    v.truncate(max);
    v
}

fn statvfs(path: &str) -> Option<(u64, u64)> {
    let c = std::ffi::CString::new(path).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: a valid C string and a zeroed struct for the kernel to fill
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let bs = s.f_frsize as u64;
    let total = s.f_blocks as u64 * bs;
    let free = s.f_bavail as u64 * bs;
    (total > 0).then(|| (total.saturating_sub(free), total))
}

/// The drives with their use (at most 3).
pub fn disks() -> Vec<Disk> {
    let mounts = read(Path::new("/proc/mounts")).unwrap_or_default();
    drive_mounts(&mounts, 3)
        .into_iter()
        .filter_map(|(_, m, name)| statvfs(&m).map(|(used, total)| Disk { name, path: m.replace("\\040", " "), used, total }))
        .collect()
}

/// The interface of the default route (/proc/net/route).
pub fn default_iface(route: &str) -> Option<String> {
    route.lines().skip(1).find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        (f.len() > 2 && f[1] == "00000000").then(|| f[0].to_string())
    })
}

/// (rx, tx) bytes of an interface in /proc/net/dev.
pub fn iface_bytes(dev: &str, iface: &str) -> Option<(u64, u64)> {
    dev.lines().find_map(|l| {
        let (name, rest) = l.split_once(':')?;
        if name.trim() != iface {
            return None;
        }
        let v: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        (v.len() >= 9).then(|| (v[0], v[8]))
    })
}

/// Keeps the previous byte counters (the rate is a difference between two samples).
#[derive(Default)]
pub struct NetSampler {
    prev: Option<(String, u64, u64, std::time::Instant)>,
}

impl NetSampler {
    pub fn sample(&mut self) -> Net {
        let Some(iface) = read(Path::new("/proc/net/route")).as_deref().and_then(default_iface) else {
            self.prev = None;
            return Net::default();
        };
        let kind = if Path::new(&format!("/sys/class/net/{iface}/wireless")).exists() { "Wi-Fi" } else { "Ethernet" };
        let mut n = Net { kind: kind.into(), ..Default::default() };
        if let Some((rx, tx)) = read(Path::new("/proc/net/dev")).as_deref().and_then(|d| iface_bytes(d, &iface)) {
            let now = std::time::Instant::now();
            if let Some((pi, prx, ptx, at)) = self.prev.as_ref() {
                let dt = now.duration_since(*at).as_secs_f64();
                if *pi == iface && dt > 0.2 {
                    n.down = rx.saturating_sub(*prx) as f64 / dt;
                    n.up = tx.saturating_sub(*ptx) as f64 / dt;
                }
            }
            self.prev = Some((iface, rx, tx, now));
        }
        n
    }
}

/// "348 GB", "1.2 TB" (decimal units, as file managers and drive labels use).
pub fn size_text(b: u64) -> String {
    let gb = b as f64 / 1e9;
    if gb >= 1000.0 {
        format!("{:.1} TB", gb / 1000.0)
    } else if gb >= 10.0 {
        format!("{gb:.0} GB")
    } else {
        format!("{gb:.1} GB")
    }
}

/// "1.2 MB/s", "48 KB/s", "0 KB/s".
pub fn rate_text(bps: f64) -> String {
    if bps >= 1e6 {
        format!("{:.1} MB/s", bps / 1e6)
    } else {
        format!("{:.0} KB/s", bps / 1e3)
    }
}

/// Demo drives and network (ANDALUS_VISUAL_DEMO).
pub fn demo_disks() -> (Vec<Disk>, Net) {
    (
        vec![
            Disk { name: "System".into(), path: "/".into(), used: 348_000_000_000, total: 884_000_000_000 },
            Disk { name: "Shared".into(), path: "/mnt/shared".into(), used: 512_000_000_000, total: 1_000_000_000_000 },
        ],
        Net { kind: "Wi-Fi".into(), down: 2_400_000.0, up: 48_000.0 },
    )
}

/// A fixed sample for screenshots (ANDALUS_VISUAL_DEMO).
pub fn demo() -> Stats {
    Stats { cpu: 0.23, ram: 0.41, gpu: Some(0.12), cpu_temp: Some(47.0), gpu_temp: Some(41.0), uptime_s: 3 * 3600 + 12 * 60, ram_used_gib: 12.6, ram_total_gib: 31.2 }
}

/// "3 h 12 min", "2 d 4 h", "45 min".
pub fn uptime_text(s: u64) -> String {
    let (d, h, m) = (s / 86_400, (s % 86_400) / 3600, (s % 3600) / 60);
    match (d, h) {
        (0, 0) => format!("{m} min"),
        (0, _) => format!("{h} h {m} min"),
        _ => format!("{d} d {h} h"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc() {
        let stat = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2 3 4\n";
        assert_eq!(cpu_counters(stat), Some((150, 1000)));
        let mi = "MemTotal:       32000000 kB\nMemFree:  1 kB\nMemAvailable:   24000000 kB\n";
        let (f, used, total) = mem(mi).unwrap();
        assert!((f - 0.25).abs() < 1e-9);
        assert!(used > 7.6 && used < 7.7 && total > 30.5 && total < 30.6);
        assert_eq!(uptime_text(3 * 3600 + 12 * 60), "3 h 12 min");
        assert_eq!(uptime_text(600), "10 min");
        assert_eq!(uptime_text(2 * 86_400 + 4 * 3600), "2 d 4 h");
    }

    #[test]
    fn drives_and_network() {
        let m = "/dev/nvme0n1p2 / btrfs rw 0 0\n/dev/nvme0n1p2 /home btrfs rw 0 0\n/dev/nvme0n1p1 /boot/efi vfat rw 0 0\n\
                 tmpfs /tmp tmpfs rw 0 0\n/dev/nvme0n1p2 /var/log btrfs rw 0 0\n/dev/sda1 /mnt/shared ntfs3 rw 0 0\n\
                 /dev/loop0 /snap/x squashfs ro 0 0\n/dev/sdb1 /run/media/me/My\\040Games ext4 rw 0 0\n";
        let d = drive_mounts(m, 3);
        let names: Vec<&str> = d.iter().map(|x| x.2.as_str()).collect();
        assert_eq!(names, ["System", "Shared", "My Games"]);
        let route = "Iface\tDestination\tGateway\nwlan0\t0000A8C0\t00000000\nwlan0\t00000000\t0100A8C0\n";
        assert_eq!(default_iface(route).as_deref(), Some("wlan0"));
        let dev = "Inter-|\n face |\n    lo: 10 1 0 0 0 0 0 0 10 1 0 0 0 0 0 0\n wlan0: 1359 11 0 0 0 0 0 0 345 5 0 6 0 0 0 0\n";
        assert_eq!(iface_bytes(dev, "wlan0"), Some((1359, 345)));
        assert_eq!(size_text(348_000_000_000), "348 GB");
        assert_eq!(size_text(1_200_000_000_000), "1.2 TB");
        assert_eq!(rate_text(2_400_000.0), "2.4 MB/s");
        assert_eq!(rate_text(48_000.0), "48 KB/s");
    }

    #[test]
    fn samples_this_machine() {
        let mut s = Sampler::default();
        let _ = s.sample_with(true);
        let b = s.sample_with(true);
        assert!((0.0..=1.0).contains(&b.cpu) && (0.0..=1.0).contains(&b.ram));
    }
}
