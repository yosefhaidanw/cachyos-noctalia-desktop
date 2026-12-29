//! Bluetooth, asked of BlueZ over the system's bus: the adapter, the paired devices and the ones found
//! while looking, connecting, and pairing.
//!
//! - **Never started from here**: every call says so, and where BlueZ does not run that is what is told.
//! - **Looking ends**: after a minute ([`LOOK`]), or before when its [`Search`] is dropped (Stop, the page left). BlueZ ends it by
//!   itself when this program goes away.
//! - **Pairing** needs an agent, which BlueZ asks to compare or type a number. Ours is there only while
//!   one device is paired, never as the one for everything, and answers for that device alone; to every
//!   other question it says no, and so it does when nobody answers. It is one object on this program's
//!   own connection: when the program ends, however it ends, the connection goes, and BlueZ takes the
//!   agent away (`agent_disconnect` in its src/agent.c). Tested with a killed program below.
//! - A device's address is only used to know it again; it is never shown and never written anywhere.
use andalus_core::phone::clean_name;
use gtk::gio::{self, prelude::*};
use gtk::glib::{self, variant::ObjectPath, Variant, VariantTy};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const AGENT: &str = "/org/andalus/center/pairing";
/// A question, something that takes the radio, and pairing with a person in it.
const ASK: i32 = 5_000;
const RADIO: i32 = 40_000;
const PAIR: i32 = 90_000;
/// How long is looked for new devices.
const LOOK: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Headphones,
    Speaker,
    Controller,
    Mouse,
    Keyboard,
    Tablet,
    Phone,
    Computer,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// BlueZ' own path of it: to know it again, never shown
    pub path: String,
    /// empty: it does not say its name (yet)
    pub name: String,
    pub kind: Kind,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radio {
    On,
    Off,
    /// turned off by a key or switch of the PC: soft (we can turn it on) or hard
    Blocked,
    Locked,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum State {
    /// not read yet
    #[default]
    Unknown,
    /// BlueZ does not run
    Stopped,
    NoAdapter,
    Here { radio: Radio, looking: bool, devices: Vec<Device> },
}

impl State {
    pub fn devices(&self) -> &[Device] {
        if let State::Here { devices, .. } = self { devices } else { &[] }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// far away, switched off, or taken by another PC or phone
    NoAnswer,
    /// it, or the person, said no
    Refused,
    /// it went away meanwhile
    Gone,
    Busy,
    /// Bluetooth is off
    Off,
    /// the person stopped it
    Stopped,
    Other,
}

fn fault(e: &glib::Error) -> Fault {
    let name = gio::DBusError::remote_error(e).map(|n| n.to_string()).unwrap_or_default();
    match name.strip_prefix("org.bluez.Error.").unwrap_or(&name) {
        "AuthenticationRejected" | "AuthenticationFailed" | "Rejected" => Fault::Refused,
        "AuthenticationCanceled" | "Canceled" => Fault::Stopped,
        "InProgress" => Fault::Busy,
        "NotReady" => Fault::Off,
        "DoesNotExist" | "UnknownObject" | "org.freedesktop.DBus.Error.UnknownObject" | "org.freedesktop.DBus.Error.UnknownMethod" => Fault::Gone,
        "Failed" | "AuthenticationTimeout" | "ConnectionAttemptFailed" | "org.freedesktop.DBus.Error.NoReply" => Fault::NoAnswer,
        _ if e.matches(gio::IOErrorEnum::TimedOut) => Fault::NoAnswer,
        _ => Fault::Other,
    }
}

/// What BlueZ asks while a device is paired.
pub enum Ask {
    /// does the device show this number too?
    Same(String, Reply),
    /// to be typed on the device itself (a keyboard); asked again as the typing goes on
    Type(String),
    /// the device's own code; `digits`: only a number will do
    Code { digits: bool, reply: Reply },
    /// what was asked is over: the question goes away
    Over,
}

enum Wants {
    Nothing,
    Word,
    Number,
}

/// The answer to a question. Dropped without one, it is a no.
pub struct Reply(Option<gio::DBusMethodInvocation>, Wants);

impl Reply {
    pub fn yes(mut self) {
        if let Some(i) = self.0.take() {
            i.return_value(None);
        }
    }

    /// The code; false when it cannot be one (the question stays then).
    pub fn code(&mut self, text: &str) -> bool {
        let t = text.trim();
        let v = match self.1 {
            Wants::Word if (1..=16).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric()) => (t,).to_variant(),
            Wants::Number if (1..=6).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit()) => (t.parse::<u32>().unwrap_or(0),).to_variant(),
            _ => return false,
        };
        if let Some(i) = self.0.take() {
            i.return_value(Some(&v));
        }
        true
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if let Some(i) = self.0.take() {
            no(i);
        }
    }
}

