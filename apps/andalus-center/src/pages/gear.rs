//! Connected now: the mice, keyboards, headsets and controllers that are plugged in or paired. First
//! those that tell their battery, each with its water; then the others. A press opens what there is to
//! say about one: how it is connected, where it is set, and the app of our catalogue made for it, as an
//! offer. Everything is read (andalus_core::gear has the rules); the only button that changes anything
//! leads to the usual review. What is built into the PC is not here: nobody connected it.
//!
//! While the page is looked at, a list the kernel keeps in memory is compared every two seconds, and
//! everything is read anew when it changed, else every ten seconds for the batteries. While it is not
//! looked at, nothing is read.
use super::blue::narrow;
use super::machine::percent;
use crate::court::{Areas, Basin, Plan, Track, GAP};
use crate::engine::{self, Ctx};
use crate::glance;
use crate::i18n::{app_name, tr, trf, trn};
use crate::kit::*;
use crate::studio::Studio;
use crate::theme::Width;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::catalog::App;
use andalus_core::gear::{self, Battery, Can, Charge, Device, Fit, Kind, Left, Level as Filled, Link, Power};
use andalus_core::live;
use andalus_core::profile::Profile;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// How often is asked whether something was plugged in, and how often the batteries are read.
const LOOK: Duration = Duration::from_secs(2);
const BATTERY: Duration = Duration::from_secs(10);

