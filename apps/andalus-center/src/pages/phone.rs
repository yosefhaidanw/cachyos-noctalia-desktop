//! "Phone and sharing": which program fits (LocalSend for files now and then, KDE Connect for phone
//! and PC working together), its steps with their true state, and what to look at when the phone is
//! not found. Reached from Apps, "I come from Windows" and the search. What can be seen of this PC is
//! read by core's `phone` and by `kdeconnect`; the firewall is opened by the tweak that exists for it,
//! through the review. Nothing is paired and no service is started here: KDE Connect's own window does
//! that. The page is read anew when KDE Connect tells of a change and when the window comes back to
//! the front; nothing asks again and again.
use super::home::{heading, room};
use crate::engine::{self, Ctx, TState};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf, tx};
use crate::kdeconnect::{self, Device, Link};
use crate::pic::Pic;
use crate::shelf::{self, Head, Shelf};
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::phone::{self, App, Seen, Wall};
use andalus_core::profile::Profile;
use andalus_core::roles;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// Its tabs, as the search and ANDALUS_CENTER_OPEN name them, and the words they are found by.
pub const PLACES: [(&str, &str, &str); 3] = [
    ("send", "ph.t_send", "localsend airdrop nearby quick share send receive files photos wifi إرسال استقبال صور ملفات"),
    ("together", "ph.t_together", "kde connect phone link notifications clipboard sms pair media إشعارات حافظة اقتران ربط"),
    ("lost", "ph.t_lost", "phone not found cannot see discover same network guest firewall vpn لا يظهر الهاتف لا يتصل شبكة ضيوف جدار"),
];

const ASK: usize = 0;
const LOST: usize = 3;

pub fn load_css() {
    theme::sheet(include_str!("../phone.css"), 15);
}

fn name(a: App) -> &'static str {
    match a {
        App::LocalSend => "LocalSend",
        App::KdeConnect => "KDE Connect",
    }
}

fn tab_of(a: App) -> usize {
    match a {
        App::LocalSend => 1,
        App::KdeConnect => 2,
    }
}

// ------------------------------------------------------------------------------- what is so, in steps

/// All that is known now.
#[derive(Debug, Clone, PartialEq)]
struct Facts {
    seen: Seen,
    link: Link,
    here: [bool; 2],
    rule: Rule,
}

/// What the tweak for the home network says of itself.
#[derive(Debug, Clone, PartialEq)]
enum Rule {
    Offer,
    /// its rules are there already
    There,
    /// not on this PC, and why
    Cannot(String),
}

impl Facts {
    fn here(&self, a: App) -> bool {
        self.here[usize::from(a == App::KdeConnect)]
    }

