//! Bluetooth: your devices, each with the one thing done with it, and beside them the way to a new one.
//! Connecting is a control of the moment: at once, no history. What is asked of BlueZ: crate::bluez.
//!
//! - New devices are looked for only when asked to, for a minute, and never after the page was left.
//! - Before the last mouse or keyboard goes away, the page asks: one could not come back.
use super::bare::{bare, beside, narrow, two};
use super::sound::setting;
use crate::audio;
use crate::bluez::{Ask as Asked, Blue, Device, Fault, Kind, Radio, Reply, Search, State};
use crate::glance;
use crate::i18n::{tr, trf, trn};
use crate::kit::*;
use crate::pages::{gear, machine::percent};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::{gear as plugged, profile::Profile};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

struct Court {
    st: Weak<Studio>,
    blue: RefCell<Option<Rc<Blue>>>,
    status: Rc<Status>,
    power: gtk::Switch,
    hold: gtk::Box,
    /// what leads elsewhere: not there where the page says the same
    links: gtk::Box,
    shows: Cell<&'static str>,
    list: RefCell<Option<ThingList>>,
    found: RefCell<Option<ThingList>>,
    finder: RefCell<Option<Finder>>,
    search: RefCell<Option<Rc<Search>>>,
    /// BlueZ said that it looks: from then on its "no longer" counts
    seen: Cell<bool>,
    /// looked for, and over
    looked: Cell<bool>,
    /// what is being done with a device, and what came of the last try
    does: RefCell<HashMap<String, &'static str>>,
    said: RefCell<HashMap<String, &'static str>>,
    buttons: RefCell<HashMap<String, gtk::Button>>,
    /// the part of the output in use that names a Bluetooth device
    plays: RefCell<String>,
    question: RefCell<Option<(adw::AlertDialog, String)>>,
}

/// The row that looks for devices.
struct Finder {
    row: Row,
    button: gtk::Button,
    nameless: gtk::Label,
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let status = status(st);
    let p = page(st, &status);
    let power = gtk::Switch::builder().valign(gtk::Align::Center).visible(false).build();
    power.add_css_class("sw");
    power.update_property(&[gtk::accessible::Property::Label(tr("so.w_bluetooth"))]);
    let turn = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    turn.add_css_class("bl-turn");
    let word = label(tr("so.w_bluetooth"), &["k-what"]);
    word.set_wrap(false);
    turn.append(&word);
    turn.append(&power);
    power.bind_property("visible", &turn, "visible").sync_create().build();
    status.end(&turn);
    let hold = gtk::Box::new(gtk::Orientation::Vertical, 0);
    hold.append(&loading(3));
    p.wide(&hold);
    let ends = links("", &[
        link_row(st, Sign::Glyph("phone"), tr("bl.phone"), tr("bl.phone_d"), To::Page("phone", None)),
        link_row(st, Sign::None, tr("bl.kde"), tr("bl.kde_d"), To::Kde("kcm_bluetooth")),
    ]);
    p.last(&ends);
    let c = Rc::new(Court {
        st: Rc::downgrade(st),
        blue: RefCell::default(),
        status,
        power,
        hold,
        links: ends,
        shows: Cell::new(""),
        list: RefCell::default(),
        found: RefCell::default(),
        finder: RefCell::default(),
        search: RefCell::default(),
        seen: Cell::new(false),
        looked: Cell::new(false),
        does: RefCell::default(),
        said: RefCell::default(),
        buttons: RefCell::default(),
        plays: RefCell::default(),
        question: RefCell::default(),
    });
    let w = Rc::downgrade(&c);
    c.power.connect_active_notify(move |s| {
        // (put by us, it says what is so already)
        let on = s.is_active();
        if let Some(c) = w.upgrade().filter(|c| on != matches!(c.state(), State::Here { radio: Radio::On, .. })) {
            c.turn(on);
        }
    });
    let w = Rc::downgrade(&c);
    audio::ear(st).follow(&c.hold, move |a| {
        if let Some(c) = w.upgrade() {
            let id = a.as_ref().ok().and_then(|a| a.out()).filter(|d| d.place == andalus_core::audio::Place::Bluetooth).map(|d| d.id.clone()).unwrap_or_default();
            if c.plays.replace(id.clone()) != id {
                c.show();
            }
        }
    });
    let w = Rc::downgrade(&c);
    st.spawn(async move {
        let bus = gio::bus_get_future(gio::BusType::System).await;
        let Some(c) = w.upgrade() else { return };
        let Ok(bus) = bus else { return c.stands(&State::Stopped) };
        let w = Rc::downgrade(&c);
        c.blue.replace(Some(Blue::on(&bus, move |_| {
            if let Some(c) = w.upgrade() {
                c.show();
            }
        })));
        // (a picture waits for the first answer)
        for _ in 0..100 {
            if !c.shows.get().is_empty() {
                break;
            }
            glib::timeout_future(std::time::Duration::from_millis(30)).await;
        }
    });
    let w = Rc::downgrade(&c);
    c.hold.connect_unmap(move |_| {
        if let Some(c) = w.upgrade() {
            c.search.take();
        }
    });
    arrive(st, &p);
    st.keep(c);
    let p = Rc::new(p);
    st.keep(p.clone());
    p.widget()
}

