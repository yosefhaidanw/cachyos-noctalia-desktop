//! A small, read-only system sampler for the layouts' side card (visual.rs): CPU and GPU load,
//! memory in use, CPU and GPU temperature and the uptime, read from /proc and sysfs. Nothing is
//! run, stored or sent; one sample costs a few file reads (every 2 s while a card is shown).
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

/// The CPU and GPU temperature inputs among the hwmon sensors (k10temp/zenpower/coretemp, amdgpu).
fn find_hwmon() -> (Option<PathBuf>, Option<PathBuf>) {
    let (mut cpu, mut gpu) = (None, None);
    let Ok(rd) = fs::read_dir("/sys/class/hwmon") else { return (None, None) };
    for e in rd.flatten() {
        let d = e.path();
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
            "amdgpu" | "nouveau" | "nvidia" if gpu.is_none() => gpu = pick(&["edge"]),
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
    pub fn sample(&mut self) -> Stats {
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
        s.gpu = gpu_busy();
        let (c, g) = self.hwmon.get_or_insert_with(find_hwmon).clone();
        s.cpu_temp = temp(&c);
        s.gpu_temp = temp(&g);
        s.uptime_s = read(Path::new("/proc/uptime"))
            .and_then(|u| u.split_whitespace().next().and_then(|x| x.parse::<f64>().ok()))
            .map(|x| x as u64)
            .unwrap_or(0);
        s
    }
}

/// A fixed sample for screenshots (ANDALUS_VISUAL_DEMO).
pub fn demo() -> Stats {
    Stats { cpu: 0.23, ram: 0.41, gpu: Some(0.12), cpu_temp: Some(47.0), gpu_temp: Some(41.0), uptime_s: 3 * 3600 + 12 * 60, ram_used_gib: 12.6, ram_total_gib: 31.2 }
}

/// "3 h 12 min", "2 d 4 h", "45 min".
pub fn uptime_text(s: u64, ar: bool) -> String {
    let (d, h, m) = (s / 86_400, (s % 86_400) / 3600, (s % 3600) / 60);
    match (d, h, ar) {
        (0, 0, false) => format!("{m} min"),
        (0, 0, true) => format!("{m} د"),
        (0, _, false) => format!("{h} h {m} min"),
        (0, _, true) => format!("{h} س {m} د"),
        (_, _, false) => format!("{d} d {h} h"),
        (_, _, true) => format!("{d} ي {h} س"),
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
        assert_eq!(uptime_text(3 * 3600 + 12 * 60, false), "3 h 12 min");
        assert_eq!(uptime_text(600, false), "10 min");
        assert_eq!(uptime_text(2 * 86_400 + 4 * 3600, false), "2 d 4 h");
    }

    #[test]
    fn samples_this_machine() {
        let mut s = Sampler::default();
        let _ = s.sample();
        let b = s.sample();
        assert!((0.0..=1.0).contains(&b.cpu) && (0.0..=1.0).contains(&b.ram));
    }
}
