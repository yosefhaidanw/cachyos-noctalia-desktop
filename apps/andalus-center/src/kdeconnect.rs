//! What KDE Connect sees, and the few things a person does with a phone, asked of the service itself on
//! the session's bus. It is never started from here (every call says so, or the bus would). A phone
//! that asks to pair is not accepted here, and none is unpaired: that happens in its own window. The
//! names of the devices were chosen on the devices, by anyone on the network: they pass `clean_name`
//! before anything else, and are never written to a log.
use andalus_core::phone::clean_name;
use gtk::{gio, glib, prelude::*};

const NAME: &str = "org.kde.kdeconnect";
const PATH: &str = "/modules/kdeconnect";
const DAEMON: &str = "org.kde.kdeconnect.daemon";
const DEVICE: &str = "org.kde.kdeconnect.device";
const BATTERY: &str = "org.kde.kdeconnect.device.battery";
/// It answers at once or not at all.
const WAIT: i32 = 3000;
/// Anything on the network can call itself a device: no more than these are shown.
const MOST: usize = 12;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    Phone,
    Tablet,
    /// another PC, a TV, or not known
    #[default]
    Other,
}

/// What a device can do for us now: its plugins that are loaded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Can {
    pub take_files: bool,
    pub ring: bool,
    pub take_copied: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// 0..100
    pub charge: u8,
    pub charging: bool,
}

