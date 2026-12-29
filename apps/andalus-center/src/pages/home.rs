//! The home page: in the light one sentence, what waits for the user with its button, and the machine;
//! before it one long pool (basins.rs) that says how much of each part is in use; beside them what is
//! at hand and what happened lately. Every check is one step away in "All checks" (pages/dashboard.rs,
//! which also does the checking).
use super::dashboard::{self, Board, Check};
use super::machine;
use crate::basins::{Basins, Say};
use crate::court::{Areas, Beside, Plan, Track, GAP};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf, trn};
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr};
use crate::kit::Level;
use adw::prelude::*;
use andalus_core::health::{self, Checked, What};
use andalus_core::live::{Point, Temp, Values};
use andalus_core::sensors::State;
use andalus_core::shape::Part;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Moves the hot box's bar.
type Move = Box<dyn Fn(&Temp)>;

/// What the headline is made of.
#[derive(Default)]
struct Says {
    /// the checks have begun
    ready: bool,
    needs: usize,
    /// the only thing that waits, in its own words: it is the headline then
    one: Option<(String, String)>,
    /// what is behind that, for the tooltip
    tip: Option<String>,
    pending: bool,
    /// a check could not be done
    unsure: bool,
    /// what was looked at: "Heat, space and disks."
    looked: String,
    at: String,
}

/// "Heat, space and disks.", of what was really looked at.
fn looked(c: &[Checked]) -> String {
    // (a word alone says nothing: a whole sentence then)
    if let [one] = c {
        return tr(match one { Checked::Heat => "h7.heat_1", Checked::Space => "h7.space_1", Checked::Disks => "h7.disks_1" }).into();
    }
    let w: Vec<&str> = c.iter().map(|c| tr(match c { Checked::Heat => "h7.heat", Checked::Space => "h7.space", Checked::Disks => "h7.disks" })).collect();
    let Some((last, first)) = w.split_last() else { return String::new() };
    let and = tr("h7.and");
    // (in Arabic every one of them has its "and")
    let all = match first {
        [] => last.to_string(),
        _ if crate::i18n::is_arabic() => w.join(and),
        _ => [&first.join(", "), and, last].concat(),
    };
    let mut l = all.chars();
    l.next().map(|a| a.to_uppercase().chain(l).chain(['.']).collect()).unwrap_or_default()
}

impl Says {
    fn title(&self) -> String {
        match (&self.one, self.needs) {
            (Some((t, _)), _) => t.clone(),
            (_, n) if n > 0 => trn("h7.needs", n, &[]),
            _ if self.pending => tr("home.checking").into(),
            // "everything is fine" only when that is known
            _ if self.unsure => tr("home.unsure").into(),
            _ => tr("home.fine").into(),
        }
    }

    fn sub(&self) -> String {
        if let Some((_, s)) = &self.one {
            return s.clone();
        }
        if self.needs > 0 || self.pending {
            return String::new();
        }
        if self.unsure {
            return tr("home.unsure_d").into();
        }
        let when = if self.at.is_empty() { String::new() } else { trf("home.checked", &[&ltr(&self.at)]) };
        let of = if self.looked.is_empty() { tr("home.fine_d") } else { &self.looked };
        [of, &when].join(" ").trim().to_string()
    }
}

// ----------------------------------------------------------------------------- where things are