fn sign(k: Kind) -> Sign {
    Sign::Glyph(match k {
        Kind::Headphones => "headset",
        Kind::Speaker => "speaker",
        Kind::Controller => "game",
        Kind::Mouse => "mouse",
        Kind::Keyboard => "keys",
        Kind::Tablet => "pen",
        Kind::Phone => "phone",
        Kind::Computer | Kind::Other => "dev",
    })
}

fn name(d: &Device) -> String {
    if d.name.is_empty() { tr("bl.unnamed").into() } else { glance::own(&d.name) }
}

fn why(f: Fault, pairing: bool) -> &'static str {
    match f {
        Fault::Stopped => "",
        Fault::Gone => "bl.f_gone",
        _ if pairing => "bl.f_pair",
        Fault::NoAnswer => "bl.f_answer",
        Fault::Refused => "bl.f_refused",
        Fault::Busy | Fault::Off | Fault::Other => "bl.f_other",
    }
}

impl Court {
    fn state(&self) -> State {
        self.blue.borrow().as_ref().map(|b| b.state()).unwrap_or_default()
    }

    fn blue(&self) -> Option<Rc<Blue>> {
        self.blue.borrow().clone()
    }

    fn show(self: &Rc<Self>) {
        self.stands(&self.state());
    }

    /// The page as things are now.
    fn stands(self: &Rc<Self>, s: &State) {
        let on = matches!(s, State::Here { radio: Radio::On, .. });
        self.power.set_visible(on);
        self.power.set_active(on);
        self.power.set_sensitive(true);
        let mut up: Vec<&Device> = s.devices().iter().filter(|d| d.connected).collect();
        up.sort_by_key(|d| !d.paired);
        let paired = s.devices().iter().any(|d| d.paired);
        let what = match s {
            State::Unknown => return,
            State::Stopped => "stopped",
            State::NoAdapter => "none",
            State::Here { radio: Radio::On, .. } if paired => "some",
            State::Here { radio: Radio::On, .. } => "empty",
            State::Here { radio: Radio::Locked, .. } => "locked",
            State::Here { radio: Radio::Blocked, .. } => "key",
            State::Here { .. } => "off",
        };
        let title = match what {
            "stopped" => tr("bl.stopped").to_string(),
            "none" => tr("bl.none").into(),
            "some" | "empty" => match up[..] {
                [] => tr(if paired { "bl.idle" } else { "bl.empty" }).into(),
                [d] => trf("bl.one", &[&name(d)]),
                _ => trn("bl.many", up.len(), &[]),
            },
            _ => tr("bl.off").into(),
        };
        // (which ones, where the heading only counts them)
        let sub = if on && up.len() > 1 { up.iter().map(|d| name(d)).collect::<Vec<_>>().join(if crate::i18n::is_arabic() { "، " } else { ", " }) } else { String::new() };
        self.status.say(&title, &sub);
        self.status.level((what == "stopped").then_some(Level::Warn));
        if let State::Here { looking, .. } = s {
            if self.search.borrow().is_some() {
                self.seen.set(self.seen.get() || *looking);
                if self.seen.get() && !looking {
                    self.search.take();
                    self.looked.set(true);
                }
            }
        }
        if self.shows.replace(what) != what {
            self.fill(what);
        }
        self.renew(s);
    }

