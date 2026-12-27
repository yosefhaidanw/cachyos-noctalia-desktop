//! The mouse and the touchpad, as KDE keeps them. What counts now is asked of KWin; a change goes to
//! KWin's own file, `kcminputrc`, as a run of its own with an Undo ([`crate::keyboard::undo`]).
//!
//! From KWin 6.8.4, `src/backends/libinput/device.cpp` (`s_configData`: the keys and their types) and
//! `connection.cpp`: each device has the groups `[Libinput][<vendor>][<product>][<name>]`, the numbers
//! written decimal. A key that is not there is libinput's own default. The signal
//! `org.kde.KGlobalSettings.notifyChange(3, 0)` ("mouse settings") makes KWin read the file again and
//! set up every pointer from it, so a key that went (Undo) is the default again at once (but for the
//! speed: [`read_again`]).
use crate::apply::UserStep;
use crate::kdebus::{self, number, yes};
use crate::tweaks::{Action, OneOrMany};
use crate::Result;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub const FILE: &str = "kcminputrc";
/// The first group of every device.
pub const GROUP: &str = "Libinput";
const KWIN: &str = "org.kde.KWin";
const PATH: &str = "/org/kde/KWin/InputDevice";
const IFACE: &str = "org.kde.KWin.InputDevice";

/// The scroll speeds of KDE's own page (`kcms/mouse/ui/main.qml`), without its extremes.
pub const SCROLL: [f64; 9] = [0.3, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0];

/// How a movement of the hand becomes one of the pointer (`PointerAccelerationProfile`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// 1: always the same
    Flat,
    /// 2: further when the hand is faster
    Adaptive,
    /// one that is set elsewhere
    Other,
}

/// What pressing a touchpad down on its right side does (`ClickMethod`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// 1: the bottom right corner is the right button
    Corner,
    /// 2: two fingers are the right button
    Fingers,
    Other,
}

/// What can be chosen. None: this device does not have it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Set {
    /// -1 to 1; 0 is the usual speed
    pub speed: Option<f64>,
    pub profile: Option<Profile>,
    pub natural: Option<bool>,
    pub left_handed: Option<bool>,
    pub scroll: Option<f64>,
    pub tap: Option<bool>,
    /// a tap with two fingers is the middle button, one with three the right (else the other way)
    pub two_is_middle: Option<bool>,
    pub click: Option<Click>,
    /// asleep while someone types
    pub typing: Option<bool>,
    /// asleep while a mouse is plugged in
    pub with_mouse: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub vendor: u32,
    pub product: u32,
    /// as KWin names them: one mouse may be several (each has a group of its own)
    pub names: Vec<String>,
    pub touchpad: bool,
    pub set: Set,
}

impl Device {
    pub fn name(&self) -> &str {
        self.names.first().map_or("", String::as_str)
    }

    fn same(&self, o: &Device) -> bool {
        (self.vendor, self.product, self.touchpad) == (o.vendor, o.product, o.touchpad)
    }

    /// The keys that turn `was` into this.
    pub fn steps(&self, was: &Device) -> Vec<UserStep> {
        let (n, w) = (&self.set, &was.set);
        let mut keys: Vec<(&str, String)> = vec![];
        let flag = |b: bool| b.to_string();
        if let Some(v) = n.speed.filter(|_| n.speed != w.speed) {
            // (as KWin writes it)
            keys.push((SPEED, format!("{:.3}", v.clamp(-1.0, 1.0))));
        }
        if let Some(v) = n.profile.filter(|_| n.profile != w.profile) {
            match v {
                Profile::Flat => keys.push(("PointerAccelerationProfile", "1".into())),
                Profile::Adaptive => keys.push(("PointerAccelerationProfile", "2".into())),
                Profile::Other => {}
            }
        }
        if let Some(v) = n.scroll.filter(|_| n.scroll != w.scroll) {
            keys.push(("ScrollFactor", format!("{v}")));
        }
        if let Some(v) = n.click.filter(|_| n.click != w.click) {
            match v {
                Click::Corner => keys.push(("ClickMethod", "1".into())),
                Click::Fingers => keys.push(("ClickMethod", "2".into())),
                Click::Other => {}
            }
        }
        for (key, now, before) in [
            ("NaturalScroll", n.natural, w.natural),
            ("LeftHanded", n.left_handed, w.left_handed),
            ("TapToClick", n.tap, w.tap),
            ("LmrTapButtonMap", n.two_is_middle, w.two_is_middle),
            ("DisableWhileTyping", n.typing, w.typing),
            ("DisableEventsOnExternalMouse", n.with_mouse, w.with_mouse),
        ] {
            if let Some(v) = now.filter(|_| now != before) {
                keys.push((key, flag(v)));
            }
        }
        let mut v = vec![];
        for name in &self.names {
            for (key, value) in &keys {
                let group = OneOrMany::Many(vec![GROUP.into(), self.vendor.to_string(), self.product.to_string(), name.clone()]);
                v.push(UserStep { tweak: "keyboard".into(), action: Action::Kconfig { file: FILE.into(), group, key: (*key).into(), value: value.clone() }, notify: vec![] });
            }
        }
        v
    }
}

