//! My devices (a tab of Devices): what is plugged in or paired, each as a card, and beside them what
//! there is to say about the chosen one: how it is connected, its battery, and the one app of our
//! catalogue made for it. Everything is read (andalus_core::gear has the rules); the only button that
//! changes anything leads to the usual review.
//!
//! While the page is looked at, a list the kernel keeps in memory is compared every two seconds, and
//! everything is read anew when it changed, else every ten seconds for the batteries. While it is not
//! looked at, nothing is read.
use super::home::{heading, room, short};
use super::part::way;
use crate::court::{Areas, Basin, Plan, Track, GAP};
use crate::engine::{self, Ctx};
use crate::glyph::Glyph;
use crate::i18n::{app_name, is_arabic, percent, tr, trf};
use crate::shelf::Shelf;
use crate::studio::Studio;
use crate::theme::Width;
use crate::widgets::{self, label, ltr};
use crate::kdepages;
use adw::prelude::*;
use andalus_core::catalog::App;
use andalus_core::gear::{self, Battery, Can, Charge, Device, Fit, Kind, Left, Level, Link, Power};
use andalus_core::live;
use andalus_core::profile::Profile;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// How often is asked whether something was plugged in, and how often the batteries are read.
const LOOK: Duration = Duration::from_secs(2);
const BATTERY: Duration = Duration::from_secs(10);

/// c: the devices, r: the chosen one.
fn plan(w: Width) -> &'static Plan {
    use Track::{Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0), Rem(20.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(26.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(32.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide | Width::Widest => &W,
    }
}

// ------------------------------------------------------------------------------------- UPower

/// The batteries UPower knows. Its answer lies ready there: no device is asked for it. Without
/// UPower: none, and the kernel's own files count.
async fn upower() -> Vec<Power> {
    let root = live::root();
    if root != Path::new("/") {
        return gear::fake_power(&root);
    }
    const NAME: &str = "org.freedesktop.UPower";
    let Ok(bus) = gio::bus_get_future(gio::BusType::System).await else { return vec![] };
    let ask = |path: String, iface: &'static str, method: &'static str, args: Option<glib::Variant>| {
        let bus = bus.clone();
        async move { bus.call_future(Some(NAME), &path, iface, method, args.as_ref(), None, gio::DBusCallFlags::NONE, 3000).await.ok() }
    };
    let Some(list) = ask("/org/freedesktop/UPower".into(), NAME, "EnumerateDevices", None).await else { return vec![] };
    let mut v = vec![];
    for path in list.try_child_value(0).iter().flat_map(|l| l.iter().filter_map(|o| o.str().map(String::from)).collect::<Vec<_>>()) {
        let args = Some(("org.freedesktop.UPower.Device",).to_variant());
        let Some(all) = ask(path, "org.freedesktop.DBus.Properties", "GetAll", args).await.and_then(|r| r.try_child_value(0)) else { continue };
        // (the serial number is among them and stays there)
        let d = glib::VariantDict::new(Some(&all));
        let num = |k: &str| d.lookup::<u32>(k).ok().flatten().unwrap_or(0);
        let text = |k: &str| d.lookup::<String>(k).ok().flatten().unwrap_or_default();
        v.push(Power {
            path: text("NativePath"),
            kind: num("Type"),
            model: text("Model"),
            percent: d.lookup("Percentage").ok().flatten().unwrap_or(0.0),
            level: num("BatteryLevel"),
            state: num("State"),
            present: d.lookup("IsPresent").ok().flatten().unwrap_or(false),
        });
    }
    v
}

/// None: this system does not let us see the list.
pub async fn read() -> Option<Vec<Device>> {
    let power = upower().await;
    engine::bg(move || {
        let root = live::root();
        root.join("proc/bus/input/devices").exists().then(|| gear::read(&root, &power))
    })
    .await
}

// ------------------------------------------------------------------------------------- words

fn kind_name(k: Kind) -> &'static str {
    tr(match k {
        Kind::Mouse => "gr.k_mouse",
        Kind::Keyboard => "gr.k_keyboard",
        Kind::Combo => "gr.k_combo",
        Kind::Touchpad => "gr.k_touchpad",
        Kind::Headset => "gr.k_headset",
        Kind::Sound => "gr.k_sound",
        Kind::Controller => "gr.k_controller",
        Kind::Tablet => "gr.k_tablet",
        Kind::Receiver => "gr.k_receiver",
    })
}

