//! What is plugged in or paired: mice, keyboards, headsets, controllers, drawing tablets. What each
//! is, how it is connected, its battery, and the one app of our catalogue that is made for it.
//!
//! **Everything here reads**, and only what the kernel and UPower know already:
//! `/proc/bus/input/devices`, `/sys` (usb, hid, power_supply) and the list of batteries the caller
//! got from UPower. No `hidraw`, no `/dev/input`, no program of a device is ever opened or started,
//! nothing is written. Serial numbers and Bluetooth addresses are not kept ([`Device::key`] is a
//! place in `/sys`, or a hash).
//!
//! How several entries become one device:
//!
//! - a device behind a receiver the kernel understands has a HID device of its own inside the
//!   receiver's: that one is the device, the receiver only the way to it;
//! - else everything on one USB device is one (a gaming mouse is a mouse, a keyboard and a volume
//!   knob to the kernel), and everything of one Bluetooth connection;
//! - what a program made up (`/devices/virtual`: keyd, Steam) is no device. Bluetooth devices lie
//!   there too, below `misc/uhid`, and Bluetooth headphones as "(AVRCP)".
//!
//! What it is comes from the lists in `data/hardware/devices.toml`, then from what it can do and what
//! it calls itself. Where these leave it open it is called what is certain ([`Kind::Combo`],
//! [`Kind::Receiver`], [`Link::Usb`]). An app is named only when the device's number is on the list of
//! that app's own makers.
use crate::shape::{self, Shape};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const SCHEMA: u32 = 1;
const FILE: &str = "hardware/devices.toml";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Mouse,
    Keyboard,
    /// it is one or both of them, and does not say which
    Combo,
    Touchpad,
    Headset,
    /// Bluetooth sound: headphones or a loudspeaker
    Sound,
    Controller,
    Tablet,
    /// a receiver that does not say what is paired with it
    Receiver,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    Cable,
    Receiver,
    Bluetooth,
    #[default]
    /// a USB port: by cable, or through a receiver that does not say so
    Usb,
    /// the round port of older PCs
    Ps2,
    /// part of the laptop or handheld itself
    Inside,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Charge {
    Charging,
    Full,
    Discharging,
    Unknown,
}

/// How full, where a device only knows it roughly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Critical,
    Low,
    Normal,
    High,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Left {
    Percent(u8),
    Level(Level),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Battery {
    /// it has one, but is switched off or asleep
    Away,
    Has { left: Left, charge: Charge },
}

/// Vendor and product, as the kernel has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(pub u16, pub u16);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    /// the same as long as it stays connected; says nothing about it
    pub key: String,
    /// what it calls itself; empty when that says nothing ("Keyboard")
    pub name: String,
    pub kind: Kind,
    pub link: Link,
    pub battery: Option<Battery>,
    id: Option<Id>,
    /// the USB device it speaks through
    host: Option<Id>,
}

impl Device {
    /// The same device, whatever its battery says?
    pub fn like(&self, other: &Device) -> bool {
        Device { battery: None, ..self.clone() } == Device { battery: None, ..other.clone() }
    }
}

/// A battery as UPower tells it. A made-up machine has them in its file `upower.toml`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Power {
    /// `NativePath`: a folder of /sys/class/power_supply, or BlueZ' name of the device
    pub path: String,
    /// `Type`
    pub kind: u32,
    pub model: String,
    pub percent: f64,
    /// `BatteryLevel`
    pub level: u32,
    /// `State`
    pub state: u32,
    /// `IsPresent`
    pub present: bool,
}

// ------------------------------------------------------------------------------------- the lists