fn no(i: gio::DBusMethodInvocation) {
    i.return_dbus_error("org.bluez.Error.Rejected", "");
}

// ------------------------------------------------------------------------------------- what BlueZ says

type Fields = BTreeMap<String, Variant>;
/// Of each object its interfaces, each with its properties.
type Objects = BTreeMap<String, BTreeMap<String, Fields>>;

fn fields(v: &Variant) -> Fields {
    v.iter().filter_map(|e| Some((e.child_value(0).str()?.to_string(), e.child_value(1).as_variant()?))).collect()
}

fn ifaces(v: &Variant) -> BTreeMap<String, Fields> {
    // (of the many interfaces only these three are kept)
    let ours = |n: &str| [ADAPTER, DEVICE, BATTERY].contains(&n);
    v.iter().filter_map(|e| Some((e.child_value(0).str().filter(|n| ours(n))?.to_string(), fields(&e.child_value(1))))).collect()
}

fn yes(f: &Fields, k: &str) -> bool {
    f.get(k).and_then(|v| v.get::<bool>()).unwrap_or(false)
}

fn text<'a>(f: &'a Fields, k: &str) -> &'a str {
    f.get(k).and_then(|v| v.str()).unwrap_or("")
}

fn kind(icon: &str) -> Kind {
    match icon {
        "audio-headset" | "audio-headphones" => Kind::Headphones,
        "audio-card" | "audio-speakers" => Kind::Speaker,
        "input-gaming" => Kind::Controller,
        "input-mouse" => Kind::Mouse,
        "input-keyboard" => Kind::Keyboard,
        "input-tablet" => Kind::Tablet,
        "phone" => Kind::Phone,
        "computer" => Kind::Computer,
        _ => Kind::Other,
    }
}

fn device(path: &str, i: &BTreeMap<String, Fields>) -> Option<Device> {
    let f = i.get(DEVICE)?;
    // (without a name the alias is the address with dashes)
    let named = !text(f, "Name").is_empty() || text(f, "Alias") != text(f, "Address").replace(':', "-");
    Some(Device {
        path: path.into(),
        name: if named { clean_name(text(f, "Alias")) } else { String::new() },
        kind: kind(text(f, "Icon")),
        paired: yes(f, "Paired") || yes(f, "Bonded"),
        connected: yes(f, "Connected"),
        battery: i.get(BATTERY).and_then(|b| b.get("Percentage")?.get::<u8>()).filter(|p| *p <= 100),
    })
}

/// The adapter used: the one that is on, else the first.
fn adapter(o: &Objects) -> Option<(&String, &Fields)> {
    let mut all = o.iter().filter_map(|(p, i)| Some((p, i.get(ADAPTER)?)));
    let first = all.next()?;
    Some(if yes(first.1, "Powered") { first } else { all.find(|a| yes(a.1, "Powered")).unwrap_or(first) })
}

fn put_together(o: &Objects, order: &[String], locked: bool) -> State {
    let Some((at, a)) = adapter(o) else { return State::NoAdapter };
    let radio = match (yes(a, "Powered"), text(a, "PowerState"), locked) {
        (true, ..) => Radio::On,
        (_, _, true) => Radio::Locked,
        (_, "off-blocked", _) => Radio::Blocked,
        _ => Radio::Off,
    };
    let here = format!("{at}/");
    let devices = order.iter().filter(|p| p.starts_with(&here)).filter_map(|p| device(p, o.get(p)?)).collect();
    State::Here { radio, looking: yes(a, "Discovering"), devices }
}

