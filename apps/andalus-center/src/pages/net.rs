//! "Internet": is this PC online and how good is it, the Wi-Fi networks here, one's own other devices
//! (each with one press to its screen), what others type to reach this PC, and saved VPNs.
//!
//! What is so comes from `NetworkManager` and Tailscale; the page hears of changes and never asks
//! again and again. Networks are looked for only when the person asks, not sooner than after
//! [`SCAN_REST`], and not while a game runs. No password is read, shown or asked for here: the system's
//! own window does that. The order is fixed when the page opens: no row moves under the pointer.
use crate::engine::bg;
use crate::glance::own;
use crate::i18n::{tr, trf};
use crate::kit::*;
use crate::nm::{self, End, Fail, Join, Link, Lock, Place, Radio, Reach, Seen, Share};
use crate::remote::{self, Went};
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::link::{self, Band, Router, Signal};
use andalus_core::phone::{self, Net};
use andalus_core::reach;
use andalus_core::tailscale::{self, Device, Kind, State, Status as Tail};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// Not sooner after the last search for networks: `NetworkManager` itself waits at least this long.
const SCAN_REST: Duration = Duration::from_secs(20);
/// Tailscale and the router are asked again when the window comes back, but not sooner than this.
const AGAIN: Duration = Duration::from_secs(10);
/// So long the first networks take to come in after Wi-Fi was switched on.
const COME_IN: Duration = Duration::from_secs(8);
/// So long NetworkManager may take to find out whether a new connection has internet.
const SETTLES: Duration = Duration::from_secs(4);
/// So many devices stand open, the others are folded.
const DEVICES: usize = 6;
/// The suggestion of Tailscale, once put away (settings: `suggest.away`).
const OFFER: &str = "tailscale-page";
const HOTSPOT: &str = "kcm_mobile_hotspot";

// --------------------------------------------------------------------------------- what is so, in words

/// Its places, as the search names them, and the words they are found by.
pub const PLACES: [(&str, &str, &str); 3] = [
    ("net-wifi", "nw.wifi", "wifi wlan wireless network connect hotspot guest واي فاي شبكة لاسلكية اتصال ضيف"),
    ("net-address", "nw.address", "ip address local minecraft server join my ip عنوان اي بي الشبكة المحلية"),
    ("net-devices", "nw.devices", "tailscale rustdesk remote desktop control other pc screen anydesk teamviewer rdp سطح مكتب بعيد تحكم حاسوب آخر شاشة"),
];

/// All that is known now.
#[derive(Debug, Clone, PartialEq)]
struct Facts {
    nm: Seen,
    /// how the router answered; not asked, or silent: Unsaid
    router: Router,
    /// none: Tailscale is not installed
    tail: Option<Tail>,
    /// the network as the system's routes have it (for when `NetworkManager` is not there)
    net: Option<Net>,
    /// VPNs of other programs that are up
    foreign: Vec<String>,
    /// the firewall gives a hotspot's guests no address
    shut: bool,
    /// KDE's page for a hotspot is here
    spot: bool,
}

impl Facts {
    fn view(&self) -> Option<&nm::View> {
        if let Seen::Here(v) = &self.nm { Some(v) } else { None }
    }

    fn address(&self) -> Option<String> {
        self.view().map_or_else(|| self.net.as_ref().and_then(|n| n.address.clone()), |v| v.address.map(|a| a.to_string()))
    }
}

/// What the heading's button does.
#[derive(Debug, Clone, PartialEq)]
enum Go {
    SignIn(String),
    Help,
    /// KDE's own page for networks
    Kde,
}

#[derive(Debug, Clone, PartialEq)]
struct Head {
    title: String,
    sub: String,
    level: Option<Level>,
    go: Option<Go>,
}

fn signal(s: Signal) -> &'static str {
    tr(match s {
        Signal::Excellent => "nw.s_excellent",
        Signal::Good => "nw.s_good",
        Signal::Fair => "nw.s_fair",
        Signal::Weak => "nw.s_weak",
    })
}

/// How good it is, in a sentence or two.
fn quality(v: &nm::View, router: Router) -> String {
    let mut s: Vec<String> = vec![];
    match (&v.link, v.in_use().map(|p| Signal::of(p.strength))) {
        (Link::Cable(speed), _) => {
            s.push(tr(match router {
                Router::Quick => "nw.cable_quick",
                Router::Slow => "nw.cable_slow",
                Router::Unsaid => "nw.cable_on",
            })
            .into());
            if let Some(n) = speed.filter(|n| *n <= 100) {
                s.push(trf("nw.cable_rate", &[&ltr(&n.to_string())]));
            }
            if let Some(w) = &v.also {
                s.push(trf("nw.also", &[&own(w)]));
            }
        }
        (Link::Wifi(_), Some(q)) => {
            s.push(match (q, router) {
                (Signal::Weak, _) => tr("nw.weak").into(),
                (Signal::Fair, _) => tr("nw.fair").into(),
                (_, Router::Quick) => trf("nw.quick", &[&signal(q)]),
                (_, Router::Slow) => trf("nw.slow", &[&signal(q)]),
                (_, Router::Unsaid) => trf("nw.only", &[&signal(q)]),
            });
            if let Some(b) = v.in_use().and_then(|p| p.faster) {
                s.push(trf("nw.faster", &[&ltr(if b == Band::G6 { "6" } else { "5" })]));
            }
        }
        _ => {}
    }
    if let Some(n) = v.vpns.iter().find(|n| n.all) {
        s.push(trf("nw.through", &[&own(&n.name)]));
    }
    s.join(" ")
}