/// What an app can do with a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Can {
    /// what each button does
    Buttons,
    /// a mouse's speed
    Speed,
    Lights,
    /// hearing one's own voice in the headphones
    Voice,
    Battery,
    /// the settings the device itself offers
    Settings,
    /// controller buttons that act as keys
    Keys,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    /// the app's id in the catalogue
    pub app: String,
    pub can: Vec<Can>,
    /// what the devices of this list are, where they are all the same
    #[serde(default)]
    pub kind: Option<Kind>,
    /// "046d:c08b"
    #[serde(default)]
    usb: Vec<String>,
    #[serde(default)]
    bluetooth: Vec<String>,
    /// these, and whatever is paired with them
    #[serde(default)]
    receivers: Vec<String>,
    /// every device of `kind`
    #[serde(default)]
    all: bool,
    /// not the app for it, only one more that some people want: told after the other, if there is one
    #[serde(default)]
    pub aside: bool,
    pub version: String,
    pub source: String,
    pub read: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Known {
    ids: Vec<String>,
    #[serde(default)]
    kind: Option<Kind>,
    #[serde(default)]
    name: String,
    /// how it is connected when it is on a USB port
    #[serde(default)]
    link: Option<Link>,
    source: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Skip {
    /// "1050:*": all of a maker's
    ids: Vec<String>,
    #[allow(dead_code)]
    why: String,
    source: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    schema: u32,
    fit: Vec<Fit>,
    #[serde(default)]
    known: Vec<Known>,
    #[serde(default)]
    skip: Vec<Skip>,
}

fn id(s: &str) -> Option<Id> {
    let (v, p) = s.split_once(':')?;
    let hex = |t: &str| (t.len() == 4 && !t.bytes().any(|b| b.is_ascii_uppercase())).then(|| u16::from_str_radix(t, 16).ok()).flatten();
    Some(Id(hex(v)?, hex(p)?))
}

fn has(list: &[String], i: Option<Id>) -> bool {
    i.is_some_and(|i| list.iter().any(|s| id(s) == Some(i) || s.strip_suffix(":*").is_some_and(|v| u16::from_str_radix(v, 16) == Ok(i.0))))
}

impl Table {
    pub fn parse(text: &str) -> crate::Result<Table> {
        let t: Table = toml::from_str(text).map_err(|e| format!("devices.toml: {e}"))?;
        if t.schema != SCHEMA {
            return Err(format!("devices.toml: schema {} is not {SCHEMA}", t.schema));
        }
        t.check()?;
        Ok(t)
    }

    fn check(&self) -> crate::Result<()> {
        let bad = |w: String| Err(format!("devices.toml: {w}"));
        for f in &self.fit {
            let ids = || f.usb.iter().chain(&f.bluetooth).chain(&f.receivers);
            if let Some(i) = ids().find(|i| id(i).is_none()) {
                return bad(format!("{}: '{i}' is not vendor:product in small letters", f.app));
            }
            let mut seen = std::collections::BTreeSet::new();
            if let Some(i) = f.usb.iter().map(|i| (0, i)).chain(f.bluetooth.iter().map(|i| (1, i))).find(|i| !seen.insert(*i)) {
                return bad(format!("{}: '{}' is there twice", f.app, i.1));
            }
            if f.can.is_empty() || f.version.is_empty() || !dated(&f.read) || !f.source.starts_with("https://") {
                return bad(format!("{}: needs what it can do, its version, an https source and the day it was read", f.app));
            }
            if f.all && (f.kind.is_none() || ids().next().is_some()) || !f.all && ids().next().is_none() {
                return bad(format!("{}: either a list of devices, or all of a kind", f.app));
            }
        }
        for (ids, source) in self.known.iter().map(|k| (&k.ids, &k.source)).chain(self.skip.iter().map(|s| (&s.ids, &s.source))) {
            if let Some(i) = ids.iter().find(|i| id(&i.replace(":*", ":0000")).is_none()) {
                return bad(format!("'{i}' is not vendor:product in small letters"));
            }
            if ids.is_empty() || !source.starts_with("https://") {
                return bad(format!("{ids:?} needs an https source"));
            }
        }
        Ok(())
    }

    /// The app made for this device: the first list it is on.
    pub fn app(&self, d: &Device) -> Option<&Fit> {
        self.first(d, false)
    }

    /// One more app some people want for it, with what it needs or is good for in its words.
    pub fn aside(&self, d: &Device) -> Option<&Fit> {
        self.first(d, true)
    }

    fn first(&self, d: &Device, aside: bool) -> Option<&Fit> {
        if d.link == Link::Inside {
            return None;
        }
        self.fit.iter().filter(|f| f.aside == aside).find(|f| {
            let by_number = if d.link == Link::Bluetooth { has(&f.bluetooth, d.id) } else { has(&f.usb, d.id) || has(&f.receivers, d.host) };
            by_number || f.all && f.kind == Some(d.kind)
        })
    }

    pub fn lists(&self) -> impl Iterator<Item = &Fit> {
        self.fit.iter()
    }

    fn known(&self, i: Option<Id>) -> Option<&Known> {
        self.known.iter().find(|k| has(&k.ids, i))
    }

    /// The kind all devices of the list with this one have.
    fn listed(&self, i: Option<Id>, bluetooth: bool) -> Option<Kind> {
        self.fit.iter().filter(|f| has(if bluetooth { &f.bluetooth } else { &f.usb }, i)).find_map(|f| f.kind)
    }
}

/// "2026-12-27"
fn dated(s: &str) -> bool {
    s.len() == 10 && s.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() })
}