fn picture(k: Kind) -> &'static str {
    match k {
        Kind::Mouse => "mouse",
        Kind::Keyboard => "keys",
        Kind::Combo => "both",
        Kind::Touchpad => "touch",
        Kind::Headset => "headset",
        Kind::Sound => "speaker",
        Kind::Controller => "game",
        Kind::Tablet => "pen",
        Kind::Receiver => "stick",
    }
}

/// In a word, and in a sentence.
fn link_name(l: Link) -> (&'static str, &'static str) {
    let (a, b) = match l {
        Link::Cable => ("gr.l_cable", "gr.l_cable_d"),
        Link::Receiver => ("gr.l_receiver", "gr.l_receiver_d"),
        Link::Bluetooth => ("gr.l_bluetooth", "gr.l_bluetooth_d"),
        Link::Usb => ("gr.l_usb", "gr.l_usb_d"),
        Link::Ps2 => ("gr.l_ps2", "gr.l_ps2_d"),
        Link::Inside => ("gr.l_inside", "gr.l_inside_d"),
    };
    (tr(a), tr(b))
}

/// Its own name (Latin letters stay in their order), or what it is.
pub fn name(d: &Device) -> String {
    if d.name.is_empty() { kind_name(d.kind).into() } else { ltr(&d.name) }
}

/// What it is and how it is connected, in one line; without what the name says already.
fn what(d: &Device) -> String {
    let link = link_name(d.link).0;
    match d.kind {
        _ if d.name.is_empty() => link.into(),
        _ => format!("{} · {link}", kind_name(d.kind)),
    }
}

/// How full in words, how full in water, and what it does now.
fn battery(b: Battery) -> (String, Option<f64>, &'static str) {
    let Battery::Has { left, charge } = b else { return (tr("gr.b_away").into(), None, tr("gr.b_away_d")) };
    let (word, full) = match left {
        Left::Percent(p) => (percent(p.into()), f64::from(p) / 100.0),
        Left::Level(l) => {
            let (k, f) = match l {
                Level::Critical => ("gr.b_critical", 0.05),
                Level::Low => ("gr.b_low", 0.15),
                Level::Normal => ("gr.b_normal", 0.5),
                Level::High => ("gr.b_high", 0.8),
                Level::Full => ("gr.b_full", 1.0),
            };
            (tr(k).to_string(), f)
        }
    };
    let now = match charge {
        Charge::Charging => tr("gr.b_charging"),
        // (not said twice)
        Charge::Full if left != Left::Level(Level::Full) => tr("gr.b_full"),
        Charge::Discharging => tr("gr.b_in_use"),
        Charge::Full | Charge::Unknown => "",
    };
    (word, Some(full), now)
}

/// The battery in the card's one line.
pub fn battery_line(b: Battery) -> String {
    let (word, _, now) = battery(b);
    if matches!(b, Battery::Has { charge: Charge::Charging, .. }) { format!("{word} · {now}") } else { word }
}

/// What an app does for a device. A test keeps this and the lists together.
fn can(f: &Fit) -> Option<&'static str> {
    Some(match f.can.as_slice() {
        [Can::Buttons, Can::Speed] => tr("gr.c_mouse"),
        [Can::Voice, Can::Battery] => tr("gr.c_voice_battery"),
        [Can::Voice] => tr("gr.c_voice"),
        [Can::Battery] => tr("gr.c_battery"),
        [Can::Lights] => tr("gr.c_lights"),
        [Can::Battery, Can::Settings] => tr("gr.c_settings"),
        [Can::Settings] => tr("gr.c_driver"),
        [Can::Buttons, Can::Lights] => tr("gr.c_keys_lights"),
        [Can::Keys] => tr("gr.c_keys"),
        _ => return None,
    })
}