    fn devices(&self) -> &[Device] {
        if let Link::On(v) = &self.link { v } else { &[] }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Install(App),
    Open(App),
    Firewall,
    /// the tweak on its own page
    Tweak,
    Tab(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sign {
    /// so it is
    Done,
    /// something is in the way
    Warn,
    /// not yet, or only the person can know
    Todo,
    /// something before it comes first
    Later,
}

#[derive(Debug, Clone, PartialEq)]
struct Step {
    sign: Sign,
    title: String,
    /// what is seen from here
    say: String,
    /// what the person looks at
    you: String,
    act: Option<(String, Act)>,
    quiet: Option<(String, Act)>,
    devices: Vec<Device>,
}

impl Step {
    fn new(sign: Sign, title: String, say: String) -> Step {
        Step { sign, title, say, you: String::new(), act: None, quiet: None, devices: vec![] }
    }

    fn act(mut self, text: String, a: Act) -> Step {
        self.act = Some((text, a));
        self
    }
}

fn install(f: &Facts, a: App) -> Step {
    let title = trf("ph.on_pc", &[&name(a)]);
    if f.here(a) { Step::new(Sign::Done, title, tr("ph.here").into()) } else { Step::new(Sign::Todo, title, tr("ph.not_here").into()).act(tr("ph.install").into(), Act::Install(a)) }
}

fn run(f: &Facts, a: App, title: String) -> Step {
    let on = || Step::new(Sign::Done, title.clone(), trf("ph.run_yes", &[&name(a)]));
    let open = |s: Step| s.act(trf("ph.open", &[&name(a)]), Act::Open(a));
    if !f.here(a) {
        return Step::new(Sign::Later, title, tr("ph.after").into());
    }
    match a {
        App::KdeConnect => match f.link {
            Link::On(_) => on(),
            Link::Silent => open(Step::new(Sign::Warn, title, tr("ph.silent").into())),
            Link::Off => open(Step::new(Sign::Todo, title, tr("ph.run_no_link").into())),
        },
        App::LocalSend if !f.seen.localsend_runs => open(Step::new(Sign::Todo, title, tr("ph.run_no_send").into())),
        App::LocalSend if !f.seen.localsend_listens => Step::new(Sign::Warn, title, trf("ph.run_deaf", &[&a.ports().0])),
        App::LocalSend => on(),
    }
}

fn ports(a: App) -> String {
    let (x, y) = a.ports();
    ltr(&if x == y { x.to_string() } else { format!("{x}-{y}") })
}

fn wall(f: &Facts, a: App, title: String) -> Step {
    let say = |s: Sign, t: String| Step::new(s, title.clone(), t);
    let closed = |t: String| match &f.rule {
        Rule::Cannot(why) => Step { you: why.clone(), ..say(Sign::Warn, t) },
        _ if !f.here(a) => say(Sign::Later, tr("ph.after").into()),
        _ => say(Sign::Warn, t).act(tr("ph.allow").into(), Act::Firewall),
    };
    match f.seen.wall(a) {
        Wall::Off => {
            let mut s = say(Sign::Done, tr("ph.wall_off").into());
            if f.rule == Rule::Offer {
                s.quiet = Some((tr("ph.wall_more").into(), Act::Tweak));
            }
            s
        }
        Wall::Open => say(Sign::Done, tr("ph.wall_open").into()),
        Wall::Closed if f.rule == Rule::There && f.here(a) => say(Sign::Warn, tr("ph.wall_own").into()),
        Wall::Closed => closed(tr("ph.wall_closed").into()),
        Wall::Moved(old) => {
            let now = f.seen.net.as_ref().map_or("", |n| n.range.as_str());
            closed(trf("ph.wall_moved", &[&ltr(old), &ltr(now)]))
        }
        Wall::Other(who) => say(Sign::Todo, trf("ph.wall_other", &[&ltr(who), &ports(a)])),
        Wall::NoNet => say(Sign::Todo, tr("ph.wall_no_net").into()),
        Wall::Unknown => say(Sign::Todo, tr("ph.wall_unknown").into()),
    }
}

/// The way from nothing to a phone that is connected.
fn steps(f: &Facts, a: App) -> Vec<Step> {
    let mut v = vec![install(f, a), run(f, a, tr("ph.run").into()), wall(f, a, tr("ph.wall").into())];
    let phone = Step::new(Sign::Todo, trf("ph.app", &[&name(a)]), trf("ph.app_d", &[&name(a)]));
    match a {
        App::LocalSend => {
            v.push(phone);
            v.push(Step::new(if f.here(a) { Sign::Todo } else { Sign::Later }, tr("ph.send").into(), tr("ph.send_d").into()));
        }
        App::KdeConnect => {
            let d = f.devices();
            v.push(if d.iter().any(|d| d.hand()) { Step::new(Sign::Done, trf("ph.app", &[&name(a)]), tr("ph.app_seen").into()) } else { phone });
            let mut p = if d.iter().any(|d| d.hand() && d.paired) {
                Step::new(Sign::Done, tr("ph.pair").into(), tr("ph.pair_ok").into())
            } else if !f.here(a) {
                Step::new(Sign::Later, tr("ph.pair").into(), tr("ph.pair_d").into())
            } else {
                Step::new(Sign::Todo, tr("ph.pair").into(), tr("ph.pair_d").into())
            };
            if matches!(f.link, Link::On(_)) {
                if d.is_empty() {
                    p.you = tr("ph.pair_none").into();
                }
                p.devices = d.to_vec();
                p.act = Some((trf("ph.open", &[&name(a)]), Act::Open(a)));
            }
            v.push(p);
        }
    }
    v
}

/// "It does not find my phone": each with what is seen here and what the person looks at.
fn causes(f: &Facts) -> Vec<Step> {
    let mut v = vec![];
    let with = |mut s: Step, you: &'static str| {
        s.you = tr(you).into();
        s
    };
    let (sign, say) = match &f.seen.net {
        None => (Sign::Warn, tr("ph.l_no_net").to_string()),
        Some(n) if !n.wifi => (Sign::Done, tr("ph.l_cable").into()),
        Some(n) => (Sign::Done, n.name.as_ref().map_or(tr("ph.l_wifi_no").into(), |n| trf("ph.l_wifi", &[&own(n)]))),
    };
    v.push(with(Step::new(sign, tr("ph.l_net").into(), say), "ph.l_net_you"));
    v.push(with(Step::new(Sign::Todo, tr("ph.l_guest").into(), tr("ph.l_guest_d").into()), "ph.l_guest_you"));
    let mine: Vec<App> = App::ALL.into_iter().filter(|a| f.here(*a)).collect();
    if mine.is_empty() {
        v.push(Step::new(Sign::Warn, tr("ph.l_none").into(), tr("ph.l_none_d").into()).act(tr("ph.t_ask").into(), Act::Tab(ASK)));
    }
    for a in &mine {
        v.push(with(run(f, *a, trf("ph.l_run", &[&name(*a)])), "ph.l_run_you"));
    }
    // (one line when both are treated alike)
    if mine.len() == 2 && matches!((f.seen.wall(mine[0]), f.seen.wall(mine[1])), (a, b) if a == b && !matches!(a, Wall::Other(_))) {
        v.push(wall(f, mine[0], tr("ph.l_wall_all").into()));
    } else {
        v.extend(mine.iter().map(|a| wall(f, *a, trf("ph.l_wall", &[&name(*a)]))));
    }
    let vpn = f.seen.vpn.iter().take(3).map(|n| ltr(n)).collect::<Vec<_>>().join(", ");
    v.push(with(if vpn.is_empty() { Step::new(Sign::Done, tr("ph.l_vpn").into(), tr("ph.l_vpn_no").into()) } else { Step::new(Sign::Warn, tr("ph.l_vpn").into(), trf("ph.l_vpn_yes", &[&vpn])) }, "ph.l_vpn_you"));
    if let Some(ip) = f.seen.net.as_ref().and_then(|n| n.address.as_ref()) {
        v.push(with(Step::new(Sign::Todo, tr("ph.l_ip").into(), trf("ph.l_ip_d", &[&ltr(ip)])), "ph.l_ip_you"));
    }
    v
}

/// A name from outside inside a sentence of ours: it keeps its own direction and does not turn
/// what is around it.
fn own(name: &str) -> String {
    format!("\u{2068}{name}\u{2069}")
}

// ------------------------------------------------------------------------------------------ the page

struct Ui {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    head: Rc<Head>,
    body: gtk::Box,
    tab: Cell<usize>,
    facts: RefCell<Option<Facts>>,
    /// the part that is shown, and the list in it
    list: RefCell<Option<gtk::Box>>,
    shown: RefCell<Vec<Step>>,
    /// a question is on its way; another one came meanwhile
    asking: Cell<bool>,
    again: Cell<bool>,
    /// "Look again" was pressed: it is said when nothing is new
    pressed: Cell<bool>,
    /// a change was told: it is read a moment later, once for all that come together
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

fn quiet(text: &str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.add_css_class("flat");
    b.add_css_class("more-link");
    b.set_halign(gtk::Align::Start);
    if let Some(l) = b.child().and_downcast::<gtk::Label>() {
        l.set_wrap(true);
        l.set_xalign(0.0);
    }
    b
}

impl Ui {
    fn presses(self: &Rc<Self>, b: &gtk::Button, a: Act) {
        let u = Rc::downgrade(self);
        b.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                u.follow(a);
            }
        });
    }

