//! Is this PC all right? One answer for every page that gives one (Home, the overview, heat), made of
//! what was read: temperatures, fans, space, what the disks say about themselves, the battery.
//!
//! It is a list of findings, the worst first, and nothing else: no number, no grade. What could not
//! be read is never called fine: [`checked`] tells what the answer rests on. A processor that is built
//! to run at its limit under load (AMD's) is no finding.
use crate::live::{Temp, Values, Whose};
use crate::sensors::Heat;
use crate::shape::Part;
use std::collections::BTreeMap;
use std::path::Path;

/// What the disks say about themselves, by device ("nvme0n1"): true = it reports a fault. A disk that
/// says nothing is not in it.
pub type Reports = BTreeMap<String, bool>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    /// worth knowing, nothing to do
    Note,
    Look,
    Fault,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// a disk reports a fault: its name
    Disk(String),
    /// the system disk: per cent in use, bytes left
    Full(f64, u64),
    /// a part has been at its limit for a while, and is not made for it
    Hot(Part),
    /// a fan stands still although its part is warm
    Still(Part),
    /// the battery holds so many per cent of what it held when new
    Worn(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub what: What,
    pub weight: Weight,
}

/// As the check "Disk space" has them.
const NEARLY_FULL: f64 = 90.0;
const FULL: f64 = 97.0;
/// From here on a battery is called worn. (Our own choice: makers speak of 80 % after some years.)
const WORN: f64 = 60.0;

/// The temperatures that have a say, with their parts. A sensor that stands still has none.
pub fn temps(v: &Values) -> impl Iterator<Item = (Part, &Temp)> {
    let cpu = v.cpu.temp.as_ref().filter(|_| !v.cpu.frozen);
    [(Part::Cpu, cpu), (Part::Gpu, v.main_gpu().and_then(|g| g.temp.as_ref())), (Part::Disk, v.system_disk().and_then(|d| d.temp.as_ref()))].into_iter().filter_map(|(p, t)| t.map(|t| (p, t)))
}

/// At its limit, and not made to run there.
pub fn too_hot(t: &Temp) -> bool {
    t.heat == Heat::Hot && !t.by_design
}

pub fn findings(v: &Values, disks: &Reports) -> Vec<Finding> {
    let mut out = vec![];
    let mut add = |weight, what| out.push(Finding { what, weight });
    for d in v.disks.iter().filter(|d| disks.get(&d.dev) == Some(&true)) {
        add(Weight::Fault, What::Disk(d.model.clone().unwrap_or_else(|| d.dev.clone())));
    }
    if let Some((s, p)) = v.system_disk().and_then(|d| d.spaces.first()).and_then(|s| Some((s, s.percent()?))) {
        if p >= NEARLY_FULL {
            add(if p >= FULL { Weight::Fault } else { Weight::Look }, What::Full(p, s.available));
        }
    }
    for (p, _) in temps(v).filter(|(_, t)| too_hot(t)) {
        add(Weight::Look, What::Hot(p));
    }
    // (which part a fan of the board cools is not known: only a card's own and a laptop's)
    let warm = |p: Part| temps(v).any(|(q, t)| p == q && t.heat != Heat::Normal);
    for (whose, p) in [(Whose::Graphics, Part::Gpu), (Whose::Laptop, Part::Cpu)] {
        let mut own = v.fans.list.iter().filter(|f| f.whose == whose && f.speed.is_some()).peekable();
        if warm(p) && own.peek().is_some() && own.all(|f| f.stopped) {
            add(Weight::Look, What::Still(p));
        }
    }
    if let Some(h) = v.battery.as_ref().and_then(|b| b.health).filter(|h| *h < WORN) {
        add(Weight::Note, What::Worn(h));
    }
    // (the order of the same weight stays: what can lose files first)
    out.sort_by_key(|f| std::cmp::Reverse(f.weight));
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checked {
    Heat,
    Space,
    Disks,
}

/// What was really looked at. The heat only when the processor's is known, with its limit.
pub fn checked(v: &Values, disks: &Reports) -> Vec<Checked> {
    let mut c = vec![];
    if temps(v).any(|(p, t)| p == Part::Cpu && t.limit.is_some()) {
        c.push(Checked::Heat);
    }
    if v.system_disk().and_then(|d| d.spaces.first()).is_some_and(|s| s.percent().is_some()) {
        c.push(Checked::Space);
    }
    // (all of them, or it is not said of "the disks")
    if !v.disks.is_empty() && v.disks.iter().all(|d| disks.contains_key(&d.dev)) {
        c.push(Checked::Disks);
    }
    c
}

/// What the PC is called, without a serial number or anybody's name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    /// a laptop's or ready-made PC's name, else its motherboard's
    pub machine: Option<String>,
    /// that is a motherboard
    pub board: bool,
    /// "CachyOS"
    pub system: Option<String>,
    /// "7.4"
    pub linux: Option<String>,
}