    fn fill(self: &Rc<Self>, what: &'static str) {
        let Some(st) = self.st.upgrade() else { return };
        widgets::clear(&self.hold);
        self.list.take();
        self.found.take();
        self.finder.take();
        self.buttons.borrow_mut().clear();
        let w = Rc::downgrade(self);
        let turn: Box<dyn Fn()> = Box::new(move || {
            if let Some(c) = w.upgrade() {
                c.turn(true);
            }
        });
        self.links.set_visible(what != "none");
        let v = match what {
            "stopped" => {
                let w = self.st.clone();
                let b = bare("warn", tr("bl.stopped_t"), tr("bl.stopped_d"), tr("bl.start"));
                b.on_press(move || {
                    if let Some(st) = w.upgrade() {
                        st.review(Profile { name: tr("so.w_bluetooth").into(), tweaks: vec!["bluetooth".into()], ..Default::default() }, tr("so.w_bluetooth").into());
                    }
                });
                narrow(&b.root)
            }
            "none" => {
                let b = bare("info", tr("bl.none_t"), tr("bl.none_d"), tr("bl.none_go"));
                let w = self.st.clone();
                b.on_press(move || {
                    if let Some((st, (_, p))) = w.upgrade().zip(crate::order::by_id("bluetooth")) {
                        st.go_at("troubleshoot", Some(crate::pages::help::of_part(p)));
                    }
                });
                let phone = Row::new(Sign::Glyph("phone"), tr("bl.wo_phone"), tr("bl.wo_phone_d"));
                let open = small_button(tr("bl.wo_open"));
                open.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("bl.wo_open"), tr("bl.wo_phone")))]);
                phone.end_named(&open, None);
                let w = self.st.clone();
                open.connect_clicked(move |_| {
                    if let Some(st) = w.upgrade() {
                        st.go_at("phone", None);
                    }
                });
                let rows = [
                    Row::new(Sign::Glyph("plus"), tr("bl.wo_adapter"), tr("bl.wo_adapter_d")),
                    Row::new(Sign::Glyph("mouse"), tr("bl.wo_stick"), tr("bl.wo_stick_d")),
                    phone,
                ];
                two(&b.root, &beside(tr("bl.wo"), &rows))
            }
            "locked" => narrow(&void(Void::NotHere, tr("bl.locked"), tr("bl.locked_d"), None)),
            "key" | "off" => {
                let b = bare("headset", tr("bl.off_t"), tr(if what == "key" { "bl.key_d" } else { "bl.off_d" }), tr("bl.on_go"));
                b.on_press(turn);
                // (whom it is for: what was paired is still known)
                let known = self.state().devices().iter().filter(|d| d.paired).map(|d| Row::new(sign(d.kind), &name(d), "")).collect::<Vec<_>>();
                if known.is_empty() { narrow(&b.root) } else { two(&b.root, &beside(tr("bl.paired"), &known)) }
            }
            "empty" => {
                let g = self.new_one(tr("bl.first"), true);
                let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
                b.append(&g.root);
                b.append(&self.boot(&st));
                b.add_css_class("so-side");
                narrow(&b)
            }
            _ => {
                let l = gtk::Box::new(gtk::Orientation::Vertical, 0);
                l.add_css_class("so-side");
                let g = group(tr("bl.paired"), "");
                let list = thing_list(tr("bl.paired"));
                g.add(&list.root);
                self.list.replace(Some(list));
                l.append(&g.root);
                l.append(&self.boot(&st));
                two(&l, &self.new_one(tr("bl.add"), false).root)
            }
        };
        self.hold.append(&v);
    }

    fn boot(&self, st: &Rc<Studio>) -> gtk::Box {
        let g = group("", "");
        g.root.set_visible(false);
        let b = setting(st, "bluetooth");
        g.add(&b);
        // (no empty room while there is nothing in it)
        let w = g.root.downgrade();
        let there = move |b: &gtk::Box| {
            if let Some(g) = w.upgrade() {
                g.set_visible(b.first_child().is_some());
            }
        };
        there(&b);
        let kids = b.observe_children();
        let w = b.downgrade();
        kids.connect_items_changed(move |_, _, _, _| {
            if let Some(b) = w.upgrade() {
                there(&b);
            }
        });
        b.connect_destroy(move |_| {
            let _held = &kids;
        });
        g.root
    }

    // --------------------------------------------------------------------------------- a new device

    /// How a device is made ready, then looking for it. `first`: nothing is paired, the guide is open.
    fn new_one(self: &Rc<Self>, title: &str, first: bool) -> Group {
        let g = group(title, "");
        let guide = guide();
        if first {
            g.add_free(&guide);
        }
        let row = Row::new(Sign::Glyph("find"), tr("bl.ready"), tr("bl.look_d"));
        let button = if first { main_button(tr("bl.look")) } else { button(tr("bl.look")) };
        row.end_named(&button, None);
        let w = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(c) = w.upgrade() {
                c.look();
            }
        });
        g.add(&row);
        let list = thing_list(tr("bl.add"));
        g.add(&list.root);
        self.found.replace(Some(list));
        let nameless = label("", &["k-what"]);
        nameless.set_visible(false);
        g.add_free(&nameless);
        if !first {
            let f = g.fold(tr("bl.how"), tr("bl.how_d"));
            f.add(&guide);
        }
        self.finder.replace(Some(Finder { row, button, nameless }));
        g
    }

    fn look(self: &Rc<Self>) {
        if self.search.take().is_some() {
            self.looked.set(true);
            return self.show();
        }
        let Some(b) = self.blue() else { return };
        self.seen.set(false);
        self.looked.set(false);
        self.said.borrow_mut().clear();
        let w = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let s = b.look().await;
            let Some(c) = w.upgrade().filter(|c| c.hold.is_mapped()) else { return };
            match s {
                Ok(s) => {
                    c.search.replace(Some(s));
                    c.show();
                }
                Err(f) => c.toast(why(f, false)),
            }
        });
    }

    fn toast(&self, key: &'static str) {
        if let Some(st) = self.st.upgrade().filter(|_| !key.is_empty()) {
            st.toast(tr(key));
        }
    }

    // --------------------------------------------------------------------------------- the rows

    fn renew(self: &Rc<Self>, s: &State) {
        let all = s.devices();
        let ours: Vec<(String, Device)> = all.iter().filter(|d| d.paired).map(|d| (d.path.clone(), d.clone())).collect();
        if let Some(l) = self.list.borrow().as_ref() {
            l.renew(&ours, |_, d| self.row(d), |r, d| self.tell(r, d));
        }
        // (what was found before somebody looked is old news)
        let show = self.search.borrow().is_some() || self.looked.get() || !self.does.borrow().is_empty();
        let new: Vec<(String, Device)> = all.iter().filter(|d| show && !d.paired && !d.name.is_empty()).map(|d| (d.path.clone(), d.clone())).collect();
        let nameless = if show { all.iter().filter(|d| !d.paired && d.name.is_empty()).count() } else { 0 };
        if let Some(l) = self.found.borrow().as_ref() {
            l.renew(&new, |_, d| self.row(d), |r, d| self.tell(r, d));
        }
        if let Some(f) = self.finder.borrow().as_ref() {
            let looks = self.search.borrow().is_some();
            let (name, what, verb) = match (looks, self.looked.get()) {
                (true, _) => ("bl.looking", "bl.looking_d", "bl.stop"),
                (_, true) if new.is_empty() => ("bl.nothing", "bl.nothing_d", "bl.again"),
                (_, true) => ("bl.missing", "bl.nothing_d", "bl.again"),
                _ => ("bl.ready", "bl.look_d", "bl.look"),
            };
            f.row.set_name(tr(name));
            f.row.set_what(tr(what));
            f.button.set_label(tr(verb));
            f.nameless.set_text(&if nameless > 0 { trn("bl.nameless", nameless, &[]) } else { String::new() });
            f.nameless.set_visible(nameless > 0);
        }
    }

    fn row(self: &Rc<Self>, d: &Device) -> ThingRow {
        let r = thing_row(sign(d.kind), &name(d), "", Level::Info);
        let (w, path) = (Rc::downgrade(self), d.path.clone());
        let b = r.act(tr("bl.connect"), move || {
            if let Some(c) = w.upgrade() {
                c.press(&path);
            }
        });
        self.buttons.borrow_mut().insert(d.path.clone(), b);
        if d.paired {
            let mut more = vec![("forget", tr("bl.forget"), true)];
            if matches!(d.kind, Kind::Headphones | Kind::Speaker) {
                more.insert(0, ("sound", tr("bl.to_sound"), false));
            }
            let (w, path) = (Rc::downgrade(self), d.path.clone());
            r.more(&more, move |id| {
                let Some(c) = w.upgrade() else { return };
                match id {
                    "sound" => {
                        if let Some((st, (_, p))) = c.st.upgrade().zip(crate::order::by_id("sound")) {
                            st.go_part(p);
                        }
                    }
                    _ => c.forget(&path),
                }
            });
        }
        r
    }

    fn tell(&self, r: &ThingRow, d: &Device) {
        let does = self.does.borrow().get(&d.path).copied();
        let said = self.said.borrow().get(&d.path).copied().filter(|s| !s.is_empty());
        let addr = d.path.rsplit("dev_").next().unwrap_or_default();
        let plays = d.connected && addr.len() > 5 && self.plays.borrow().contains(addr);
        let (mut text, l) = match (does, said) {
            (Some(k), _) => (tr(k).to_string(), Level::Info),
            (_, Some(k)) => (tr(k).into(), Level::Fail),
            _ if plays => (tr("bl.plays").into(), Level::Ok),
            _ if d.connected => (tr("bl.on").into(), Level::Ok),
            _ if d.paired => (tr("bl.not").into(), Level::Info),
            _ => (String::new(), Level::Info),
        };
        if let Some(p) = d.battery.filter(|_| d.connected && does.is_none()) {
            text = format!("{text} · {}", percent(p.into()));
        }
        r.row.set_name(&name(d));
        r.say(&text, l);
        r.row.lit(d.connected);
        r.level(d.battery.filter(|_| d.connected).map(|p| f64::from(p) / 100.0));
        if let Some(b) = self.buttons.borrow().get(&d.path) {
            let verb = tr(match does {
                Some("bl.pairing") => "common.cancel",
                Some(_) => "bl.connect",
                None if d.connected => "bl.disconnect",
                None if d.paired => "bl.connect",
                None => "bl.pair",
            });
            b.set_label(verb);
            b.update_property(&[gtk::accessible::Property::Label(&format!("{verb}: {}", name(d)))]);
            // (pairing can be stopped; one at a time)
            let other = self.does.borrow().iter().any(|(p, k)| *p != d.path && *k == "bl.pairing");
            b.set_sensitive(does.is_none_or(|k| k == "bl.pairing") && !(other && !d.paired));
        }
    }

    // --------------------------------------------------------------------------------- what is done

    fn press(self: &Rc<Self>, path: &str) {
        let Some(d) = self.state().devices().iter().find(|d| d.path == path).cloned() else { return };
        if self.does.borrow().get(path) == Some(&"bl.pairing") {
            if let Some(b) = self.blue() {
                b.stop_pairing();
            }
        } else if d.connected {
            self.guarded(vec![d.clone()], move |c, _| c.work(&d, "bl.leaving"));
        } else {
            self.work(&d, if d.paired { "bl.connecting" } else { "bl.pairing" });
        }
    }

    fn work(self: &Rc<Self>, d: &Device, what: &'static str) {
        let Some(b) = self.blue() else { return };
        self.said.borrow_mut().remove(&d.path);
        self.does.borrow_mut().insert(d.path.clone(), what);
        self.show();
        let (w, d) = (Rc::downgrade(self), d.clone());
        glib::spawn_future_local(async move {
            let r = match what {
                "bl.leaving" => b.disconnect(&d.path).await,
                "bl.connecting" => b.connect(&d.path).await,
                _ => {
                    let (w, n) = (w.clone(), name(&d));
                    b.pair(&d.path, move |q| {
                        if let Some(c) = w.upgrade() {
                            c.asked(&n, q);
                        }
                    })
                    .await
                }
            };
            let Some(c) = w.upgrade() else { return };
            c.does.borrow_mut().remove(&d.path);
            if let Err(f) = r {
                // (paired, and only the connection failed: that is what is said)
                let paired = c.state().devices().iter().any(|x| x.path == d.path && x.paired);
                let k = why(f, !paired);
                if c.state().devices().iter().any(|x| x.path == d.path) {
                    c.said.borrow_mut().insert(d.path.clone(), k);
                } else {
                    c.toast(k);
                }
            }
            c.show();
        });
    }

    fn forget(self: &Rc<Self>, path: &str) {
        let Some(d) = self.state().devices().iter().find(|d| d.path == path).cloned() else { return };
        let gone: Vec<Device> = Some(d.clone()).filter(|d| d.connected).into_iter().collect();
        let q = Ask { title: trf("bl.forget_t", &[&name(&d)]), text: tr("bl.forget_d").into(), verb: tr("bl.forget_go").into(), danger: true };
        let w = Rc::downgrade(self);
        let go = move || {
            let Some((c, b)) = w.upgrade().and_then(|c| Some((c.clone(), c.blue()?))) else { return };
            glib::spawn_future_local(async move {
                if let Err(f) = b.forget(&d.path).await {
                    c.toast(why(f, false));
                }
            });
        };
        // (one question, not two)
        self.guarded(gone, move |c, asked| {
            if asked {
                return go();
            }
            if let Some(st) = c.st.upgrade() {
                ask(&st, q, move |_| go());
            }
        });
    }

    fn turn(self: &Rc<Self>, on: bool) {
        let gone: Vec<Device> = if on { vec![] } else { self.state().devices().iter().filter(|d| d.connected).cloned().collect() };
        self.search.take();
        self.looked.set(false);
        self.guarded(gone, move |c, _| {
            let Some(b) = c.blue() else { return };
            c.power.set_sensitive(false);
            let c = c.clone();
            glib::spawn_future_local(async move {
                if let Err(f) = b.power(on).await {
                    c.toast(why(f, false));
                }
                c.show();
            });
        });
        // (until it is so, and when the answer is no, the switch says how it is)
        self.show();
    }

    /// Do it, but ask first when these go away and no other mouse or keyboard of their kind is there.
    fn guarded(self: &Rc<Self>, gone: Vec<Device>, f: impl FnOnce(&Rc<Self>, bool) + 'static) {
        if !gone.iter().any(|d| matches!(d.kind, Kind::Mouse | Kind::Keyboard)) {
            return f(self, false);
        }
        let w = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let there = gear::read().await.unwrap_or_default();
            let Some((c, st)) = w.upgrade().and_then(|c| Some((c.clone(), c.st.upgrade()?))) else { return };
            let stay: Vec<Kind> = c.state().devices().iter().filter(|d| d.connected && !gone.iter().any(|g| g.path == d.path)).map(|d| d.kind).collect();
            match only(&gone, &stay, &there) {
                None => f(&c, false),
                Some(d) => {
                    let q = Ask { title: trf("bl.guard_t", &[&name(d)]), text: tr("bl.guard_d").into(), verb: tr("bl.guard_go").into(), danger: true };
                    let c = c.clone();
                    ask(&st, q, move |_| f(&c, true));
                }
            }
        });
    }

    // --------------------------------------------------------------------------------- the number

    /// BlueZ asks something about the device that is being paired.
    fn asked(self: &Rc<Self>, name: &str, q: Asked) {
        let (title, text, shown) = match &q {
            Asked::Over => {
                if let Some((d, _)) = self.question.take() {
                    d.force_close();
                }
                return;
            }
            Asked::Same(n, _) => (trf("bl.same_t", &[&name]), "", n.clone()),
            Asked::Type(n) => (trf("bl.type_t", &[&name]), "", n.clone()),
            Asked::Code { .. } => (trf("bl.code_t", &[&name]), tr("bl.code_d"), String::new()),
        };
        // (told again with every key typed on it)
        if matches!(q, Asked::Type(_)) && self.question.borrow().as_ref().is_some_and(|o| o.1 == shown) {
            return;
        }
        if let Some((d, _)) = self.question.take() {
            d.force_close();
        }
        let Some(st) = self.st.upgrade() else { return };
        let d = adw::AlertDialog::new(Some(&title), (!text.is_empty()).then_some(text));
        let w = Rc::downgrade(self);
        let stop = move || {
            if let Some(c) = w.upgrade() {
                c.question.take();
                if let Some(b) = c.blue() {
                    b.stop_pairing();
                }
            }
        };
        if !shown.is_empty() {
            let n = label(&widgets::ltr(&shown), &["bl-number"]);
            n.set_xalign(0.5);
            d.set_extra_child(Some(&n));
        }
        let no = if matches!(q, Asked::Same(..)) { "bl.same_no" } else { "common.cancel" };
        d.add_response("no", tr(no));
        d.set_close_response("no");
        match q {
            Asked::Same(_, reply) => {
                d.add_response("yes", tr("bl.same_go"));
                d.set_response_appearance("yes", adw::ResponseAppearance::Suggested);
                d.set_default_response(Some("yes"));
                self.answers(&d, reply, None, stop);
            }
            Asked::Code { digits, reply } => {
                let e = gtk::Entry::builder().max_length(if digits { 6 } else { 16 }).activates_default(true).build();
                e.set_input_purpose(if digits { gtk::InputPurpose::Digits } else { gtk::InputPurpose::Alpha });
                e.update_property(&[gtk::accessible::Property::Label(tr("bl.code"))]);
                d.set_extra_child(Some(&e));
                d.add_response("yes", tr("bl.pair"));
                d.set_response_appearance("yes", adw::ResponseAppearance::Suggested);
                d.set_default_response(Some("yes"));
                d.set_response_enabled("yes", false);
                let d2 = d.downgrade();
                e.connect_changed(move |e| {
                    let t = e.text();
                    let t = t.trim();
                    let fits = !t.is_empty() && t.bytes().all(|b| if digits { b.is_ascii_digit() } else { b.is_ascii_alphanumeric() });
                    if let Some(d) = d2.upgrade() {
                        d.set_response_enabled("yes", fits);
                    }
                });
                self.answers(&d, reply, Some(e), stop);
            }
            _ => {
                d.connect_response(Some("no"), move |_, _| stop());
            }
        }
        d.present(Some(&st.host));
        self.question.replace(Some((d, shown)));
    }

    fn answers(self: &Rc<Self>, d: &adw::AlertDialog, reply: Reply, code: Option<gtk::Entry>, stop: impl Fn() + 'static) {
        let reply = RefCell::new(Some(reply));
        let w = Rc::downgrade(self);
        d.connect_response(None, move |_, r| {
            let Some(mut a) = reply.take() else { return };
            if r != "yes" {
                drop(a);
                return stop();
            }
            match &code {
                Some(e) => {
                    a.code(&e.text());
                }
                None => a.yes(),
            }
            if let Some(c) = w.upgrade() {
                c.question.take();
            }
        });
    }
}