/// `new`: connected a moment ago, and NetworkManager has not looked for the internet yet.
fn head(f: &Facts, new: bool) -> Head {
    let say = |title: String, sub: String| Head { title, sub, level: None, go: None };
    let bad = |h: Head, go: Go| Head { level: Some(Level::Warn), go: Some(go), ..h };
    let v = match &f.nm {
        Seen::Here(v) => v,
        Seen::Silent => return bad(say(tr("nw.silent").into(), tr("nw.silent_d").into()), Go::Help),
        Seen::NotHere => {
            let title = tr(match &f.net {
                None => "nw.offline",
                Some(n) if n.wifi => "nw.on_wifi",
                Some(_) => "nw.on_cable",
            });
            return say(title.into(), tr("nw.other_program").into());
        }
    };
    if !v.on {
        return bad(say(tr("nw.all_off").into(), tr("nw.all_off_d").into()), Go::Kde);
    }
    if v.link == Link::None {
        return match v.radio {
            Radio::Blocked => Head { level: Some(Level::Warn), ..say(tr("nw.blocked").into(), tr("nw.blocked_d").into()) },
            Radio::Off => say(tr("nw.wifi_off").into(), tr("nw.wifi_off_d").into()),
            Radio::None if !v.socket => bad(say(tr("nw.no_card").into(), tr("nw.no_card_d").into()), Go::Help),
            Radio::None => bad(say(tr("nw.offline").into(), tr("nw.no_cable").into()), Go::Help),
            Radio::On => Head { level: Some(Level::Warn), ..say(tr("nw.offline").into(), tr(if v.places.is_empty() { "nw.none_here" } else { "nw.choose" }).into()) },
        };
    }
    // (a hidden network may have no name for us)
    let wifi = if let Link::Wifi(n) = &v.link { Some(n.as_str()).filter(|n| !n.is_empty()) } else { None };
    let named = |with: &'static str, without: &'static str| wifi.map_or_else(|| tr(without).to_string(), |n| trf(with, &[&own(n)]));
    match v.reach {
        Reach::Full => say(if matches!(v.link, Link::Cable(_)) { tr("nw.on_cable").into() } else { named("nw.on_named", "nw.on_wifi") }, quality(v, f.router)),
        Reach::Portal => {
            let h = Head { level: Some(Level::Warn), ..say(named("nw.portal", "nw.portal_cable"), tr("nw.portal_d").into()) };
            Head { go: Some(v.sign_in.clone().map_or(Go::Help, Go::SignIn)), ..h }
        }
        Reach::Limited | Reach::None if new => say(named("nw.linked", "nw.linked_cable"), tr("nw.new_d").into()),
        Reach::Limited | Reach::None => bad(say(named("nw.limited", "nw.limited_cable"), tr("nw.limited_d").into()), Go::Help),
        Reach::Unknown => say(named("nw.linked", "nw.linked_cable"), tr("nw.unknown_d").into()),
    }
}

/// For [`crate::glance::net`]. Nothing is started for it.
pub async fn short() -> Option<(String, bool)> {
    let Seen::Here(v) = nm::read().await else { return None };
    Some(in_short(&v))
}

fn in_short(v: &nm::View) -> (String, bool) {
    match (&v.link, v.reach) {
        (Link::None, _) => (tr("nw.short_off").into(), true),
        (_, Reach::Portal) => (tr("nw.short_portal").into(), true),
        (_, Reach::Limited | Reach::None) => (tr("nw.short_no").into(), true),
        (Link::Wifi(n), _) if !n.is_empty() => (own(n), false),
        (Link::Wifi(_), _) => (tr("nw.short_wifi").into(), false),
        (Link::Cable(_), _) => (tr("nw.short_cable").into(), false),
    }
}

/// How a network is, under its name.
fn state(p: &Place) -> String {
    let q = signal(Signal::of(p.strength));
    let q = trf("nw.signal", &[&q]);
    match p.lock {
        _ if p.in_use => q,
        _ if p.saved.is_some() => trf("nw.two", &[&tr("nw.saved"), &q]),
        Lock::Open => trf("nw.two", &[&q, &tr("nw.open")]),
        Lock::Company => trf("nw.two", &[&q, &tr("nw.company")]),
        Lock::Old => trf("nw.two", &[&q, &tr("nw.old")]),
        Lock::Password => trf("nw.two", &[&q, &tr("nw.locked")]),
        Lock::Veiled => trf("nw.two", &[&q, &tr("nw.veiled")]),
    }
}

fn id_of(p: &Place) -> String {
    let hex: String = p.ssid.iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}-{:?}", p.lock)
}

fn failed_in(f: Option<Fail>) -> &'static str {
    tr(match f {
        Some(Fail::Denied) => "nw.e_denied",
        Some(Fail::Gone) => "nw.e_gone",
        _ => "nw.e_other",
    })
}

/// How a try to connect ended, in the row's line. None: connected.
fn ended(e: End) -> Option<(&'static str, Level)> {
    match e {
        End::On => None,
        End::Refused => Some((tr("nw.e_refused"), Level::Warn)),
        End::Closed => Some((tr("nw.e_closed"), Level::Info)),
        End::Gone => Some((tr("nw.e_gone"), Level::Info)),
        End::Failed(f) => Some((failed_in(f), Level::Warn)),
    }
}

fn device_state(d: &Device) -> (String, Level) {
    let s = match (d.online, d.seen) {
        (true, _) => tr("nw.d_on").to_string(),
        (false, Some(t)) => trf("nw.d_seen", &[&widgets::date_in(&t.to_string())]),
        (false, None) => tr("nw.d_off").into(),
    };
    let s = d.also.as_ref().map_or(s.clone(), |a| trf("nw.two", &[&ltr(a), &s]));
    (s, if d.online { Level::Ok } else { Level::Info })
}

/// What the room says when Tailscale is there but the devices are not: and the command that helps.
fn tail_state(s: State) -> Option<(&'static str, Option<&'static str>)> {
    match s {
        State::Running | State::Unclear => None,
        State::SignedOut => Some((tr("nw.t_out"), Some("sudo tailscale up"))),
        State::Stopped => Some((tr("nw.t_stopped"), Some("sudo tailscale up"))),
        State::Starting => Some((tr("nw.t_starting"), None)),
        State::Waits => Some((tr("nw.t_waits"), None)),
        State::Off => Some((tr("nw.t_off"), Some("sudo systemctl start tailscaled"))),
    }
}

// ------------------------------------------------------------------------------------------- the page

/// What a row for a network can do, and how a try on it stands.
struct Knot {
    connect: gtk::Button,
    cancel: gtk::Button,
    more: Option<gtk::Widget>,
}