/// All of a card in one sentence, for a screen reader and the tooltip.
fn said(d: &Device) -> String {
    let mut v = vec![name(d), what(d)];
    v.extend(d.battery.map(|b| format!("{}: {}", tr("gr.battery"), battery_line(b))));
    v.join(if is_arabic() { "، " } else { ", " })
}

// ------------------------------------------------------------------------------------- the page

struct Card {
    button: gtk::ToggleButton,
    battery: gtk::Label,
}

impl Card {
    fn set(&self, d: &Device) {
        self.battery.set_text(&d.battery.map(battery_line).unwrap_or_default());
        let words = said(d);
        self.button.set_tooltip_text(Some(&words));
        self.button.update_property(&[gtk::accessible::Property::Label(&words)]);
    }
}

/// The battery's part of the room, which follows the battery without the rest being built anew.
struct Tank {
    basin: Basin,
    word: gtk::Label,
    now: gtk::Label,
}

impl Tank {
    fn set(&self, b: Battery) {
        let (word, full, now) = battery(b);
        self.basin.set_visible(full.is_some());
        self.basin.set(full);
        self.word.set_text(&word);
        self.now.set_text(now);
        self.now.set_visible(!now.is_empty());
    }
}

struct Page {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    root: gtk::Box,
    room: gtk::Box,
    shelf: Shelf,
    list: RefCell<Vec<Device>>,
    cards: RefCell<Vec<Card>>,
    /// the key of the device whose room is shown
    chosen: RefCell<String>,
    cell: RefCell<Option<Tank>>,
    /// pages of KDE's settings that are here
    kde: RefCell<Vec<&'static str>>,
    print: Cell<u64>,
    read: Cell<Option<Instant>>,
    /// the state that is shown instead of devices
    empty: Cell<bool>,
}

/// The same devices, whatever their batteries say?
fn same(a: &[Device], b: &[Device]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.like(b) && a.battery.is_some() == b.battery.is_some())
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    st.fill_when_ready(&holder, |st, ctx, holder| {
        let spin = widgets::spinner_box(tr("common.looking"));
        spin.add_css_class("pg");
        holder.append(&spin);
        let p = Rc::new(Page {
            st: Rc::downgrade(st),
            ctx: ctx.clone(),
            root: holder.clone(),
            room: room(),
            shelf: Shelf::new(15.0, 11.0),
            list: RefCell::default(),
            cards: RefCell::default(),
            chosen: RefCell::default(),
            cell: RefCell::default(),
            kde: RefCell::default(),
            print: Cell::new(0),
            read: Cell::new(None),
            empty: Cell::new(false),
        });
        p.room.set_valign(gtk::Align::Start);
        p.room.add_css_class("gr-room");
        p.shelf.set_gaps(0.9, 0.9);
        st.keep(p.clone());
        let w = Rc::downgrade(&p);
        st.spawn(async move {
            let print = engine::bg(|| gear::print(&live::root())).await;
            let list = read().await;
            let kde = engine::bg(|| kdepages::here().into_iter().map(|(p, _)| p.id).collect()).await;
            if let Some(p) = w.upgrade() {
                p.kde.replace(kde);
                p.print.set(print);
                p.read.set(Some(Instant::now()));
                p.show(list);
                // (pictures and tests: ANDALUS_CENTER_GEAR=2 presses the third card, 2! the app's button too)
                if let Some(b) = std::env::var("ANDALUS_CENTER_GEAR").ok().and_then(|n| p.cards.borrow().get(n.trim_end_matches('!').parse::<usize>().ok()?).map(|c| (c.button.clone(), n.ends_with('!')))) {
                    b.0.set_active(true);
                    let app = p.room.last_child().and_downcast::<gtk::Button>().filter(|_| b.1);
                    app.inspect(|a| a.emit_clicked());
                }
                // (not one of the window's tasks: it goes on as long as the page is there)
                glib::spawn_future_local(follow(w));
            }
        });
    });
    holder.upcast()
}