/// KWin reads the file again and sets up its devices from it.
pub(crate) fn read_again(signal: impl Fn() -> Result<()>) -> Result<()> {
    signal()?;
    if kdebus::fake("input").is_some() {
        return Ok(());
    }
    // KWin 6.8.4 leaves the speed as it is when its key is gone, unlike everything else (device.h:
    // `defaultPointerAccelerationToString` gives the speed of now; seen in a VM, too). So after an Undo
    // it is told the default once, and then the file is as it was again
    std::thread::sleep(Duration::from_millis(60));
    let mut told: Vec<([String; 4], f64)> = vec![];
    for m in ask().unwrap_or_default() {
        let (Some(now), Some(usual)) = (number(&m, "pointerAcceleration"), number(&m, "defaultPointerAcceleration")) else { continue };
        if !yes(&m, "supportsPointerAcceleration") || (now - usual).abs() < 0.002 {
            continue;
        }
        let Some(groups) = groups(&m).filter(|g| crate::settings::kread_groups(FILE, g, SPEED).is_none()) else { continue };
        if !told.iter().any(|t| t.0 == groups) && write(&groups, &format!("{usual:.3}")) {
            told.push((groups, usual));
        }
    }
    if told.is_empty() {
        return Ok(());
    }
    let said = signal();
    let end = Instant::now() + Duration::from_millis(1500);
    let there = |m: &Map<String, Value>| told.iter().all(|(g, usual)| groups(m).as_ref() != Some(g) || number(m, "pointerAcceleration").is_some_and(|n| (n - usual).abs() < 0.002));
    while Instant::now() < end && !ask().unwrap_or_default().iter().all(there) {
        std::thread::sleep(Duration::from_millis(60));
    }
    for (g, _) in &told {
        crate::settings::kforget(FILE, g, SPEED)?;
    }
    said
}

const SPEED: &str = "PointerAcceleration";

fn groups(m: &Map<String, Value>) -> Option<[String; 4]> {
    let n = |k: &str| number(m, k).map(|n| (n as u32).to_string());
    Some([GROUP.into(), n("vendor")?, n("product")?, m.get("name")?.as_str()?.into()])
}

fn write(groups: &[String], value: &str) -> bool {
    let mut a = vec!["--file".to_string(), FILE.into()];
    a.extend(groups.iter().flat_map(|g| ["--group".to_string(), g.clone()]));
    a.extend(["--key".to_string(), SPEED.into()]);
    a.extend(crate::settings::kvalue(value));
    std::process::Command::new("kwriteconfig6").args(&a).status().is_ok_and(|s| s.success())
}

/// The mice and touchpads, touchpads first. None: no KWin to ask.
pub fn read() -> Option<Vec<Device>> {
    Some(devices(match kdebus::fake("input") {
        Some(f) => as_kwin_would(f?.as_object()?.clone()),
        None => ask()?,
    }))
}

fn ask() -> Option<Vec<Map<String, Value>>> {
    let all = kdebus::properties(KWIN, PATH, "org.kde.KWin.InputDeviceManager")?;
    let names = all.get("devicesSysNames")?.as_array()?;
    let node = |n: &str| n.strip_prefix("event").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
    // (one that is pulled out meanwhile does not answer)
    Some(names.iter().filter_map(Value::as_str).filter(|n| node(n)).filter_map(|n| kdebus::properties(KWIN, &format!("{PATH}/{n}"), IFACE)).collect())
}