/// c: the court, p: the pool, h: at hand, l: lately, g: the last two minutes.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Fr(1.0), Auto, Auto], map: &[&["c"], &["p"], &["h"], &["l"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(23.5)], rows: &[Fr(1.25), Fr(1.0)], map: &[&["c", "h"], &["p", "l"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(GRAPH), Rem(25.0)], rows: &[Fr(1.35), Fr(1.0)], map: &[&["c", "c", "h"], &["p", "g", "l"]] };
    const X: Plan = Plan { cols: &[Fr(1.0), Rem(GRAPH), Rem(27.0), Rem(27.0)], rows: &[Fr(1.35), Fr(1.0)], map: &[&["c", "c", "h", "l"], &["p", "g", "h", "l"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide => &W,
        Width::Widest => &X,
    }
}

/// How wide the graph is where there is room for it, under the court.
const GRAPH: f64 = 30.0;

/// How wide the court is in a window of this width: the light falls on it.
pub fn court(window: i32) -> i32 {
    let w = theme::width();
    let more = if matches!(w, Width::Wide | Width::Widest) { theme::rem(GRAPH + GAP) } else { 0 };
    plan(w).lit(window, GAP) + more
}

pub fn heading(text: &str) -> gtk::Label {
    let l = label(text, &["room-h"]);
    l.set_accessible_role(gtk::AccessibleRole::Heading);
    l
}

pub fn room() -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Vertical, 0);
    r.add_css_class("room");
    r
}

/// One line that is cut when there is no room for it, whole in its tooltip.
pub(super) fn short(text: &str, class: &str) -> gtk::Label {
    let l = label(text, &[class]);
    l.set_wrap(false);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_tooltip_text(Some(text));
    l
}

// ------------------------------------------------------------------------------------- the court

fn icon_of(id: &str) -> &'static str {
    match id {
        "0-restart" => "clock",
        "3-snapshots" => "snap",
        "2-disk" | "4-disk" | "4-full" => "ssd",
        "4-fan" => "fan",
        "4-temp" => "ram",
        "5-services" => "tool",
        "6-drivers" => "gpu",
        "7-microcode" => "cpu",
        _ => "prof",
    }
}

/// One thing: icon, words, its button.
fn thing(icon: &'static str, title: &str, sub: &str, button: Option<gtk::Button>) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    r.add_css_class("thing");
    let g = Glyph::new(icon, 22);
    g.set_valign(gtk::Align::Center);
    r.append(&g);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.set_valign(gtk::Align::Center);
    t.append(&label(title, &["thing-title"]));
    if !sub.trim().is_empty() {
        t.append(&short(sub, "thing-sub"));
    }
    r.append(&t);
    if let Some(b) = button {
        b.set_valign(gtk::Align::Center);
        r.append(&b);
    }
    r
}

/// A link's name, and where it leads.
type Link<'a> = (&'a str, Box<dyn Fn()>);

/// What is good to know and nothing that waits: a quiet line under the rest, with a link.
fn note(text: &str, tip: &str, link: Option<Link>) -> gtk::Widget {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    r.add_css_class("note");
    let l = short(text, "note-text");
    l.set_tooltip_text(Some(if tip.is_empty() { text } else { tip }));
    r.append(&l);
    if let Some((name, go)) = link {
        let b = gtk::Button::builder().label(name).valign(gtk::Align::Center).build();
        b.add_css_class("flat");
        b.add_css_class("more-link");
        b.connect_clicked(move |_| go());
        r.append(&b);
    }
    r.upcast()
}

/// The updates: how they stand, and the way there. Nothing when there are none.
fn updates(st: &Rc<Studio>, c: &Check) -> Option<gtk::Widget> {
    if c.level == Some(Level::Ok) {
        return None;
    }
    // (never asked: the page says more of that)
    let never = c.title == tr("upd.s_never");
    let ask = never || c.title == tr("upd.s_unknown");
    let link = if ask { "h7.look_updates" } else { "page.updates" };
    let w = Rc::downgrade(st);
    let go = move || {
        match w.upgrade() {
            Some(st) if ask => super::updates::look(&st),
            Some(st) => st.go("updates"),
            None => (),
        }
    };
    Some(note(if never { tr("h7.never") } else { &c.title }, if never { "" } else { &c.sub }, Some((tr(link), Box::new(go)))))
}