/// Is a radio of this kind held off by a switch we cannot turn? (/sys/class/rfkill)
fn locked() -> bool {
    // (a made-up BlueZ is not held off by this PC's switch)
    if std::env::var_os("DBUS_SYSTEM_BUS_ADDRESS").is_some() {
        return false;
    }
    let read = |p: std::path::PathBuf| std::fs::read_to_string(p).unwrap_or_default().trim().to_string();
    let radios = std::fs::read_dir("/sys/class/rfkill").into_iter().flatten().flatten().map(|e| e.path());
    radios.filter(|r| read(r.join("type")) == "bluetooth").any(|r| read(r.join("hard")) == "1")
}

// ------------------------------------------------------------------------------------- the client

pub struct Blue {
    bus: gio::DBusConnection,
    objects: RefCell<Objects>,
    /// the devices as they were first seen: the list keeps its order
    order: RefCell<Vec<String>>,
    /// BlueZ' own name on the bus; empty while it does not run
    owner: RefCell<String>,
    read: Cell<bool>,
    told: RefCell<State>,
    heard: Box<dyn Fn(&State)>,
    subs: RefCell<Vec<gio::SignalSubscription>>,
    search: RefCell<Weak<Search>>,
    pairing: RefCell<Option<Rc<Pairing>>>,
}

/// While it lives, new devices are looked for.
pub struct Search {
    blue: Weak<Blue>,
    at: String,
    /// ends it after a while; it goes with the search, on the thread it was made on
    clock: RefCell<Option<glib::JoinHandle<()>>>,
}

impl Drop for Search {
    fn drop(&mut self) {
        if let Some(c) = self.clock.take() {
            c.abort();
        }
        if let Some(b) = self.blue.upgrade() {
            b.tell(&self.at, ADAPTER, "StopDiscovery");
        }
    }
}

/// The one pairing there may be; over also when the page that waits for it goes away.
struct Busy(Rc<Blue>);

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.pairing.replace(None);
    }
}

struct Pairing {
    path: String,
    bluez: String,
    stopped: Cell<bool>,
    ask: Box<dyn Fn(Ask)>,
}

impl Blue {
    /// Follow BlueZ on this bus; `heard` is told when something changed. Dropped, it hears no more.
    pub fn on(bus: &gio::DBusConnection, heard: impl Fn(&State) + 'static) -> Rc<Blue> {
        let b = Rc::new(Blue {
            bus: bus.clone(),
            objects: RefCell::default(),
            order: RefCell::default(),
            owner: RefCell::default(),
            read: Cell::new(false),
            told: RefCell::default(),
            heard: Box::new(heard),
            subs: RefCell::default(),
            search: RefCell::default(),
            pairing: RefCell::default(),
        });
        let sub = |from: &str, iface: &str, signal: &str, arg: Option<&str>, f: fn(&Rc<Blue>, &str, &Variant)| {
            let w = Rc::downgrade(&b);
            b.bus.subscribe_to_signal(Some(from), Some(iface), Some(signal), None, arg, gio::DBusSignalFlags::NONE, move |s| {
                if let Some(b) = w.upgrade() {
                    f(&b, s.object_path, s.parameters);
                }
            })
        };
        let subs = vec![
            sub(BLUEZ, MANAGER, "InterfacesAdded", None, |b, _, v| b.added(&v.child_value(0), &v.child_value(1))),
            sub(BLUEZ, MANAGER, "InterfacesRemoved", None, |b, _, v| b.removed(v)),
            sub(BLUEZ, PROPS, "PropertiesChanged", None, |b, path, v| b.changed(path, v)),
            sub("org.freedesktop.DBus", "org.freedesktop.DBus", "NameOwnerChanged", Some(BLUEZ), |b, _, _| b.again()),
        ];
        b.subs.replace(subs);
        b.again();
        b
    }

    /// What is so now, asked once.
    pub async fn once(bus: &gio::DBusConnection) -> State {
        let b = Blue::on(bus, |_| {});
        for _ in 0..ASK / 20 {
            if b.read.get() {
                break;
            }
            glib::timeout_future(Duration::from_millis(20)).await;
        }
        b.state()
    }

