//! "Phone": the phone that is connected, with its battery and what one does with it (send files, send
//! what was copied, let it ring); how to connect one; LocalSend for files without pairing; and what to
//! look at when the phone does not appear.
//!
//! KDE Connect does the work and is asked over the session's bus; it is never started unasked. We start
//! a pairing and show its code. A phone that asks from its side is answered in KDE Connect's own window.
//! The page hears of changes; nothing asks again and again.
use crate::engine::{self, Ctx};
use crate::glance::own;
use crate::handset::Handset;
use crate::i18n::{tr, trf, trn};
use crate::kdeconnect::{self, Battery, Device, Kind, Link, No};
use crate::kit::*;
use crate::qr::{self, Qr};
use crate::studio::Studio;
use crate::theme;
use crate::widgets::{self, label, ltr};
use andalus_core::phone::{self, App, Seen, Wall};
use andalus_core::reach::Known;
use andalus_core::roles;
use gtk::{gio, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// Its places, as the search and ANDALUS_CENTER_OPEN name them, and the words they are found by.
pub const PLACES: [(&str, &str, &str); 3] = [
    ("send", "ph.p_send", "localsend airdrop nearby quick share send receive files photos wifi إرسال استقبال صور ملفات"),
    ("together", "ph.p_pair", "kde connect phone link notifications clipboard sms pair media qr إشعارات حافظة اقتران ربط رمز"),
    ("lost", "ph.t_lost", "phone not found cannot see discover same network guest firewall vpn لا يظهر الهاتف لا يتصل شبكة ضيوف جدار"),
];

/// So long a phone has to answer; KDE Connect itself gives up after 30 seconds.
const PATIENCE: Duration = Duration::from_secs(32);

pub fn load_css() {
    theme::sheet(include_str!("../phone.css"), 15);
}

fn name(a: App) -> &'static str {
    match a {
        App::LocalSend => "LocalSend",
        App::KdeConnect => "KDE Connect",
    }
}

fn setting(a: App) -> &'static str {
    match a {
        App::LocalSend => Known::LocalSend.setting(),
        App::KdeConnect => Known::KdeConnect.setting(),
    }
}

// ------------------------------------------------------------------------------------------ what is so

/// All that is known now.
#[derive(Debug, Clone, PartialEq)]
struct Facts {
    seen: Seen,
    link: Link,
    /// LocalSend, KDE Connect: installed
    here: [bool; 2],
}

/// What the page is about.
#[derive(Debug, Clone, PartialEq)]
enum Stage {
    /// KDE Connect is not installed
    NotHere,
    Off,
    Silent,
    /// these are connected
    Near(Vec<Device>),
    /// paired, and none of them near
    Away(Device),
    None,
}

impl Facts {
    fn here(&self, a: App) -> bool {
        self.here[usize::from(a == App::KdeConnect)]
    }

    fn devices(&self) -> &[Device] {
        if let Link::On(v) = &self.link { v } else { &[] }
    }

    fn stage(&self) -> Stage {
        if !self.here(App::KdeConnect) {
            return Stage::NotHere;
        }
        match &self.link {
            Link::Off => Stage::Off,
            Link::Silent => Stage::Silent,
            Link::On(all) => {
                let hands = || all.iter().filter(|d| d.hand() && d.paired);
                let near: Vec<Device> = hands().filter(|d| d.near).cloned().collect();
                match hands().next() {
                    _ if !near.is_empty() => Stage::Near(near),
                    Some(d) => Stage::Away(d.clone()),
                    None => Stage::None,
                }
            }
        }
    }
}

fn called(d: &Device) -> String {
    if d.name.is_empty() { tr("ph.no_name").into() } else { own(&d.name) }
}

/// The heading: which phone, and how it stands.
fn head(f: &Facts) -> (String, &'static str) {
    if let Some(d) = f.devices().iter().find(|d| d.asks && !d.paired) {
        return (trf("ph.h_asks", &[&called(d)]), tr("ph.h_asks_d"));
    }
    match f.stage() {
        Stage::Near(v) if v.len() > 1 => (trn("ph.h_near_n", v.len(), &[]), tr("ph.h_near_d")),
        Stage::Near(v) => (trf("ph.h_near", &[&called(&v[0])]), tr("ph.h_near_d")),
        _ if f.seen.net.is_none() => (tr("ph.h_no_net").into(), tr("ph.h_no_net_d")),
        Stage::Away(d) => (trf("ph.h_away", &[&called(&d)]), tr("ph.h_away_d")),
        Stage::Off => (tr("ph.h_off").into(), tr("ph.h_off_d")),
        Stage::Silent => (tr("ph.h_silent").into(), tr("ph.h_silent_d")),
        Stage::None => (tr("ph.h_none").into(), tr("ph.h_none_d")),
        Stage::NotHere => (tr("ph.link").into(), tr("ph.h_none_d")),
    }
}

/// Beside the phone, in words; only what asks for something, or what the picture cannot say.
fn battery_words(b: Option<Battery>) -> (&'static str, Level) {
    match b {
        None => (tr("ph.b_unknown"), Level::Info),
        Some(b) if b.low() => (tr("ph.b_low"), Level::Warn),
        Some(b) if b.charging => (tr("ph.b_charging"), Level::Ok),
        Some(_) => ("", Level::Info),
    }
}