/// The light of the page: the sentence, what waits, and the machine beside them.
fn the_court(st: &Rc<Studio>, waiting: Rc<dyn Fn(usize)>) -> (gtk::Widget, machine::Update) {
    let col = Beside::new();
    col.add_css_class("court");
    let head = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let title = label(tr("home.checking"), &["home-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    title.set_visible(false);
    let sub = label("", &["home-sub"]);
    sub.set_visible(false);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    title.set_hexpand(true);
    top.append(&title);
    head.append(&top);
    head.append(&sub);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // until what is installed is known (or the error, when it cannot be read)
    let load = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // an overheated part comes before everything else
    let alarm = gtk::Box::new(gtk::Orientation::Vertical, 0);
    alarm.set_visible(false);
    // beside it: how many things wait
    let second = label("", &["home-title", "second"]);
    second.set_visible(false);
    // the button of the only thing that waits
    let answer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    answer.add_css_class("answer");
    answer.set_visible(false);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rows.add_css_class("things");
    rows.set_visible(false);
    let notes = gtk::Box::new(gtk::Orientation::Vertical, 0);
    notes.add_css_class("notes");
    notes.set_visible(false);
    let more = gtk::Button::builder().label(tr("home.all")).halign(gtk::Align::Start).visible(false).build();
    more.add_css_class("flat");
    more.add_css_class("more-link");
    let w = Rc::downgrade(st);
    more.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go("status");
        }
    });
    for x in [alarm.upcast_ref::<gtk::Widget>(), load.upcast_ref(), second.upcast_ref(), answer.upcast_ref(), rows.upcast_ref(), notes.upcast_ref(), more.upcast_ref()] {
        body.append(x);
    }
    let stage = machine::drawing(st);
    col.put(&head, &body, &stage);

    // one headline at a time: beside "very hot" nothing is called fine
    let hot: Rc<Cell<Option<Part>>> = Rc::default();
    let say: Rc<RefCell<Says>> = Rc::default();
    let shown_needs = Rc::new(Cell::new(0usize));
    let tell: Rc<dyn Fn()> = {
        let (hot, say, shown_needs) = (hot.clone(), say.clone(), shown_needs.clone());
        let (title, sub, second, answer, rows, more) = (title.clone(), sub.clone(), second.clone(), answer.clone(), rows.clone(), more.clone());
        let notes = notes.clone();
        Rc::new(move || {
            let (s, hot) = (say.borrow(), hot.get());
            title.set_text(&match hot {
                Some(p) => tr(if p == Part::Gpu { "hot.gpu" } else { "hot.cpu" }).to_string(),
                None => s.title(),
            });
            title.set_tooltip_text(s.tip.as_deref().filter(|_| hot.is_none()));
            title.set_visible(hot.is_some() || s.ready);
            let line = if hot.is_some() { String::new() } else { s.sub() };
            sub.set_text(&line);
            sub.set_visible(s.ready && !line.trim().is_empty());
            second.set_text(&trn("h7.needs", s.needs, &[]));
            second.set_visible(hot.is_some() && s.needs > 0);
            answer.set_visible(hot.is_none() && answer.first_child().is_some());
            // beside the box of a hot part there is room for the headline and "All checks" only
            rows.set_visible(hot.is_none() && rows.first_child().is_some());
            notes.set_visible(hot.is_none() && notes.first_child().is_some());
            let left = if hot.is_some() { 0 } else { s.needs.saturating_sub(shown_needs.get()) };
            more.set_visible(s.ready);
            more.set_label(&if left > 0 { trf("home.all_n", &[&left]) } else { tr("home.all").to_string() });
        })
    };
    let (w, told, says_now) = (Rc::downgrade(st), tell.clone(), say.clone());
    let show = move |board: &Rc<Board>, checks: &BTreeMap<&'static str, Check>| {
        let Some(st) = w.upgrade() else { return };
        let mut v: Vec<(&&str, &Check)> = checks.iter().collect();
        v.sort_by_key(|(_, c)| dashboard::place(c));
        let needs: Vec<_> = v.iter().filter(|(_, c)| c.waits()).collect();
        let pending = v.iter().any(|(_, c)| c.level.is_none());
        let unsure = v.iter().any(|(_, c)| c.unsure);
        let button = |c: &Check, first: bool| {
            let b = c.act.as_ref().and_then(|a| board.button(a));
            if let Some(b) = b.as_ref().filter(|_| first) {
                b.add_css_class("suggested-action");
            }
            b
        };
        // (not before all is known: a second one would take the headline away again; in a small window
        // its button would cost a line of its own)
        let one = match needs.as_slice() {
            [(_, c)] if !pending && theme::width() != Width::Small => Some(c),
            _ => None,
        };
        widgets::clear(&answer);
        if let Some(b) = one.and_then(|c| button(c, true)) {
            answer.append(&b);
        }
        // (a service that will not start and is not missed)
        if one.is_some_and(|c| c.act == Some(dashboard::Act::Services)) {
            let b = gtk::Button::with_label(tr("h7.hush"));
            b.add_css_class("hush");
            hushes(board, &b);
            answer.append(&b);
        }
        let looked = std::mem::take(&mut says_now.borrow_mut().looked);
        says_now.replace(Says { ready: true, looked, needs: needs.len(), one: one.map(|c| (c.title.clone(), c.sub.clone())), tip: one.and_then(|c| c.tip.clone()), pending, unsure, at: board.checked_at() });
        // (in a small window a headline with a sentence under it leaves room for one)
        let room = match (theme::width(), needs.len()) {
            (Width::Small, 0) => 1,
            // (the last room gives way then)
            (Width::Small, 2..) => 3,
            (w, _) => places(w),
        };
        // (the last place belongs to the quiet line)
        let waits: Vec<_> = if one.is_some() { vec![] } else { needs.iter().take(room.saturating_sub(1).max(1)).collect() };
        shown_needs.set(if one.is_some() { 1 } else { waits.len() });
        widgets::clear(&rows);
        for (i, (id, c)) in waits.iter().enumerate() {
            let t = thing(icon_of(id), &c.title, &c.sub, button(c, i == 0));
            t.set_tooltip_text(c.tip.as_deref());
            if c.act == Some(dashboard::Act::Services) {
                let no = gtk::Button::builder().child(&Glyph::new("win-close", 16)).tooltip_text(tr("h7.hush")).valign(gtk::Align::Center).build();
                no.add_css_class("put-away");
                no.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("h7.hush"), c.title))]);
                hushes(board, &no);
                // (before the button: all buttons end on one line)
                t.insert_child_after(&no, t.last_child().and_then(|x| x.prev_sibling()).as_ref());
            }
            rows.append(&t);
        }
        // under them what is no need: it is not counted, and does not look like one
        let mut quiet: Vec<gtk::Widget> = vec![];
        let chosen = st.waiting.borrow().len();
        if chosen > 0 {
            let w = Rc::downgrade(&st);
            let go = move || {
                if let Some(st) = w.upgrade() {
                    st.review_waiting();
                }
            };
            quiet.push(note(&trn("wait.changes", chosen, &[]), tr("wait.nothing_yet"), Some((tr("wait.review"), Box::new(go)))));
        }
        quiet.extend(checks.get("1-updates").filter(|c| c.level.is_some()).and_then(|c| updates(&st, c)));
        // (what could not be checked)
        quiet.extend(v.iter().filter(|(id, c)| **id != "1-updates" && !c.waits() && c.unsure).map(|(_, c)| note(&c.title, &c.sub, None)));
        quiet.truncate(if theme::width() == Width::Small { 1 } else { 3 });
        widgets::clear(&notes);
        quiet.iter().for_each(|x| notes.append(x));
        told();
        st.set_needs(needs.len());
        waiting(needs.len());
    };
    // another width has another number of places
    let last: Rc<RefCell<std::rc::Weak<Board>>> = Rc::default();
    let (again, board) = (last.clone(), last.clone());
    let (top, under, link) = (top.downgrade(), body.downgrade(), more.clone());
    theme::follow(&col, move |w| {
        // in a small window the way to all checks stands at the end of the headline
        if let (Some(top), Some(under)) = (top.upgrade(), under.upgrade()) {
            let to = if w == Width::Small { &top } else { &under };
            if link.parent().as_ref() != Some(to.upcast_ref()) {
                if let Some(b) = link.parent().and_downcast::<gtk::Box>() {
                    b.remove(&link);
                }
                to.append(&link);
            }
        }
        let board = again.borrow().upgrade();
        if let Some(b) = board {
            b.render();
        }
    });
    // the context first (what is installed, the drivers), then the checks
    st.fill_when_ready(&load, move |st, ctx, _| {
        let b = dashboard::checks(st, ctx, Box::new(show));
        last.replace(Rc::downgrade(&b));
        st.keep(b);
    });
    let (w, bar) = (Rc::downgrade(st), RefCell::new(None::<Move>));
    let update = move |v: &Values| {
        stage.set_tags(&machine::tags(v));
        let Some(st) = w.upgrade() else { return };
        let reports = crate::disks::reports(v);
        let found = health::findings(v, &reports);
        let l = looked(&health::checked(v, &reports));
        if say.borrow().looked != l {
            say.borrow_mut().looked = l;
            tell();
        }
        // (what is found besides the heat waits like every other check)
        if let Some(b) = board.borrow().upgrade() {
            b.found(&found);
        }
        let now = found.iter().find_map(|f| match f.what {
            What::Hot(p) if p != Part::Disk => health::temps(v).find(|(q, _)| *q == p).map(|(p, t)| (p, *t)),
            _ => None,
        });
        let part = now.as_ref().map(|(p, _)| *p);
        if part != hot.replace(part) {
            widgets::clear(&alarm);
            alarm.set_visible(part.is_some());
            tell();
            bar.replace(now.as_ref().map(|(_, t)| hot_box(&st, t, &alarm)));
        }
        if let (Some(f), Some((_, t))) = (bar.borrow().as_ref(), &now) {
            f(t);
        }
    };
    (col.upcast(), Box::new(update))
}

