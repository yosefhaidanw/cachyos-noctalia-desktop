//! The network as `NetworkManager` sees it: what this PC is connected to, the Wi-Fi networks here, the
//! saved VPNs, a hotspot; and the few things a person does with them. Everything goes over the system's
//! bus without blocking, and the service is never started from here.
//!
//! No password passes through here. A new network is joined with an empty description:
//! `NetworkManager` sees itself how it is locked and lets the desktop ask, in the desktop's own window.
//! Nothing here can read a saved one either (`GetSecrets` is not called).
//!
//! The names of networks come from the air, chosen by anyone: they pass `clean_name`, are shown as
//! plain text, and are never written to a log.
use andalus_core::link::Band;
use andalus_core::phone::clean_name;
use gtk::glib::variant::{ObjectPath, ToVariant, Variant};
use gtk::{gio, glib};
use std::collections::{BTreeMap, HashMap};
use std::net::Ipv4Addr;
use std::time::Duration;

const NAME: &str = "org.freedesktop.NetworkManager";
const PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const IP4: &str = "org.freedesktop.NetworkManager.IP4Config";
const PROPS: &str = "org.freedesktop.DBus.Properties";
/// It answers at once or not at all.
const WAIT: i32 = 5000;
/// A change may ask for the person's password first (polkit), in the system's window.
const LONG: i32 = 120_000;

/// Is the internet reached? `NetworkManager`'s own check, nothing is sent from here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Full,
    /// the network wants a sign-in on a page of its own first
    Portal,
    /// connected, and nothing beyond the router
    Limited,
    None,
    /// the check is off
    Unknown,
}

/// What carries the connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    None,
    /// its speed in Mbit/s, if told
    Cable(Option<u32>),
    /// the network's name; empty when nothing readable is left of it
    Wifi(String),
}