#[derive(Clone)]
enum Try {
    /// the connecting, for "Cancel" (empty: not begun yet)
    Runs(String),
    Said(&'static str, Level),
}

/// The rows that are told what is so.
struct Rooms {
    switch: gtk::Switch,
    quiet: Rc<Cell<bool>>,
    under: gtk::Label,
    list: ThingList,
    fold: Option<(Fold, ThingList)>,
    hotspot: ThingRow,
}

struct Ui {
    st: Weak<Studio>,
    status: Rc<Status>,
    page: Page,
    go: gtk::Button,
    facts: RefCell<Option<Facts>>,
    /// what the rooms on the page were built for
    built: RefCell<Option<Shape>>,
    wifi: RefCell<Option<Rooms>>,
    vpns: RefCell<Vec<(String, SwitchRow)>>,
    /// the row of the address at home, and what stands in it
    home: RefCell<Option<(FactRow, Option<String>)>>,
    share: RefCell<Option<gtk::Button>>,
    /// the connection is this one since then (without a time: since before the page opened)
    since: RefCell<Option<(Link, Option<Instant>)>>,
    /// the networks that have a row: those saved, the others
    mine: RefCell<Vec<String>>,
    others: RefCell<Vec<String>>,
    came: Cell<Option<Instant>>,
    knots: RefCell<HashMap<String, Knot>>,
    tries: RefCell<HashMap<String, Try>>,
    watch: RefCell<Option<nm::Watch>>,
    scanned: Cell<Option<Instant>>,
    /// Tailscale and the router were asked then
    asked: Cell<Option<Instant>>,
    reading: Cell<bool>,
    again: Cell<bool>,
    active: RefCell<Option<glib::SignalHandlerId>>,
    at: RefCell<Option<String>>,
}

/// Which rooms there are. As long as this is the same, only what stands in them changes.
#[derive(Debug, Clone, PartialEq)]
struct Shape {
    wifi: bool,
    may: bool,
    vpns: Vec<String>,
    foreign: Vec<String>,
    tail: Option<Tail>,
    here: bool,
}

impl Shape {
    fn of(f: &Facts) -> Shape {
        let v = f.view();
        Shape {
            wifi: v.is_some_and(|v| v.radio != Radio::None),
            may: v.is_some_and(|v| v.may),
            vpns: v.map(|v| v.vpns.iter().map(|x| x.name.clone()).collect()).unwrap_or_default(),
            // (Tailscale has its own room)
            foreign: f.foreign.iter().filter(|n| !n.starts_with("tailscale")).cloned().collect(),
            tail: f.tail.clone().filter(|t| t.state != State::Unclear),
            here: f.nm != Seen::NotHere,
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        if let (Some(st), Some(h)) = (self.st.upgrade(), self.active.take()) {
            st.win.disconnect(h);
        }
    }
}

/// `at`: the place on it that was asked for.
pub fn build(st: &Rc<Studio>, at: Option<String>) -> gtk::Widget {
    let status = status(st);
    let page = page(st, &status);
    let go = main_button("");
    go.set_visible(false);
    status.end(&go);
    page.put(&loading(4));
    let root = page.widget();
    let ui = Rc::new(Ui {
        st: Rc::downgrade(st),
        status,
        page,
        go,
        facts: RefCell::default(),
        built: RefCell::default(),
        wifi: RefCell::default(),
        vpns: RefCell::default(),
        home: RefCell::default(),
        share: RefCell::default(),
        since: RefCell::default(),
        mine: RefCell::default(),
        others: RefCell::default(),
        came: Cell::new(None),
        knots: RefCell::default(),
        tries: RefCell::default(),
        watch: RefCell::default(),
        scanned: Cell::new(None),
        asked: Cell::new(None),
        reading: Cell::new(false),
        again: Cell::new(false),
        active: RefCell::default(),
        at: RefCell::new(at),
    });
    let w = Rc::downgrade(&ui);
    ui.go.connect_clicked(move |_| {
        if let Some(u) = w.upgrade() {
            u.follow();
        }
    });
    ui.read();
    let w = Rc::downgrade(&ui);
    ui.active.replace(Some(st.win.connect_is_active_notify(move |win| {
        // (back from the sign-in page, or from the router)
        if let Some(u) = w.upgrade().filter(|u| win.is_active() && u.waits_for_internet()) {
            if let Some(st) = u.st.upgrade() {
                st.spawn(nm::check());
            }
        }
        if let Some(u) = w.upgrade().filter(|u| win.is_active() && u.asked.get().is_some_and(|t| t.elapsed() > AGAIN)) {
            u.asked.set(None);
            u.read();
        }
    })));
    let w = Rc::downgrade(&ui);
    st.spawn(async move {
        let w2 = w.clone();
        let watch = nm::watch(move || {
            if let Some(u) = w2.upgrade() {
                u.read();
            }
        })
        .await;
        if let Some(u) = w.upgrade() {
            u.watch.replace(watch);
        }
    });
    st.keep(ui);
    root
}

impl Ui {
    /// Look at what is so. Tailscale and the router only when it is their time.
    fn read(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        if self.reading.replace(true) {
            return self.again.set(true);
        }
        let w = Rc::downgrade(self);
        st.spawn(async move {
            let nm = nm::read().await;
            let Some(u) = w.upgrade() else { return };
            let old = u.facts.borrow().clone();
            let router = if let Seen::Here(v) = &nm { v.router } else { None };
            let moved = old.as_ref().is_some_and(|o| o.view().and_then(|v| v.router) != router);
            let full = u.asked.get().is_none() || moved;
            drop(u);
            let facts = match old.filter(|_| !full) {
                Some(o) => Facts { nm, ..o },
                None => {
                    let (tail, seen, shut, spot) = bg(|| (tailscale::read(), phone::read(), reach::turns_guests_away(), crate::kdepages::has(HOTSPOT))).await;
                    // (NetworkManager's own tunnels have their switch; settled now, as both were read now)
                    let own = |n: &String| matches!(&nm, Seen::Here(v) if v.tunnels.contains(n));
                    let foreign = seen.vpn.into_iter().filter(|n| !own(n)).collect();
                    let f = Facts { nm, router: Router::Unsaid, tail, net: seen.net, foreign, shut, spot };
                    // (the router's answer takes a second: the page does not wait for it)
                    if let (Some(u), Some(to)) = (w.upgrade(), router) {
                        u.ask_router(to);
                    }
                    f
                }
            };
            let Some(u) = w.upgrade() else { return };
            if full {
                u.asked.set(Some(Instant::now()));
                if facts.tail.as_ref().is_some_and(|t| t.state == State::Starting) {
                    u.soon();
                }
            }
            let facts = Facts { router: u.facts.borrow().as_ref().filter(|_| !moved).map_or(facts.router, |f| f.router), ..facts };
            u.facts.replace(Some(facts));
            u.show();
            u.reading.set(false);
            if u.again.take() {
                u.read();
            }
        });
    }