/// A press on it: this service is not spoken of here any more.
fn hushes(board: &Rc<Board>, b: &gtk::Button) {
    let w = Rc::downgrade(board);
    b.connect_clicked(move |_| {
        if let Some(b) = w.upgrade() {
            b.hush(true);
        }
    });
}

/// How many rows there is room for under the headline.
fn places(w: Width) -> usize {
    match w {
        Width::Small => 2,
        Width::Normal => 4,
        _ => 5,
    }
}

/// Under "The graphics card is very hot": how near its limit it is, and what helps. Returns what moves
/// the bar with the next readings.
fn hot_box(st: &Rc<Studio>, t: &Temp, into: &gtk::Box) -> Move {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    b.add_css_class("hot-box");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let g = Glyph::new("warn", 24);
    g.set_valign(gtk::Align::Start);
    head.append(&g);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let line = label("", &["need-title"]);
    words.append(&line);
    words.append(&label(tr("sn.hot_d"), &["need-sub"]));
    head.append(&words);
    b.append(&head);
    let bar = gtk::LevelBar::new();
    bar.add_css_class("heat");
    for o in ["low", "high", "full"] {
        bar.remove_offset_value(Some(o));
    }
    b.append(&bar);
    let acts = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let q = gtk::Button::with_label(tr("hot.quiet"));
    q.add_css_class("suggested-action");
    let w = Rc::downgrade(st);
    q.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.power.set(&st, "power-saver");
        }
    });
    acts.append(&q);
    // there while it would change something: it goes when the service has really switched
    let q = q.downgrade();
    st.power.watch(move |p| {
        let Some(q) = q.upgrade() else { return false };
        q.set_visible(p.offers("power-saver") && p.active() != "power-saver");
        true
    });
    let f = gtk::Button::with_label(tr("part.fans"));
    let w = Rc::downgrade(st);
    f.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go("part-fans");
        }
    });
    acts.append(&f);
    b.append(&acts);
    into.append(&b);
    let show = move |t: &Temp| {
        let deg = |v: f64| widgets::stat_text(&format!("{v:.0} °C"));
        line.set_text(&match t.limit {
            Some(l) => trf("hot.at_of", &[&deg(t.celsius), &deg(l)]),
            None => trf("hot.at", &[&deg(t.celsius)]),
        });
        bar.set_visible(t.limit.is_some());
        if let Some(l) = t.limit {
            bar.set_value(((t.celsius - 30.0) / (l + 5.0 - 30.0)).clamp(0.0, 1.0));
            bar.update_property(&[gtk::accessible::Property::Label(&line.text())]);
        }
    };
    show(t);
    Box::new(show)
}