/// The file itself, in order ([`table`] would quietly use the built-in copy).
pub fn load() -> crate::Result<Table> {
    Table::parse(&crate::data::read(&crate::data::dir().join(FILE))?)
}

/// The data file, else the copy this program was built with.
pub fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| load().or_else(|_| Table::parse(include_str!("../../../data/hardware/devices.toml"))).expect("the built-in table is tested"))
}

// ------------------------------------------------------------------------------------- what an entry can do

/// One entry of /proc/bus/input/devices.
#[derive(Debug, Clone, Default)]
struct Node {
    bus: u16,
    id: Option<Id>,
    name: String,
    /// "/devices/pci0000:00/…"
    path: String,
    /// the address of a Bluetooth device (never shown, never kept)
    uniq: String,
    props: Vec<u64>,
    keys: Vec<u64>,
    rel: Vec<u64>,
    abs: Vec<u64>,
}

fn bits(s: &str) -> Vec<u64> {
    s.split_whitespace().rev().filter_map(|w| u64::from_str_radix(w, 16).ok()).collect()
}

fn bit(v: &[u64], n: usize) -> bool {
    v.get(n / 64).is_some_and(|w| w >> (n % 64) & 1 == 1)
}

/// What a device can do, all its entries together.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Does {
    mouse: bool,
    keyboard: bool,
    pad: bool,
    pen: bool,
    touchpad: bool,
}

impl Does {
    fn any(self) -> bool {
        self != Does::default()
    }

    fn and(self, o: Does) -> Does {
        Does { mouse: self.mouse || o.mouse, keyboard: self.keyboard || o.keyboard, pad: self.pad || o.pad, pen: self.pen || o.pen, touchpad: self.touchpad || o.touchpad }
    }
}

impl Node {
    fn parse(block: &str) -> Option<Node> {
        let mut n = Node::default();
        for l in block.lines() {
            let Some((t, v)) = l.split_once(": ") else { continue };
            match t {
                "I" => {
                    let of = |k: &str| v.split_whitespace().find_map(|w| w.strip_prefix(k)).and_then(|h| u16::from_str_radix(h, 16).ok());
                    n.bus = of("Bus=")?;
                    n.id = of("Vendor=").zip(of("Product=")).map(|(v, p)| Id(v, p));
                }
                "N" => n.name = v.strip_prefix("Name=")?.trim_matches('"').to_string(),
                "S" => n.path = v.strip_prefix("Sysfs=")?.to_string(),
                "U" => n.uniq = v.strip_prefix("Uniq=")?.trim().to_ascii_lowercase(),
                "B" => match v.split_once('=') {
                    Some(("PROP", b)) => n.props = bits(b),
                    Some(("KEY", b)) => n.keys = bits(b),
                    Some(("REL", b)) => n.rel = bits(b),
                    Some(("ABS", b)) => n.abs = bits(b),
                    _ => {}
                },
                _ => {}
            }
        }
        (!n.path.is_empty()).then_some(n)
    }

    /// The same questions udev's input_id asks (numbers: linux/input-event-codes.h).
    fn does(&self) -> Does {
        let key = |n| bit(&self.keys, n);
        let place = bit(&self.abs, 0) && bit(&self.abs, 1);
        let moves = bit(&self.rel, 0) && bit(&self.rel, 1);
        // INPUT_PROP_DIRECT: a touchscreen, or a screen with a pen
        let direct = bit(&self.props, 1);
        let pen = place && (key(0x140) || key(0x14b));
        Does {
            mouse: moves && key(0x110),
            // Esc, the digits and the first letters: what udev calls a keyboard
            keyboard: self.keys.first().is_some_and(|w| w & 0xffff_fffe == 0xffff_fffe),
            // BTN_TRIGGER, BTN_SOUTH (some keyboards claim one of them, without a stick)
            pad: place && !moves && !pen && (key(0x120) || key(0x130)),
            pen: pen && !(direct && self.inside_bus()),
            touchpad: place && key(0x145) && !pen && !direct,
        }
    }