    /// Tailscale is just starting: look once more.
    fn soon(self: &Rc<Self>) {
        let w = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_secs(3), move || {
            if let Some(u) = w.upgrade().filter(|u| u.page.root.is_mapped()) {
                u.asked.set(None);
                u.read();
            }
        });
    }

    fn ask_router(self: &Rc<Self>, to: std::net::Ipv4Addr) {
        let Some(st) = self.st.upgrade() else { return };
        let w = Rc::downgrade(self);
        st.spawn(async move {
            let r = bg(move || link::router(to)).await;
            let Some(u) = w.upgrade() else { return };
            if let Some(f) = u.facts.borrow_mut().as_mut() {
                f.router = r;
            }
            u.tell();
        });
    }

    fn follow(self: &Rc<Self>) {
        let (Some(st), Some(f)) = (self.st.upgrade(), self.facts.borrow().clone()) else { return };
        match head(&f, self.is_new()).go {
            Some(Go::SignIn(u)) => {
                // (http, and from NetworkManager's own settings: nm.rs)
                if let Err(e) = gio::AppInfo::launch_default_for_uri(&u, gio::AppLaunchContext::NONE) {
                    st.toast(e.message());
                }
            }
            Some(Go::Help) => st.go_at("troubleshoot", Some("no-internet".into())),
            Some(Go::Kde) => kde(&st),
            None => {}
        }
    }

    fn show(self: &Rc<Self>) {
        let Some(f) = self.facts.borrow().clone() else { return };
        let shape = Shape::of(&f);
        self.mark_new(&f);
        if self.built.borrow().as_ref() != Some(&shape) {
            let first = self.built.replace(Some(shape)).is_none();
            self.lay(&f, first);
        }
        self.tell();
        super::phone::press(&self.page.root);
    }

    fn is_new(&self) -> bool {
        self.since.borrow().as_ref().is_some_and(|(_, t)| t.is_some_and(|t| t.elapsed() < SETTLES))
    }

    fn waits_for_internet(&self) -> bool {
        self.facts.borrow().as_ref().and_then(Facts::view).is_some_and(|v| v.link != Link::None && matches!(v.reach, Reach::Portal | Reach::Limited | Reach::None))
    }

    /// The connection became another one while the page is open: its check needs a moment.
    fn mark_new(self: &Rc<Self>, f: &Facts) {
        let Some(v) = f.view() else { return };
        let first = self.since.borrow().is_none();
        if self.since.borrow().as_ref().is_some_and(|(l, _)| l.same(&v.link)) {
            return;
        }
        self.since.replace(Some((v.link.clone(), (!first).then(Instant::now))));
        if !first {
            let w = Rc::downgrade(self);
            glib::timeout_add_local_once(SETTLES + Duration::from_millis(100), move || {
                if let Some(u) = w.upgrade() {
                    u.tell();
                }
            });
        }
    }

    /// The rooms, in their order.
    fn lay(self: &Rc<Self>, f: &Facts, first: bool) {
        let Some(st) = self.st.upgrade() else { return };
        // (what the person opened stays open)
        let open = self.wifi.borrow().as_ref().and_then(|r| r.fold.as_ref()).is_some_and(|(f, _)| f.row.is_open());
        self.page.clear();
        self.knots.borrow_mut().clear();
        self.wifi.replace(None);
        self.home.replace(None);
        self.vpns.borrow_mut().clear();
        let shape = self.built.borrow().clone();
        let Some(shape) = shape else { return };
        let mut rooms: Vec<gtk::Box> = vec![];
        if let Some(v) = f.view().filter(|_| shape.wifi) {
            rooms.push(self.wifi_room(&st, v, first));
            if let Some((f, _)) = self.wifi.borrow().as_ref().and_then(|r| r.fold.as_ref()).filter(|_| open) {
                f.open(true);
            }
        }
        rooms.push(self.address_room(&shape));
        if let Some(t) = &shape.tail {
            rooms.push(self.devices_room(&st, t));
        }
        rooms.extend(self.vpn_room(&shape));
        if shape.tail.is_none() && !st.settings.borrow().suggest.away.iter().any(|a| a == OFFER) {
            rooms.push(offer(&st));
        }
        rooms.iter().for_each(|r| self.page.put(r));
        let mut ways = vec![link_row(&st, Sign::Glyph("perf"), tr("nw.w_speed"), tr("nw.w_speed_d"), To::Page("troubleshoot", Some("network")))];
        if shape.here {
            ways.push(link_row(&st, Sign::Glyph("net"), tr("nw.w_kde"), tr("nw.w_kde_d"), To::Kde("kcm_networkmanagement")));
        }
        ways.push(link_row(&st, Sign::Glyph("tune"), tr("nw.w_proxy"), tr("nw.w_proxy_d"), To::Kde("kcm_proxy")));
        // (the last one, as it comes and goes with the cable: the others keep their places)
        self.share.replace(None);
        if shape.here {
            let r = link_row(&st, Sign::Glyph("globe"), tr("nw.w_share"), tr("nw.w_share_d"), To::Kde(HOTSPOT));
            // (a link to KDE shows itself once it knows that the page is there)
            let w = Rc::downgrade(self);
            r.connect_visible_notify(move |_| {
                if let Some(u) = w.upgrade() {
                    u.show_share();
                }
            });
            self.share.replace(Some(r.clone()));
            ways.push(r);
        }
        self.page.last(&links(tr("nw.ways"), &ways));
        if first {
            // ("net-address": the part's word, then the row's)
            if let Some(at) = self.at.take() {
                arrive_at(&self.page.root, &at);
            }
        }
    }