// ------------------------------------------------------------------------------------- the rooms

/// How much of a part is in use, and what one wants to know besides: the numbers and words of the
/// overview (machine.rs). None: this PC has no such part, or nobody can tell anything about it.
fn says(p: Part, v: &Values) -> Option<Say> {
    let found = machine::found();
    let (there, loads): (bool, Option<&[Point]>) = match p {
        Part::Fans => return None,
        Part::Cpu => (true, Some(&v.cpu.loads)),
        Part::Gpu => match v.main_gpu() {
            Some(g) if machine::silent(g) => return None,
            Some(g) if g.state == State::Asleep => return Some(Say { value: tr("sn.asleep").into(), ..Say::default() }),
            Some(g) => (true, Some(&g.loads)),
            None if found.gpu => (false, None),
            None => return None,
        },
        Part::Battery if v.battery.is_none() && !found.battery => return None,
        Part::Battery => (v.battery.is_some(), None),
        Part::Ram | Part::Disk => (true, None),
    };
    // nothing at all was read yet: that is no missing answer. (The first load takes a moment longer.)
    let new = !there || (v.memory.used.is_none() && v.cpu.temp.is_none() && v.system_disk().is_none()) || loads.is_some_and(|h| h.len() < 4 && h.iter().all(|p| p.value.is_none()));
    let used = machine::in_use(p, v);
    let value = used.map_or_else(|| if new { "…" } else { tr("mach.no_reading") }.into(), machine::percent);
    Some(Say { level: used.map(|u| u / 100.0), value, word: machine::besides(p, v), alarm: health::temps(v).any(|(q, t)| p == q && health::too_hot(t)) })
}