/// The firewall in the way of a program that is here: what the row says.
fn wall(f: &Facts, a: App) -> Option<(String, String)> {
    if !f.here(a) {
        return None;
    }
    match f.seen.wall(a) {
        Wall::Closed => Some((tr("ph.w_closed").into(), trf("ph.w_closed_d", &[&name(a)]))),
        Wall::Moved(_) => Some((tr("ph.w_closed").into(), tr("ph.w_moved_d").into())),
        _ => None,
    }
}

/// Something to look at when the phone does not appear. `well`: this PC's side is seen to be fine;
/// None: only the person can tell.
#[derive(Debug, Clone, PartialEq)]
struct Cause {
    well: Option<bool>,
    title: String,
    say: String,
    fire: Option<App>,
}

fn causes(f: &Facts) -> Vec<Cause> {
    let cause = |well, title: String, say: String| Cause { well, title, say, fire: None };
    let two = |a: String, b: &'static str| format!("{a} {}", tr(b));
    let mut v = vec![match &f.seen.net {
        None => cause(Some(false), tr("ph.l_net").into(), tr("ph.l_no_net").into()),
        Some(n) if !n.wifi => cause(Some(true), tr("ph.l_net").into(), two(tr("ph.l_cable").into(), "ph.l_net_you")),
        Some(n) => cause(Some(true), tr("ph.l_net").into(), two(n.name.as_ref().map_or(tr("ph.l_wifi_no").into(), |n| trf("ph.l_wifi", &[&own(n)])), "ph.l_net_you")),
    }];
    for a in App::ALL.into_iter().filter(|a| f.here(*a)) {
        let t = trf("ph.l_wall", &[&name(a)]);
        v.push(match f.seen.wall(a) {
            Wall::Off | Wall::Open => cause(Some(true), t, tr("ph.l_wall_ok").into()),
            Wall::Closed | Wall::Moved(_) => Cause { fire: Some(a), ..cause(Some(false), t, wall(f, a).unwrap_or_default().1) },
            Wall::Other(who) => {
                let (x, y) = a.ports();
                cause(None, t, trf("ph.l_wall_other", &[&ltr(who), &ltr(&if x == y { x.to_string() } else { format!("{x}-{y}") })]))
            }
            Wall::NoNet | Wall::Unknown => cause(None, t, tr("ph.l_wall_unknown").into()),
        });
    }
    v.push(cause(None, tr("ph.l_app").into(), tr("ph.l_app_d").into()));
    v.push(cause(None, tr("ph.l_guest").into(), tr("ph.l_guest_you").into()));
    let vpn = f.seen.vpn.iter().filter(|n| !n.starts_with("tailscale")).take(3).map(|n| ltr(n)).collect::<Vec<_>>().join(", ");
    v.push(if vpn.is_empty() { cause(None, tr("ph.l_vpn").into(), tr("ph.l_vpn_you").into()) } else { cause(Some(false), tr("ph.l_vpn").into(), trf("ph.l_vpn_yes", &[&vpn])) });
    v
}

/// For [`crate::glance::phone`]. A KDE Connect that does not run is not asked.
pub async fn short() -> Option<(String, bool)> {
    let Link::On(v) = kdeconnect::read().await else { return None };
    in_short(&v)
}

fn in_short(v: &[Device]) -> Option<(String, bool)> {
    let mut hands = v.iter().filter(|d| d.hand() && d.paired);
    let Some(d) = hands.clone().find(|d| d.near) else { return hands.next().map(|_| (tr("ph.short_away").into(), false)) };
    Some(match d.battery {
        Some(b) => (trf("nw.pair", &[&called(d), &ltr(&super::machine::percent(b.charge.into()))]), b.low()),
        None => (called(d), false),
    })
}

// ------------------------------------------------------------------------------------------- the page

struct Ui {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    status: Rc<Status>,
    /// answers a phone that asks, at the heading
    answer: gtk::Button,
    page: Page,
    facts: RefCell<Option<Facts>>,
    /// what the rooms were built for; a battery alone builds nothing anew
    built: RefCell<Option<Facts>>,
    /// the one of several that is shown
    chosen: RefCell<String>,
    phone: RefCell<Option<(Handset, gtk::Label)>>,
    found: RefCell<Option<ThingList>>,
    /// "iPhone" was chosen for the steps
    iphone: Cell<bool>,
    /// we asked this one, and how that ended for the last one
    asked: RefCell<Option<String>>,
    refused: RefCell<Option<String>>,
    reading: Cell<bool>,
    again: Cell<bool>,
    soon: Cell<bool>,
    watch: RefCell<Option<kdeconnect::Watch>>,
    active: RefCell<Option<glib::SignalHandlerId>>,
}

impl Drop for Ui {
    fn drop(&mut self) {
        if let (Some(st), Some(h)) = (self.st.upgrade(), self.active.take()) {
            st.win.disconnect(h);
        }
    }
}