    /// The way to KDE's hotspot, while this PC could be one.
    fn show_share(&self) {
        let (can, shut) = self.facts.borrow().as_ref().filter(|f| f.spot).map_or((None, false), |f| (f.view().and_then(nm::View::share), f.shut));
        let r = self.share.borrow().clone();
        if let Some(r) = r {
            // (where the card has no hand free, that is said: the place stays the same)
            let says = match &can {
                Some(Share::NeedsCable) => tr("nw.w_share_cable").to_string(),
                Some(Share::Busy(n)) => trf("nw.w_share_busy", &[&own(n)]),
                _ => tr(if shut { "nw.w_share_shut" } else { "nw.w_share_d" }).into(),
            };
            link_rests(&r, &says, can != Some(Share::Can));
            r.set_visible(can.is_some());
        }
    }

    /// What stands in the rooms now.
    fn tell(self: &Rc<Self>) {
        let Some(f) = self.facts.borrow().clone() else { return };
        let h = head(&f, self.is_new());
        self.status.say(&h.title, &h.sub);
        self.status.level(h.level);
        self.go.set_visible(h.go.is_some());
        if let Some(g) = &h.go {
            self.go.set_label(tr(match g {
                Go::SignIn(_) => "nw.go_sign",
                Go::Help => "nw.go_help",
                Go::Kde => "nw.go_kde",
            }));
        }
        if let Some((r, now)) = self.home.borrow_mut().as_mut().filter(|(_, now)| *now != f.address()) {
            *now = f.address();
            r.set(now.as_deref().unwrap_or_default());
            r.copy();
            r.row.set_what(tr(if now.is_some() { "nw.a_home_d" } else { "nw.a_none" }));
        }
        self.show_share();
        let Some(v) = f.view() else { return };
        if let Some(r) = self.wifi.borrow().as_ref() {
            r.quiet.set(true);
            r.switch.set_active(v.radio == Radio::On);
            r.quiet.set(false);
            r.switch.set_sensitive(v.may && v.radio != Radio::Blocked);
            let on = v.radio == Radio::On;
            self.arrive(v);
            // the one in use has its row in front, not in the fold (also one that was joined elsewhere)
            if let Some(p) = v.in_use().map(id_of).filter(|i| !self.mine.borrow().contains(i)) {
                self.others.borrow_mut().retain(|i| *i != p);
                self.mine.borrow_mut().push(p);
            }
            self.fill(&r.list, &self.mine.borrow(), v);
            r.list.root.set_visible(on);
            if let Some((fold, l)) = &r.fold {
                fold.row.set_name(&trf("nw.others", &[&ltr(&self.others.borrow().len().to_string())]));
                self.fill(l, &self.others.borrow(), v);
                // (as a hotspot the card sees nobody else)
                fold.row.set_visible(on && !(v.hotspot.is_some() && self.others.borrow().is_empty()));
            }
            let under = match v.radio {
                _ if !v.may => tr("nw.may_not"),
                // (the switch is beside it)
                Radio::Off | Radio::Blocked => "",
                Radio::On if v.places.is_empty() && v.hotspot.is_none() => tr("nw.none_here"),
                _ => "",
            };
            // (the heading may have said it)
            let under = if under == h.sub { "" } else { under };
            r.under.set_text(under);
            r.under.set_visible(!under.is_empty());
            r.hotspot.row.set_visible(v.hotspot.is_some());
            if let Some(h) = &v.hotspot {
                r.hotspot.row.set_name(&trf("nw.hotspot", &[&own(&h.name)]));
                r.hotspot.say(tr(if f.shut { "nw.hotspot_shut" } else { "nw.hotspot_on" }), if f.shut { Level::Warn } else { Level::Ok });
                r.hotspot.row.lit(true);
            }
        }
        for (n, r) in self.vpns.borrow().iter() {
            if let Some(x) = v.vpns.iter().find(|x| x.name == *n) {
                r.set(x.on || x.busy);
                r.row.what_is(tr(if x.busy { "nw.v_busy" } else if x.all { "nw.v_all" } else if x.on { "nw.v_part" } else { "" }), Level::Info);
            }
        }
    }

    // ------------------------------------------------------------------------------------- Wi-Fi

    fn wifi_room(self: &Rc<Self>, st: &Rc<Studio>, v: &nm::View, first: bool) -> gtk::Box {
        let g = group(tr("nw.wifi"), "");
        g.root.set_widget_name("at-net-wifi");
        let (switch, quiet) = (gtk::Switch::builder().valign(gtk::Align::Center).active(v.radio == Radio::On).build(), Rc::new(Cell::new(false)));
        switch.add_css_class("sw");
        switch.update_property(&[gtk::accessible::Property::Label(tr("nw.wifi"))]);
        let (w, q) = (Rc::downgrade(self), quiet.clone());
        switch.connect_active_notify(move |s| {
            if let Some(u) = w.upgrade().filter(|_| !q.get()) {
                u.turn_wifi(s.is_active());
            }
        });
        g.beside(&switch);
        let under = label("", &["k-note"]);
        g.add_free(&under);
        // which networks have a row is settled now
        if first || self.mine.borrow().is_empty() && self.others.borrow().is_empty() {
            self.sort(v);
        }
        let hotspot = thing_row(Sign::Glyph("net"), tr("nw.wifi"), "", Level::Ok);
        let w = Rc::downgrade(self);
        hotspot.act(tr("nw.turn_off"), move || {
            if let Some(u) = w.upgrade() {
                u.stop_hotspot();
            }
        });
        g.add(&hotspot.row);
        let list = thing_list(tr("nw.wifi"));
        g.add(&list.root);
        let n = self.others.borrow().len();
        let fold = (v.radio != Radio::Blocked).then(|| {
            let f = g.fold(&trf("nw.others", &[&ltr(&n.to_string())]), "");
            let l = thing_list(tr("nw.others_l"));
            l.root.set_widget_name("at-net-others");
            f.add(&l.root);
            let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            foot.add_css_class("nw-foot");
            let look = quiet_button(tr("nw.look"));
            let w = Rc::downgrade(self);
            look.connect_clicked(move |b| {
                if let Some(u) = w.upgrade() {
                    u.look_again(b);
                }
            });
            let hidden = quiet_button(tr("nw.hidden"));
            let s = Rc::downgrade(st);
            hidden.connect_clicked(move |_| {
                if let Some(st) = s.upgrade() {
                    kde(&st);
                }
            });
            foot.append(&look);
            foot.append(&hidden);
            f.add(&foot);
            // not connected and nothing saved here: these are what one came for
            if v.link == Link::None && self.mine.borrow().is_empty() {
                f.open(true);
            }
            (f, l)
        });
        self.wifi.replace(Some(Rooms { switch, quiet, under, list, fold, hotspot }));
        g.root
    }