/// Look again, only while somebody looks at the page.
async fn follow(page: Weak<Page>) {
    loop {
        glib::timeout_future(LOOK).await;
        let Some(p) = page.upgrade() else { return };
        if !p.root.is_mapped() || p.root.root().and_downcast::<gtk::Window>().is_none_or(|w| w.is_suspended()) {
            continue;
        }
        let due = p.read.get().is_none_or(|t| t.elapsed() >= BATTERY);
        let was = p.print.get();
        drop(p);
        let print = engine::bg(|| gear::print(&live::root())).await;
        if !due && print == was {
            continue;
        }
        let list = read().await;
        let Some(p) = page.upgrade() else { return };
        p.print.set(print);
        p.read.set(Some(Instant::now()));
        p.show(list);
    }
}

impl Page {
    fn show(self: &Rc<Self>, list: Option<Vec<Device>>) {
        let Some(list) = list else { return self.nothing("gr.unread", "gr.unread_d") };
        if list.is_empty() {
            self.list.take();
            return self.nothing("gr.none", "gr.none_d");
        }
        if !self.empty.get() && !self.cards.borrow().is_empty() && same(&self.list.borrow(), &list) {
            // only the batteries
            self.cards.borrow().iter().zip(&list).for_each(|(c, d)| c.set(d));
            if let (Some(c), Some(b)) = (self.cell.borrow().as_ref(), list.iter().find(|d| d.key == *self.chosen.borrow()).and_then(|d| d.battery)) {
                c.set(b);
            }
            self.list.replace(list);
            return;
        }
        // (the keyboard stays where it was, on the card or in the room beside it)
        let held = self.shelf.focus_child().is_some() || self.room.focus_child().is_some();
        if !list.iter().any(|d| d.key == *self.chosen.borrow()) {
            self.chosen.replace(list[0].key.clone());
        }
        self.list.replace(list);
        self.fill();
        self.tell();
        if self.shelf.root().is_none() {
            let page = Areas::new(GAP, plan);
            page.add_css_class("dev-body");
            let court = gtk::Box::new(gtk::Orientation::Vertical, 0);
            court.append(&self.shelf);
            court.append(&self.pair());
            page.put("c", &court);
            page.put("r", &self.room);
            let sc = super::scrolls(&page);
            sc.set_vexpand(true);
            widgets::clear(&self.root);
            self.root.append(&sc);
        }
        self.empty.set(false);
        if held {
            if let Some(c) = self.cards.borrow().iter().find(|c| c.button.is_active()) {
                c.button.grab_focus();
            }
        }
    }

    /// One card for each device.
    fn fill(self: &Rc<Self>) {
        self.shelf.clear();
        self.cards.take();
        let mut first: Option<gtk::ToggleButton> = None;
        for d in self.list.borrow().iter() {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
            b.append(&Glyph::new(picture(d.kind), 46));
            let n = short(&name(d), "gr-name");
            n.set_tooltip_text(None);
            let w = short(&what(d), "gr-what");
            w.set_tooltip_text(None);
            let battery = short("", "gr-what");
            battery.set_tooltip_text(None);
            for l in [&n, &w, &battery] {
                l.set_xalign(0.5);
                b.append(l);
            }
            let button = gtk::ToggleButton::builder().child(&b).build();
            button.add_css_class("scr");
            button.add_css_class("gr-card");
            button.set_group(first.as_ref());
            first.get_or_insert_with(|| button.clone());
            button.set_active(d.key == *self.chosen.borrow());
            let (p, key) = (Rc::downgrade(self), d.key.clone());
            button.connect_toggled(move |b| {
                if let Some(p) = p.upgrade().filter(|_| b.is_active()) {
                    p.chosen.replace(key.clone());
                    p.tell();
                }
            });
            self.shelf.put(&button);
            let c = Card { button, battery };
            c.set(d);
            self.cards.borrow_mut().push(c);
        }
    }