    fn follow(self: &Rc<Self>, a: Act) {
        let Some(st) = self.st.upgrade() else { return };
        // (the profile's English name names the snapshot)
        let review = |apps: Vec<String>, tweaks: Vec<String>, title: &str| st.review(Profile { name: "Phone and sharing".into(), apps, tweaks, ..Default::default() }, title.to_string());
        match a {
            Act::Install(a) => review(vec![a.id().into()], vec![], name(a)),
            Act::Firewall => review(vec![], vec![phone::TWEAK.into()], tr("ph.review")),
            Act::Tweak => st.go_at("tweaks", Some(phone::TWEAK.into())),
            Act::Open(a) => open_app(&st, a),
            Act::Tab(i) => {
                // (not from inside the button that goes with the part)
                let u = self.clone();
                glib::idle_add_local_once(move || {
                    u.head.light(i);
                    u.open(i);
                    u.head.root.child_focus(gtk::DirectionType::TabForward);
                });
            }
        }
    }

    fn open(self: &Rc<Self>, i: usize) {
        self.tab.set(i);
        widgets::clear(&self.body);
        self.list.replace(None);
        self.shown.borrow_mut().clear();
        match i {
            ASK => self.question(),
            LOST => self.part(&room_lost()),
            i => self.part(&room_of(self, if i == 1 { App::LocalSend } else { App::KdeConnect })),
        }
        self.show();
        if let Some(sc) = self.body.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>() {
            sc.vadjustment().set_value(0.0);
        }
    }