    /// Read everything anew (BlueZ came or went).
    fn again(self: &Rc<Self>) {
        let b = self.clone();
        glib::spawn_future_local(async move {
            let owner = b.bus.call_future(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetNameOwner", Some(&(BLUEZ,).to_variant()), None, gio::DBusCallFlags::NO_AUTO_START, ASK).await;
            b.owner.replace(owner.ok().and_then(|v| v.child_value(0).str().map(String::from)).unwrap_or_default());
            let all = if b.owner.borrow().is_empty() { None } else { b.call("/", MANAGER, "GetManagedObjects", None, ASK).await.ok() };
            b.objects.borrow_mut().clear();
            if all.is_none() {
                b.owner.borrow_mut().clear();
            }
            for e in all.iter().flat_map(|v| v.child_value(0).iter().collect::<Vec<_>>()) {
                b.keep(&e.child_value(0), &e.child_value(1));
            }
            // the connected ones first, then the paired ones: once, when it is read
            let o = b.objects.borrow();
            let rank = |p: &String| o.get(p).and_then(|i| device(p, i)).map(|d| (!d.connected, !d.paired, d.name));
            b.order.borrow_mut().retain(|p| o.contains_key(p));
            if !b.read.replace(true) {
                b.order.borrow_mut().sort_by_cached_key(rank);
            }
            drop(o);
            b.tell_page();
        });
    }

    fn keep(&self, path: &Variant, i: &Variant) {
        let Some(path) = path.str().map(String::from) else { return };
        let new = ifaces(i);
        if new.contains_key(DEVICE) && !self.order.borrow().contains(&path) {
            self.order.borrow_mut().push(path.clone());
        }
        if !new.is_empty() {
            self.objects.borrow_mut().entry(path).or_default().extend(new);
        }
    }

    fn added(&self, path: &Variant, i: &Variant) {
        self.keep(path, i);
        self.tell_page();
    }

    fn removed(&self, v: &Variant) {
        let (path, gone) = (v.child_value(0), v.child_value(1));
        let path = path.str().unwrap_or_default();
        let mut o = self.objects.borrow_mut();
        if let Some(i) = o.get_mut(path) {
            for n in gone.iter() {
                i.remove(n.str().unwrap_or_default());
            }
            if i.is_empty() {
                o.remove(path);
            }
        }
        if !o.get(path).is_some_and(|i| i.contains_key(DEVICE)) {
            self.order.borrow_mut().retain(|p| p != path);
        }
        drop(o);
        self.tell_page();
    }

    fn changed(&self, path: &str, v: &Variant) {
        let iface = v.child_value(0);
        if let Some(f) = self.objects.borrow_mut().get_mut(path).and_then(|i| i.get_mut(iface.str().unwrap_or_default())) {
            f.extend(fields(&v.child_value(1)));
            for k in v.child_value(2).iter() {
                f.remove(k.str().unwrap_or_default());
            }
        }
        self.tell_page();
    }

    pub fn state(&self) -> State {
        if !self.read.get() {
            return State::Unknown;
        }
        if self.owner.borrow().is_empty() {
            return State::Stopped;
        }
        put_together(&self.objects.borrow(), &self.order.borrow(), locked())
    }

    /// (the signal strength changes all the time: only what is shown is told)
    fn tell_page(&self) {
        let s = self.state();
        if self.read.get() && *self.told.borrow() != s {
            self.told.replace(s.clone());
            (self.heard)(&s);
        }
    }

    async fn call(&self, path: &str, iface: &str, method: &str, args: Option<&Variant>, wait: i32) -> Result<Variant, glib::Error> {
        self.bus.call_future(Some(BLUEZ), path, iface, method, args, None, gio::DBusCallFlags::NO_AUTO_START, wait).await
    }

    /// A call nobody waits for.
    fn tell(&self, path: &str, iface: &str, method: &str) {
        self.bus.call(Some(BLUEZ), path, iface, method, None, None, gio::DBusCallFlags::NO_AUTO_START, ASK, gio::Cancellable::NONE, |_| {});
    }

    async fn put(&self, path: &str, iface: &str, key: &str, v: Variant, wait: i32) -> Result<(), Fault> {
        self.call(path, PROPS, "Set", Some(&(iface, key, v).to_variant()), wait).await.map(|_| ()).map_err(|e| fault(&e))
    }

    fn at(&self) -> Result<String, Fault> {
        adapter(&self.objects.borrow()).map(|a| a.0.clone()).ok_or(Fault::Gone)
    }

    /// Turn Bluetooth on or off, for now.
    pub async fn power(&self, on: bool) -> Result<(), Fault> {
        let at = self.at()?;
        // a key had turned it off: what the key does, undone (util-linux; the person at the PC may)
        if on && matches!(self.state(), State::Here { radio: Radio::Blocked, .. }) && std::env::var_os("DBUS_SYSTEM_BUS_ADDRESS").is_none() {
            let _ = crate::engine::bg(|| andalus_core::system::output_c("rfkill", &["unblock", "bluetooth"], 5)).await;
            glib::timeout_future(Duration::from_millis(400)).await;
        }
        self.put(&at, ADAPTER, "Powered", on.to_variant(), RADIO).await
    }

    pub async fn connect(&self, path: &str) -> Result<(), Fault> {
        match self.call(path, DEVICE, "Connect", None, RADIO).await {
            Err(e) if gio::DBusError::remote_error(&e).is_some_and(|n| n == "org.bluez.Error.AlreadyConnected") => Ok(()),
            r => r.map(|_| ()).map_err(|e| fault(&e)),
        }
    }

    pub async fn disconnect(&self, path: &str) -> Result<(), Fault> {
        self.call(path, DEVICE, "Disconnect", None, RADIO).await.map(|_| ()).map_err(|e| fault(&e))
    }

    /// Forget a paired device.
    pub async fn forget(&self, path: &str) -> Result<(), Fault> {
        let (at, o) = (self.at()?, ObjectPath::try_from(path).map_err(|_| Fault::Other)?);
        self.call(&at, ADAPTER, "RemoveDevice", Some(&(o,).to_variant()), ASK).await.map(|_| ()).map_err(|e| fault(&e))
    }

    /// Look for new devices for as long as the answer is kept.
    pub async fn look(self: &Rc<Self>) -> Result<Rc<Search>, Fault> {
        if let Some(s) = self.search.borrow().upgrade() {
            return Ok(s);
        }
        let at = self.at()?;
        // (made first: whoever stops while BlueZ still thinks about it stops it for sure)
        let s = Rc::new(Search { blue: Rc::downgrade(self), at: at.clone(), clock: RefCell::default() });
        self.search.replace(Rc::downgrade(&s));
        match self.call(&at, ADAPTER, "StartDiscovery", None, ASK).await {
            Ok(_) => {
                let w = Rc::downgrade(&s);
                // (on the thread's own loop, as everything here: `timeout_add_local` takes the main one)
                let clock = glib::spawn_future_local(async move {
                    glib::timeout_future(LOOK).await;
                    if let Some((b, s)) = w.upgrade().and_then(|s| Some((s.blue.upgrade()?, s))) {
                        b.search.take();
                        b.tell(&s.at, ADAPTER, "StopDiscovery");
                    }
                });
                s.clock.replace(Some(clock));
                Ok(s)
            }
            Err(e) => Err(fault(&e)),
        }
    }

    /// Pair a device, then trust it (it may come back by itself) and connect it. `ask` puts BlueZ'
    /// questions to the person. One device at a time.
    pub async fn pair(self: &Rc<Self>, path: &str, ask: impl Fn(Ask) + 'static) -> Result<(), Fault> {
        if self.pairing.borrow().is_some() {
            return Err(Fault::Busy);
        }
        let p = Rc::new(Pairing { path: path.into(), bluez: self.owner.borrow().clone(), stopped: Cell::new(false), ask: Box::new(ask) });
        self.pairing.replace(Some(p.clone()));
        let busy = Busy(self.clone());
        // (many adapters cannot look and pair at the same time)
        if let Some(s) = self.search.borrow().upgrade() {
            self.tell(&s.at, ADAPTER, "StopDiscovery");
        }
        let done = match Agent::up(self, &p).await {
            Ok(_agent) => self.call(path, DEVICE, "Pair", None, PAIR).await.map(|_| ()).map_err(|e| fault(&e)),
            Err(f) => Err(f),
        };
        // (the agent is gone here)
        drop(busy);
        (p.ask)(Ask::Over);
        if let Err(f) = done {
            let there = self.objects.borrow().contains_key(path);
            // ours may have ended by our clock: BlueZ is told to end too
            self.tell(path, DEVICE, "CancelPairing");
            return Err(if p.stopped.get() { Fault::Stopped } else if !there { Fault::Gone } else { f });
        }
        // (paired is paired: what follows is comfort)
        let _ = self.put(path, DEVICE, "Trusted", true.to_variant(), ASK).await;
        if !self.state().devices().iter().any(|d| d.path == path && d.connected) {
            self.connect(path).await?;
        }
        Ok(())
    }

    /// The person stops the pairing.
    pub fn stop_pairing(&self) {
        if let Some(p) = self.pairing.borrow().as_ref() {
            p.stopped.set(true);
            self.tell(&p.path, DEVICE, "CancelPairing");
        }
    }
}

// ------------------------------------------------------------------------------------- the agent

const XML: &str = r#"<node><interface name="org.bluez.Agent1">
<method name="Release"/><method name="Cancel"/>
<method name="RequestPinCode"><arg type="o" direction="in"/><arg type="s" direction="out"/></method>
<method name="DisplayPinCode"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
<method name="RequestPasskey"><arg type="o" direction="in"/><arg type="u" direction="out"/></method>
<method name="DisplayPasskey"><arg type="o" direction="in"/><arg type="u" direction="in"/><arg type="q" direction="in"/></method>
<method name="RequestConfirmation"><arg type="o" direction="in"/><arg type="u" direction="in"/></method>
<method name="RequestAuthorization"><arg type="o" direction="in"/></method>
<method name="AuthorizeService"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
</interface></node>"#;

/// Our agent, for as long as this lives.
struct Agent {
    blue: Rc<Blue>,
    id: Option<gio::RegistrationId>,
}

impl Agent {
    async fn up(blue: &Rc<Blue>, p: &Rc<Pairing>) -> Result<Agent, Fault> {
        let info = gio::DBusNodeInfo::for_xml(XML).ok().and_then(|n| n.lookup_interface("org.bluez.Agent1")).ok_or(Fault::Other)?;
        let p = p.clone();
        let id = blue.bus.register_object(AGENT, &info).method_call(move |_, from, _, _, method, args, i| p.asked(from, method, &args, i)).build().map_err(|_| Fault::Other)?;
        // (from here on dropping it takes it down again)
        let a = Agent { blue: blue.clone(), id: Some(id) };
        let path = ObjectPath::try_from(AGENT).map_err(|_| Fault::Other)?;
        a.blue.call("/org/bluez", "org.bluez.AgentManager1", "RegisterAgent", Some(&(path, "KeyboardDisplay").to_variant()), ASK).await.map_err(|e| fault(&e))?;
        Ok(a)
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        if let Ok(path) = ObjectPath::try_from(AGENT) {
            let args = (path,).to_variant();
            self.blue.bus.call(Some(BLUEZ), "/org/bluez", "org.bluez.AgentManager1", "UnregisterAgent", Some(&args), None, gio::DBusCallFlags::NO_AUTO_START, ASK, gio::Cancellable::NONE, |_| {});
        }
        if let Some(i) = self.id.take() {
            let _ = self.blue.bus.unregister_object(i);
        }
    }
}

impl Pairing {
    fn asked(&self, from: Option<&str>, method: &str, args: &Variant, i: gio::DBusMethodInvocation) {
        // only BlueZ asks, and only about the device that is being paired
        if from != Some(self.bluez.as_str()) {
            return no(i);
        }
        if matches!(method, "Release" | "Cancel") {
            i.return_value(None);
            return (self.ask)(Ask::Over);
        }
        let about = args.n_children() > 0 && args.child_value(0).type_() == VariantTy::OBJECT_PATH && args.child_value(0).str() == Some(&self.path);
        if !about || self.stopped.get() {
            return no(i);
        }
        let number = || format!("{:06}", args.child_value(1).get::<u32>().unwrap_or(0));
        match method {
            "RequestConfirmation" => (self.ask)(Ask::Same(number(), Reply(Some(i), Wants::Nothing))),
            "RequestPinCode" => (self.ask)(Ask::Code { digits: false, reply: Reply(Some(i), Wants::Word) }),
            "RequestPasskey" => (self.ask)(Ask::Code { digits: true, reply: Reply(Some(i), Wants::Number) }),
            "DisplayPasskey" => {
                i.return_value(None);
                (self.ask)(Ask::Type(number()));
            }
            "DisplayPinCode" => {
                i.return_value(None);
                (self.ask)(Ask::Type(clean_name(args.child_value(1).str().unwrap_or(""))));
            }
            // the person has just asked for this very device
            "RequestAuthorization" | "AuthorizeService" => i.return_value(None),
            _ => no(i),
        }
    }
}

#[cfg(test)]
#[path = "bluez_tests.rs"]
mod tests;