/// Of those that go away, the mouse or keyboard after which none of its kind is left.
fn only<'a>(gone: &'a [Device], stay: &[Kind], there: &[plugged::Device]) -> Option<&'a Device> {
    use plugged::Kind as K;
    gone.iter().find(|d| {
        let kinds: &[K] = match d.kind {
            Kind::Mouse => &[K::Mouse, K::Touchpad],
            Kind::Keyboard => &[K::Keyboard],
            _ => return false,
        };
        !stay.contains(&d.kind) && !there.iter().any(|t| t.link != plugged::Link::Bluetooth && kinds.contains(&t.kind))
    })
}

/// How a device is made ready: a press on what it is changes the sentence, nothing else.
fn guide() -> gtk::Box {
    const HEAD: &[(&str, &str)] = &[("bl.t_over", "bl.k_over"), ("bl.t_buds", "bl.k_buds"), ("bl.t_airpods", "AirPods")];
    const PADS: &[(&str, &str)] = &[("bl.t_xbox", "Xbox"), ("bl.t_ps", "PlayStation"), ("bl.t_switch", "Switch Pro"), ("bl.t_8bitdo", "8BitDo")];
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("bl-guide");
    b.append(&label(tr("bl.what"), &["k-name"]));
    let what = seg(tr("bl.what"), &[("head", tr("bl.g_head")), ("pad", tr("bl.g_pad")), ("bl.t_keys", tr("bl.g_keys")), ("bl.t_phone", tr("bl.g_phone"))], "head");
    b.append(what.widget());
    let words = |l: &'static [(&'static str, &'static str)]| l.iter().map(|(k, n)| (*k, if n.starts_with("bl.") { tr(n) } else { *n })).collect::<Vec<_>>();
    let head = Rc::new(seg(tr("bl.h_kind"), &words(HEAD), HEAD[0].0));
    let pads = Rc::new(seg(tr("bl.h_kind"), &words(PADS), PADS[0].0));
    b.append(head.widget());
    b.append(pads.widget());
    let how = label(tr(HEAD[0].0), &["bl-how"]);
    b.append(&how);
    pads.widget().set_visible(false);
    for c in [&head, &pads] {
        let h = how.downgrade();
        c.on_change(move |k| {
            if let Some(h) = h.upgrade() {
                h.set_text(tr(key(k)));
            }
        });
    }
    let h = how.downgrade();
    what.on_change(move |k| {
        head.widget().set_visible(k == "head");
        pads.widget().set_visible(k == "pad");
        let k = match k {
            "head" => head.now(),
            "pad" => pads.now(),
            k => k.into(),
        };
        if let Some(h) = h.upgrade() {
            h.set_text(tr(key(&k)));
        }
    });
    b
}