    /// The way to KDE's page where Bluetooth devices are paired.
    fn pair(&self) -> gtk::Box {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("wall-foot");
        b.add_css_class("gr-pair");
        if self.kde.borrow().contains(&"kcm_bluetooth") {
            let l = gtk::Button::with_label(tr("gr.pair"));
            l.add_css_class("flat");
            l.add_css_class("more-link");
            l.set_halign(gtk::Align::Start);
            l.set_tooltip_text(Some(tr("gr.in_kde")));
            let st = self.st.clone();
            l.connect_clicked(move |_| {
                if let Some(st) = st.upgrade() {
                    kdepages::open(&st, "kcm_bluetooth");
                }
            });
            b.append(&l);
        }
        b
    }

    fn nothing(&self, title: &'static str, text: &'static str) {
        if self.empty.replace(true) {
            return;
        }
        widgets::clear(&self.root);
        self.shelf.clear();
        self.cards.take();
        self.cell.take();
        // (they are used again when something is plugged in)
        for w in [self.shelf.upcast_ref::<gtk::Widget>(), self.room.upcast_ref()] {
            if w.parent().is_some() {
                w.unparent();
            }
        }
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("pg");
        let r = room();
        r.set_valign(gtk::Align::Start);
        r.append(&heading(tr(title)));
        r.append(&label(tr(text), &["basket-sub"]));
        b.append(&r);
        b.append(&self.pair());
        self.root.append(&b);
    }

    /// The room beside the cards: everything about the chosen device.
    fn tell(&self) {
        let (r, Some(st)) = (&self.room, self.st.upgrade()) else { return };
        let list = self.list.borrow();
        let Some(d) = list.iter().find(|d| d.key == *self.chosen.borrow()) else { return };
        widgets::clear(r);
        self.cell.take();
        r.append(&heading(&name(d)));
        if !d.name.is_empty() {
            r.append(&label(kind_name(d.kind), &["need-sub"]));
        }

        if let Some(b) = d.battery {
            let part = heading(tr("gr.battery"));
            part.add_css_class("gr-part");
            r.append(&part);
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            line.add_css_class("gr-cell");
            let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
            words.set_valign(gtk::Align::Center);
            words.set_hexpand(true);
            let c = Tank { basin: Basin::new(tr("gr.battery")), word: label("", &["val-w"]), now: label("", &["val-k"]) };
            words.append(&c.word);
            words.append(&c.now);
            line.append(&c.basin);
            line.append(&words);
            r.append(&line);
            c.set(b);
            self.cell.replace(Some(c));
        }

        let part = heading(tr("gr.link"));
        part.add_css_class("gr-part");
        r.append(&part);
        r.append(&label(link_name(d.link).1, &["know-d"]));
        if d.battery.is_none() && matches!(d.link, Link::Receiver | Link::Bluetooth) && d.kind != Kind::Receiver {
            r.append(&label(tr("gr.b_silent"), &["know-d"]));
        }

        let fit = gear::table().app(d).and_then(|f| Some((f, self.ctx.cat.app(&f.app)?, can(f)?)));
        let part = heading(tr(if fit.is_some() { "gr.app" } else { "gr.works" }));
        part.add_css_class("gr-part");
        r.append(&part);
        match fit {
            Some((_, a, can)) => self.app(&st, r, a, can),
            None => {
                let text = match d.kind {
                    Kind::Receiver => tr("gr.behind"),
                    Kind::Controller => tr("gr.pad"),
                    _ => tr("gr.works_d"),
                };
                r.append(&label(text, &["know-d"]));
                // (said where one could expect an app)
                if d.link != Link::Inside && matches!(d.kind, Kind::Mouse | Kind::Keyboard | Kind::Headset) {
                    r.append(&label(tr("gr.unlisted"), &["know-d"]));
                }
            }
        }
        // one more that some people want: to its page, with what it needs
        if let Some((a, can)) = gear::table().aside(d).and_then(|f| Some((self.ctx.cat.app(&f.app)?, can(f)?))) {
            let id = a.id.clone();
            r.append(&way(&st, &ltr(&app_name(a)), can, "chev", move |st| st.go_at("center-apps", Some(id.clone()))));
        }
        match d.kind {
            Kind::Keyboard => r.append(&way(&st, tr("gr.keys"), tr("dev.keyboard"), "chev", |st| st.go_at("devices", Some("keyboard".into())))),
            Kind::Mouse | Kind::Touchpad => {
                let at = if d.kind == Kind::Mouse { "mouse" } else { "mouse-touchpad" };
                r.append(&way(&st, tr("gr.point"), tr("ev.mouse_tab"), "chev", move |st| st.go_at("devices", Some(at.into()))));
            }
            Kind::Tablet if self.kde.borrow().contains(&"kcm_tablet") => r.append(&way(&st, tr("gr.pen"), tr("gr.in_kde"), "ext", |st| kdepages::open(st, "kcm_tablet"))),
            _ => {}
        }
    }