fn devices(all: Vec<Map<String, Value>>) -> Vec<Device> {
    let mut found: BTreeMap<(bool, u32, u32), Device> = BTreeMap::new();
    for m in all {
        let touchpad = yes(&m, "touchpad");
        // what only calls itself a pointer (a keyboard's media keys, a controller) has no buttons and
        // no speed; a mouse made by a program (keyd) is not the person's
        let real = yes(&m, "pointer") && (touchpad || !yes(&m, "isVirtual")) && yes(&m, "supportsPointerAcceleration") && number(&m, "supportedButtons").is_some_and(|b| b > 0.0);
        let (Some(vendor), Some(product), Some(name)) = (number(&m, "vendor"), number(&m, "product"), m.get("name").and_then(Value::as_str)) else { continue };
        if !real || name.contains("virtual pointer") {
            continue;
        }
        let (vendor, product) = (vendor as u32, product as u32);
        let d = found.entry((!touchpad, vendor, product)).or_insert_with(|| Device { vendor, product, names: vec![], touchpad, set: set(&m, touchpad) });
        if !d.names.iter().any(|n| n == name) {
            d.names.push(name.to_string());
        }
    }
    found.into_values().collect()
}

fn kind<T>(a: bool, b: bool, x: T, y: T, other: T) -> T {
    if a {
        x
    } else if b {
        y
    } else {
        other
    }
}

fn set(m: &Map<String, Value>, touchpad: bool) -> Set {
    let has = |can: &str, now: &str| yes(m, can).then(|| yes(m, now));
    let tap = number(m, "tapFingerCount").is_some_and(|n| n > 0.0);
    Set {
        speed: number(m, "pointerAcceleration"),
        profile: (yes(m, "supportsPointerAccelerationProfileFlat") && yes(m, "supportsPointerAccelerationProfileAdaptive"))
            .then(|| kind(yes(m, "pointerAccelerationProfileFlat"), yes(m, "pointerAccelerationProfileAdaptive"), Profile::Flat, Profile::Adaptive, Profile::Other)),
        natural: has("supportsNaturalScroll", "naturalScroll"),
        left_handed: has("supportsLeftHanded", "leftHanded"),
        scroll: number(m, "scrollFactor"),
        tap: (touchpad && tap).then(|| yes(m, "tapToClick")),
        two_is_middle: (touchpad && tap && yes(m, "supportsLmrTapButtonMap")).then(|| yes(m, "lmrTapButtonMap")),
        click: (touchpad && yes(m, "supportsClickMethodAreas") && yes(m, "supportsClickMethodClickfinger"))
            .then(|| kind(yes(m, "clickMethodAreas"), yes(m, "clickMethodClickfinger"), Click::Corner, Click::Fingers, Click::Other)),
        typing: has("supportsDisableWhileTyping", "disableWhileTyping").filter(|_| touchpad),
        with_mouse: has("supportsDisableEventsOnExternalMouse", "disableEventsOnExternalMouse").filter(|_| touchpad),
    }
}

/// Made-up devices with what the file says over what they came with.
fn as_kwin_would(all: Map<String, Value>) -> Vec<Map<String, Value>> {
    let mut v = vec![];
    for (_, d) in all {
        let Some(mut m) = d.as_object().cloned() else { continue };
        let Some(groups) = groups(&m) else { continue };
        let key = |k: &str| crate::settings::kread_groups(FILE, &groups, k);
        for (k, p) in [("PointerAcceleration", "pointerAcceleration"), ("ScrollFactor", "scrollFactor")] {
            if let Some(x) = key(k).and_then(|t| t.parse::<f64>().ok()) {
                m.insert(p.into(), x.into());
            }
        }
        for (k, a, b) in [("PointerAccelerationProfile", "pointerAccelerationProfileFlat", "pointerAccelerationProfileAdaptive"), ("ClickMethod", "clickMethodAreas", "clickMethodClickfinger")] {
            if let Some(x) = key(k) {
                m.insert(a.into(), (x == "1").into());
                m.insert(b.into(), (x == "2").into());
            }
        }
        for (k, p) in [
            ("NaturalScroll", "naturalScroll"),
            ("LeftHanded", "leftHanded"),
            ("TapToClick", "tapToClick"),
            ("LmrTapButtonMap", "lmrTapButtonMap"),
            ("DisableWhileTyping", "disableWhileTyping"),
            ("DisableEventsOnExternalMouse", "disableEventsOnExternalMouse"),
        ] {
            if let Some(x) = key(k) {
                m.insert(p.into(), (x == "true").into());
            }
        }
        v.push(m);
    }
    v
}