/// The facts without what changes all the time.
fn shape(f: &Facts) -> Facts {
    let mut f = f.clone();
    if let Link::On(v) = &mut f.link {
        v.iter_mut().for_each(|d| d.battery = None);
        // (those that are only seen have rows of their own, which follow by themselves)
        v.retain(|d| d.paired);
    }
    f
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let at = st.take_at();
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let status = status(st);
        let page = page(st, &status);
        let answer = main_button(tr("ph.answer"));
        answer.set_visible(false);
        status.end(&answer);
        let w = Rc::downgrade(st);
        answer.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                open_app(&st, App::KdeConnect);
            }
        });
        page.put(&loading(3));
        holder.append(&page.widget());
        let ui = Rc::new(Ui {
            st: Rc::downgrade(st),
            ctx: ctx.clone(),
            status,
            answer,
            page,
            facts: RefCell::default(),
            built: RefCell::default(),
            chosen: RefCell::default(),
            phone: RefCell::default(),
            found: RefCell::default(),
            iphone: Cell::new(false),
            asked: RefCell::default(),
            refused: RefCell::default(),
            reading: Cell::new(false),
            again: Cell::new(false),
            soon: Cell::new(false),
            watch: RefCell::default(),
            active: RefCell::default(),
        });
        ui.read(at);
        // back from KDE Connect's or LocalSend's window, or from a network's settings
        let w = Rc::downgrade(&ui);
        ui.active.replace(Some(st.win.connect_is_active_notify(move |win| {
            if let Some(u) = w.upgrade().filter(|_| win.is_active()) {
                u.stir();
            }
        })));
        let w = Rc::downgrade(&ui);
        st.spawn(async move {
            let w2 = w.clone();
            let watch = kdeconnect::watch(move || {
                if let Some(u) = w2.upgrade() {
                    u.stir();
                }
            })
            .await;
            if let Some(u) = w.upgrade() {
                u.watch.replace(watch);
            }
        });
        st.keep(ui);
    });
    holder.upcast()
}

impl Ui {
    fn read(self: &Rc<Self>, at: Option<String>) {
        let Some(st) = self.st.upgrade() else { return };
        if self.reading.replace(true) {
            return self.again.set(true);
        }
        let here = App::ALL.map(|a| self.ctx.installed.contains_key(a.id()));
        let w = Rc::downgrade(self);
        st.spawn(async move {
            let link = kdeconnect::read().await;
            let seen = engine::bg(phone::read).await;
            let Some(u) = w.upgrade() else { return };
            // (the service is there: so the program is, whatever package it came with)
            let here = [here[0], here[1] || link != Link::Off];
            u.facts.replace(Some(Facts { seen, link, here }));
            u.answered();
            u.show();
            if let Some(at) = at {
                arrive_at(&u.page.root, &at);
            }
            press(&u.page.root);
            u.reading.set(false);
            if u.again.take() {
                u.read(None);
            }
        });
    }