    // ---------------------------------------------------------------------------- the question

    fn question(self: &Rc<Self>) {
        let two = Shelf::new(24.0, 14.0);
        two.set_gaps(1.4, 1.0);
        for (tab, pic, title, say, facts) in [(1, "phone-send", "ph.q_send", "ph.q_send_d", ["ph.s_send_and", "ph.s_send_ios"]), (2, "phone-link", "ph.q_link", "ph.q_link_d", ["ph.s_link_and", "ph.s_link_ios"])] {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let p = Pic::tweak(pic, None, "");
            theme::follow(&p, {
                let p = p.downgrade();
                move |w| {
                    if let Some(p) = p.upgrade() {
                        p.set_shape(if w == Width::Small { 2.3 } else { 2.0 });
                    }
                }
            });
            v.append(&p);
            v.append(&label(tr(title), &["need-title"]));
            v.append(&label(tr(say), &["need-sub"]));
            for f in facts {
                v.append(&label(tr(f), &["ph-fact"]));
            }
            let b = gtk::Button::builder().child(&v).build();
            b.add_css_class("ledge");
            b.add_css_class("ph-card");
            b.update_property(&[gtk::accessible::Property::Label(tr(title)), gtk::accessible::Property::Description(&format!("{} {}. {}.", tr(say), tr(facts[0]), tr(facts[1])))]);
            self.presses(&b, Act::Tab(tab));
            two.put(&b);
        }
        let w = two.downgrade();
        theme::follow(&two, move |x| {
            if let Some(two) = w.upgrade() {
                // (two answers do not grow without end)
                two.set_columns(24.0, 14.0, Some(if x == Width::Widest { 3 } else { 2 }));
            }
        });
        self.body.append(&two);
    }

    // ------------------------------------------------------------------------------- the lists