/// b: those with a battery, r: the others.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const ONE: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto], map: &[&["b"], &["r"]] };
    const TWO: Plan = Plan { cols: &[Fr(1.0), Fr(1.0)], rows: &[Auto], map: &[&["b", "r"]] };
    const WIDE: Plan = Plan { cols: &[Rem(42.0), Rem(42.0), Fr(1.0)], rows: &[Auto], map: &[&["b", "r", "."]] };
    match w {
        Width::Small => &ONE,
        Width::Normal => &TWO,
        Width::Wide | Width::Widest => &WIDE,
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
        Left::Percent(p) => (percent(f64::from(p)), f64::from(p) / 100.0),
        Left::Level(l) => {
            let (k, f) = match l {
                Filled::Critical => ("gr.b_critical", 0.05),
                Filled::Low => ("gr.b_low", 0.15),
                Filled::Normal => ("gr.b_normal", 0.5),
                Filled::High => ("gr.b_high", 0.8),
                Filled::Full => ("gr.b_full", 1.0),
            };
            (tr(k).to_string(), f)
        }
    };
    let now = match charge {
        Charge::Charging => tr("gr.b_charging"),
        // (not said twice)
        Charge::Full if left != Left::Level(Filled::Full) => tr("gr.b_full"),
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

// ------------------------------------------------------------------------------------- the page

/// A battery in a row: its water and, large, how much is left.
struct Tank {
    basin: Basin,
    word: gtk::Label,
}

struct Page {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    status: Rc<Status>,
    hold: gtk::Box,
    shows: Cell<&'static str>,
    lists: RefCell<Vec<ThingList>>,
    tanks: RefCell<HashMap<String, Tank>>,
    print: Cell<u64>,
    read: Cell<Option<Instant>>,
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let status = status(st);
    let page = Rc::new(page(st, &status));
    let hold = gtk::Box::new(gtk::Orientation::Vertical, 0);
    hold.append(&loading(3));
    page.wide(&hold);
    page.last(&links("", &[link_row(st, Sign::Glyph("plus"), tr("gr.pair"), tr("gr.pair_d"), To::Page(crate::order::THING, Some("bluetooth")))]));
    let w = hold.downgrade();
    st.with_ctx(move |st, ctx| {
        let Some(hold) = w.upgrade() else { return };
        let p = Rc::new(Page { st: Rc::downgrade(st), ctx: ctx.clone(), status, hold, shows: Cell::new(""), lists: RefCell::default(), tanks: RefCell::default(), print: Cell::new(0), read: Cell::new(None) });
        st.keep(p.clone());
        let w = Rc::downgrade(&p);
        st.spawn(async move {
            let print = engine::bg(|| gear::print(&live::root())).await;
            let list = read().await;
            let Some(p) = w.upgrade() else { return };
            p.print.set(print);
            p.read.set(Some(Instant::now()));
            p.show(list);
            // (pictures and tests: ANDALUS_CENTER_GEAR=<part of a name> opens that one)
            if let Ok(n) = std::env::var("ANDALUS_CENTER_GEAR") {
                p.open(&n);
            }
            // (not one of the window's tasks: it goes on as long as the page is there)
            glib::spawn_future_local(follow(w));
        });
    });
    arrive(st, &page);
    st.keep(page.clone());
    page.widget()
}

/// Look again, only while somebody looks at the page.
async fn follow(page: Weak<Page>) {
    loop {
        glib::timeout_future(LOOK).await;
        let Some(p) = page.upgrade() else { return };
        if !p.hold.is_mapped() || p.hold.root().and_downcast::<gtk::Window>().is_none_or(|w| w.is_suspended()) {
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

/// The page's heading, and what stands under it.
fn heading(v: &[Device]) -> (String, String, bool) {
    let count = trn("bl.many", v.len(), &[]);
    if let Some(d) = glance::emptiest(v) {
        let title = match d.battery {
            Some(Battery::Has { left: Left::Percent(p), .. }) => trf("gr.is_at", &[&glance::own(&name(d)), &percent(f64::from(p))]),
            _ => trf("gr.is_low", &[&glance::own(&name(d))]),
        };
        return (title, tr("gr.charge").into(), true);
    }
    let batteries = v.iter().filter_map(|d| d.battery).collect::<Vec<_>>();
    if !batteries.is_empty() && batteries.iter().all(|b| matches!(b, Battery::Has { .. })) {
        return (tr(if batteries.len() == 1 { "gr.fine_one" } else { "gr.fine" }).into(), count, false);
    }
    (count, String::new(), false)
}

impl Page {
    fn show(self: &Rc<Self>, list: Option<Vec<Device>>) {
        let read = list.is_some();
        let v: Vec<Device> = list.unwrap_or_default().into_iter().filter(|d| d.link != Link::Inside).collect();
        let what = match (read, v.iter().any(|d| d.battery.is_some()), v.iter().any(|d| d.battery.is_none())) {
            (false, ..) => "unread",
            (_, false, false) => "none",
            (_, true, true) => "two",
            _ => "one",
        };
        if v.is_empty() {
            self.status.say(tr(if read { "gr.none" } else { "gr.unread" }), "");
            self.status.level(None);
        } else {
            let (title, sub, low) = heading(&v);
            self.status.say(&title, &sub);
            self.status.level(low.then_some(Level::Warn));
        }
        if self.shows.replace(what) != what {
            self.fill(what);
        }
        let (with, without): (Vec<_>, Vec<_>) = v.into_iter().map(|d| (format!("{} {:?} {:?} {}", d.key, d.kind, d.link, d.name), d)).partition(|d| d.1.battery.is_some());
        let lists = self.lists.borrow();
        let make = |id: &str, d: &Device| self.row(id, d);
        let show = |r: &ThingRow, d: &Device| self.tell(r, d);
        match &lists[..] {
            [a, b] => {
                a.renew(&with, make, show);
                b.renew(&without, make, show);
            }
            [a] => a.renew(if with.is_empty() { &without } else { &with }, make, show),
            _ => {}
        }
        self.tanks.borrow_mut().retain(|k, _| with.iter().any(|d| d.0 == *k));
    }

    fn fill(&self, what: &str) {
        widgets::clear(&self.hold);
        self.lists.take();
        self.tanks.borrow_mut().clear();
        // (alone it needs no name: the page's heading has said it)
        let room = |title: &'static str| {
            let (g, l) = (group(if what == "one" { "" } else { tr(title) }, ""), thing_list(tr(title)));
            g.add(&l.root);
            self.lists.borrow_mut().push(l);
            g.root
        };
        let v: gtk::Widget = match what {
            "unread" => void(Void::NotHere, tr("gr.unread_t"), tr("gr.unread_d"), None).upcast(),
            "none" => void(Void::Empty, tr("gr.none_t"), tr("gr.none_d"), None).upcast(),
            "one" => narrow(&room("gr.here")).upcast(),
            _ => {
                let a = Areas::new(GAP, plan);
                a.put("b", &room("gr.batteries"));
                a.put("r", &room("gr.silent"));
                a.upcast()
            }
        };
        self.hold.append(&v);
    }

    fn open(&self, part: &str) {
        for l in self.lists.borrow().iter() {
            for c in std::iter::successors(l.root.first_child(), |c| c.next_sibling()) {
                if let Some(r) = c.downcast_ref::<Row>().filter(|r| r.name().contains(part)) {
                    r.open(true);
                }
            }
        }
    }

    fn row(&self, id: &str, d: &Device) -> ThingRow {
        let t = thing_row(Sign::Glyph(picture(d.kind)), &name(d), "", Level::Info);
        if d.battery.is_some() {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            b.add_css_class("gr-tank");
            let tank = Tank { basin: Basin::new(&format!("{}: {}", tr("gr.battery"), name(d))), word: label("", &["gr-left"]) };
            tank.word.set_wrap(false);
            tank.word.set_xalign(1.0);
            b.append(&tank.word);
            b.append(&tank.basin);
            t.row.beside(&b);
            self.tanks.borrow_mut().insert(id.into(), tank);
        }
        if let Some(st) = self.st.upgrade() {
            t.opens(&self.about(&st, d));
        }
        t.row.set_widget_name(id);
        t
    }

    fn tell(&self, t: &ThingRow, d: &Device) {
        let Some(b) = d.battery else { return t.say(&what(d), Level::Info) };
        let (word, full, now) = battery(b);
        let low = glance::needs_charge(d).is_some();
        let state = match b {
            Battery::Away => tr("gr.b_away"),
            _ if low => tr("gr.charge"),
            Battery::Has { charge: Charge::Charging | Charge::Full, .. } => now,
            _ => "",
        };
        let line = [what(d).as_str(), state].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ");
        t.say(&line, if low { Level::Warn } else { Level::Info });
        if let Some(x) = self.tanks.borrow().get(t.row.widget_name().as_str()) {
            x.basin.set(full);
            t.row.shows(&if full.is_some() { format!("{} {word}", tr("gr.battery")) } else { String::new() });
            x.basin.set_visible(full.is_some());
            x.word.set_text(if full.is_some() { &word } else { "" });
        }
    }

    /// Everything about one of them, behind its row.
    fn about(&self, st: &Rc<Studio>, d: &Device) -> gtk::Box {
        let r = gtk::Box::new(gtk::Orientation::Vertical, 0);
        r.add_css_class("gr-about");
        r.append(&label(link_name(d.link).1, &["k-what"]));
        if d.battery == Some(Battery::Away) {
            r.append(&label(tr("gr.b_away_d"), &["k-what"]));
        } else if d.battery.is_none() && matches!(d.link, Link::Receiver | Link::Bluetooth) && d.kind != Kind::Receiver {
            r.append(&label(tr("gr.b_silent"), &["k-what"]));
        }
        let fit = gear::table().app(d).and_then(|f| Some((self.ctx.cat.app(&f.app)?, can(f)?)));
        match d.kind {
            Kind::Receiver => r.append(&label(tr("gr.behind"), &["k-what"])),
            Kind::Controller => r.append(&label(tr("gr.pad"), &["k-what"])),
            _ if fit.is_none() => r.append(&label(tr("gr.works_d"), &["k-what"])),
            _ => {}
        }
        let mut ways = vec![];
        match d.kind {
            Kind::Keyboard => ways.push(link_row(st, Sign::None, tr("gr.keys"), tr("dev.keyboard"), To::Page("devices", Some("keyboard")))),
            Kind::Mouse => ways.push(link_row(st, Sign::None, tr("gr.point"), tr("ev.mouse_tab"), To::Page("devices", Some("mouse")))),
            Kind::Touchpad => ways.push(link_row(st, Sign::None, tr("gr.point"), tr("ev.mouse_tab"), To::Page("devices", Some("mouse-touchpad")))),
            Kind::Headset | Kind::Sound => ways.push(link_row(st, Sign::None, tr("gr.sound"), tr("or.sound"), To::Page(crate::order::THING, Some("sound")))),
            Kind::Tablet => ways.push(link_row(st, Sign::None, tr("gr.pen"), tr("gr.in_kde"), To::Kde("kcm_tablet"))),
            _ => {}
        }
        ways.iter().for_each(|w| r.append(w));
        if let Some((a, can)) = fit {
            r.append(&self.app(st, a, can));
        }
        // one more that some people want: what it does, with the same quiet button
        if let Some((a, can)) = gear::table().aside(d).and_then(|f| Some((self.ctx.cat.app(&f.app)?, can(f)?))) {
            r.append(&self.app(st, a, can));
        }
        r
    }

    /// An app that goes with it. The device works without: it is an offer, and stands back.
    fn app(&self, st: &Rc<Studio>, a: &App, can: &str) -> Row {
        let shown = ltr(&app_name(a));
        let windowless = a.icon.is_empty();
        let row = Row::new(Sign::Pic(widgets::app_icon(a, 28)), &shown, can);
        let here = self.ctx.installed.contains_key(&a.id);
        let (verb, full) = match (here, windowless) {
            (false, _) => (tr("gr.v_install"), trf("gr.install", &[&shown])),
            (true, false) => (tr("gr.v_open"), trf("gr.open", &[&shown])),
            (true, true) => (tr("gr.copy"), tr("gr.copy").into()),
        };
        if windowless {
            row.set_what(&format!("{can}. {}", tr("gr.no_window")));
        }
        let b = quiet_button(verb);
        b.update_property(&[gtk::accessible::Property::Label(&full)]);
        row.end_named(&b, None);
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
        row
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