    /// Something was told: read a moment later, once for all that come together.
    fn stir(self: &Rc<Self>) {
        if self.soon.replace(true) {
            return;
        }
        let w = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(400), move || {
            if let Some(u) = w.upgrade() {
                u.soon.set(false);
                u.read(None);
            }
        });
    }

    /// What became of the phone we asked.
    fn answered(&self) {
        let Some(id) = self.asked.borrow().clone() else { return };
        let f = self.facts.borrow();
        let d = f.as_ref().and_then(|f| f.devices().iter().find(|d| d.id == id));
        match d {
            Some(d) if d.asked => return,
            Some(d) if d.paired => {
                if let Some(st) = self.st.upgrade() {
                    st.toast(&trf("ph.paired_now", &[&called(d)]));
                }
            }
            _ => drop(self.refused.replace(Some(id))),
        }
        self.asked.replace(None);
    }

    fn show(self: &Rc<Self>) {
        let Some(f) = self.facts.borrow().clone() else { return };
        let (title, sub) = head(&f);
        self.status.say(&title, sub);
        self.answer.set_visible(f.devices().iter().any(|d| d.asks && !d.paired));
        let new = shape(&f);
        if self.built.borrow().as_ref() != Some(&new) {
            self.built.replace(Some(new));
            self.lay(&f);
        }
        self.tell(&f);
    }

    fn lay(self: &Rc<Self>, f: &Facts) {
        let Some(st) = self.st.upgrade() else { return };
        self.page.clear();
        self.phone.replace(None);
        self.found.replace(None);
        let stage = f.stage();
        match &stage {
            Stage::Near(v) => self.page.put(&self.phone_room(v)),
            Stage::Away(d) => self.page.put(&self.away_room(d)),
            Stage::Off | Stage::Silent => self.page.put(&self.off_room(&st)),
            Stage::NotHere | Stage::None => self.page.put(&self.pair_room(&st, f, stage == Stage::NotHere, false)),
        }
        self.page.put(&self.files_room(&st, f));
        if let Some(o) = self.others_room(&st, f, &stage) {
            self.page.put(&o);
        }
        self.page.put(&self.lost_room(&st, f));
        self.page.last(&links("", &[link_row(&st, Sign::Glyph("phone"), tr("ph.more"), tr("ph.more_d"), To::App("kdeconnect-app"))]));
    }

    /// The battery, and those that were seen.
    fn tell(self: &Rc<Self>, f: &Facts) {
        if let Some((h, words)) = self.phone.borrow().as_ref() {
            let d = match f.stage() {
                Stage::Near(v) => self.shown(&v).cloned(),
                Stage::Away(d) => Some(Device { battery: None, ..d }),
                _ => None,
            };
            if let Some(d) = d {
                h.show(d.kind, d.battery);
                if d.near {
                    let (t, l) = battery_words(d.battery);
                    words.set_text(t);
                    words.set_visible(!t.is_empty());
                    for (c, on) in [("ph-low", l == Level::Warn), ("ph-well", l == Level::Ok)] {
                        if on { words.add_css_class(c) } else { words.remove_css_class(c) }
                    }
                }
            }
        }
        let Some(l) = self.found.take() else { return };
        let new: Vec<(String, Device)> = f.devices().iter().filter(|d| d.hand() && d.near && !d.paired).map(|d| (d.id.clone(), d.clone())).collect();
        // (another row where nothing was found yet; it is no thing)
        let none = new.is_empty();
        l.renew(&new, |id, d| self.new_phone(id, d), |r, d| self.say_new(r, d));
        if let Some(w) = l.root.next_sibling() {
            w.set_visible(none);
        }
        self.found.replace(Some(l));
    }

    fn shown<'a>(&self, v: &'a [Device]) -> Option<&'a Device> {
        let id = self.chosen.borrow();
        v.iter().find(|d| d.id == *id).or(v.first())
    }

    fn now(&self) -> Option<Device> {
        let f = self.facts.borrow();
        let Stage::Near(v) = f.as_ref()?.stage() else { return None };
        self.shown(&v).cloned()
    }

    // --------------------------------------------------------------------------- the phone that is here

    fn phone_room(self: &Rc<Self>, v: &[Device]) -> gtk::Box {
        let Some(d) = self.shown(v) else { return gtk::Box::new(gtk::Orientation::Vertical, 0) };
        let g = group("", "");
        if v.len() > 1 {
            let names: Vec<(String, String)> = v.iter().take(4).map(|d| (d.id.clone(), called(d))).collect();
            let c = seg(tr("ph.which"), &names.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>(), &d.id);
            let w = Rc::downgrade(self);
            c.on_change(move |id| {
                let (w, id) = (w.clone(), id.to_string());
                // (not from inside the control that goes with the room)
                glib::idle_add_local_once(move || {
                    if let Some(u) = w.upgrade() {
                        u.chosen.replace(id);
                        u.built.replace(None);
                        u.show();
                    }
                });
            });
            g.add_free(c.widget());
            if let Some(st) = self.st.upgrade() {
                st.keep(Rc::new(c));
            }
        }
        let (line, col, words) = self.beside_phone();
        if d.can.take_files {
            let b = main_button(tr("ph.send_files"));
            b.add_css_class("ph-send");
            let w = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(u) = w.upgrade() {
                    u.choose_files();
                }
            });
            col.append(&b);
            col.append(&label(tr("ph.drop"), &["ph-say"]));
            self.takes_drops(&g.root);
        } else {
            col.append(&label(tr("ph.no_files"), &["ph-say"]));
        }
        let two = gtk::Box::new(gtk::Orientation::Horizontal, theme::rem(0.6));
        two.add_css_class("ph-two");
        if d.can.take_copied {
            let b = button(tr("ph.send_copied"));
            b.set_tooltip_text(Some(tr("ph.send_copied_d")));
            let w = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(u) = w.upgrade() {
                    u.tells(|id| async move { kdeconnect::send_copied(&id).await }, tr("ph.sent_copied").into());
                }
            });
            two.append(&b);
        }
        if d.can.ring {
            let b = button(tr("ph.ring"));
            b.set_tooltip_text(Some(tr("ph.ring_d")));
            let w = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(u) = w.upgrade() {
                    u.tells(|id| async move { kdeconnect::ring(&id).await }, tr("ph.rings").into());
                }
            });
            two.append(&b);
        }
        col.append(&two);
        g.add_free(&line);
        let f = g.fold(tr("ph.from"), "");
        for (who, k) in [("Android", "ph.from_and"), ("iPhone", "ph.from_ios")] {
            f.add(&Row::new(Sign::None, who, tr(k)));
        }
        self.words(words);
        g.root
    }

    /// The picture, and beside it a column with the battery in words first.
    fn beside_phone(&self) -> (gtk::Box, gtk::Box, (Handset, gtk::Label)) {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, theme::rem(1.6));
        line.add_css_class("ph-hero");
        let h = Handset::new();
        line.append(&h);
        let col = gtk::Box::new(gtk::Orientation::Vertical, theme::rem(0.5));
        col.set_hexpand(true);
        col.set_valign(gtk::Align::Center);
        let words = label("", &["ph-battery"]);
        words.set_visible(false);
        col.append(&words);
        line.append(&col);
        (line, col, (h, words))
    }

    fn words(&self, w: (Handset, gtk::Label)) {
        self.phone.replace(Some(w));
    }

    fn away_room(self: &Rc<Self>, _: &Device) -> gtk::Box {
        let g = group("", "");
        let (line, col, words) = self.beside_phone();
        col.append(&label(tr("ph.away_1"), &[]));
        col.append(&label(tr("ph.away_2"), &["ph-say"]));
        let b = button(tr("ph.look"));
        b.set_halign(gtk::Align::Start);
        self.looks(&b);
        col.append(&b);
        g.add_free(&line);
        self.words(words);
        g.root
    }

    fn off_room(self: &Rc<Self>, st: &Rc<Studio>) -> gtk::Box {
        let w = Rc::downgrade(st);
        void(Void::Empty, tr("ph.off_t"), tr("ph.off_d"), Some((tr("ph.start"), Box::new(move || {
            if let Some(st) = w.upgrade() {
                open_app(&st, App::KdeConnect);
            }
        }))))
    }

    /// Files dropped anywhere on the room go to the phone.
    fn takes_drops(self: &Rc<Self>, on: &gtk::Box) {
        on.add_css_class("ph-drop");
        let t = gtk::DropTarget::new(gtk::gdk::FileList::static_type(), gtk::gdk::DragAction::COPY);
        let w = Rc::downgrade(self);
        t.connect_drop(move |_, v, _, _| {
            let files = v.get::<gtk::gdk::FileList>().map(|l| l.files()).unwrap_or_default();
            let Some(u) = w.upgrade().filter(|_| !files.is_empty()) else { return false };
            u.send(&files);
            true
        });
        on.add_controller(t);
    }

    fn choose_files(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let d = gtk::FileDialog::builder().title(tr("ph.send_files")).accept_label(tr("ph.send_verb")).modal(true).build();
        let w = Rc::downgrade(self);
        d.open_multiple(Some(&st.win), gio::Cancellable::NONE, move |r| {
            let (Some(u), Ok(l)) = (w.upgrade(), r) else { return };
            let files: Vec<gio::File> = (0..l.n_items()).filter_map(|i| l.item(i).and_downcast()).collect();
            u.send(&files);
        });
    }

    fn send(self: &Rc<Self>, files: &[gio::File]) {
        let Some(st) = self.st.upgrade() else { return };
        match kdeconnect::files(files) {
            Err(No::Folder) => st.toast(tr("ph.e_folder")),
            Err(No::Unread) => st.toast(tr("ph.e_unread")),
            Ok(l) if l.is_empty() => {}
            Ok(l) => {
                let said = trn("ph.handed", l.len(), &[]);
                self.tells(move |id| async move { kdeconnect::send(&id, &l).await }, said);
            }
        }
    }

    /// Ask the phone that is shown for something, and say what came of it.
    fn tells<F: std::future::Future<Output = bool> + 'static>(self: &Rc<Self>, f: impl FnOnce(String) -> F, said: String) {
        let (Some(st), Some(d)) = (self.st.upgrade(), self.now()) else { return };
        let (work, w) = (f(d.id), self.st.clone());
        st.spawn(async move {
            let ok = work.await;
            if let Some(st) = w.upgrade() {
                st.toast(if ok { &said } else { tr("ph.e_away") });
            }
        });
    }

    fn looks(self: &Rc<Self>, b: &gtk::Button) {
        let w = Rc::downgrade(self);
        b.connect_clicked(move |b| {
            let Some(st) = w.upgrade().and_then(|u| u.st.upgrade()) else { return };
            b.set_sensitive(false);
            let (w, b) = (w.clone(), b.downgrade());
            st.spawn(async move {
                kdeconnect::look_again().await;
                glib::timeout_future(Duration::from_secs(3)).await;
                if let Some(b) = b.upgrade() {
                    b.set_sensitive(true);
                }
                if let Some(u) = w.upgrade() {
                    u.read(None);
                }
            });
        });
    }

    // --------------------------------------------------------------------------------------- pairing

    /// The steps from nothing to a phone that is connected.
    /// `another`: in a fold that has said it already.
    fn pair_room(self: &Rc<Self>, st: &Rc<Studio>, f: &Facts, install: bool, another: bool) -> gtk::Box {
        let g = group(if another { "" } else { tr("ph.p_pair") }, "");
        if another {
            g.root.remove_css_class("room");
            g.root.remove_css_class("k-room");
        }
        g.root.set_widget_name("at-together");
        let c = seg(tr("ph.which_kind"), &[("android", "Android"), ("iphone", "iPhone")], if self.iphone.get() { "iphone" } else { "android" });
        if another { g.add_free(c.widget()) } else { g.beside(c.widget()) }
        self.wall_row(st, f, App::KdeConnect, &g);
        let mut n = 0;
        let mut step = |t: String, under: &str| {
            n += 1;
            let l = gtk::Box::new(gtk::Orientation::Vertical, 0);
            l.set_hexpand(true);
            l.append(&label(&trf("nw.step", &[&ltr(&n.to_string()), &t]), &["ph-step"]));
            let u = label(under, &["ph-say"]);
            u.set_visible(!under.is_empty());
            l.append(&u);
            (l, u)
        };
        if install {
            let (l, _) = step(tr("ph.s_install").into(), tr("ph.s_install_d"));
            let b = main_button(tr("ph.s_see"));
            b.set_halign(gtk::Align::Start);
            b.add_css_class("ph-under");
            let w = Rc::downgrade(st);
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    st.go_at("center-apps", Some(App::KdeConnect.id().into()));
                }
            });
            l.append(&b);
            g.add_free(&l);
        }
        let line = gtk::Box::new(gtk::Orientation::Horizontal, theme::rem(1.2));
        let words = gtk::Box::new(gtk::Orientation::Vertical, theme::rem(0.9));
        words.set_hexpand(true);
        let (get, _) = step(tr("ph.s_get").into(), tr("ph.s_get_d"));
        words.append(&get);
        let net = f.seen.net.as_ref().and_then(|n| n.name.as_ref().filter(|_| n.wifi)).map_or_else(|| tr("ph.s_net").to_string(), |n| trf("ph.s_net_named", &[&own(n)]));
        let (open, os) = step(net, "");
        words.append(&open);
        line.append(&words);
        let code = Qr::new();
        line.append(&code);
        g.add_free(&line);
        let shown = {
            let (code, os) = (code.downgrade(), os.downgrade());
            move |iphone: bool| {
                if let (Some(c), Some(os)) = (code.upgrade(), os.upgrade()) {
                    c.show(if iphone { qr::IPHONE } else { qr::ANDROID }, tr(if iphone { "ph.qr_ios" } else { "ph.qr_and" }));
                    os.set_visible(true);
                    os.set_text(tr(if iphone { "ph.s_ios" } else { "ph.s_and" }));
                }
            }
        };
        shown(self.iphone.get());
        let w = Rc::downgrade(self);
        c.on_change(move |id| {
            shown(id == "iphone");
            if let Some(u) = w.upgrade() {
                u.iphone.set(id == "iphone");
            }
        });
        st.keep(Rc::new(c));
        if !install {
            let (l, _) = step(tr("ph.s_here").into(), "");
            g.add_free(&l);
            self.seen_list(&g);
        }
        g.root
    }

    /// The phones that are near and not paired, or that none is.
    fn seen_list(self: &Rc<Self>, g: &Group) {
        let l = thing_list(tr("ph.s_here"));
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.append(&l.root);
        let none = Row::new(Sign::Glyph("find"), tr("ph.none_yet"), tr("ph.none_yet_d"));
        let look = small_button(tr("ph.look"));
        self.looks(&look);
        none.end_named(&look, None);
        b.append(&none);
        g.add(&b);
        self.found.replace(Some(l));
    }

    fn new_phone(self: &Rc<Self>, id: &str, d: &Device) -> ThingRow {
        let r = thing_row(Sign::Glyph("phone"), &called(d), "", Level::Info);
        let act = |verb: &str, f: fn(&Rc<Ui>, String)| {
            let (w, id) = (Rc::downgrade(self), id.to_string());
            r.act(verb, move || {
                if let Some(u) = w.upgrade() {
                    f(&u, id.clone());
                }
            })
        };
        act(tr("nw.connect"), |u, id| u.ask(id)).set_widget_name("ask");
        act(tr("common.cancel"), |u, id| u.ask_no_more(id)).set_widget_name("stop");
        r
    }

    fn say_new(&self, r: &ThingRow, d: &Device) {
        let waits = d.asked;
        let (says, l) = match (d.asks, waits, &d.code) {
            (true, ..) => (tr("ph.d_asks").to_string(), Level::Warn),
            (_, true, Some(c)) => (trf("ph.d_code", &[&ltr(c)]), Level::Ok),
            (_, true, None) => (tr("ph.d_asked").into(), Level::Info),
            _ if self.refused.borrow().as_ref() == Some(&d.id) => (tr("ph.d_refused").into(), Level::Warn),
            _ => (tr("ph.d_new").into(), Level::Info),
        };
        r.say(&says, l);
        for (n, on) in [("ask", !d.asks && !waits), ("stop", waits)] {
            if let Some(b) = child(r.row.upcast_ref(), n) {
                b.set_visible(on);
            }
        }
    }

    fn ask(self: &Rc<Self>, id: String) {
        let Some(st) = self.st.upgrade() else { return };
        self.refused.replace(None);
        let w = Rc::downgrade(self);
        st.spawn(async move {
            let ok = kdeconnect::ask(&id).await;
            let Some(u) = w.upgrade() else { return };
            if !ok {
                u.refused.replace(Some(id));
                return u.read(None);
            }
            // (its state is told by the service; until then a reading could say "not asked")
            glib::timeout_future(Duration::from_millis(300)).await;
            u.asked.replace(Some(id));
            u.read(None);
            glib::timeout_future(PATIENCE).await;
            u.read(None);
        });
    }

    fn ask_no_more(self: &Rc<Self>, id: String) {
        let Some(st) = self.st.upgrade() else { return };
        // (it is the person's own doing: nobody refused)
        self.asked.replace(None);
        let w = Rc::downgrade(self);
        st.spawn(async move {
            kdeconnect::ask_no_more(&id).await;
            if let Some(u) = w.upgrade() {
                u.read(None);
            }
        });
    }

    // ------------------------------------------------------------------------------- the rooms beside

    fn wall_row(&self, st: &Rc<Studio>, f: &Facts, a: App, g: &Group) {
        let Some((title, says)) = wall(f, a) else { return };
        let r = Row::new(Sign::Glyph("shield"), &title, "");
        r.what_is(&says, Level::Warn);
        let b = small_button(tr("ph.let_in"));
        b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("ph.let_in"), name(a)))]);
        self.leads_to_wall(st, &b, a);
        r.end_named(&b, None);
        g.add(&r);
    }

    fn leads_to_wall(&self, st: &Rc<Studio>, b: &gtk::Button, a: App) {
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.go_at(crate::order::THING, Some(setting(a).into()));
            }
        });
    }

    /// LocalSend: a file now and then, to any device, without pairing.
    fn files_room(self: &Rc<Self>, st: &Rc<Studio>, f: &Facts) -> gtk::Box {
        let g = group(tr("ph.p_send"), "");
        g.root.set_widget_name("at-send");
        let here = f.here(App::LocalSend);
        let says = if !here {
            tr("ph.ls_not")
        } else if !f.seen.localsend_runs {
            tr("ph.ls_closed")
        } else if f.seen.localsend_listens {
            tr("ph.ls_ready")
        } else {
            tr("ph.ls_deaf")
        };
        let r = thing_row(Sign::Pic(crate::changes::app_icon(&self.ctx, Some(App::LocalSend.id()), name(App::LocalSend), 32)), name(App::LocalSend), says, Level::Info);
        let w = Rc::downgrade(st);
        r.act(tr(if here { "ph.ls_open" } else { "ph.ls_see" }), move || {
            let Some(st) = w.upgrade() else { return };
            if here { open_app(&st, App::LocalSend) } else { st.go_at("center-apps", Some(App::LocalSend.id().into())) }
        });
        g.add(&r.row);
        self.wall_row(st, f, App::LocalSend, &g);
        g.root
    }

    /// The others that are paired, and the way to one more.
    fn others_room(self: &Rc<Self>, st: &Rc<Studio>, f: &Facts, stage: &Stage) -> Option<gtk::Box> {
        let main: &[Device] = match stage {
            Stage::Near(v) => v,
            Stage::Away(d) => std::slice::from_ref(d),
            _ => return None,
        };
        let more: Vec<&Device> = f.devices().iter().filter(|d| d.paired && !main.iter().any(|m| m.id == d.id)).collect();
        let g = group(if more.is_empty() { "" } else { tr("ph.others") }, "");
        for d in more {
            let r = thing_row(Sign::Glyph(if d.kind == Kind::Other { "dev" } else { "phone" }), &called(d), tr(if d.near { "ph.d_near" } else { "ph.d_away" }), if d.near { Level::Ok } else { Level::Info });
            r.row.lit(d.near);
            g.add(&r.row);
        }
        let fold = g.fold(tr("ph.another"), "");
        fold.add(&self.pair_room(st, f, false, true));
        Some(g.root)
    }

    fn lost_room(self: &Rc<Self>, st: &Rc<Studio>, f: &Facts) -> gtk::Box {
        let g = group("", "");
        let fold = g.fold(tr("ph.t_lost"), tr("ph.l_sub"));
        let fold = inside(&fold, "at-lost");
        for c in causes(f) {
            let r = Row::new(Sign::Glyph(match c.well {
                Some(true) => "check",
                Some(false) => "warn",
                None => "phone",
            }), &c.title, &c.say);
            if let Some(a) = c.fire {
                let b = small_button(tr("ph.let_in"));
                self.leads_to_wall(st, &b, a);
                r.end_named(&b, None);
            }
            fold.append(&r);
        }
        if let Some(ip) = f.seen.net.as_ref().and_then(|n| n.address.as_ref()) {
            let a = fact_row(tr("ph.l_ip"), ip);
            a.row.set_what(tr("ph.l_ip_you"));
            a.copy();
            fold.append(&a.row);
        }
        g.root
    }
}