    fn sort(&self, v: &nm::View) {
        let (mine, others): (Vec<&Place>, Vec<&Place>) = v.places.iter().partition(|p| p.in_use || p.saved.is_some());
        self.mine.replace(mine.into_iter().map(id_of).collect());
        self.others.replace(others.into_iter().map(id_of).collect());
    }

    /// Wi-Fi was just switched on, or nothing was seen at first: the networks come in one after the
    /// other. Those of the first moments get a row at the end; later ones wait for "Look again".
    fn arrive(&self, v: &nm::View) {
        if v.places.is_empty() {
            return;
        }
        if self.mine.borrow().is_empty() && self.others.borrow().is_empty() {
            self.came.set(Some(Instant::now()));
            return self.sort(v);
        }
        if self.came.get().is_some_and(|t| t.elapsed() < COME_IN) {
            for p in &v.places {
                let id = id_of(p);
                if !self.mine.borrow().contains(&id) && !self.others.borrow().contains(&id) {
                    if p.saved.is_some() { &self.mine } else { &self.others }.borrow_mut().push(id);
                }
            }
        }
    }

    /// The rows of `ids`. One whose network went away stays, dimmed, until the person looks again.
    fn fill(self: &Rc<Self>, l: &ThingList, ids: &[String], v: &nm::View) {
        let now: Vec<(String, Option<Place>)> = ids.iter().map(|i| (i.clone(), v.places.iter().find(|p| id_of(p) == *i).cloned())).filter(|(i, p)| p.is_some() || l.get(i).is_some()).collect();
        // (what was said of the last try is over once it went away: it may come back)
        self.tries.borrow_mut().retain(|i, t| !matches!(t, Try::Said(..)) || !now.iter().any(|(id, p)| id == i && p.is_none()));
        l.renew(&now, |id, p| self.row(id, p.as_ref(), v.may), |r, p| self.say(r, p.as_ref()));
    }

    fn row(self: &Rc<Self>, id: &str, p: Option<&Place>, may: bool) -> ThingRow {
        // (a name from the air is text and nothing else: a label of ours reads no markup)
        let name = p.map(|p| own(&p.name)).unwrap_or_default();
        let r = thing_row(Sign::Glyph("net"), &name, "", Level::Info);
        if !may {
            return r;
        }
        let known = p.is_some_and(|p| p.saved.is_some());
        let (w, i) = (Rc::downgrade(self), id.to_string());
        let connect = r.act(tr(if known { "nw.connect" } else { "nw.connect_new" }), move || {
            if let Some(u) = w.upgrade() {
                u.join(&i);
            }
        });
        let (w, i) = (Rc::downgrade(self), id.to_string());
        let cancel = r.act(tr("common.cancel"), move || {
            if let Some(u) = w.upgrade() {
                u.cancel(&i);
            }
        });
        let w = Rc::downgrade(self);
        r.more(&[("guest", tr("nw.guest"), false), ("leave", tr("nw.leave"), false)], move |what| {
            if let Some(u) = w.upgrade() {
                if what == "leave" { u.leave() } else { u.guest() }
            }
        });
        let more = cancel.parent().and_then(|p| p.last_child());
        self.knots.borrow_mut().insert(id.into(), Knot { connect, cancel, more });
        r
    }

    fn say(&self, r: &ThingRow, p: Option<&Place>) {
        let Some(p) = p else {
            r.current(false);
            return r.row.why_not(Some(tr("nw.e_gone")));
        };
        r.row.why_not(None);
        let id = id_of(p);
        let t = self.tries.borrow().get(&id).cloned();
        r.current(p.in_use);
        match &t {
            _ if p.in_use => r.say(&state(p), Level::Info),
            Some(Try::Runs(_)) => r.say(tr(if p.saved.is_some() || p.lock == Lock::Open || p.lock == Lock::Veiled { "nw.joining" } else { "nw.joining_new" }), Level::Info),
            Some(Try::Said(s, l)) => r.say(s, *l),
            None if p.busy => r.say(tr("nw.joining"), Level::Info),
            None => r.say(&state(p), Level::Info),
        }
        if let Some(k) = self.knots.borrow().get(&id) {
            let runs = !p.in_use && matches!(t, Some(Try::Runs(_)));
            k.connect.set_visible(!p.in_use && !runs);
            k.cancel.set_visible(runs);
            if let Some(m) = &k.more {
                m.set_visible(p.in_use);
            }
        }
    }

    fn place(&self, id: &str) -> Option<Place> {
        self.facts.borrow().as_ref()?.view()?.places.iter().find(|p| id_of(p) == id).cloned()
    }