/// The pool: how much of each part is in use; a press opens the part's page.
fn the_pool(st: &Rc<Studio>) -> (gtk::Widget, machine::Update) {
    const PARTS: [Part; 5] = [Part::Battery, Part::Cpu, Part::Gpu, Part::Ram, Part::Disk];
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    col.add_css_class("now");
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    top.add_css_class("now-top");
    let h = heading(tr("h7.now"));
    h.set_hexpand(true);
    top.append(&h);
    top.append(&modes(st));
    col.append(&top);
    let pool = Basins::new();
    pool.set_vexpand(true);
    for p in PARTS {
        let w = Rc::downgrade(st);
        pool.add(if p == Part::Disk { tr("h7.disk") } else { machine::part_name(p) }, p == Part::Battery, move || {
            if let Some(st) = w.upgrade() {
                st.go(&format!("part-{}", p.id()));
            }
        });
    }
    col.append(&pool);
    (col.upcast(), Box::new(move |v| pool.set(PARTS.map(|p| says(p, v)).into())))
}

/// The three ways the PC can run. What the chosen one means is one press away (and in the tooltip):
/// beside the heading there is no line for it.
fn modes(st: &Rc<Studio>) -> gtk::Widget {
    let m = crate::mode::widget(st);
    if let Some(l) = m.last_child() {
        l.set_visible(false);
        l.bind_property("label", &m, "tooltip-text").sync_create().build();
    }
    m.set_valign(gtk::Align::Center);
    m.upcast()
}