/// A box in a fold that is a place of its own: who is led there finds the fold open.
pub fn inside(f: &Fold, name: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.set_widget_name(name);
    f.add(&b);
    b
}

/// ANDALUS_CENTER_PHONE_PRESS=<text>: press the button with these words, once (pictures and tests).
pub fn press(root: &impl IsA<gtk::Widget>) {
    thread_local!(static LEFT: RefCell<Option<String>> = RefCell::new(std::env::var("ANDALUS_CENTER_PHONE_PRESS").ok()));
    fn find(w: &gtk::Widget, text: &str) -> Option<gtk::Button> {
        w.downcast_ref::<gtk::Button>().filter(|b| b.label().is_some_and(|l| l == text) && b.is_visible()).cloned().or_else(|| std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| find(&c, text)))
    }
    let b = LEFT.with_borrow(|t| find(root.upcast_ref(), t.as_deref()?));
    if let Some(b) = b {
        LEFT.take();
        b.emit_clicked();
    }
}

/// A child by its name, however deep.
fn child(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if w.widget_name() == name {
        return Some(w.clone());
    }
    std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| child(&c, name))
}

/// Its own window. (For KDE Connect that also starts its service.)
fn open_app(st: &Rc<Studio>, a: App) {
    let (programs, menu): (&[&str], &[&str]) = match a {
        App::LocalSend => (&["localsend", "localsend_app"], &["org.localsend.localsend_app.desktop", "localsend.desktop", "localsend_app.desktop"]),
        App::KdeConnect => (&["kdeconnect-app"], &["org.kde.kdeconnect.app.desktop"]),
    };
    if let Some(p) = programs.iter().find(|p| glib::find_program_in_path(p).is_some()) {
        return widgets::launch(st, p);
    }
    match menu.iter().find_map(|d| roles::find_desktop(d)) {
        Some(p) => widgets::launch_with(st, "gio", &["launch", &p.to_string_lossy()]),
        None => st.toast(&trf("ph.no_open", &[&name(a)])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::phone::Net;

    fn net() -> Net {
        Net { range: "192.168.1.0/24".into(), device: "wlan0".into(), address: Some("192.168.1.23".into()), wifi: true, name: Some("Home".into()) }
    }

    fn facts(w: Wall, link: Link, here: bool) -> Facts {
        Facts { seen: Seen::new(Some(net()), vec![], true, true, [w.clone(), w]), link, here: [here; 2] }
    }

    fn phone(paired: bool, near: bool) -> Device {
        Device { id: "a".into(), name: "Sara's phone".into(), kind: Kind::Phone, paired, near, ..Device::default() }
    }

    #[test]
    fn the_page_is_about_the_phone_that_is_here() {
        let of = |v: Vec<Device>| facts(Wall::Open, Link::On(v), true).stage();
        assert_eq!(of(vec![]), Stage::None);
        assert_eq!(of(vec![phone(false, true)]), Stage::None);
        assert_eq!(of(vec![phone(true, false)]), Stage::Away(phone(true, false)));
        assert_eq!(of(vec![phone(true, false), phone(true, true)]), Stage::Near(vec![phone(true, true)]));
        // another PC is not the phone
        assert_eq!(of(vec![Device { kind: Kind::Other, ..phone(true, true) }]), Stage::None);
        assert_eq!(facts(Wall::Open, Link::Off, true).stage(), Stage::Off);
        assert_eq!(facts(Wall::Open, Link::Off, false).stage(), Stage::NotHere);
    }

    #[test]
    fn a_low_battery_is_said_in_words() {
        let b = |charge, charging| battery_words(Some(Battery { charge, charging }));
        assert_eq!(b(12, false), (tr("ph.b_low"), Level::Warn));
        assert_eq!(b(12, true), (tr("ph.b_charging"), Level::Ok));
        assert_eq!(b(72, false).0, "");
        assert_eq!(battery_words(None).0, tr("ph.b_unknown"));
        let with = |c| Device { battery: Some(Battery { charge: c, charging: false }), ..phone(true, true) };
        let (says, low) = in_short(&[with(72)]).unwrap();
        assert!(says.contains("Sara's phone") && says.contains("72") && !low);
        assert!(in_short(&[with(9)]).unwrap().1);
        assert_eq!(in_short(&[phone(false, true)]), None);
    }

    #[test]
    fn the_firewall_is_named_only_where_it_is_in_the_way() {
        let of = |w: Wall, here| wall(&facts(w, Link::Off, here), App::LocalSend);
        assert!(of(Wall::Closed, true).is_some());
        assert_eq!(of(Wall::Moved("10.0.0.0/24".into()), true).unwrap().1, tr("ph.w_moved_d"));
        assert_eq!(of(Wall::Closed, false), None, "nothing is let in for a program that is not here");
        for w in [Wall::Off, Wall::Open, Wall::Other("firewalld"), Wall::NoNet, Wall::Unknown] {
            assert_eq!(of(w, true), None);
        }
    }

    #[test]
    fn the_causes_name_what_is_here() {
        let mut f = facts(Wall::Open, Link::On(vec![]), true);
        assert!(crate::widgets::plain(&causes(&f)[0].say).contains("Home"));
        assert_eq!(causes(&f).iter().map(|c| c.well).collect::<Vec<_>>(), [Some(true), Some(true), Some(true), None, None, None]);
        f.seen = Seen::new(None, vec!["wg0".into(), "tailscale0".into()], false, false, [Wall::NoNet, Wall::NoNet]);
        f.here = [false; 2];
        let v = causes(&f);
        assert_eq!(v.iter().map(|c| c.well).collect::<Vec<_>>(), [Some(false), None, None, Some(false)]);
        assert!(!v[3].say.contains("tailscale"));
    }

    #[test]
    fn a_battery_alone_builds_nothing_anew() {
        let of = |c, seen: bool| {
            let mut v = vec![Device { battery: Some(Battery { charge: c, charging: false }), ..phone(true, true) }];
            if seen {
                v.push(Device { id: "b".into(), ..phone(false, true) });
            }
            shape(&facts(Wall::Open, Link::On(v), true))
        };
        assert_eq!(of(50, false), of(49, true));
    }

    #[test]
    fn the_catalog_has_both_apps_and_their_settings_are_there() {
        let cat = andalus_core::catalog::Catalog::load().unwrap();
        let t = andalus_core::tweaks::load().unwrap();
        for a in App::ALL {
            assert!(cat.app(a.id()).is_some() && t.iter().any(|t| t.id == setting(a)));
        }
    }
}