/// Set `now` where it differs from `was`, and see that KWin took it; else everything is put back.
/// None: there was nothing to change.
pub fn change(now: &Device, was: &Device) -> Result<Option<String>> {
    let steps = now.steps(was);
    if steps.is_empty() {
        return Ok(None);
    }
    let run = crate::keyboard::change_by("pointer", &steps)?;
    let close = |a: Option<f64>, b: Option<f64>| (a.unwrap_or(0.0) - b.unwrap_or(0.0)).abs() < 0.002;
    let taken = |d: &Device| {
        let (a, b) = (&d.set, &now.set);
        close(a.speed, b.speed) && close(a.scroll, b.scroll) && Set { speed: None, scroll: None, ..a.clone() } == Set { speed: None, scroll: None, ..b.clone() }
    };
    let end = Instant::now() + Duration::from_millis(2000);
    loop {
        match read() {
            Some(all) => match all.iter().find(|d| d.same(now)) {
                Some(d) if taken(d) => return Ok(Some(run)),
                Some(_) => {}
                // pulled out meanwhile: the file has it for next time
                None => return Ok(Some(run)),
            },
            None => return Ok(Some(run)),
        }
        if Instant::now() > end {
            crate::keyboard::undo(&run)?;
            return Err("KWin did not take it".into());
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, more: Value) -> Map<String, Value> {
        let mut m = serde_json::json!({
            "name": name, "vendor": 1133, "product": 49291, "pointer": true, "touchpad": false, "isVirtual": false, "supportedButtons": 31,
            "supportsPointerAcceleration": true, "pointerAcceleration": 0.0, "scrollFactor": 1.0,
            "supportsPointerAccelerationProfileFlat": true, "supportsPointerAccelerationProfileAdaptive": true, "pointerAccelerationProfileAdaptive": true,
            "supportsNaturalScroll": true, "supportsLeftHanded": true, "supportsDisableEventsOnExternalMouse": true, "tapFingerCount": 0
        })
        .as_object()
        .cloned()
        .unwrap();
        m.extend(more.as_object().cloned().unwrap());
        m
    }

    #[test]
    fn only_what_a_hand_moves_is_a_mouse() {
        let v = devices(vec![
            node("Example Mouse", serde_json::json!({})),
            node("Example Mouse", serde_json::json!({})),
            node("Example Mouse Consumer Control", serde_json::json!({ "supportsPointerAcceleration": false, "supportedButtons": 0 })),
            node("keyd virtual pointer", serde_json::json!({ "vendor": 4012, "product": 2782 })),
            node("Controller Keyboard", serde_json::json!({ "vendor": 1, "supportedButtons": 0 })),
            node("Pad", serde_json::json!({ "vendor": 2, "touchpad": true, "tapFingerCount": 3, "tapToClick": true })),
        ]);
        assert_eq!(v.iter().map(|d| (d.name(), d.names.len(), d.touchpad)).collect::<Vec<_>>(), [("Pad", 1, true), ("Example Mouse", 1, false)]);
        assert_eq!((v[0].set.tap, v[1].set.tap, v[1].set.with_mouse, v[1].set.profile), (Some(true), None, None, Some(Profile::Adaptive)));
    }

    #[test]
    fn only_what_changed_is_written() {
        let was = devices(vec![node("A", serde_json::json!({}))]).remove(0);
        let mut now = was.clone();
        assert!(now.steps(&was).is_empty());
        now.set.speed = Some(-0.4);
        now.set.profile = Some(Profile::Flat);
        now.set.natural = Some(true);
        let keys: Vec<(String, String)> = now
            .steps(&was)
            .into_iter()
            .map(|s| match s.action {
                Action::Kconfig { group, key, value, .. } => (format!("{}|{key}", group.list().join("/")), value),
                _ => unreachable!(),
            })
            .collect();
        let g = "Libinput/1133/49291/A";
        assert_eq!(keys, [(format!("{g}|PointerAcceleration"), "-0.400".to_string()), (format!("{g}|PointerAccelerationProfile"), "1".into()), (format!("{g}|NaturalScroll"), "true".into())]);
        // what is set elsewhere is not something to write
        now = was.clone();
        now.set.profile = Some(Profile::Other);
        assert!(now.steps(&was).is_empty());
    }
}