    /// A list that is filled when it is known, and a room beside it (under it in a small window).
    fn part(self: &Rc<Self>, side: &gtk::Box) {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, theme::rem(1.8));
        let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
        left.set_hexpand(true);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.append(&widgets::spinner_box(tr("common.looking")));
        left.append(&list);
        let foot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        foot.add_css_class("ph-foot");
        if self.tab.get() != LOST {
            let l = quiet(tr("ph.lost"));
            self.presses(&l, Act::Tab(LOST));
            foot.append(&l);
        }
        let again = quiet(tr("ph.again"));
        let u = Rc::downgrade(self);
        again.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                u.pressed.set(true);
                u.read();
            }
        });
        foot.append(&again);
        left.append(&foot);
        side.set_valign(gtk::Align::Start);
        side.add_css_class("ph-side");
        b.append(&left);
        b.append(side);
        theme::follow(&b, {
            let (b, side) = (b.downgrade(), side.downgrade());
            move |w| {
                let (Some(b), Some(side)) = (b.upgrade(), side.upgrade()) else { return };
                let small = w == Width::Small;
                b.set_orientation(if small { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal });
                side.set_size_request(if small { -1 } else { theme::rem(21.0) }, -1);
                side.set_hexpand(small);
            }
        });
        self.body.append(&b);
        self.list.replace(Some(list));
    }

    /// Show what is known; nothing is touched when it is what is shown already.
    fn show(self: &Rc<Self>) {
        let (facts, list) = (self.facts.borrow(), self.list.borrow());
        let (Some(f), Some(list)) = (facts.as_ref(), list.as_ref()) else { return };
        let all = match self.tab.get() {
            LOST => causes(f),
            1 => steps(f, App::LocalSend),
            _ => steps(f, App::KdeConnect),
        };
        if *self.shown.borrow() == all {
            return;
        }
        // (the keyboard stays on the line it was on)
        let mut at = None;
        if let Some(x) = list.focus_child() {
            at = std::iter::successors(list.first_child(), |w| w.next_sibling()).position(|w| w == x);
        }
        widgets::clear(list);
        let numbers = self.tab.get() != LOST;
        let now = all.iter().position(|s| s.sign != Sign::Done);
        for (i, s) in all.iter().enumerate() {
            list.append(&self.line(s, i, numbers, now == Some(i)));
        }
        if let Some(i) = at {
            let line = std::iter::successors(list.first_child(), |w| w.next_sibling()).nth(i);
            if !line.is_some_and(|l| l.child_focus(gtk::DirectionType::TabForward)) {
                list.child_focus(gtk::DirectionType::TabForward);
            }
        }
        self.shown.replace(all);
    }

    fn line(self: &Rc<Self>, s: &Step, i: usize, numbers: bool, now: bool) -> gtk::Widget {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("ph-step");
        root.set_accessible_role(gtk::AccessibleRole::Group);
        let sign: gtk::Widget = match s.sign {
            Sign::Done => Glyph::new("check", 24).upcast(),
            Sign::Warn if !numbers => Glyph::new("warn", 20).upcast(),
            _ if numbers => gtk::Label::new(Some(&(i + 1).to_string())).upcast(),
            _ => Glyph::new("find", 20).upcast(),
        };
        sign.set_hexpand(true);
        sign.set_halign(gtk::Align::Center);
        let num = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        num.add_css_class("ph-num");
        num.set_valign(gtk::Align::Start);
        num.set_hexpand(false);
        match s.sign {
            Sign::Done => num.add_css_class("done"),
            Sign::Warn => num.add_css_class("warn"),
            _ if now && numbers => num.add_css_class("now"),
            _ => {}
        }
        num.append(&sign);
        root.append(&num);
        if s.sign == Sign::Later {
            root.add_css_class("later");
        }
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        v.set_valign(gtk::Align::Center);
        v.append(&label(&s.title, &["need-title"]));
        v.append(&label(&s.say, &["need-sub"]));
        if !s.you.is_empty() {
            v.append(&label(&s.you, &["ph-you"]));
        }
        for d in &s.devices {
            v.append(&device(d));
        }
        if let Some((t, a)) = &s.quiet {
            let b = quiet(t);
            self.presses(&b, *a);
            v.append(&b);
        }
        root.append(&v);
        if let Some((t, a)) = &s.act {
            let b = gtk::Button::with_label(t);
            b.add_css_class("ledge");
            b.set_valign(gtk::Align::Start);
            b.update_property(&[gtk::accessible::Property::Description(&s.title)]);
            self.presses(&b, *a);
            root.append(&b);
        }
        let how = match s.sign {
            Sign::Done => tr(if numbers { "ph.done" } else { "ph.s_ok" }),
            Sign::Warn => tr("ph.s_look"),
            Sign::Todo if !numbers => tr("ph.s_you"),
            _ => "",
        };
        let name = if numbers { trf("ph.step", &[&(i + 1), &s.title]) } else { s.title.clone() };
        root.update_property(&[gtk::accessible::Property::Label(&if how.is_empty() { name } else { format!("{name}. {how}") })]);
        root.upcast()
    }

    // ------------------------------------------------------------------------------ looking anew

    fn read(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        if self.asking.replace(true) {
            return self.again.set(true);
        }
        let here = App::ALL.map(|a| self.ctx.installed.contains_key(a.id()));
        let rule = match self.ctx.state(phone::TWEAK) {
            TState::Applied => Rule::There,
            TState::Unavailable(v) => Rule::Cannot(v.iter().map(tx).collect::<Vec<_>>().join("\n")),
            _ => Rule::Offer,
        };
        let u = Rc::downgrade(self);
        st.spawn(async move {
            let link = kdeconnect::read().await;
            let seen = engine::bg(phone::read).await;
            let Some(u) = u.upgrade() else { return };
            let old = u.facts.replace(Some(Facts { seen, link, here, rule }));
            if let (true, true, Some(st)) = (u.pressed.take(), old == *u.facts.borrow(), u.st.upgrade()) {
                st.toast(tr("ph.same"));
            }
            u.show();
            u.asking.set(false);
            if u.again.take() {
                u.read();
            }
        });
    }

    /// Something was told: read a moment later, once.
    fn stir(self: &Rc<Self>) {
        if self.soon.replace(true) {
            return;
        }
        let u = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(500), move || {
            if let Some(u) = u.upgrade() {
                u.soon.set(false);
                u.read();
            }
        });
    }
}