impl Link {
    /// The same connection (a cable's speed may be told a moment later).
    pub fn same(&self, o: &Link) -> bool {
        self == o || matches!((self, o), (Link::Cable(_), Link::Cable(_)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radio {
    /// no Wi-Fi card
    None,
    /// by a switch or key of the PC: no program can undo it
    Blocked,
    Off,
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lock {
    /// others nearby can see what is not encrypted
    Open,
    /// no password, encrypted all the same (OWE)
    Veiled,
    Password,
    /// a name and a password, as in companies: KDE's settings
    Company,
    /// an old lock (WEP) that needs KDE's settings, too
    Old,
}

/// A network here: one for each name and kind of lock, however many points send it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// as sent, to tell networks apart
    pub ssid: Vec<u8>,
    /// to show
    pub name: String,
    pub lock: Lock,
    /// of the point in use, else of the strongest one, 0..100
    pub strength: u8,
    pub band: Band,
    /// a faster band of the same network is strong here, too
    pub faster: Option<Band>,
    pub in_use: bool,
    /// it is just being connected to (by us or by the system)
    pub busy: bool,
    /// its saved profile
    pub saved: Option<String>,
    card: String,
    point: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vpn {
    pub name: String,
    pub on: bool,
    /// it is connecting
    pub busy: bool,
    /// everything goes through it
    pub all: bool,
    profile: String,
    active: Option<String>,
}

/// This PC passes its internet on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hotspot {
    pub name: String,
    active: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// networking as a whole is on
    pub on: bool,
    pub reach: Reach,
    pub link: Link,
    /// connected as well, and ready when the cable is pulled
    pub also: Option<String>,
    pub radio: Radio,
    /// Wi-Fi cards that are not passing internet on
    pub cards: Vec<String>,
    /// a socket for a cable is here
    pub socket: bool,
    /// this account may change networks
    pub may: bool,
    /// in use, then saved, then the others; by strength
    pub places: Vec<Place>,
    pub vpns: Vec<Vpn>,
    /// the devices of those that are on ("wg0"): not another program's
    pub tunnels: Vec<String>,
    pub hotspot: Option<Hotspot>,
    pub address: Option<Ipv4Addr>,
    pub router: Option<Ipv4Addr>,
    /// where a network's sign-in page can be reached; http only
    pub sign_in: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Share {
    Can,
    /// the only card brings the internet itself
    NeedsCable,
    /// the only card is on this network, beside the cable
    Busy(String),
}

impl View {
    /// Can the internet be passed on by Wi-Fi? Not by the only card while it brings the internet.
    /// Can this PC pass its internet on? Not said (none) where the question does not arise.
    pub fn share(&self) -> Option<Share> {
        if self.radio != Radio::On || self.hotspot.is_some() || self.cards.is_empty() {
            return None;
        }
        match (&self.link, &self.also) {
            (Link::None, _) => None,
            _ if self.cards.len() > 1 => Some(Share::Can),
            (Link::Wifi(_), _) => Some(Share::NeedsCable),
            (Link::Cable(_), Some(n)) => Some(Share::Busy(n.clone())),
            (Link::Cable(_), None) => Some(Share::Can),
        }
    }

    pub fn in_use(&self) -> Option<&Place> {
        self.places.iter().find(|p| p.in_use)
    }
}

/// `NetworkManager` as the page has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// another program manages the network
    NotHere,
    /// it runs and does not answer
    Silent,
    Here(Box<View>),
}

// ------------------------------------------------------------------------------------------ reading

/// What is in an array, a dictionary or a tuple; nothing for what is none.
fn kids(v: &Variant) -> impl Iterator<Item = Variant> + '_ {
    (0..if v.is_container() { v.n_children() } else { 0 }).filter_map(|i| v.try_child_value(i))
}

/// The first part of an answer.
fn first(v: &Variant) -> Variant {
    kids(v).next().unwrap_or_else(|| ().to_variant())
}

fn dict(v: Variant) -> Option<glib::VariantDict> {
    (v.type_() == glib::VariantTy::VARDICT).then(|| glib::VariantDict::new(Some(&v)))
}

/// Everything the service shows: path → interface → its properties.
#[derive(Default)]
struct Things(BTreeMap<String, HashMap<String, glib::VariantDict>>);

impl Things {
    fn of(v: &Variant) -> Things {
        let text = |v: &Variant| v.str().unwrap_or_default().to_string();
        let faces = |v: &Variant| kids(v).filter_map(|e| Some((text(&e.try_child_value(0)?), dict(e.try_child_value(1)?)?))).collect();
        Things(kids(v).filter_map(|e| Some((text(&e.try_child_value(0)?), faces(&e.try_child_value(1)?)))).collect())
    }

    fn raw(&self, path: &str, face: &str, name: &str) -> Option<Variant> {
        self.0.get(path)?.get(face)?.lookup_value(name, None)
    }

    fn get<T: glib::variant::FromVariant>(&self, path: &str, face: &str, name: &str) -> Option<T> {
        self.raw(path, face, name)?.get()
    }

    /// A property that is another thing's path; "/" is none.
    fn way(&self, path: &str, face: &str, name: &str) -> Option<String> {
        self.raw(path, face, name)?.str().filter(|s| *s != "/").map(str::to_string)
    }

    fn ways(&self, path: &str, face: &str, name: &str) -> Vec<String> {
        self.raw(path, face, name).map(|v| kids(&v).filter_map(|p| p.str().map(str::to_string)).collect()).unwrap_or_default()
    }

    fn with<'a>(&'a self, face: &'a str) -> impl Iterator<Item = &'a str> {
        self.0.iter().filter(move |(_, f)| f.contains_key(face)).map(|(p, _)| p.as_str())
    }
}

/// A saved profile, as far as it matters here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Saved {
    name: String,
    kind: String,
    ssid: Vec<u8>,
    lock: Option<Lock>,
    hotspot: bool,
}

impl Saved {
    /// From `GetSettings`, which leaves secrets out.
    fn of(v: &Variant) -> Saved {
        let part = |name: &str| kids(v).find(|e| e.try_child_value(0).is_some_and(|k| k.str() == Some(name))).and_then(|e| dict(e.try_child_value(1)?));
        let text = |d: &Option<glib::VariantDict>, k: &str| d.as_ref().and_then(|d| d.lookup_value(k, None)).and_then(|v| v.str().map(str::to_string)).unwrap_or_default();
        let (main, wifi, guard) = (part("connection"), part("802-11-wireless"), part("802-11-wireless-security"));
        let key = text(&guard, "key-mgmt");
        let lock = match key.as_str() {
            _ if wifi.is_none() => None,
            _ if guard.is_none() => Some(Lock::Open),
            "owe" => Some(Lock::Veiled),
            "wpa-psk" | "sae" => Some(Lock::Password),
            "none" | "ieee8021x" => Some(Lock::Old),
            _ => Some(Lock::Company),
        };
        Saved {
            name: clean_name(&text(&main, "id")),
            kind: text(&main, "type"),
            ssid: wifi.as_ref().and_then(|d| d.lookup_value("ssid", None)).and_then(|v| v.get()).unwrap_or_default(),
            lock,
            hotspot: text(&wifi, "mode") == "ap",
        }
    }
}

/// How a point is locked, from what it says of itself.
fn lock(flags: u32, wpa: u32, rsn: u32) -> Lock {
    const PSK: u32 = 0x100;
    const COMPANY: u32 = 0x200 | 0x2000;
    const SAE: u32 = 0x400;
    const OWE: u32 = 0x800 | 0x1000;
    match wpa | rsn {
        k if k & (PSK | SAE) != 0 => Lock::Password,
        k if k & COMPANY != 0 => Lock::Company,
        k if k & OWE != 0 => Lock::Veiled,
        0 if flags & 1 == 0 => Lock::Open,
        _ => Lock::Old,
    }
}

/// From here on a band is strong enough to be worth a word.
const GOOD: u8 = 53;

fn places(t: &Things, saved: &BTreeMap<String, Saved>, cards: &[String]) -> Vec<Place> {
    struct Point {
        strength: u8,
        band: Band,
        used: bool,
        busy: bool,
        card: String,
        path: String,
    }
    let mut all: BTreeMap<(Vec<u8>, Lock), Vec<Point>> = BTreeMap::new();
    for card in cards {
        // (it has the point from the first moment on, also while the password is still asked for)
        let (now, state) = (t.way(card, WIRELESS, "ActiveAccessPoint"), t.get::<u32>(card, DEVICE, "State").unwrap_or(0));
        for path in t.ways(card, WIRELESS, "AccessPoints") {
            let Some(ssid) = t.get::<Vec<u8>>(&path, POINT, "Ssid").filter(|s| s.iter().any(|b| *b != 0)) else { continue };
            let n = |k: &str| t.get::<u32>(&path, POINT, k).unwrap_or(0);
            let point = Point { strength: t.get(&path, POINT, "Strength").unwrap_or(0), band: Band::of(n("Frequency")), used: state == 100 && now.as_ref() == Some(&path), busy: (40..100).contains(&state) && now.as_ref() == Some(&path), card: card.clone(), path: path.clone() };
            all.entry((ssid, lock(n("Flags"), n("WpaFlags"), n("RsnFlags")))).or_default().push(point);
        }
    }
    let mut v: Vec<Place> = all
        .into_iter()
        .filter_map(|((ssid, lock), points)| {
            let p = points.iter().max_by_key(|p| (p.used, p.strength))?;
            let faster = points.iter().filter(|x| p.band == Band::G2 && x.band > p.band && x.strength >= GOOD).max_by_key(|x| x.strength).map(|x| x.band);
            // (an open network that only calls itself like a saved one is another network)
            let saved = saved.iter().find(|(_, s)| s.ssid == ssid && s.lock == Some(lock) && !s.hotspot).map(|(p, _)| p.clone());
            Some(Place { name: clean_name(&String::from_utf8_lossy(&ssid)), ssid, lock, strength: p.strength, band: p.band, faster, in_use: p.used, busy: points.iter().any(|p| p.busy), saved, card: p.card.clone(), point: p.path.clone() })
        })
        .collect();
    v.sort_by(|a, b| (b.in_use, b.saved.is_some(), b.strength).cmp(&(a.in_use, a.saved.is_some(), a.strength)).then_with(|| a.ssid.cmp(&b.ssid)));
    v
}

/// Has this connection a route for every address? For `WireGuard` that is all there is to see:
/// `NetworkManager` keeps that route in a table of its own and does not call it the default one.
/// (Some programs write it as two halves.)
fn takes_all(t: &Things, active: &str) -> bool {
    let routes = t.way(active, ACTIVE, "Ip4Config").and_then(|c| t.raw(&c, IP4, "RouteData"));
    let routes: Vec<(String, u32)> = routes.iter().flat_map(kids).filter_map(|r| Some((dict(r.clone())?.lookup("dest").ok()??, dict(r)?.lookup("prefix").ok()??))).collect();
    let has = |d: &str, p: u32| routes.iter().any(|(a, b)| a == d && *b == p);
    has("0.0.0.0", 0) || has("0.0.0.0", 1) && has("128.0.0.0", 1)
}

fn view(t: &Things, saved: &BTreeMap<String, Saved>, may: bool) -> View {
    let main = |k: &str| t.get::<bool>(PATH, NAME, k);
    let kind = |d: &str| t.get::<u32>(d, DEVICE, "DeviceType").unwrap_or(0);
    let managed = |d: &&str| t.get::<bool>(d, DEVICE, "Managed").unwrap_or(true);
    let devices = |k: u32| t.with(DEVICE).filter(managed).filter(move |d| kind(d) == k).map(str::to_string).collect::<Vec<_>>();
    let (cables, wifis) = (devices(1), devices(2));
    let sends = |d: &str| t.get::<u32>(d, WIRELESS, "Mode") == Some(3);
    let cards: Vec<String> = wifis.iter().filter(|d| !sends(d)).cloned().collect();
    let up = |d: &&String| t.get::<u32>(d, DEVICE, "State") == Some(100);
    let profile = |active: &str| t.way(active, ACTIVE, "Connection").and_then(|c| saved.get(&c));
    let is_vpn = |s: &Saved| s.kind == "vpn" || s.kind == "wireguard";

    // the device that carries the connection; under a VPN, the one below it
    let main_link = t.way(PATH, NAME, "PrimaryConnection");
    let devices_of = |a: &str| t.ways(a, ACTIVE, "Devices");
    let ready: Vec<&String> = cables.iter().chain(&cards).filter(up).collect();
    let carrier = main_link.iter().flat_map(|a| devices_of(a)).find_map(|d| ready.iter().find(|r| ***r == d).copied()).or_else(|| ready.first().copied());
    let places = places(t, saved, &cards);
    let wifi_name = |d: &str| {
        let point = t.way(d, WIRELESS, "ActiveAccessPoint").and_then(|p| t.get::<Vec<u8>>(&p, POINT, "Ssid")).filter(|s| !s.is_empty());
        let hidden = || t.way(d, DEVICE, "ActiveConnection").and_then(|a| profile(&a).map(|s| s.ssid.clone()));
        clean_name(&String::from_utf8_lossy(&point.or_else(hidden).unwrap_or_default()))
    };
    let link = match carrier {
        None => Link::None,
        Some(d) if kind(d) == 1 => Link::Cable(t.get(d, WIRED, "Speed").filter(|s| *s > 0)),
        Some(d) => Link::Wifi(wifi_name(d)),
    };
    let also = ready.iter().find(|d| kind(d) == 2 && matches!(link, Link::Cable(_))).map(|d| wifi_name(d));

    let actives: Vec<&str> = t.with(ACTIVE).collect();
    let mut vpns: Vec<Vpn> = saved
        .iter()
        .filter(|(_, s)| is_vpn(s))
        .map(|(p, s)| {
            // (4: it has ended, and is about to go)
            let a = actives.iter().find(|a| t.way(a, ACTIVE, "Connection").as_ref() == Some(p)).map(|a| (*a, t.get::<u32>(a, ACTIVE, "State").unwrap_or(0))).filter(|a| a.1 < 3);
            let on = a.is_some_and(|a| a.1 == 2);
            let all = on && a.is_some_and(|a| t.get(a.0, ACTIVE, "Default") == Some(true) || main_link.as_deref() == Some(a.0) || takes_all(t, a.0));
            Vpn { name: s.name.clone(), on, busy: a.is_some() && !on, all, profile: p.clone(), active: a.map(|a| a.0.to_string()) }
        })
        .collect();
    vpns.sort_by_cached_key(|v| v.name.to_lowercase());
    // (a `WireGuard` has its device; the tunnel of another kind is only known by its address)
    let first = |config: Option<String>| config.and_then(|c| t.raw(&c, IP4, "AddressData")).and_then(|v| kids(&v).next()).and_then(|d| dict(d)?.lookup::<String>("address").ok()?);
    let mut tunnels = vec![];
    for a in vpns.iter().filter_map(|v| v.active.as_deref()) {
        let (own, at) = (devices_of(a), first(t.way(a, ACTIVE, "Ip4Config")));
        let is = |d: &str| kind(d) == 29 && own.iter().any(|o| o == d) || at.is_some() && first(t.way(d, DEVICE, "Ip4Config")) == at;
        tunnels.extend(t.with(DEVICE).filter(|d| is(d)).filter_map(|d| t.get::<String>(d, DEVICE, "Interface")));
    }

    let hotspot = wifis.iter().filter(|d| sends(d)).filter(up).find_map(|d| {
        let active = t.way(d, DEVICE, "ActiveConnection")?;
        let s = profile(&active)?;
        Some(Hotspot { name: clean_name(&String::from_utf8_lossy(&s.ssid)), active })
    });

    let config = carrier.and_then(|d| t.way(d, DEVICE, "Ip4Config"));
    let ip = |v: Option<Variant>| v.and_then(|v| v.str().and_then(|s| s.parse::<Ipv4Addr>().ok()));
    let address = config.as_ref().and_then(|c| t.raw(c, IP4, "AddressData")).and_then(|v| kids(&v).next()).and_then(|d| ip(dict(d)?.lookup_value("address", None)));
    let router = config.as_ref().and_then(|c| ip(t.raw(c, IP4, "Gateway")));
    let sign_in = t.get::<String>(PATH, NAME, "ConnectivityCheckUri").filter(|u| u.starts_with("http://") && !u.contains(char::is_whitespace));
    View {
        on: main("NetworkingEnabled").unwrap_or(true),
        reach: match t.get::<u32>(PATH, NAME, "Connectivity") {
            Some(4) => Reach::Full,
            Some(3) => Reach::Limited,
            Some(2) => Reach::Portal,
            Some(1) => Reach::None,
            _ => Reach::Unknown,
        },
        link,
        also,
        radio: match () {
            () if wifis.is_empty() => Radio::None,
            () if main("WirelessHardwareEnabled") == Some(false) => Radio::Blocked,
            () if main("WirelessEnabled") == Some(false) => Radio::Off,
            () => Radio::On,
        },
        cards,
        socket: !cables.is_empty(),
        may,
        places,
        vpns,
        tunnels,
        hotspot,
        address,
        router,
        sign_in,
    }
}

async fn bus() -> Option<gio::DBusConnection> {
    gio::bus_get_future(gio::BusType::System).await.ok()
}

async fn ask(bus: &gio::DBusConnection, to: &str, path: &str, face: &str, method: &str, args: Option<&Variant>, wait: i32) -> Result<Variant, glib::Error> {
    bus.call_future(Some(to), path, face, method, args, None, gio::DBusCallFlags::NO_AUTO_START, wait).await
}

/// Look now.
pub async fn read() -> Seen {
    let Some(bus) = bus().await else { return Seen::NotHere };
    let owned = ask(&bus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", Some(&(NAME,).to_variant()), WAIT).await;
    if owned.ok().and_then(|r| first(&r).get::<bool>()) != Some(true) {
        return Seen::NotHere;
    }
    let (Ok(all), Ok(rights)) = (
        ask(&bus, NAME, "/org/freedesktop", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects", None, WAIT).await,
        ask(&bus, NAME, PATH, NAME, "GetPermissions", None, WAIT).await,
    ) else {
        return Seen::Silent;
    };
    let t = Things::of(&first(&all));
    let rights: HashMap<String, String> = first(&rights).get().unwrap_or_default();
    let may = rights.get("org.freedesktop.NetworkManager.network-control").is_some_and(|v| v != "no");
    let mut saved = BTreeMap::new();
    for p in t.with(PROFILE) {
        // (one that was deleted meanwhile, or belongs to another account, is not ours to show)
        if let Ok(r) = ask(&bus, NAME, p, PROFILE, "GetSettings", None, WAIT).await {
            saved.insert(p.to_string(), Saved::of(&first(&r)));
        }
    }
    Seen::Here(Box::new(view(&t, &saved, may)))
}

/// Tells when something changed, until it is dropped.
pub struct Watch {
    _subs: Vec<gio::SignalSubscription>,
}

/// `changed` is called once for a burst of changes. Not for the strength of the points: it changes
/// all the time, and no row may move for it.
pub async fn watch(changed: impl Fn() + 'static) -> Option<Watch> {
    let bus = bus().await?;
    let waits = std::rc::Rc::new(std::cell::Cell::new(false));
    let changed = std::rc::Rc::new(changed);
    let tell = move || {
        if !waits.replace(true) {
            let (waits, changed) = (std::rc::Rc::downgrade(&waits), std::rc::Rc::downgrade(&changed));
            // (weak: nothing is told after the watch is dropped)
            glib::timeout_add_local_once(Duration::from_millis(250), move || {
                if let (Some(w), Some(f)) = (waits.upgrade(), changed.upgrade()) {
                    w.set(false);
                    f();
                }
            });
        }
    };
    let on = |from: &str, face: &str, signal: Option<&str>, about: Option<&str>| {
        let tell = tell.clone();
        bus.subscribe_to_signal(Some(from), Some(face), signal, None, about, gio::DBusSignalFlags::NONE, move |s| {
            let of = s.parameters.try_child_value(0);
            let noise = of.as_ref().and_then(|v| v.str()).is_some_and(|f| f == POINT || f.ends_with(".Statistics"));
            if !noise {
                tell();
            }
        })
    };
    let dbus = "org.freedesktop.DBus";
    let _subs = vec![on(NAME, PROPS, Some("PropertiesChanged"), None), on(NAME, PROFILE, Some("Updated"), None), on(dbus, dbus, Some("NameOwnerChanged"), Some(NAME))];
    Some(Watch { _subs })
}

// ------------------------------------------------------------------------------------------- acting

/// Why nothing happened. (The service's own words are not passed on: they can name a network.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    /// this account may not
    Denied,
    /// it is not there any more
    Gone,
    Other,
}

fn fail(e: &glib::Error) -> Fail {
    match gio::DBusError::remote_error(e).as_deref().and_then(|n| n.rsplit('.').next()) {
        Some("PermissionDenied" | "NotAuthorized" | "AccessDenied" | "NotAllowed") => Fail::Denied,
        Some("UnknownConnection" | "UnknownDevice" | "ConnectionNotActive" | "ConnectionNotAvailable" | "UnknownObject" | "UnknownMethod" | "ServiceUnknown") => Fail::Gone,
        _ => Fail::Other,
    }
}

fn way(p: &str) -> Result<ObjectPath, Fail> {
    ObjectPath::try_from(p.to_string()).map_err(|_| Fail::Gone)
}

fn nothing(kind: &str) -> Variant {
    glib::VariantTy::new(kind).map_or_else(|_| ().to_variant(), |t| Variant::parse(Some(t), "{}").unwrap_or_else(|_| ().to_variant()))
}

async fn act(path: &str, face: &str, method: &str, args: Option<Variant>) -> Result<Variant, Fail> {
    let bus = bus().await.ok_or(Fail::Gone)?;
    ask(&bus, NAME, path, face, method, args.as_ref(), LONG).await.map_err(|e| fail(&e))
}

/// Wi-Fi on or off, as in the desktop's own menu.
pub async fn set_wifi(on: bool) -> Result<(), Fail> {
    act(PATH, PROPS, "Set", Some((NAME, "WirelessEnabled", on.to_variant()).to_variant())).await.map(drop)
}

/// Look for the internet now. By itself NetworkManager does so only every few minutes: too late for
/// one who comes back from a sign-in page. Its own check, where the system has it on.
pub async fn check() {
    if let Err(e) = act(PATH, NAME, "CheckConnectivity", None).await {
        glib::g_debug!("andalus", "no check for the internet: {e:?}");
    }
}

/// Look around again. The rows that are there stay; the caller sorts anew.
pub async fn scan(place: &View) -> Result<(), Fail> {
    for c in &place.cards {
        act(c, WIRELESS, "RequestScan", Some(Variant::tuple_from_iter([nothing("a{sv}")]))).await?;
    }
    Ok(())
}

impl Vpn {
    pub async fn turn(&self, on: bool) -> Result<(), Fail> {
        match (&self.active, on) {
            (Some(a), false) => end(a).await,
            (None, true) => act(PATH, NAME, "ActivateConnection", Some((way(&self.profile)?, way("/")?, way("/")?).to_variant())).await.map(drop),
            _ => Ok(()),
        }
    }
}

impl Hotspot {
    pub async fn stop(&self) -> Result<(), Fail> {
        end(&self.active).await
    }
}

async fn end(active: &str) -> Result<(), Fail> {
    act(PATH, NAME, "DeactivateConnection", Some((way(active)?,).to_variant())).await.map(drop)
}

/// How a connecting ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    On,
    /// perhaps the password was wrong
    Refused,
    /// the person closed the window that asks, or cancelled here
    Closed,
    Gone,
    Failed(Option<Fail>),
}

/// What a card's new state means for the network it is connecting to. None: it is still at it.
fn ended(state: u32, reason: u32) -> Option<End> {
    match (state, reason) {
        (100, _) => Some(End::On),
        (120, 7) => Some(End::Closed),
        (120, 8..=10) => Some(End::Refused),
        (120 | 30, 53) => Some(End::Gone),
        (120, _) => Some(End::Failed(None)),
        // (the person's own doing: 39)
        (30 | 110, 39) => Some(End::Closed),
        (0..=30, _) => Some(End::Failed(None)),
        _ => None,
    }
}

const NEED_AUTH: u32 = 60;

/// A connecting that runs. Dropped: it goes on without being watched.
pub struct Join {
    active: String,
    /// what was made for a network that was not known
    profile: Option<String>,
    states: async_channel::Receiver<(u32, u32)>,
    _sub: gio::SignalSubscription,
}

impl Join {
    /// Connect to a network: with its saved profile, or as a new one. For a new one with a lock the
    /// desktop asks for the password, in its own window.
    pub async fn start(p: &Place) -> Result<Join, Fail> {
        let bus = bus().await.ok_or(Fail::Gone)?;
        let (tell, states) = async_channel::unbounded();
        // listen first: a saved one can be through before the answer is here
        let _sub = bus.subscribe_to_signal(Some(NAME), Some(DEVICE), Some("StateChanged"), Some(&p.card), None, gio::DBusSignalFlags::NONE, move |s| {
            if let Some((new, _, why)) = s.parameters.get::<(u32, u32, u32)>() {
                let _ = tell.try_send((new, why));
            }
        });
        let (card, point) = (way(&p.card)?, way(&p.point)?);
        let text = |v: Variant| v.str().map(str::to_string).ok_or(Fail::Other);
        if let Some(s) = &p.saved {
            let r = act(PATH, NAME, "ActivateConnection", Some((way(s)?, card, way("/")?).to_variant())).await?;
            return Ok(Join { active: text(first(&r))?, profile: None, states, _sub });
        }
        // it is written down only once it works: a wrong password leaves nothing behind
        let options = Variant::parse(None, "@a{sv} {'persist': <'volatile'>}").map_err(|_| Fail::Other)?;
        let args = Variant::tuple_from_iter([nothing("a{sa{sv}}"), card.to_variant(), point.to_variant(), options]);
        let r = act(PATH, NAME, "AddAndActivateConnection2", Some(args)).await?;
        Ok(Join { active: text(r.try_child_value(1).ok_or(Fail::Other)?)?, profile: Some(text(first(&r))?), states, _sub })
    }

    /// Wait for its end. The time the person takes for the password does not count.
    pub async fn end(self) -> End {
        let mut begun = false;
        let mut left = 45;
        loop {
            match glib::future_with_timeout(Duration::from_secs(left), self.states.recv()).await {
                Ok(Ok((state, why))) => {
                    // (the network before this one is left first)
                    begun |= (40..=100).contains(&state);
                    left = if state == NEED_AUTH { 600 } else { 45 };
                    if let Some(e) = ended(state, why).filter(|_| begun) {
                        return if e == End::On { self.keep().await } else { e };
                    }
                }
                _ => return End::Failed(None),
            }
        }
    }

    async fn keep(self) -> End {
        if let Some(p) = &self.profile {
            // (an empty description: as it is; 1: on disk)
            let args = Variant::tuple_from_iter([nothing("a{sa{sv}}"), 1u32.to_variant(), nothing("a{sv}")]);
            // connected all the same if it cannot be kept
            let _ = act(p, PROFILE, "Update2", Some(args)).await;
        }
        End::On
    }

    /// What [`cancel`] needs while [`Join::end`] waits.
    pub fn active(&self) -> String {
        self.active.clone()
    }
}

/// Stop a connecting ([`Join::active`]).
pub async fn cancel(active: &str) -> Result<(), Fail> {
    end(active).await
}

/// Leave the network in use, until the person connects again.
pub async fn leave(p: &Place) -> Result<(), Fail> {
    act(&p.card, DEVICE, "Disconnect", None).await.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(kind: u32, state: u32, more: &str) -> String {
        format!("'{DEVICE}': {{'DeviceType': <uint32 {kind}>, 'State': <uint32 {state}>, 'Managed': <true>, 'ActiveConnection': <objectpath '/a/1'>, 'Ip4Config': <objectpath '/ip'>}}{more}")
    }

    fn point(n: u32, ssid: &str, strength: u8, mhz: u32, rsn: u32) -> String {
        format!("objectpath '/p/{n}': {{'{POINT}': {{'Ssid': <@ay {:?}>, 'Strength': <byte {strength}>, 'Frequency': <uint32 {mhz}>, 'Flags': <uint32 0>, 'WpaFlags': <uint32 0>, 'RsnFlags': <uint32 {rsn}>}}}}", ssid.as_bytes())
    }

    fn things(main: &str, rest: &[String]) -> Things {
        let ip = format!("objectpath '/ip': {{'{IP4}': {{'Gateway': <'192.168.1.1'>, 'AddressData': <[{{'address': <'192.168.1.23'>, 'prefix': <uint32 24>}}]>}}}}");
        let t = format!("{{objectpath '{PATH}': {{'{NAME}': {{{main}}}}}, {ip}, {}}}", rest.join(", "));
        Things::of(&Variant::parse(None, &t).unwrap_or_else(|e| panic!("{e}\n{t}")))
    }

    fn saved(name: &str, kind: &str, lock: Option<Lock>) -> Saved {
        Saved { name: name.into(), kind: kind.into(), ssid: name.into(), lock, hotspot: false }
    }

    const ON: &str = "'Connectivity': <uint32 4>, 'WirelessEnabled': <true>, 'WirelessHardwareEnabled': <true>, 'PrimaryConnection': <objectpath '/a/1'>, 'ConnectivityCheckUri': <'http://check.example/nm.txt'>";

    #[test]
    fn one_row_for_a_name_and_a_kind_of_lock() {
        let card = format!(", '{WIRELESS}': {{'Mode': <uint32 2>, 'ActiveAccessPoint': <objectpath '/p/2'>, 'AccessPoints': <[objectpath '/p/1', '/p/2', '/p/3', '/p/4', '/p/5', '/p/6']>}}");
        let t = things(ON, &[
            format!("objectpath '/d/1': {{{}}}", dev(2, 100, &card)),
            format!("objectpath '/a/1': {{'{ACTIVE}': {{'Connection': <objectpath '/s/1'>, 'Devices': <[objectpath '/d/1']>, 'State': <uint32 2>}}}}"),
            point(1, "Home", 80, 5180, 0x188),
            point(2, "Home", 70, 2437, 0x188),
            point(3, "Home", 95, 2412, 0), // somebody else's, open
            point(4, "<b>Cafe</b>", 90, 2412, 0),
            point(5, "Uni", 30, 2412, 0x288),
            point(6, "\0\0", 99, 2412, 0x188), // it hides its name
        ]);
        let s = BTreeMap::from([("/s/1".to_string(), saved("Home", "802-11-wireless", Some(Lock::Password))), ("/s/2".to_string(), saved("Uni", "802-11-wireless", Some(Lock::Company)))]);
        let v = view(&t, &s, true);
        let rows: Vec<_> = v.places.iter().map(|p| (p.name.as_str(), p.lock, p.strength, p.in_use, p.saved.is_some())).collect();
        assert_eq!(rows, [("Home", Lock::Password, 70, true, true), ("Uni", Lock::Company, 30, false, true), ("Home", Lock::Open, 95, false, false), ("<b>Cafe</b>", Lock::Open, 90, false, false)]);
        assert_eq!((v.places[0].band, v.places[0].faster), (Band::G2, Some(Band::G5)));
        assert_eq!((&v.link, v.reach, v.radio, v.cards.len()), (&Link::Wifi("Home".into()), Reach::Full, Radio::On, 1));
        assert_eq!((v.address, v.router), (Some(Ipv4Addr::new(192, 168, 1, 23)), Some(Ipv4Addr::new(192, 168, 1, 1))));
        assert_eq!(v.share(), Some(Share::NeedsCable), "the only card brings the internet");
    }

    #[test]
    fn a_network_that_is_still_asked_its_password_is_not_in_use() {
        let card = format!(", '{WIRELESS}': {{'Mode': <uint32 2>, 'ActiveAccessPoint': <objectpath '/p/1'>, 'AccessPoints': <[objectpath '/p/1']>}}");
        let of = |state| view(&things(ON, &[format!("objectpath '/d/1': {{{}}}", dev(2, state, &card)), point(1, "Home", 80, 5180, 0x188)]), &BTreeMap::new(), true).in_use().is_some();
        assert!(of(100) && !of(60) && !of(70));
    }

    #[test]
    fn a_vpn_over_the_cable() {
        let t = things(&ON.replace("/a/1", "/a/2").replace("http:", "https:"), &[
            format!("objectpath '/d/1': {{{}}}", dev(1, 100, &format!(", '{WIRED}': {{'Speed': <uint32 100>}}"))),
            format!("objectpath '/d/2': {{{}}}", dev(29, 100, "").replace("'Managed'", "'Interface': <'wg0'>, 'Managed'")),
            format!("objectpath '/d/3': {{{}}}", dev(2, 30, "")),
            format!("objectpath '/a/1': {{'{ACTIVE}': {{'Connection': <objectpath '/s/1'>, 'Devices': <[objectpath '/d/1']>, 'State': <uint32 2>}}}}"),
            format!("objectpath '/a/2': {{'{ACTIVE}': {{'Connection': <objectpath '/s/2'>, 'Devices': <[objectpath '/d/2']>, 'State': <uint32 2>}}}}"),
        ]);
        let s = BTreeMap::from([("/s/1".to_string(), saved("Cable", "802-3-ethernet", None)), ("/s/2".to_string(), saved("Work", "wireguard", None)), ("/s/3".to_string(), saved("Alone", "vpn", None))]);
        let v = view(&t, &s, true);
        assert_eq!((&v.link, &v.also, v.socket), (&Link::Cable(Some(100)), &None, true));
        let l: Vec<_> = v.vpns.iter().map(|v| (v.name.as_str(), v.on, v.all)).collect();
        assert_eq!(l, [("Alone", false, false), ("Work", true, true)]);
        assert_eq!(v.tunnels, ["wg0"]);
        assert_eq!(v.share(), Some(Share::Can));
        assert_eq!(v.sign_in, None, "a sign-in page is never behind https");
    }

    #[test]
    fn a_wireguard_that_takes_everything_says_so() {
        let of = |routes: &str| {
            let t = things(ON, &[
                format!("objectpath '/a/2': {{'{ACTIVE}': {{'Connection': <objectpath '/s/2'>, 'Default': <false>, 'State': <uint32 2>, 'Ip4Config': <objectpath '/ip/2'>}}}}"),
                format!("objectpath '/ip/2': {{'{IP4}': {{'RouteData': <[{routes}]>}}}}"),
            ]);
            view(&t, &BTreeMap::from([("/s/2".to_string(), saved("wg", "wireguard", None))]), true).vpns[0].all
        };
        let one = "{'dest': <'10.98.0.0'>, 'prefix': <uint32 24>, 'metric': <uint32 50>}";
        assert!(!of(one));
        assert!(of(&format!("{{'dest': <'0.0.0.0'>, 'prefix': <uint32 0>, 'table': <uint32 52025>}}, {one}")));
        assert!(of("{'dest': <'0.0.0.0'>, 'prefix': <uint32 1>}, {'dest': <'128.0.0.0'>, 'prefix': <uint32 1>}"));
        assert!(!of("{'dest': <'0.0.0.0'>, 'prefix': <uint32 1>}"));
    }

    #[test]
    fn nothing_to_see_is_no_fault() {
        let v = view(&Things::default(), &BTreeMap::new(), false);
        assert_eq!((v.link, v.radio, v.reach, v.socket, v.places.len()), (Link::None, Radio::None, Reach::Unknown, false, 0));
        assert_eq!(Things::of(&"garbage".to_variant()).0.len(), 0);
    }

    #[test]
    fn locks() {
        let l = [(0, 0, 0), (1, 0, 0), (1, 0x188, 0), (1, 0, 0x488), (1, 0, 0x588), (1, 0, 0x288), (0, 0, 0x888), (1, 0, 0x2088)].map(|(f, w, r)| lock(f, w, r));
        assert_eq!(l, [Lock::Open, Lock::Old, Lock::Password, Lock::Password, Lock::Password, Lock::Company, Lock::Veiled, Lock::Company]);
        let of = |t: &str| Saved::of(&Variant::parse(None, t).unwrap());
        let s = of("{'connection': {'id': <'Home'>, 'type': <'802-11-wireless'>}, '802-11-wireless': {'ssid': <b'Home'>, 'mode': <'infrastructure'>}, '802-11-wireless-security': {'key-mgmt': <'sae'>}}");
        assert_eq!((s.lock, s.hotspot, s.name.as_str()), (Some(Lock::Password), false, "Home"));
        assert_eq!(of("{'connection': {'id': <'Cable'>, 'type': <'802-3-ethernet'>}}").lock, None);
    }

    #[test]
    fn how_a_connecting_ends() {
        for (s, why, e) in [(40, 0, None), (60, 0, None), (100, 0, Some(End::On)), (120, 8, Some(End::Refused)), (120, 7, Some(End::Closed)), (120, 53, Some(End::Gone)), (120, 5, Some(End::Failed(None))), (110, 39, Some(End::Closed)), (110, 60, None)] {
            assert_eq!(ended(s, why), e, "{s} {why}");
        }
    }

    /// On a stand-in for the service, on a bus of its own (pages7/network/fakes/with.sh). What to do
    /// is in `ANDALUS_NM_TRY`; the script reads what is printed.
    #[test]
    #[ignore = "needs a stand-in for NetworkManager on a private bus"]
    fn on_a_stand_in() {
        let bus = std::env::var("DBUS_SYSTEM_BUS_ADDRESS").unwrap_or_default();
        assert!(std::env::var_os("FAKE_LOG").is_some() && !bus.is_empty() && !bus.contains("/run/dbus"), "never on the real bus");
        let what = std::env::var("ANDALUS_NM_TRY").unwrap_or_default();
        glib::MainContext::default().block_on(async move {
            let Seen::Here(v) = read().await else { return println!("SAID {:?}", read().await) };
            let place = |n: &str| v.places.iter().find(|p| p.name == n).cloned().unwrap_or_else(|| panic!("{n} is not here"));
            let now = || async { if let Seen::Here(v) = read().await { *v } else { panic!("gone") } };
            match what.split_once(' ').unwrap_or((&what, "")) {
                ("join", n) => match Join::start(&place(n)).await {
                    Ok(j) => {
                        let e = j.end().await;
                        glib::timeout_future(Duration::from_millis(500)).await;
                        let v = now().await;
                        println!("SAID {e:?} link {:?} saved {}", v.link, v.places.iter().filter(|p| p.saved.is_some()).count());
                    }
                    Err(e) => println!("SAID {e:?}"),
                },
                ("cancel", n) => {
                    let j = Join::start(&place(n)).await.unwrap();
                    let a = j.active();
                    glib::timeout_future(Duration::from_millis(500)).await;
                    cancel(&a).await.unwrap();
                    println!("SAID {:?}", j.end().await);
                }
                ("wifi", n) => println!("SAID {:?} {:?}", set_wifi(n == "on").await, now().await.radio),
                ("vpn", n) => {
                    let r = v.vpns[0].turn(n == "on").await;
                    glib::timeout_future(Duration::from_millis(1300)).await;
                    println!("SAID {r:?} {:?}", now().await.vpns[0].on);
                }
                ("hotspot", _) => println!("SAID {:?} {:?}", v.hotspot.as_ref().unwrap().stop().await, now().await.hotspot),
                ("leave", _) => println!("SAID {:?} {:?}", leave(v.in_use().unwrap()).await, now().await.link),
                ("scan", _) => {
                    let n = std::rc::Rc::new(std::cell::Cell::new(0));
                    let m = n.clone();
                    let w = watch(move || m.set(m.get() + 1)).await;
                    scan(&v).await.unwrap();
                    glib::timeout_future(Duration::from_millis(2500)).await;
                    println!("SAID told {} more {}", n.get(), now().await.places.len() - v.places.len());
                    drop(w);
                }
                _ => println!("SAID {:?} {:?} also {:?} {:?} may {} places {} vpns {:?} hot {} share {} router {:?}", v.reach, v.link, v.also, v.radio, v.may, v.places.len(), v.vpns.iter().map(|v| (v.on, v.all)).collect::<Vec<_>>(), v.hotspot.is_some(), v.share() == Some(Share::Can), v.router),
            }
        });
    }
}