/// The two last minutes, where there is room for them.
fn minutes() -> (gtk::Widget, machine::Update) {
    let names = [tr("part.cpu"), tr("part.gpu")];
    let two = machine::found().gpu;
    let (stone, graph) = crate::basins::two_minutes(tr("h7.minutes"), if two { &names } else { &names[..1] });
    let r = gtk::Box::new(gtk::Orientation::Vertical, 0);
    r.add_css_class("minutes");
    let h = heading(tr("h7.minutes"));
    h.set_wrap(false);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    top.add_css_class("now-top");
    top.append(&h);
    r.append(&top);
    stone.set_vexpand(true);
    r.append(&stone);
    let show = move |v: &Values| {
        let gpu = v.main_gpu().filter(|g| two && !g.loads.is_empty()).map(|g| super::perf::waves(&g.loads));
        graph.set([Some(super::perf::waves(&v.cpu.loads)), gpu].into_iter().flatten().collect(), false);
    };
    (r.upcast(), Box::new(show))
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let page = Areas::new(GAP, plan);
    page.add_css_class("pg");
    let (side, waiting) = super::side::build(st);
    let ((c, court), (p, pool), (g, graph)) = (the_court(st, waiting), the_pool(st), minutes());
    page.put("c", &c);
    page.put("p", &p);
    page.put("h", &super::hand::build(st));
    page.put("g", &g);
    page.put("l", &side);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&page).build();
    // which basins there are stands from the first picture on
    pool(&machine::readings().latest());
    machine::follow(st, &sc, move |v| {
        court(v);
        pool(v);
        graph(v);
    });
    sc.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fine_is_only_said_when_it_is_known() {
        let fine = tr("home.fine");
        let of = |f: fn(&mut Says)| {
            let mut s = Says { ready: true, at: "11:02".into(), ..Says::default() };
            f(&mut s);
            (s.title(), s.sub())
        };
        assert_eq!(of(|_| {}).0, fine);
        assert_ne!(of(|s| s.pending = true).0, fine);
        let unsure = of(|s| s.unsure = true);
        assert!(unsure.0 != fine && unsure.1 == tr("home.unsure_d"), "no time of a check that failed");
        assert_eq!(of(|s| s.needs = 2), (trn("h7.needs", 2, &[]), String::new()));
        // the only thing that waits is the headline
        assert_eq!(of(|s| (s.needs, s.one) = (1, Some(("Restart".into(), "Now".into())))), ("Restart".into(), "Now".into()));
    }

    #[test]
    fn water_and_number_say_the_same() {
        use andalus_core::live::{Battery, Power};
        use andalus_core::sensors::Heat;
        let mut v = Values::default();
        v.cpu.load = Some(12.4);
        v.cpu.temp = Some(Temp { celsius: 64.0, warm: Some(85.0), limit: Some(95.0), by_design: false, heat: Heat::Normal });
        v.memory.used = Some(7 << 30);
        v.memory.total = Some(48 << 30);
        let cpu = says(Part::Cpu, &v).unwrap();
        assert!(cpu.value == machine::percent(12.4) && (cpu.level.unwrap() - 0.124).abs() < 1e-9 && cpu.word.contains("64"), "{cpu:?}");
        let ram = says(Part::Ram, &v).unwrap();
        assert!(ram.value == machine::percent(15.0) && ram.word.contains("41"), "{ram:?}");
        // no disk could be read: dry, and it says so
        let disk = says(Part::Disk, &v).unwrap();
        assert_eq!((disk.level, disk.value.as_str()), (None, tr("mach.no_reading")));
        v.battery = Some(Battery { percent: Some(76.0), power: Some(Power::OnBattery), left: Some(std::time::Duration::from_secs(3 * 3600 + 300)), count: 1, health: None, limits: false, limit: None, history: vec![] });
        let b = says(Part::Battery, &v).unwrap();
        assert!(b.value == machine::percent(76.0) && b.word.contains("3:05"), "{b:?}");
        v.cpu.temp = Some(Temp { celsius: 97.0, warm: Some(85.0), limit: Some(95.0), by_design: false, heat: Heat::Hot });
        assert!(says(Part::Cpu, &v).unwrap().alarm);
        // a processor that is made to run there is no alarm
        v.cpu.temp.as_mut().unwrap().by_design = true;
        assert!(!says(Part::Cpu, &v).unwrap().alarm);
    }
}