    fn app(&self, st: &Rc<Studio>, r: &gtk::Box, a: &App, can: &str) {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line.add_css_class("gr-app");
        let pic = widgets::app_icon(a, 36);
        pic.set_valign(gtk::Align::Center);
        pic.set_accessible_role(gtk::AccessibleRole::Presentation);
        line.append(&pic);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_valign(gtk::Align::Center);
        v.set_hexpand(true);
        let shown = app_name(a);
        v.append(&label(&ltr(&shown), &["need-title"]));
        v.append(&label(can, &["need-sub"]));
        line.append(&v);
        r.append(&line);
        let windowless = a.icon.is_empty();
        if windowless {
            r.append(&label(tr("gr.no_window"), &["know-d"]));
        }
        r.append(&label(tr("gr.works_too"), &["know-d"]));
        let here = self.ctx.installed.contains_key(&a.id);
        let text = match (here, windowless) {
            (false, _) => trf("gr.install", &[&ltr(&shown)]),
            (true, false) => trf("gr.open", &[&ltr(&shown)]),
            (true, true) => tr("gr.copy").into(),
        };
        let b = gtk::Button::with_label(&text);
        b.add_css_class("ledge");
        b.set_halign(gtk::Align::Start);
        let (w, a) = (Rc::downgrade(st), a.clone());
        b.connect_clicked(move |b| {
            let Some(st) = w.upgrade() else { return };
            match (here, windowless) {
                (false, _) => st.review(Profile { name: a.name.clone(), apps: vec![a.id.clone()], ..Default::default() }, a.name.clone()),
                (true, false) => open(&st, &a),
                (true, true) => {
                    b.clipboard().set_text(&a.id);
                    st.toast(&trf("gr.copied", &[&ltr(&a.id)]));
                }
            }
        });
        r.append(&b);
    }
}

/// Start an app that is here, by the entry its package or Flatpak put into the menu.
fn open(st: &Rc<Studio>, a: &App) {
    let ids = [&a.desktop, &a.icon, &a.packages.flatpak].map(|i| if i.is_empty() || i.ends_with(".desktop") { i.clone() } else { format!("{i}.desktop") });
    let shown = app_name(a);
    let st2 = st.clone();
    st.spawn(async move {
        match engine::bg(move || ids.iter().find_map(|i| andalus_core::roles::find_desktop(i))).await {
            Some(p) => widgets::launch_with(&st2, "gio", &["launch", &p.to_string_lossy()]),
            None => st2.toast(&trf("gr.no_open", &[&ltr(&shown)])),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_list_has_its_words() {
        let t = gear::table();
        let cat = andalus_core::catalog::Catalog::load().unwrap();
        for f in t.lists() {
            assert!(can(f).is_some(), "{}: no words for {:?}", f.app, f.can);
            let a = cat.app(&f.app).unwrap();
            assert_eq!(a.icon.is_empty(), a.id == "headsetcontrol", "{}: is there a window to open?", a.id);
        }
    }
}
