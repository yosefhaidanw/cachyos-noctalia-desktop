//! What KDE Connect sees, asked of the service itself on the session's bus. Only questions: it is
//! never started from here (every call says so, or the bus would), and nothing is paired; that
//! happens in its own window. The names of the devices were chosen on the devices, by anyone on the
//! network: they pass `clean_name` before anything else, and are never written to a log.
use andalus_core::phone::clean_name;
use gtk::{gio, glib};

const NAME: &str = "org.kde.kdeconnect";
const PATH: &str = "/modules/kdeconnect";
const DAEMON: &str = "org.kde.kdeconnect.daemon";
const DEVICE: &str = "org.kde.kdeconnect.device";
/// It answers at once or not at all.
const WAIT: i32 = 3000;
/// Anything on the network can call itself a device: no more than these are shown.
const MOST: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// cleaned; empty when nothing readable is left
    pub name: String,
    /// a phone or a tablet, not another PC (not known: false)
    pub hand: bool,
    pub paired: bool,
    /// it is there now
    pub near: bool,
    /// it asks this PC to pair, and waits for an answer
    pub asks: bool,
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

/// What a device says of itself: is it a phone, does it ask to pair?
async fn about(bus: &gio::DBusConnection, id: &str) -> (bool, bool) {
    if !is_id(id) {
        return (false, false);
    }
    let r = call(bus, NAME, &format!("{PATH}/devices/{id}"), "org.freedesktop.DBus.Properties", "GetAll", (DEVICE,).to_variant()).await;
    let Some(d) = r.and_then(|r| r.try_child_value(0)).map(|d| glib::VariantDict::new(Some(&d))) else { return (false, false) };
    let kind = d.lookup_value("type", None).and_then(|v| v.str().map(str::to_string)).unwrap_or_default();
    let asks = d.lookup_value("isPairRequestedByPeer", None).and_then(|v| v.get::<bool>()).unwrap_or(false);
    (["phone", "smartphone", "tablet"].contains(&kind.as_str()), asks)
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
        let (hand, asks) = about(&bus, &id).await;
        v.push(Device { name, hand, paired: !strange, near: !away, asks });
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
    let _subs = vec![on(NAME, DAEMON, None, None), on(NAME, DEVICE, None, None), on(dbus, dbus, Some("NameOwnerChanged"), Some(NAME))];
    Some(Watch { _subs })
}

use glib::variant::ToVariant;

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
}
