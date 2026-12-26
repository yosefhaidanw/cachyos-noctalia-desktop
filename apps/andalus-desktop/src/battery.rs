//! The laptop's battery, read only: how full, charging or not, and for how long. Nothing is ever
//! written. `ANDALUS_LIVE_ROOT` reads a made-up machine instead (as andalus-core's live.rs).
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Discharging,
    Charging,
    Full,
    /// on the mains, not charging (a limit is reached, or it rests)
    Plugged,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Battery {
    /// 0..1
    pub level: f64,
    pub state: State,
    /// seconds until it is empty, or full
    pub left: Option<u64>,
}

fn root() -> PathBuf {
    std::env::var_os("ANDALUS_LIVE_ROOT").filter(|v| !v.is_empty()).map_or_else(|| "/".into(), PathBuf::from)
}

fn text(p: PathBuf) -> Option<String> {
    Some(fs::read_to_string(p).ok()?.trim().to_string())
}

/// The computer's own batteries: a mouse or a headset has one too, and says so (scope=Device).
fn found(root: &Path) -> Vec<PathBuf> {
    let is = |d: &PathBuf, f: &str, v: &str| text(d.join(f)).as_deref() == Some(v);
    let all = fs::read_dir(root.join("sys/class/power_supply")).into_iter().flatten().flatten().map(|e| e.path());
    let mut v: Vec<PathBuf> = all.filter(|d| is(d, "type", "Battery") && !is(d, "scope", "Device") && !is(d, "present", "0")).collect();
    v.sort();
    v
}

/// Does this computer have one? (Reads files: not on the UI thread.)
pub fn present() -> bool {
    !found(&root()).is_empty()
}

/// Looks at it now and then; what it draws jumps from moment to moment, so its mean is kept.
#[derive(Default)]
pub struct Sampler {
    power: Option<(State, f64)>,
}

impl Sampler {
    pub fn read(&mut self) -> Option<Battery> {
        self.read_at(&root())
    }

    fn read_at(&mut self, root: &Path) -> Option<Battery> {
        let all = found(root);
        // energy (Wh) or, with the voltage, charge (Ah): now, full, and what flows (W)
        let (mut now, mut full, mut flow, mut percent, mut known) = (0.0, 0.0, 0.0, vec![], true);
        let mut states = vec![];
        for d in &all {
            let n = |f: &str| text(d.join(f)).and_then(|v| v.parse::<f64>().ok()).map(|v| v.abs() / 1e6).filter(|v| v.is_finite());
            let volt = n("voltage_now").filter(|v| *v > 0.0);
            let either = |e: &str, c: &str| n(e).or_else(|| Some(n(c)? * volt?));
            match (either("energy_now", "charge_now"), either("energy_full", "charge_full").filter(|v| *v > 0.0)) {
                (Some(a), Some(b)) => (now, full) = (now + a, full + b),
                _ => known = false,
            }
            flow += either("power_now", "current_now").unwrap_or(0.0);
            percent.extend(text(d.join("capacity")).and_then(|v| v.parse::<f64>().ok()).filter(|v| (0.0..=100.0).contains(v)));
            states.push(text(d.join("status")).unwrap_or_default());
        }
        let known = known && full > 0.0;
        let level = match (percent.len(), known) {
            // (one battery: the number everything else on the computer shows)
            (1, _) if all.len() == 1 => percent[0] / 100.0,
            (_, true) => (now / full).clamp(0.0, 1.0),
            (n, _) if n > 0 => percent.iter().sum::<f64>() / n as f64 / 100.0,
            _ => return None,
        };
        // (two batteries take turns: one that works says what happens)
        let any = |s: &str| states.iter().any(|x| x == s);
        let state = if any("Charging") {
            State::Charging
        } else if any("Discharging") {
            State::Discharging
        } else if states.iter().all(|s| s == "Full") {
            State::Full
        } else {
            State::Plugged
        };
        self.power = match self.power {
            _ if flow <= 0.0 => None,
            Some((s, p)) if s == state => Some((s, p * 0.7 + flow * 0.3)),
            _ => Some((state, flow)),
        };
        let rest = match state {
            State::Discharging => now,
            State::Charging => full - now,
            _ => 0.0,
        };
        // (more than two days is not a measurement, it is a computer that has just woken)
        let left = self.power.filter(|_| known && rest > 0.0).map(|(_, p)| rest / p * 3600.0).filter(|s| *s < 48.0 * 3600.0).map(|s| s.round() as u64);
        Some(Battery { level, state, left })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Files<'a> = &'a [(&'a str, &'a str)];

    fn read(n: &str, all: &[(&str, Files)]) -> Option<Battery> {
        let d = std::env::temp_dir().join(format!("andalus-battery-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("sys/class/power_supply")).unwrap();
        for (name, files) in all {
            let b = d.join("sys/class/power_supply").join(name);
            fs::create_dir_all(&b).unwrap();
            files.iter().for_each(|(f, v)| fs::write(b.join(f), format!("{v}\n")).unwrap());
        }
        let r = Sampler::default().read_at(&d);
        fs::remove_dir_all(d).unwrap();
        r
    }

    #[test]
    fn a_laptop() {
        let b = [("type", "Battery"), ("status", "Discharging"), ("capacity", "76"), ("energy_now", "38000000"), ("energy_full", "50000000"), ("power_now", "9500000")];
        assert_eq!(read("laptop", &[("AC0", &[("type", "Mains")]), ("BAT0", &b)]), Some(Battery { level: 0.76, state: State::Discharging, left: Some(4 * 3600) }));
        // charge instead of energy, a driver that counts the current below zero
        let c = [("type", "Battery"), ("status", "Charging"), ("capacity", "50"), ("charge_now", "2000000"), ("charge_full", "4000000"), ("current_now", "-1000000"), ("voltage_now", "12000000")];
        assert_eq!(read("charge", &[("BAT1", &c)]), Some(Battery { level: 0.5, state: State::Charging, left: Some(2 * 3600) }));
        let held = [("type", "Battery"), ("status", "Not charging"), ("capacity", "80"), ("power_now", "0")];
        assert_eq!(read("held", &[("BAT0", &held)]), Some(Battery { level: 0.8, state: State::Plugged, left: None }));
    }

    #[test]
    fn two_batteries_count_as_one() {
        let a = [("type", "Battery"), ("status", "Unknown"), ("capacity", "100"), ("energy_now", "20000000"), ("energy_full", "20000000"), ("power_now", "0")];
        let b = [("type", "Battery"), ("status", "Discharging"), ("capacity", "50"), ("energy_now", "30000000"), ("energy_full", "60000000"), ("power_now", "10000000")];
        let r = read("two", &[("BAT0", &a), ("BAT1", &b)]).unwrap();
        assert_eq!((r.level, r.state, r.left), (0.625, State::Discharging, Some(5 * 3600)));
    }

    #[test]
    fn none_and_nonsense() {
        let mouse = [("type", "Battery"), ("scope", "Device"), ("capacity", "40"), ("status", "Discharging")];
        assert_eq!(read("mouse", &[("hidpp_battery_0", &mouse), ("AC", &[("type", "Mains")])]), None);
        assert_eq!(read("empty", &[]), None);
        assert_eq!(read("odd", &[("BAT0", &[("type", "Battery"), ("capacity", "x"), ("energy_full", "0"), ("energy_now", "5")])]), None);
    }
}