    /// PS/2, I²C or SPI: where a laptop's own keyboard and touchpad are.
    fn inside_bus(&self) -> bool {
        matches!(self.bus, 0x11 | 0x18 | 0x1c)
    }
}

// ------------------------------------------------------------------------------------- the places

/// "0003:046D:C547.0006"
fn is_hid(c: &str) -> bool {
    let b = c.as_bytes();
    b.len() == 19 && b[4] == b':' && b[9] == b':' && b[14] == b'.' && c.split([':', '.']).all(|p| p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// "5-1.3", not "5-1.3:1.0"
fn is_usb(c: &str) -> bool {
    c.split_once('-').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && a.bytes().all(|x| x.is_ascii_digit()) && b.bytes().all(|x| x.is_ascii_digit() || x == b'.'))
}

/// `path` up to and with the last part that is `what`.
fn up_to(path: &str, what: fn(&str) -> bool) -> Option<&str> {
    let parts: Vec<&str> = path.split('/').collect();
    let n = parts.iter().rposition(|c| what(c))?;
    Some(&path[..parts[..=n].iter().map(|p| p.len() + 1).sum::<usize>() - 1])
}

fn text(p: &Path) -> Option<String> {
    let s = fs::read(p).ok()?;
    Some(String::from_utf8_lossy(&s).trim().to_string()).filter(|s| !s.is_empty())
}

fn dirs(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v
}

fn file(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// A device while it is put together.
#[derive(Default)]
struct Found {
    /// its folder, from the root ("/devices/…"); none for Bluetooth sound
    dir: String,
    /// the folder of the USB device it speaks through
    usb: Option<String>,
    child: bool,
    nodes: Vec<Node>,
    /// a Bluetooth address, to find its battery
    address: String,
}

/// Which device an entry belongs to, and that device's places. None: a program's, or a button of
/// the case.
fn group(n: &Node, t: &Table) -> Option<(String, Found)> {
    let found = |dir: &str| Found { dir: dir.into(), address: n.uniq.clone(), ..Default::default() };
    let hid = up_to(&n.path, is_hid);
    if n.bus == 5 {
        return match hid {
            Some(h) => Some((h.into(), found(h))),
            // (BlueZ' own entry for the buttons on headphones)
            None if n.name.ends_with("(AVRCP)") => Some((hashed(&n.uniq), found(""))),
            None => None,
        };
    }
    if n.path.starts_with("/devices/virtual/") {
        return None;
    }
    if let Some(u) = up_to(&n.path, is_usb) {
        let host = Some(u.to_string());
        let behind = hid.filter(|h| h.split('/').filter(|c| is_hid(c)).count() > 1);
        if let Some(h) = behind {
            return Some((h.into(), Found { usb: host, child: true, ..found(h) }));
        }
        // (one receiver, up to four controllers, each on its own part of it)
        let many = t.known(n.id).is_some_and(|k| k.link == Some(Link::Receiver) && k.kind == Some(Kind::Controller));
        let dir = if many { up_to(&n.path, |c| c.split_once(':').is_some_and(|(a, _)| is_usb(a))).unwrap_or(u) } else { u };
        return Some((dir.into(), Found { usb: host, ..found(dir) }));
    }
    if n.inside_bus() {
        let dir = hid.or_else(|| n.path.split_once("/input/").map(|x| x.0))?;
        return Some((dir.into(), found(dir)));
    }
    None
}

/// An address becomes a word that says nothing.
fn hashed(address: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    address.to_ascii_lowercase().hash(&mut h);
    format!("bt-{:016x}", h.finish())
}

/// "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF" → "aa:bb:cc:dd:ee:ff"
fn bluez(path: &str) -> Option<String> {
    let a = path.split("/dev_").nth(1)?.split('/').next()?;
    (a.len() == 17).then(|| a.replace('_', ":").to_ascii_lowercase())
}

// ------------------------------------------------------------------------------------- what it is

/// What a USB device says about itself.
#[derive(Default)]
struct Usb {
    id: Option<Id>,
    maker: String,
    product: String,
    sound: bool,
    camera: bool,
    /// the class code of headphones or a headset among its sound outputs
    worn: bool,
    /// interfaces that start as a keyboard (1) or a mouse (2), in their order
    boots: Vec<u8>,
    fixed: bool,
}

fn usb(d: &Path) -> Usb {
    let num = |p: PathBuf, r| text(&p).and_then(|t| u32::from_str_radix(&t, r).ok());
    let mut u = Usb {
        id: num(d.join("idVendor"), 16).zip(num(d.join("idProduct"), 16)).map(|(v, p)| Id(v as u16, p as u16)),
        maker: text(&d.join("manufacturer")).unwrap_or_default(),
        product: text(&d.join("product")).unwrap_or_default(),
        fixed: text(&d.join("removable")).as_deref() == Some("fixed"),
        ..Default::default()
    };
    for i in dirs(d).iter().filter(|i| file(i).contains(':')) {
        match num(i.join("bInterfaceClass"), 16) {
            Some(1) => u.sound = true,
            Some(0x0e) => u.camera = true,
            Some(3) if num(i.join("bInterfaceSubClass"), 16) == Some(1) => u.boots.extend(num(i.join("bInterfaceProtocol"), 16).map(|p| p as u8)),
            _ => {}
        }
    }
    u.worn = u.sound && fs::read(d.join("descriptors")).is_ok_and(|b| worn(&b));
    u
}

/// Headphones (0x0302) or a headset (0x0402) among the terminals of the sound part: what the maker
/// wrote into the device's description, which the kernel read when it was plugged in.
fn worn(b: &[u8]) -> bool {
    let (mut at, mut control) = (0, false);
    while let Some(&len) = b.get(at).filter(|l| **l >= 2) {
        let Some(d) = b.get(at..at + len as usize) else { break };
        match (d[1], d.get(2)) {
            (4, _) => control = d.get(5..7) == Some(&[1, 1]),
            (0x24, Some(2 | 3)) if control && d.len() >= 6 => {
                if matches!(u16::from_le_bytes([d[4], d[5]]), 0x0302 | 0x0402) {
                    return true;
                }
            }
            _ => {}
        }
        at += len as usize;
    }
    false
}

/// The word a name has for what it is.
fn said(name: &str) -> Option<Kind> {
    let n = name.to_lowercase();
    let any = |w: &[&str]| w.iter().any(|w| n.contains(w));
    let (key, mouse) = (any(&["keyboard", "keypad"]), any(&["mouse", "trackball"]));
    if key && mouse {
        return Some(Kind::Combo);
    }
    [
        (key, Kind::Keyboard),
        (mouse, Kind::Mouse),
        (any(&["headset", "headphone", "earphone", "earbud"]), Kind::Headset),
        (any(&["controller", "gamepad", "joystick"]) && !any(&["led ", "rgb"]), Kind::Controller),
        (any(&["touchpad", "trackpad"]), Kind::Touchpad),
    ]
    .into_iter()
    .find(|x| x.0)
    .map(|x| x.1)
}

fn is_receiver(name: &str) -> bool {
    let n = name.to_lowercase();
    ["receiver", "dongle", "transceiver"].iter().any(|w| n.contains(w))
}

fn from_upower(kind: u32) -> Option<Kind> {
    Some(match kind {
        5 => Kind::Mouse,
        6 => Kind::Keyboard,
        10 | 13 => Kind::Tablet,
        12 => Kind::Controller,
        14 => Kind::Touchpad,
        17 | 19 => Kind::Headset,
        18 | 21 => Kind::Sound,
        _ => return None,
    })
}

/// What it is, by what it can do; its own word only where it can also do that.
fn kind(d: Does, name: &str, boots: &[u8], power: Option<Kind>) -> Option<Kind> {
    let word = said(name).filter(|k| match k {
        Kind::Keyboard => d.keyboard,
        Kind::Mouse => d.mouse,
        Kind::Controller => d.pad,
        Kind::Touchpad => d.touchpad,
        Kind::Combo => d.keyboard && d.mouse,
        _ => false,
    });
    if word.is_some() {
        return word;
    }
    if d.pen {
        return Some(Kind::Tablet);
    }
    if d.pad {
        return Some(Kind::Controller);
    }
    match (d.mouse, d.keyboard) {
        (false, false) => d.touchpad.then_some(Kind::Touchpad),
        (true, false) => Some(if d.touchpad { Kind::Touchpad } else { Kind::Mouse }),
        (false, true) => Some(if is_receiver(name) { Kind::Receiver } else { Kind::Keyboard }),
        (true, true) if is_receiver(name) => Some(Kind::Receiver),
        (true, true) => {
            let first = boots.iter().find(|b| matches!(b, 1 | 2));
            let both = boots.contains(&1) && boots.contains(&2);
            match first {
                Some(2) => Some(Kind::Mouse),
                Some(1) if !both => Some(Kind::Keyboard),
                _ => Some(power.filter(|k| matches!(k, Kind::Mouse | Kind::Keyboard)).unwrap_or(Kind::Combo)),
            }
        }
    }
}

// ------------------------------------------------------------------------------------- its name

/// Makers whose name helps when the product's leaves it out, as they write it.
const MAKERS: &[&str] = &[
    "Logitech", "Razer", "Corsair", "SteelSeries", "HyperX", "Microsoft", "Sony", "Nintendo", "Valve", "ASUS", "Lenovo", "Dell", "Apple", "Keychron", "Wacom", "HUION", "XP-Pen", "Roccat",
    "Glorious", "8BitDo", "GameSir", "Cherry", "Ducky", "Audeze", "Jabra", "Sennheiser", "Turtle Beach", "Thrustmaster", "Redragon", "UGREEN", "Rapoo", "A4Tech", "Genius", "HP",
];

/// A name a person can read: without odd signs, and with the maker's name where that is known.
fn plain(product: &str, maker: &str) -> String {
    let clean = |s: &str| s.replace(['®', '™', '_', '\0'], " ").chars().filter(|c| !c.is_control()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let (p, m) = (clean(product), clean(maker));
    let has = |s: &str, b: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '-').any(|w| w == b.to_lowercase()) || b.contains(' ') && s.to_lowercase().contains(&b.to_lowercase());
    let brand = MAKERS.iter().find(|b| has(&m, b)).filter(|_| !MAKERS.iter().any(|b| has(&p, b)));
    let n = match brand {
        _ if p.is_empty() => return String::new(),
        Some(b) => format!("{b} {p}"),
        None => p,
    };
    n.chars().take(60).collect()
}

/// "Keyboard", "USB Device": a name that is none.
fn says_nothing(name: &str) -> bool {
    const EMPTY: &[&str] = &["usb", "device", "keyboard", "mouse", "wireless", "optical", "gaming", "composite", "hid", "receiver", "2.4g", "controller", "touchpad", "input", "at", "translated", "set", "2", "generic", "ps/2", "and", "wired", "bluetooth", "gamepad"];
    name.to_lowercase().split_whitespace().all(|w| EMPTY.contains(&w))
}

// ------------------------------------------------------------------------------------- its battery

fn charge(state: u32) -> Charge {
    match state {
        1 | 5 => Charge::Charging,
        4 => Charge::Full,
        2 | 3 | 6 => Charge::Discharging,
        _ => Charge::Unknown,
    }
}

impl Power {
    fn battery(&self) -> Option<Battery> {
        let left = match self.level {
            3 => Left::Level(Level::Low),
            4 => Left::Level(Level::Critical),
            6 => Left::Level(Level::Normal),
            7 => Left::Level(Level::High),
            8 => Left::Level(Level::Full),
            _ if self.percent > 0.0 && self.percent <= 100.0 => Left::Percent(self.percent.round() as u8),
            // (0 is what stands there before the first answer)
            _ => return None,
        };
        self.present.then_some(Battery::Has { left, charge: charge(self.state) })
    }
}

/// The battery folder of a device, asked only where UPower has nothing.
fn battery(dir: &Path, power: &[Power]) -> Option<Battery> {
    let word = |f: &str| text(&dir.join(f));
    if word("type").as_deref() != Some("Battery") {
        return None;
    }
    // (the last value stays there when a mouse is switched off)
    if word("online").as_deref() == Some("0") || word("present").as_deref() == Some("0") {
        return Some(Battery::Away);
    }
    if let Some(b) = power.iter().find(|p| p.path == file(dir)).and_then(Power::battery) {
        return Some(b);
    }
    let left = match word("capacity").and_then(|c| c.parse::<u8>().ok()).filter(|c| *c <= 100) {
        Some(c) => Left::Percent(c),
        None => Left::Level(match word("capacity_level")?.as_str() {
            "Critical" => Level::Critical,
            "Low" => Level::Low,
            "Normal" => Level::Normal,
            "High" => Level::High,
            "Full" => Level::Full,
            _ => return None,
        }),
    };
    let charge = match word("status").as_deref() {
        Some("Charging") => Charge::Charging,
        Some("Full") => Charge::Full,
        Some("Discharging" | "Not charging") => Charge::Discharging,
        _ => Charge::Unknown,
    };
    Some(Battery::Has { left, charge })
}

// ------------------------------------------------------------------------------------- all of them

/// Every device, those that are part of the PC last. `power`: what UPower knows ([`fake_power`] for a
/// made-up machine).
pub fn read(root: &Path, power: &[Power]) -> Vec<Device> {
    read_with(root, power, table())
}

fn read_with(root: &Path, power: &[Power], t: &Table) -> Vec<Device> {
    let sys = root.join("sys");
    let of = |dir: &str| sys.join(dir.trim_start_matches('/'));
    let mut all: BTreeMap<String, Found> = BTreeMap::new();
    let list = fs::read(root.join("proc/bus/input/devices")).unwrap_or_default();
    for n in String::from_utf8_lossy(&list).split("\n\n").filter_map(Node::parse) {
        if let Some((key, f)) = group(&n, t) {
            all.entry(key).or_insert(f).nodes.push(n);
        }
    }
    // sound that has no buttons is on no list of input devices
    for d in dirs(&sys.join("bus/usb/devices")).iter().filter(|d| is_usb(&file(d))) {
        let Ok(real) = d.canonicalize() else { continue };
        let Some(dir) = real.to_str().zip(sys.canonicalize().ok()).and_then(|(r, s)| r.strip_prefix(s.to_str()?).map(String::from)) else { continue };
        all.entry(dir.clone()).or_insert_with(|| Found { usb: Some(dir.clone()), dir, ..Default::default() });
    }
    // which battery is whose: its folder lies in the device's
    let cells: Vec<(PathBuf, PathBuf)> = dirs(&sys.join("class/power_supply")).into_iter().filter_map(|d| d.canonicalize().ok().map(|r| (d, r))).collect();
    let shape = shape::detect(root).shape;
    let mut addresses = vec![];
    let mut v: Vec<Device> = all
        .into_iter()
        .filter_map(|(key, f)| {
            let folder = (!f.dir.is_empty()).then(|| of(&f.dir));
            let real = folder.as_ref().and_then(|d| d.canonicalize().ok());
            let by_air = power.iter().find(|p| !f.address.is_empty() && bluez(&p.path).as_deref() == Some(&f.address));
            let cell = cells.iter().find(|(_, r)| real.as_ref().is_some_and(|d| r.starts_with(d)));
            let mut d = one(&key, &f, folder.as_deref(), of, t, shape, by_air.or_else(|| power.iter().find(|p| cell.is_some_and(|c| p.path == file(&c.0)))))?;
            d.battery = cell.and_then(|(c, _)| battery(c, power)).or_else(|| by_air.and_then(Power::battery));
            addresses.push(f.address);
            Some(d)
        })
        .collect();
    // Bluetooth headphones that only UPower knows
    for p in power {
        let Some(a) = bluez(&p.path).filter(|a| !addresses.contains(a)) else { continue };
        if let Some(kind) = from_upower(p.kind) {
            v.push(Device { key: hashed(&a), name: plain(&p.model, ""), kind, link: Link::Bluetooth, battery: p.battery(), id: None, host: None });
        }
    }
    v.sort_by_key(|d| (d.link == Link::Inside, d.kind, d.name.to_lowercase(), d.key.clone()));
    // a laptop has one keyboard and one touchpad, whatever it takes to run them
    let mut own = vec![];
    v.retain(|d| d.link != Link::Inside || !own.contains(&d.kind) && { own.push(d.kind); true });
    v
}

fn one(key: &str, f: &Found, folder: Option<&Path>, of: impl Fn(&str) -> PathBuf, t: &Table, shape: Shape, power: Option<&Power>) -> Option<Device> {
    let first = f.nodes.first();
    let bluetooth = first.is_some_and(|n| n.bus == 5);
    let u = f.usb.as_ref().map(|d| usb(&of(d))).unwrap_or_default();
    let id = if f.usb.is_some() && !f.child { u.id.or(first.and_then(|n| n.id)) } else { first.and_then(|n| n.id) };
    if t.skip.iter().any(|s| has(&s.ids, id)) || u.camera {
        return None;
    }
    let known = t.known(id);
    let does = f.nodes.iter().fold(Does::default(), |d, n| d.and(n.does()));
    // its own name: the USB device's, the HID device's, else the kernel driver's
    let hid = || folder.and_then(|d| text(&d.join("uevent"))).and_then(|t| t.lines().find_map(|l| l.strip_prefix("HID_NAME=").map(String::from)));
    let spoken = first.map(|n| n.name.trim_end_matches("(AVRCP)").trim().to_string()).unwrap_or_default();
    let own = match (known, f.usb.is_some() && !f.child) {
        (Some(k), _) if !k.name.is_empty() => k.name.clone(),
        // (controllers whose driver knows the model better than the plug does: "Controller")
        (_, true) if hid_less(&f.nodes) && !spoken.is_empty() => spoken,
        (_, true) if !u.product.is_empty() => plain(&u.product, &u.maker),
        _ => plain(&hid().unwrap_or(spoken), ""),
    };
    let hinted = power.and_then(|p| from_upower(p.kind));
    let sure = known.and_then(|k| k.kind).or_else(|| t.listed(id, bluetooth));
    let kind = if folder.is_none() {
        hinted.or(sure).unwrap_or(Kind::Sound)
    } else if let Some(k) = sure {
        k
    } else if does.any() {
        // (a headset with a full set of keys is still one)
        if u.worn && !does.mouse && !does.pad { Kind::Headset } else { kind(does, &own, &u.boots, hinted)? }
    } else if u.sound && !u.fixed && (u.worn || said(&own) == Some(Kind::Headset)) {
        Kind::Headset
    } else {
        return None;
    };
    let lap = matches!(shape, Shape::Laptop | Shape::Handheld);
    let serial = first.is_some_and(Node::inside_bus);
    let link = if bluetooth {
        Link::Bluetooth
    } else if lap && (serial || u.fixed) || known.is_some_and(|k| k.link == Some(Link::Inside)) {
        Link::Inside
    } else if serial {
        // a desktop's own I²C has no keyboard on it
        first.filter(|n| n.bus == 0x11).map(|_| Link::Ps2)?
    } else if f.child {
        Link::Receiver
    } else {
        known.and_then(|k| k.link).unwrap_or(if kind == Kind::Receiver || is_receiver(&u.product) { Link::Receiver } else { Link::Usb })
    };
    if link == Link::Inside {
        // on a handheld the extra buttons report as a keyboard; on many laptops a mouse is reported
        // that is not there
        let there = match shape {
            Shape::Handheld => !matches!(kind, Kind::Keyboard | Kind::Combo | Kind::Mouse),
            _ => kind != Kind::Mouse && kind != Kind::Combo,
        };
        if !there {
            return None;
        }
    }
    let name = if link == Link::Inside && known.is_none_or(|k| k.name.is_empty()) || says_nothing(&own) { String::new() } else { own };
    Some(Device { key: key.into(), name, kind, link, battery: None, id, host: u.id })
}

/// Its driver speaks to the USB device itself (xpad), not through HID.
fn hid_less(nodes: &[Node]) -> bool {
    !nodes.is_empty() && nodes.iter().all(|n| up_to(&n.path, is_hid).is_none())
}

/// The batteries of a made-up machine (`<root>/upower.toml`).
pub fn fake_power(root: &Path) -> Vec<Power> {
    #[derive(Deserialize, Default)]
    struct F {
        device: Vec<Power>,
    }
    text(&root.join("upower.toml")).and_then(|t| toml::from_str::<F>(&t).map_err(|e| eprintln!("upower.toml: {e}")).ok()).unwrap_or_default().device
}

/// Changes when something is connected or taken away. Lists the kernel has in memory: no device is
/// asked.
pub fn print(root: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    fs::read(root.join("proc/bus/input/devices")).unwrap_or_default().hash(&mut h);
    for d in ["sys/bus/usb/devices", "sys/class/power_supply"] {
        dirs(&root.join(d)).hash(&mut h);
    }
    h.finish()
}

#[cfg(test)]
#[path = "gear_tests.rs"]
mod tests;