    fn join(self: &Rc<Self>, id: &str) {
        let (Some(st), Some(p)) = (self.st.upgrade(), self.place(id)) else { return };
        if p.saved.is_none() && matches!(p.lock, Lock::Company | Lock::Old) {
            return kde(&st);
        }
        // (one after the other: a second one ends the first)
        self.tries.borrow_mut().retain(|_, t| !matches!(t, Try::Said(..)));
        self.tries.borrow_mut().insert(id.into(), Try::Runs(String::new()));
        self.tell();
        let (w, id) = (Rc::downgrade(self), id.to_string());
        st.spawn(async move {
            let e = match Join::start(&p).await {
                Err(f) => End::Failed(Some(f)),
                Ok(j) => {
                    if let Some(u) = w.upgrade() {
                        u.tries.borrow_mut().insert(id.clone(), Try::Runs(j.active()));
                    }
                    j.end().await
                }
            };
            let Some(u) = w.upgrade() else { return };
            match ended(e) {
                Some((s, l)) => u.tries.borrow_mut().insert(id, Try::Said(s, l)),
                None => u.tries.borrow_mut().remove(&id),
            };
            u.tell();
            u.read();
        });
    }

    fn cancel(self: &Rc<Self>, id: &str) {
        let Some(Try::Runs(a)) = self.tries.borrow().get(id).cloned() else { return };
        self.act(async move { if a.is_empty() { Ok(()) } else { nm::cancel(&a).await } });
    }

    fn leave(self: &Rc<Self>) {
        let p = self.facts.borrow().as_ref().and_then(|f| f.view()?.in_use().cloned());
        if let Some(p) = p {
            self.act(async move { nm::leave(&p).await });
        }
    }

    fn turn_wifi(self: &Rc<Self>, on: bool) {
        if on {
            // (they are all gone from sight anyway)
            self.mine.borrow_mut().clear();
            self.others.borrow_mut().clear();
        }
        self.tries.borrow_mut().retain(|_, t| !matches!(t, Try::Said(..)));
        self.act(async move { nm::set_wifi(on).await });
    }

    fn stop_hotspot(self: &Rc<Self>) {
        let h = self.facts.borrow().as_ref().and_then(|f| f.view()?.hotspot.clone());
        if let Some(h) = h {
            self.act(async move { h.stop().await });
        }
    }

    /// Do it, then show what is so; a failure is said.
    fn act(self: &Rc<Self>, f: impl std::future::Future<Output = Result<(), Fail>> + 'static) {
        let Some(st) = self.st.upgrade() else { return };
        let (w, s) = (Rc::downgrade(self), self.st.clone());
        st.spawn(async move {
            let r = f.await;
            if let (Some(st), Err(e)) = (s.upgrade(), r) {
                st.toast(failed_in(Some(e)));
            }
            if let Some(u) = w.upgrade() {
                u.read();
            }
        });
    }

    /// The code for a guest holds the password: the desktop's own network list shows it, not we.
    fn guest(&self) {
        let (Some(st), Some(p)) = (self.st.upgrade(), self.facts.borrow().as_ref().and_then(|f| f.view()?.in_use().cloned())) else { return };
        let d = adw::AlertDialog::new(Some(tr("nw.guest_t")), Some(&trf("nw.guest_d", &[&own(&p.name)])));
        d.add_response("close", tr("common.close"));
        d.set_close_response("close");
        d.present(Some(&st.host));
    }

    fn look_again(self: &Rc<Self>, b: &gtk::Button) {
        let (Some(st), Some(v)) = (self.st.upgrade(), self.facts.borrow().as_ref().and_then(|f| f.view().cloned())) else { return };
        b.set_sensitive(false);
        b.set_label(tr("nw.looking"));
        let rests = self.scanned.get().is_some_and(|t| t.elapsed() < SCAN_REST);
        let (w, b) = (Rc::downgrade(self), b.downgrade());
        st.spawn(async move {
            let game = bg(|| link::game_runs(std::path::Path::new("/proc"))).await;
            if !game && !rests && nm::scan(&v).await.is_ok() {
                if let Some(u) = w.upgrade() {
                    u.scanned.set(Some(Instant::now()));
                }
                glib::timeout_future(Duration::from_secs(4)).await;
            }
            let seen = nm::read().await;
            if let Some(b) = b.upgrade() {
                b.set_sensitive(true);
                b.set_label(tr("nw.look"));
            }
            let Some(u) = w.upgrade() else { return };
            if let (true, Some(st)) = (game, u.st.upgrade()) {
                st.toast(tr("nw.look_game"));
            }
            if let Some(f) = u.facts.borrow_mut().as_mut() {
                f.nm = seen;
            }
            u.sort_anew();
        });
    }

    /// The person asked: now rows may come, go and change places.
    fn sort_anew(self: &Rc<Self>) {
        let v = self.facts.borrow().as_ref().and_then(|f| f.view().cloned());
        let Some(v) = v else { return };
        self.sort(&v);
        self.tries.borrow_mut().retain(|_, t| matches!(t, Try::Runs(_)));
        if let Some(r) = self.wifi.borrow().as_ref() {
            self.knots.borrow_mut().clear();
            r.list.renew::<()>(&[], |_, ()| unreachable!(), |_, ()| {});
            if let Some((f, l)) = &r.fold {
                l.renew::<()>(&[], |_, ()| unreachable!(), |_, ()| {});
                f.row.set_name(&trf("nw.others", &[&ltr(&self.others.borrow().len().to_string())]));
            }
        }
        self.tell();
    }

    // -------------------------------------------------------------------------- one's other devices