fn device(d: &Device) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("ph-device");
    let name = if d.name.is_empty() { tr("ph.no_name").to_string() } else { own(&d.name) };
    b.append(&super::home::short(&name, "need-title"));
    let how = match (d.asks, d.paired, d.near) {
        (true, false, _) => "ph.d_asks",
        (_, true, true) => "ph.d_near",
        (_, true, false) => "ph.d_away",
        _ => "ph.d_new",
    };
    b.append(&label(tr(how), &["need-sub"]));
    b.upcast()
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

// ---------------------------------------------------------------------------------- the rooms beside

fn room_of(ui: &Rc<Ui>, a: App) -> gtk::Box {
    let r = room();
    r.append(&heading(tr("ph.what")));
    let (and, ios, other, to) = match a {
        App::LocalSend => ("ph.w_send_and", "ph.w_send_ios", "ph.other_send", App::KdeConnect),
        App::KdeConnect => ("ph.w_link_and", "ph.w_link_ios", "ph.other_link", App::LocalSend),
    };
    for (who, what) in [("Android", and), ("iPhone", ios)] {
        r.append(&label(who, &["ph-who"]));
        r.append(&label(tr(what), &["know-d"]));
    }
    at_home(&r);
    narrow(&r);
    let l = quiet(tr(other));
    ui.presses(&l, Act::Tab(tab_of(to)));
    r.append(&l);
    r
}

fn at_home(r: &gtk::Box) {
    let h = heading(tr("ph.home"));
    h.add_css_class("next");
    r.append(&h);
    r.append(&label(tr("ph.home_d"), &["know-d"]));
}

fn room_lost() -> gtk::Box {
    let r = room();
    r.append(&heading(tr("ph.lost")));
    r.append(&label(tr("ph.l_sub"), &["know-d"]));
    at_home(&r);
    narrow(&r);
    r
}