impl Battery {
    /// Worth a word: it will not last long.
    pub fn low(self) -> bool {
        self.charge <= 15 && !self.charging
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    /// cleaned; empty when nothing readable is left
    pub name: String,
    pub kind: Kind,
    pub paired: bool,
    /// it is there now
    pub near: bool,
    /// it asks this PC to pair, and waits for an answer
    pub asks: bool,
    /// this PC asked it, and it has not answered yet
    pub asked: bool,
    /// while one of the two is asked: the code both sides show, "1A2B 3C4D"
    pub code: Option<String>,
    /// none: not told, and then nothing is said of it
    pub battery: Option<Battery>,
    pub can: Can,
}

impl Device {
    /// A phone or a tablet, not another PC.
    pub fn hand(&self) -> bool {
        self.kind != Kind::Other
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// the service does not run (or there is no session bus)
    Off,
    /// it runs and does not answer
    Silent,
    On(Vec<Device>),
}

async fn call(bus: &gio::DBusConnection, name: &str, path: &str, iface: &str, method: &str, args: glib::Variant) -> Option<glib::Variant> {
    // (what went wrong is not passed on: the message can carry a device's name)
    bus.call_future(Some(name), path, iface, method, Some(&args), None, gio::DBusCallFlags::NO_AUTO_START, WAIT).await.ok()
}

async fn runs(bus: &gio::DBusConnection) -> bool {
    let r = call(bus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", (NAME,).to_variant()).await;
    r.and_then(|r| r.try_child_value(0)).and_then(|v| v.get::<bool>()).unwrap_or(false)
}

/// The ids of the devices of a kind.
async fn ids(bus: &gio::DBusConnection, near: bool, paired: bool) -> Option<Vec<String>> {
    call(bus, NAME, PATH, DAEMON, "devices", (near, paired).to_variant()).await?.try_child_value(0)?.get()
}

/// An id is part of an object's path: letters, digits and "_" only.
fn is_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn place(id: &str) -> String {
    format!("{PATH}/devices/{id}")
}

async fn all_of(bus: &gio::DBusConnection, path: &str, iface: &str) -> Option<glib::VariantDict> {
    let r = call(bus, NAME, path, "org.freedesktop.DBus.Properties", "GetAll", (iface,).to_variant()).await?.try_child_value(0)?;
    (r.type_() == glib::VariantTy::VARDICT).then(|| glib::VariantDict::new(Some(&r)))
}

fn value<T: glib::variant::FromVariant>(d: &glib::VariantDict, k: &str) -> Option<T> {
    d.lookup_value(k, None)?.get()
}

/// "1a2b3c4d" as both screens show it, in two halves; none for what is no such code.
fn code(key: &str) -> Option<String> {
    (key.len() == 8 && key.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("{} {}", &key[..4], &key[4..]).to_uppercase())
}

/// What a device says of itself goes into `d`.
async fn about(bus: &gio::DBusConnection, d: &mut Device) {
    if !is_id(&d.id) {
        return;
    }
    let path = place(&d.id);
    let Some(p) = all_of(bus, &path, DEVICE).await else { return };
    d.kind = match value::<String>(&p, "type").unwrap_or_default().as_str() {
        "phone" | "smartphone" => Kind::Phone,
        "tablet" => Kind::Tablet,
        _ => Kind::Other,
    };
    d.asks = value(&p, "isPairRequestedByPeer").unwrap_or(false);
    d.asked = value(&p, "isPairRequested").unwrap_or(false);
    if d.asks || d.asked {
        d.code = value::<String>(&p, "verificationKey").and_then(|k| code(&k));
    }
    if !(d.paired && d.near) {
        return;
    }
    let plugins: Vec<String> = call(bus, NAME, &path, DEVICE, "loadedPlugins", ().to_variant()).await.and_then(|r| r.try_child_value(0)).and_then(|v| v.get()).unwrap_or_default();
    let has = |n: &str| plugins.iter().any(|p| p.strip_prefix("kdeconnect_") == Some(n));
    d.can = Can { take_files: has("share"), ring: has("findmyphone"), take_copied: has("clipboard") };
    if has("battery") {
        d.battery = all_of(bus, &format!("{path}/battery"), BATTERY).await.and_then(|b| battery(&b));
    }
}

fn battery(b: &glib::VariantDict) -> Option<Battery> {
    // (-1: not told yet)
    let charge = value::<i32>(b, "charge").and_then(|c| u8::try_from(c).ok()).filter(|c| *c <= 100)?;
    (value::<bool>(b, "hasBattery") != Some(false)).then(|| Battery { charge, charging: value(b, "isCharging").unwrap_or(false) })
}

/// Ask now.
pub async fn read() -> Link {
    let Ok(bus) = gio::bus_get_future(gio::BusType::Session).await else { return Link::Off };
    if !runs(&bus).await {
        return Link::Off;
    }
    let names = call(&bus, NAME, PATH, DAEMON, "deviceNames", (false, false).to_variant()).await;
    let names: Option<std::collections::BTreeMap<String, String>> = names.and_then(|r| r.try_child_value(0)).and_then(|v| v.get());
    let (Some(names), Some(near), Some(paired)) = (names, ids(&bus, true, false).await, ids(&bus, false, true).await) else { return Link::Silent };
    // the paired ones first, then those that are there
    let mut all: Vec<(bool, bool, String, String)> = names.into_iter().map(|(id, n)| (!paired.contains(&id), !near.contains(&id), clean_name(&n), id)).collect();
    all.sort();
    let mut v = vec![];
    for (strange, away, name, id) in all.into_iter().take(MOST) {
        let mut d = Device { id, name, paired: !strange, near: !away, ..Device::default() };
        about(&bus, &mut d).await;
        v.push(d);
    }
    Link::On(v)
}

/// Tells when something about the devices changed, or the service came or went, until it is dropped.
pub struct Watch {
    _subs: Vec<gio::SignalSubscription>,
}

pub async fn watch(changed: impl Fn() + Clone + 'static) -> Option<Watch> {
    let bus = gio::bus_get_future(gio::BusType::Session).await.ok()?;
    let on = |from: &str, iface: &str, signal: Option<&str>, about: Option<&str>| {
        let f = changed.clone();
        bus.subscribe_to_signal(Some(from), Some(iface), signal, None, about, gio::DBusSignalFlags::NONE, move |_| f())
    };
    let dbus = "org.freedesktop.DBus";
    let _subs = vec![on(NAME, DAEMON, None, None), on(NAME, DEVICE, None, None), on(NAME, BATTERY, None, None), on(dbus, dbus, Some("NameOwnerChanged"), Some(NAME))];
    Some(Watch { _subs })
}

// ------------------------------------------------------------------------------------- what is done

/// Something on a device's own path; false: it did not take it.
async fn tell(id: &str, part: &str, method: &str, args: glib::Variant) -> bool {
    let Ok(bus) = gio::bus_get_future(gio::BusType::Session).await else { return false };
    let iface = format!("{DEVICE}{}{part}", if part.is_empty() { "" } else { "." });
    let path = format!("{}{}{part}", place(id), if part.is_empty() { "" } else { "/" });
    is_id(id) && call(&bus, NAME, &path, &iface, method, args).await.is_some()
}

/// Why a file cannot be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    Folder,
    /// it is not on this PC, or cannot be read
    Unread,
}

/// The addresses of files to send. One that cannot go stops all: nothing is left behind unsaid.
pub fn files(l: &[gio::File]) -> Result<Vec<String>, No> {
    let one = |f: &gio::File| {
        let p = f.path().ok_or(No::Unread)?;
        let m = std::fs::metadata(&p).map_err(|_| No::Unread)?;
        if m.is_dir() {
            return Err(No::Folder);
        }
        // (a pipe or a device would never end)
        if !m.is_file() || std::fs::File::open(&p).is_err() {
            return Err(No::Unread);
        }
        Ok(f.uri().to_string())
    };
    l.iter().map(one).collect()
}

/// Hand files over ([`files`]). It goes on by itself; how it ends is not told, only the phone shows it.
pub async fn send(id: &str, files: &[String]) -> bool {
    tell(id, "share", "shareUrls", (files,).to_variant()).await
}

/// Let it ring, until somebody presses on it.
pub async fn ring(id: &str) -> bool {
    tell(id, "findmyphone", "ring", ().to_variant()).await
}

/// Send what was copied last, whatever it is: only after a press.
pub async fn send_copied(id: &str) -> bool {
    tell(id, "clipboard", "sendClipboard", ().to_variant()).await
}

/// Ask a device to pair. What comes of it is told by [`watch`], and [`Device::code`] is there meanwhile.
pub async fn ask(id: &str) -> bool {
    tell(id, "", "requestPairing", ().to_variant()).await
}

/// Take the asking back.
pub async fn ask_no_more(id: &str) -> bool {
    tell(id, "", "cancelPairing", ().to_variant()).await
}

/// Look for devices again.
pub async fn look_again() -> bool {
    let Ok(bus) = gio::bus_get_future(gio::BusType::Session).await else { return false };
    call(&bus, NAME, PATH, DAEMON, "forceOnNetworkChange", ().to_variant()).await.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_never_leaves_its_place() {
        assert!(is_id("2817739f15614e6ab11361ae901871a5") && is_id("_a_b_"));
        for s in ["", "a/b", "../x", "a-b", "é", &"a".repeat(200)] {
            assert!(!is_id(s), "{s}");
        }
    }

    #[test]
    fn a_battery_is_told_or_not() {
        let of = |t: &str| battery(&glib::VariantDict::new(Some(&glib::Variant::parse(None, t).unwrap())));
        assert_eq!(of("{'charge': <9>, 'isCharging': <false>, 'hasBattery': <true>}"), Some(Battery { charge: 9, charging: false }));
        assert!(Battery { charge: 9, charging: false }.low() && !Battery { charge: 9, charging: true }.low() && !Battery { charge: 16, charging: false }.low());
        for t in ["{'charge': <-1>, 'isCharging': <false>}", "{'charge': <50>, 'hasBattery': <false>}", "{'charge': <900>}", "{'isCharging': <true>}", "@a{sv} {}"] {
            assert_eq!(of(t), None, "{t}");
        }
    }

    #[test]
    fn a_code_is_shown_in_halves() {
        assert_eq!(code("1a2b3c4d").as_deref(), Some("1A2B 3C4D"));
        assert!(["", "1A2B3C4", "1A2B3C4DE", "<b>A&B</", "éééé"].iter().all(|k| code(k).is_none()));
    }

    #[test]
    fn only_files_are_sent() {
        let d = andalus_core::scratch::Scratch::new("kdeconnect-files");
        std::fs::write(d.join("a b.txt"), "x").unwrap();
        let f = |n: &str| gio::File::for_path(d.join(n));
        assert!(files(&[f("a b.txt")]).unwrap()[0].ends_with("/a%20b.txt"));
        assert_eq!(files(&[f("a b.txt"), f("")]), Err(No::Folder));
        assert_eq!(files(&[f("gone")]), Err(No::Unread));
        assert_eq!(files(&[gio::File::for_uri("https://example.org/x")]), Err(No::Unread));
        assert_eq!(files(&[gio::File::for_path("/dev/zero")]), Err(No::Unread));
    }

    /// On a stand-in for the service, on a bus of its own (pages7/network/fakes/with.sh).
    #[test]
    #[ignore = "needs a stand-in for KDE Connect on a private bus"]
    fn on_a_stand_in() {
        let bus = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
        assert!(std::env::var_os("FAKE_LOG").is_some() && !bus.is_empty() && !bus.contains("/run/user"), "never on the real bus");
        let what = std::env::var("ANDALUS_KC_TRY").unwrap_or_default();
        glib::MainContext::default().block_on(async move {
            let now = || async { if let Link::On(v) = read().await { v } else { vec![] } };
            let l = read().await;
            let wait = |ms| glib::timeout_future(std::time::Duration::from_millis(ms));
            match (what.as_str(), now().await.first().cloned()) {
                ("pair", Some(d)) => {
                    let told = std::rc::Rc::new(std::cell::Cell::new(0));
                    let t = told.clone();
                    let _w = watch(move || t.set(t.get() + 1)).await;
                    let a = ask(&d.id).await;
                    let mid = now().await[0].clone();
                    wait(2600).await;
                    println!("SAID {a} {} {:?} then {} told {}", mid.asked, mid.code, now().await[0].paired, told.get() > 0);
                }
                ("cancel", Some(d)) => {
                    let r = (ask(&d.id).await, ask_no_more(&d.id).await);
                    println!("SAID {r:?} {}", now().await[0].asked);
                }
                ("do", Some(d)) => println!("SAID {} {} {} {}", send(&d.id, &["file:///x/a%20b.txt".into(), "file:///y".into()]).await, ring(&d.id).await, send_copied(&d.id).await, look_again().await),
                _ => println!("SAID {l:?}"),
            }
        });
    }
}