    fn devices_room(self: &Rc<Self>, st: &Rc<Studio>, t: &Tail) -> gtk::Box {
        let g = group(tr("nw.devices"), tr("nw.devices_d"));
        g.root.set_widget_name("at-net-devices");
        if let Some((says, cmd)) = tail_state(t.state) {
            g.add(&Row::new(Sign::Glyph("info"), says, ""));
            if let Some(c) = cmd {
                let f = fact_row(tr("nw.t_cmd"), c);
                f.copy();
                g.add(&f.row);
            }
            return g.root;
        }
        if t.others.is_empty() {
            g.add(&Row::new(Sign::Glyph("info"), tr("nw.t_alone"), tr("nw.t_alone_d")));
            return g.root;
        }
        if let Some(d) = t.others.iter().find(|d| d.exit) {
            g.add(&Row::new(Sign::Glyph("globe"), &trf("nw.t_exit", &[&own(&d.name)]), ""));
        }
        let rd = remote::here();
        let (open, rest) = t.others.split_at(t.others.len().min(DEVICES));
        for d in open {
            g.add(&self.device(d, rd).row);
        }
        if !rest.is_empty() {
            let f = g.fold(&trf("nw.d_more", &[&ltr(&rest.len().to_string())]), "");
            for d in rest {
                f.add(&self.device(d, rd).row);
            }
        }
        if t.others.iter().any(|d| d.kind.desk()) {
            if rd {
                let f = g.fold(tr("nw.once"), "");
                let f = super::phone::inside(&f, "at-net-once");
                for (i, k) in ["nw.once_1", "nw.once_2", "nw.once_3", "nw.once_4"].into_iter().enumerate() {
                    f.append(&label(&trf("nw.step", &[&ltr(&(i + 1).to_string()), &tr(k)]), &["nw-step"]));
                }
                f.append(&label(tr("nw.once_no"), &["nw-step", "ph-say"]));
            } else {
                g.add(&link_row(st, Sign::Glyph("down"), tr("nw.rd_get"), tr("nw.rd_get_d"), To::Page("center-apps", Some("rustdesk"))));
            }
        }
        g.root
    }

    fn device(self: &Rc<Self>, d: &Device, rd: bool) -> ThingRow {
        let (says, l) = device_state(d);
        let r = thing_row(Sign::Glyph(if d.kind == Kind::Hand { "phone" } else { "dev" }), &own(&d.name), &says, l);
        r.row.lit(d.online);
        r.row.tech(&d.address.to_string());
        if rd && d.online && d.kind.desk() {
            let (to, w, me) = (d.address, self.st.clone(), r.row.downgrade());
            let b = r.act(tr("nw.rd"), move || {
                let (Some(st), Some(row)) = (w.upgrade(), me.upgrade()) else { return };
                row.clipboard().set_text(&to.to_string());
                row.busy(true);
                row.what_is(tr("nw.rd_opening"), Level::Info);
                let (me, says) = (me.clone(), says.clone());
                st.spawn(async move {
                    let went = remote::show(to).await;
                    let Some(row) = me.upgrade() else { return };
                    row.busy(false);
                    match went {
                        Went::Over => row.what_is(&says, Level::Ok),
                        Went::ByHand | Went::Not => row.what_is(tr("nw.rd_hand"), Level::Info),
                    }
                });
            });
            b.set_tooltip_text(Some(tr("nw.rd_d")));
        }
        // (before the button: the button stands where the others' do)
        r.row.beside(&copy_button(&trf("nw.d_address", &[&own(&d.name)]), &d.address.to_string()));
        r
    }

    // ----------------------------------------------------------------------- what others type; VPN

    fn address_room(&self, shape: &Shape) -> gtk::Box {
        let me = shape.tail.as_ref().and_then(|t| t.me);
        let g = group(tr("nw.address"), tr("nw.address_d"));
        g.root.set_widget_name("at-net-address");
        if let Some(a) = me {
            let r = fact_row(tr("nw.a_any"), &a.to_string());
            r.row.set_what(tr("nw.a_any_d"));
            r.copy();
            g.add(&r.row.clone().at("net-address"));
        }
        // (`tell` puts the address in)
        let r = fact_row(tr("nw.a_home"), "");
        r.row.set_what(tr("nw.a_none"));
        r.copy();
        g.add(&if me.is_none() { r.row.clone().at("net-address") } else { r.row.clone() });
        self.home.replace(Some((r, None)));
        g.root
    }

    fn vpn_room(self: &Rc<Self>, shape: &Shape) -> Option<gtk::Box> {
        if shape.vpns.is_empty() && shape.foreign.is_empty() {
            return None;
        }
        let g = group(tr("nw.vpn"), "");
        for n in &shape.vpns {
            let r = switch_row(Sign::Glyph("lock"), &own(n), "", false);
            if shape.may {
                let (w, n) = (Rc::downgrade(self), n.clone());
                r.on_change(move |on| {
                    let Some(u) = w.upgrade() else { return };
                    let v = u.facts.borrow().as_ref().and_then(|f| f.view()?.vpns.iter().find(|v| v.name == n).cloned());
                    if let Some(v) = v {
                        u.act(async move { v.turn(on).await });
                    }
                });
            } else {
                r.row.why_not(Some(tr("nw.may_not")));
            }
            g.add(&r.row);
            self.vpns.borrow_mut().push((n.clone(), r));
        }
        for n in &shape.foreign {
            let r = Row::new(Sign::Glyph("lock"), &own(n), tr("nw.v_foreign"));
            r.lit(true);
            r.state(tr("kit.on"), Level::Ok);
            g.add(&r);
        }
        Some(g.root)
    }
}

/// KDE's own page for networks (it asks for passwords in its own window).
fn kde(st: &Rc<Studio>) {
    if glib::find_program_in_path("systemsettings").is_some() {
        widgets::launch_with(st, "systemsettings", &["kcm_networkmanagement"]);
    } else {
        st.toast(tr("nw.no_kde"));
    }
}

/// Tailscale, for who does not have it: said once, put away for good with one press.
fn offer(st: &Rc<Studio>) -> gtk::Box {
    let g = group(tr("nw.offer"), "");
    let r = Row::new(Sign::Glyph("both"), tr("nw.offer_n"), tr("nw.offer_d"));
    g.add(&r);
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    foot.add_css_class("nw-foot");
    let see = small_button(tr("nw.offer_go"));
    let w = Rc::downgrade(st);
    see.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go_at("center-apps", Some("tailscale".into()));
        }
    });
    let no = quiet_button(tr("nw.offer_no"));
    let (w, me) = (Rc::downgrade(st), g.root.downgrade());
    no.connect_clicked(move |_| {
        if let (Some(st), Some(g)) = (w.upgrade(), me.upgrade()) {
            st.settings.borrow_mut().suggest.put_away(OFFER);
            st.settings.borrow().save();
            g.set_visible(false);
        }
    });
    foot.append(&see);
    foot.append(&no);
    g.add(&foot);
    g.root
}