/// Long sentences do not widen the room: the list beside it has the space.
fn narrow(r: &gtk::Box) {
    for l in std::iter::successors(r.first_child(), |w| w.next_sibling()).filter_map(|w| w.downcast::<gtk::Label>().ok()) {
        l.set_max_width_chars(34);
    }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let at = st.take_at().or_else(|| std::env::var("ANDALUS_CENTER_OPEN").ok());
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let slot: Rc<RefCell<Weak<Ui>>> = Rc::default();
        let s2 = slot.clone();
        let head = Head::new(&["ph.t_ask", "ph.t_send", "ph.t_together", "ph.t_lost"].map(|k| (tr(k).to_string(), None)), move |i| {
            if let Some(u) = s2.borrow().upgrade() {
                u.open(i);
            }
        });
        head.say(tr("page.phone"), tr("ph.sub"));
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let page = shelf::page(&head.root, &body);
        page.set_vexpand(true);
        holder.append(&page);
        let tab = at.and_then(|a| PLACES.iter().position(|p| p.0 == a)).map_or(ASK, |i| i + 1);
        let ui = Rc::new(Ui {
            st: Rc::downgrade(st),
            ctx: ctx.clone(),
            head,
            body,
            tab: Cell::new(tab),
            facts: RefCell::default(),
            list: RefCell::default(),
            shown: RefCell::default(),
            asking: Cell::new(false),
            again: Cell::new(false),
            pressed: Cell::new(false),
            soon: Cell::new(false),
            watch: RefCell::default(),
            active: RefCell::default(),
        });
        slot.replace(Rc::downgrade(&ui));
        ui.head.light(tab);
        ui.open(tab);
        ui.read();
        // back from KDE Connect's or LocalSend's window, or from a network's settings
        let w = Rc::downgrade(&ui);
        ui.active.replace(Some(st.win.connect_is_active_notify(move |win| {
            if let Some(u) = w.upgrade().filter(|_| win.is_active()) {
                u.stir();
            }
        })));
        // (pictures and tests: as if the button of that line was pressed)
        if let Some(n) = std::env::var("ANDALUS_CENTER_PHONE_PRESS").ok().and_then(|v| v.parse::<usize>().ok()) {
            let w = Rc::downgrade(&ui);
            glib::timeout_add_local_once(Duration::from_millis(900), move || {
                if let Some(u) = w.upgrade() {
                    let a = u.shown.borrow().get(n).and_then(|s| s.act.as_ref()).map(|a| a.1);
                    if let Some(a) = a {
                        u.follow(a);
                    }
                }
            });
        }
        let w = Rc::downgrade(&ui);
        st.spawn(async move {
            let w2 = w.clone();
            let watch = kdeconnect::watch(move || {
                if let Some(u) = w2.upgrade() {
                    u.stir();
                }
            });
            let watch = watch.await;
            if let Some(u) = w.upgrade() {
                u.watch.replace(watch);
            }
        });
        st.keep(ui);
    });
    holder.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::phone::Net;

    fn net() -> Net {
        Net { range: "192.168.1.0/24".into(), device: "wlan0".into(), address: Some("192.168.1.23".into()), wifi: true, name: Some("Home".into()) }
    }

    fn facts(w: Wall, link: Link, here: bool) -> Facts {
        Facts { seen: Seen::new(Some(net()), vec![], true, true, [w.clone(), w]), link, here: [here; 2], rule: Rule::Offer }
    }

    fn phone(paired: bool) -> Device {
        Device { name: "Sara's phone".into(), kind: kdeconnect::Kind::Phone, paired, near: true, ..Device::default() }
    }

    fn signs(v: &[Step]) -> Vec<Sign> {
        v.iter().map(|s| s.sign).collect()
    }

    #[test]
    fn a_step_is_done_only_when_it_is_seen() {
        use Sign::*;
        let f = facts(Wall::Open, Link::On(vec![phone(true)]), true);
        assert_eq!(signs(&steps(&f, App::KdeConnect)), [Done; 5]);
        // LocalSend tells nobody about the phone: those two stay the person's
        assert_eq!(signs(&steps(&f, App::LocalSend)), [Done, Done, Done, Todo, Todo]);
        assert_eq!(signs(&steps(&facts(Wall::Closed, Link::Off, true), App::KdeConnect)), [Done, Todo, Warn, Todo, Todo]);
        assert_eq!(signs(&steps(&facts(Wall::Closed, Link::Off, false), App::KdeConnect)), [Todo, Later, Later, Todo, Later]);
        // another PC is not the phone
        let pc = Device { kind: kdeconnect::Kind::Other, ..phone(true) };
        let v = steps(&facts(Wall::Off, Link::On(vec![pc]), true), App::KdeConnect);
        assert_eq!((v[3].sign, v[4].sign, v[4].devices.len()), (Todo, Todo, 1));
    }

    #[test]
    fn the_firewall_is_offered_only_where_the_rule_helps() {
        let act = |w: Wall, rule: Rule| {
            let mut f = facts(w, Link::Off, true);
            f.rule = rule;
            wall(&f, App::LocalSend, String::new()).act.map(|a| a.1)
        };
        assert_eq!(act(Wall::Closed, Rule::Offer), Some(Act::Firewall));
        // the state of the tweak was read when the window opened: the network can be another one since
        assert_eq!(act(Wall::Moved("10.0.0.0/24".into()), Rule::There), Some(Act::Firewall));
        assert_eq!(act(Wall::Closed, Rule::There), None, "a rule of the person's own comes first");
        assert_eq!(act(Wall::Closed, Rule::Cannot("no".into())), None);
        for w in [Wall::Off, Wall::Open, Wall::Other("firewalld"), Wall::NoNet, Wall::Unknown] {
            assert_eq!(act(w, Rule::Offer), None);
        }
    }

    #[test]
    fn the_causes_name_what_is_here() {
        let mut f = facts(Wall::Open, Link::On(vec![]), true);
        assert_eq!(causes(&f).len(), 7);
        assert!(causes(&f)[0].say.contains("\u{2068}Home\u{2069}"));
        f.seen = Seen::new(None, vec!["wg0".into()], false, false, [Wall::NoNet, Wall::NoNet]);
        f.here = [false; 2];
        let v = causes(&f);
        assert_eq!(signs(&v), [Sign::Warn, Sign::Todo, Sign::Warn, Sign::Warn]);
        assert_eq!(v[2].act.as_ref().map(|a| a.1), Some(Act::Tab(ASK)));
    }

    #[test]
    fn the_catalog_has_both_apps_and_the_tweak_is_there() {
        let cat = andalus_core::catalog::Catalog::load().unwrap();
        assert!(App::ALL.iter().all(|a| cat.app(a.id()).is_some()));
        assert!(andalus_core::tweaks::load().unwrap().iter().any(|t| t.id == phone::TWEAK));
    }
}