pub fn about(root: &Path) -> About {
    let dmi = |f: &str| {
        let t = std::fs::read_to_string(root.join("sys/class/dmi/id").join(f)).ok()?;
        let t: String = t.trim().chars().filter(|c| !c.is_control()).take(60).collect();
        // what makers leave there when they fill in nothing
        let l = t.to_lowercase();
        let empty = ["to be filled", "o.e.m.", "system product name", "system name", "default string", "not applicable", "not specified", "none", "unknown", "example"];
        (!t.is_empty() && !empty.iter().any(|e| l == *e || (e.contains(' ') || e.contains('.')) && l.contains(e))).then_some(t)
    };
    let product = dmi("product_name");
    let board = dmi("board_name");
    let same = product == board;
    let (machine, is_board) = match (product, board) {
        // (a PC built from parts often repeats its board there)
        (Some(p), _) if !same => (Some(p), false),
        (_, b) => (b, true),
    };
    let release = std::fs::read_to_string(root.join("etc/os-release")).unwrap_or_default();
    let system = release.lines().find_map(|l| l.strip_prefix("NAME=")).map(|n| n.trim().trim_matches('"').to_string()).filter(|n| !n.is_empty());
    let kernel = std::fs::read_to_string(root.join("proc/sys/kernel/osrelease")).unwrap_or_default();
    let mut n = kernel.trim().split(|c: char| !c.is_ascii_digit());
    let linux = n.next().zip(n.next()).filter(|(a, b)| !a.is_empty() && !b.is_empty()).map(|(a, b)| format!("{a}.{b}"));
    About { machine, board: is_board, system, linux }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{Battery, Disk, Fan, Gpu, Space, Speed};
    use crate::sensors::{Name, State};

    fn temp(heat: Heat, by_design: bool) -> Option<Temp> {
        Some(Temp { celsius: 95.0, warm: Some(85.0), limit: Some(95.0), by_design, heat })
    }

    fn disk(used: u64) -> Disk {
        let s = Space { mount: "/".into(), fs: "ext4".into(), size: 100, used, available: 100 - used };
        Disk { dev: "nvme0n1".into(), model: Some("Sample 1TB".into()), size: Some(100), ssd: Some(true), system: true, spaces: vec![s], temp: None, health: None }
    }

    fn card(t: Option<Temp>) -> Gpu {
        Gpu { id: "0".into(), name: None, separate: Some(true), driver: None, state: State::Ok, temp: t, load: None, vram_used: None, vram_total: None, fan: None, history: vec![], loads: vec![] }
    }

    fn whats(v: &Values, r: &Reports) -> Vec<What> {
        findings(v, r).into_iter().map(|f| f.what).collect()
    }

    #[test]
    fn a_ryzen_at_its_limit_is_no_finding() {
        let mut v = Values::default();
        v.cpu.temp = temp(Heat::Hot, true);
        assert_eq!(findings(&v, &Reports::new()), []);
        v.cpu.temp = temp(Heat::Hot, false);
        assert_eq!(whats(&v, &Reports::new()), [What::Hot(Part::Cpu)]);
        v.cpu.temp = temp(Heat::Warm, false);
        assert_eq!(findings(&v, &Reports::new()), [], "warm is common in games");
        v.cpu.temp = temp(Heat::Hot, false);
        v.cpu.frozen = true;
        assert_eq!(findings(&v, &Reports::new()), [], "a sensor that stands still says nothing");
    }

    #[test]
    fn the_worst_comes_first() {
        let mut v = Values { disks: vec![disk(91)], ..Values::default() };
        v.cpu.temp = temp(Heat::Hot, false);
        assert_eq!(whats(&v, &Reports::new()), [What::Full(91.0, 9), What::Hot(Part::Cpu)]);
        let bad = Reports::from([("nvme0n1".to_string(), true)]);
        assert_eq!(whats(&v, &bad), [What::Disk("Sample 1TB".into()), What::Full(91.0, 9), What::Hot(Part::Cpu)]);
        v.disks = vec![disk(98)];
        assert_eq!(findings(&v, &Reports::new())[0], Finding { what: What::Full(98.0, 2), weight: Weight::Fault });
        v.disks = vec![disk(89)];
        assert_eq!(whats(&v, &Reports::from([("nvme0n1".to_string(), false)])), [What::Hot(Part::Cpu)]);
    }

    #[test]
    fn a_fan_that_should_turn() {
        let fan = |whose, stopped| Fan { name: Name { key: "fan", arg: "1".into() }, speed: Some(Speed::Rpm(if stopped { 0.0 } else { 900.0 })), whose, stopped, maybe_empty: false };
        let mut v = Values { gpus: vec![card(temp(Heat::Warm, false))], ..Values::default() };
        assert_eq!(findings(&v, &Reports::new()), [], "no fan is known");
        v.fans.list = vec![fan(Whose::Graphics, true)];
        assert_eq!(whats(&v, &Reports::new()), [What::Still(Part::Gpu)]);
        v.fans.list.push(fan(Whose::Graphics, false));
        assert_eq!(findings(&v, &Reports::new()), [], "one of two turns");
        v.fans.list = vec![fan(Whose::Graphics, true)];
        v.gpus = vec![card(temp(Heat::Normal, false))];
        assert_eq!(findings(&v, &Reports::new()), [], "it rests while the card is cool");
    }

    #[test]
    fn a_worn_battery_is_a_note() {
        let b = |h| Some(Battery { count: 1, percent: Some(80.0), power: None, health: h, left: None, limits: false, limit: None, history: vec![] });
        let v = |h| Values { battery: b(h), ..Values::default() };
        assert_eq!(findings(&v(Some(58.0)), &Reports::new()), [Finding { what: What::Worn(58.0), weight: Weight::Note }]);
        assert_eq!(findings(&v(Some(91.0)), &Reports::new()), []);
        assert_eq!(findings(&v(None), &Reports::new()), []);
    }

    #[test]
    fn what_was_not_read_is_not_called_fine() {
        let mut v = Values::default();
        assert_eq!(checked(&v, &Reports::new()), []);
        v.disks = vec![disk(50)];
        assert_eq!(checked(&v, &Reports::new()), [Checked::Space]);
        let mut other = disk(50);
        (other.dev, other.system) = ("sda".into(), false);
        v.disks.push(other);
        let mut r = Reports::from([("nvme0n1".to_string(), false)]);
        assert_eq!(checked(&v, &r), [Checked::Space], "one of two disks says nothing");
        r.insert("sda".into(), false);
        v.cpu.temp = temp(Heat::Normal, true);
        assert_eq!(checked(&v, &r), [Checked::Heat, Checked::Space, Checked::Disks]);
        v.cpu.frozen = true;
        assert_eq!(checked(&v, &r), [Checked::Space, Checked::Disks]);
    }

    #[test]
    fn the_name_of_the_pc() {
        let d = crate::scratch::Scratch::new("health-about");
        let put = |f: &str, t: &str| {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        assert_eq!(about(&d).machine, None);
        put("sys/class/dmi/id/board_name", "B1 PLUS\n");
        put("sys/class/dmi/id/product_name", "System Product Name\n");
        put("etc/os-release", "NAME=\"CachyOS Linux\"\nID=cachyos\n");
        put("proc/sys/kernel/osrelease", "7.4.0-6-cachyos\n");
        assert_eq!(about(&d), About { machine: Some("B1 PLUS".into()), board: true, system: Some("CachyOS Linux".into()), linux: Some("7.4".into()) });
        put("sys/class/dmi/id/product_name", "Laptop 16\n");
        assert_eq!((about(&d).machine.as_deref(), about(&d).board), (Some("Laptop 16"), false));
        put("sys/class/dmi/id/product_name", "B1 PLUS\n");
        assert!(about(&d).board);
        put("sys/class/dmi/id/product_name", "To Be Filled By O.E.M.");
        put("sys/class/dmi/id/board_name", "Default string");
        assert_eq!(about(&d).machine, None);
    }
}