/// The sentence's key as `tr` wants it.
fn key(k: &str) -> &'static str {
    ["bl.t_over", "bl.t_buds", "bl.t_airpods", "bl.t_xbox", "bl.t_ps", "bl.t_switch", "bl.t_8bitdo", "bl.t_keys", "bl.t_phone"].into_iter().find(|x| *x == k).unwrap_or("bl.t_keys")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_mouse_is_asked_about() {
        let d = |kind| Device { path: String::new(), name: String::new(), kind, paired: true, connected: true, battery: None };
        let p = |kind, link| {
            let mut d = plugged::Device::default();
            (d.kind, d.link) = (kind, link);
            d
        };
        let (mouse, head) = ([d(Kind::Mouse)], [d(Kind::Headphones)]);
        assert!(only(&head, &[], &[]).is_none());
        assert!(only(&mouse, &[], &[]).is_some());
        assert!(only(&mouse, &[], &[p(plugged::Kind::Mouse, plugged::Link::Bluetooth)]).is_some(), "that is the same one");
        assert!(only(&mouse, &[], &[p(plugged::Kind::Touchpad, plugged::Link::Inside)]).is_none());
        assert!(only(&mouse, &[Kind::Mouse], &[]).is_none());
        assert!(only(&mouse, &[], &[p(plugged::Kind::Keyboard, plugged::Link::Usb)]).is_some());
    }
}
