//! The home page: in the light one sentence, what waits for the user with its button, and the machine;
//! before it one long pool (basins.rs) that says how much of each part is in use; beside them what is
//! at hand and what happened lately. Every check is one step away in "All checks" (pages/dashboard.rs,
//! which also does the checking).
use super::dashboard::{self, Board, Check};
use super::machine;
use crate::basins::{Basins, Say};
use crate::court::{Areas, Beside, Plan, Pool, Track, Wave, GAP};
use crate::engine;
use crate::glyph::Glyph;
use crate::i18n::{tr, trf, trn};
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::live::{Point, Temp, Values};
use andalus_core::sensors::{Heat, State};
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
    pending: bool,
    /// a check could not be done
    unsure: bool,
    at: String,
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
        [tr("home.fine_d"), &when].join(" ")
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

/// Show the first `n(width)` of these.
fn first(owner: &impl IsA<gtk::Widget>, list: Vec<gtk::Widget>, n: fn(Width) -> usize) {
    let list: Vec<_> = list.iter().map(|w| w.downgrade()).collect();
    theme::follow(owner, move |w| {
        for (i, x) in list.iter().enumerate() {
            if let Some(x) = x.upgrade() {
                x.set_visible(i < n(w));
            }
        }
    });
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
        "4-disk" => "ssd",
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

/// A card that is there until it is put away: what it leads to, and what to remember then.
fn until_put_away(st: &Rc<Studio>, icon: &'static str, (title, sub, go): (&str, &str, &str), page: &'static str, seen: fn(&mut crate::config::Settings), once: bool) -> gtk::Box {
    let go = gtk::Button::with_label(go);
    let w = Rc::downgrade(st);
    go.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            if once {
                seen(&mut st.settings.borrow_mut());
                st.settings.borrow().save();
            }
            st.go(page);
        }
    });
    let b = thing(icon, title, sub, Some(go));
    let no = gtk::Button::builder().child(&Glyph::new("win-close", 16)).tooltip_text(tr("wn.card_no")).valign(gtk::Align::Center).build();
    no.add_css_class("put-away");
    no.update_property(&[gtk::accessible::Property::Label(tr("wn.card_no"))]);
    let (w, me) = (Rc::downgrade(st), b.downgrade());
    no.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            seen(&mut st.settings.borrow_mut());
            st.settings.borrow().save();
        }
        if let Some(b) = me.upgrade() {
            b.set_visible(false);
        }
    });
    // (before the button: all buttons end on one line)
    b.insert_child_after(&no, b.last_child().and_then(|x| x.prev_sibling()).as_ref());
    b
}

/// For people who come from Windows, until they put it away.
fn from_windows(st: &Rc<Studio>) -> gtk::Box {
    until_put_away(st, "window", (tr("wn.card"), tr("wn.card_d"), tr("wn.card_go")), "windows", |s| s.windows_hidden = true, false)
}

/// For people who knew the places before 0.18: said once.
fn moved(st: &Rc<Studio>) -> gtk::Box {
    until_put_away(st, "help", (tr("or.moved"), tr("or.moved_d"), tr("wn.card_go")), "map", |s| s.order_known = true, true)
}

/// A temperature's history on the water's scale: 25 °C is its surface, 95 °C the top.
pub(super) fn waves(h: &[Point]) -> Wave {
    h.iter().map(|p| (p.ago.as_secs_f64(), p.value.map(|v| ((v - 25.0) / 70.0).clamp(0.0, 1.0)))).collect()
}

/// How much was in use, as the water of the pool beside it.
fn fill(pool: &Pool, v: &Values) {
    let gpu = v.main_gpu().filter(|g| !g.loads.is_empty());
    pool.name(0, true);
    pool.name(1, gpu.is_some());
    pool.set([Some(super::perf::waves(&v.cpu.loads)), gpu.map(|g| super::perf::waves(&g.loads))].into_iter().flatten().collect());
}

/// The updates, always at the same place: how they stand, and the way there.
fn updates(board: &Rc<Board>, c: &Check) -> gtk::Widget {
    // (never asked: the page says more of that)
    let (title, sub) = if c.title == tr("upd.s_never") { (tr("h7.never"), "") } else { (c.title.as_str(), c.sub.as_str()) };
    thing("down", title, sub, c.act.as_ref().and_then(|a| board.button(a))).upcast()
}

/// The light of the page: the sentence, what waits, and the machine beside them.
fn the_court(st: &Rc<Studio>) -> (gtk::Widget, machine::Update) {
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
    let more = gtk::Button::builder().label(tr("home.all")).halign(gtk::Align::Start).visible(false).build();
    more.add_css_class("flat");
    more.add_css_class("more-link");
    let w = Rc::downgrade(st);
    more.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go("status");
        }
    });
    for x in [alarm.upcast_ref::<gtk::Widget>(), load.upcast_ref(), second.upcast_ref(), answer.upcast_ref(), rows.upcast_ref(), more.upcast_ref()] {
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
        Rc::new(move || {
            let (s, hot) = (say.borrow(), hot.get());
            title.set_text(&match hot {
                Some(p) => tr(if p == Part::Gpu { "hot.gpu" } else { "hot.cpu" }).to_string(),
                None => s.title(),
            });
            title.set_visible(hot.is_some() || s.ready);
            let line = if hot.is_some() { String::new() } else { s.sub() };
            sub.set_text(&line);
            sub.set_visible(s.ready && !line.trim().is_empty());
            second.set_text(&trn("h7.needs", s.needs, &[]));
            second.set_visible(hot.is_some() && s.needs > 0);
            answer.set_visible(hot.is_none() && answer.first_child().is_some());
            // beside the box of a hot part there is room for the headline and "All checks" only
            rows.set_visible(hot.is_none() && rows.first_child().is_some());
            let left = if hot.is_some() { 0 } else { s.needs.saturating_sub(shown_needs.get()) };
            more.set_visible(s.ready);
            more.set_label(&if left > 0 { trf("home.all_n", &[&left]) } else { tr("home.all").to_string() });
        })
    };
    let (w, told) = (Rc::downgrade(st), tell.clone());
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
        say.replace(Says { ready: true, needs: needs.len(), one: one.map(|c| (c.title.clone(), c.sub.clone())), pending, unsure, at: board.checked_at() });
        // (in a small window a headline with a sentence under it leaves room for one)
        let room = if theme::width() == Width::Small && needs.is_empty() { 1 } else { places(theme::width()) };
        let mut list: Vec<gtk::Widget> = vec![];
        // what was chosen elsewhere and not reviewed (never counted: it is no problem)
        let chosen = st.waiting.borrow().len();
        if chosen > 0 {
            let go = gtk::Button::with_label(tr("wait.review"));
            let w = Rc::downgrade(&st);
            go.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    st.review_waiting();
                }
            });
            list.push(thing("prof", &trn("wait.changes", chosen, &[]), tr("wait.nothing_yet"), Some(go)).upcast());
        }
        // the updates have the last place of their own
        let free = room.saturating_sub(list.len() + 1).max(1);
        let waits: Vec<_> = if one.is_some() { vec![] } else { needs.iter().take(free).collect() };
        shown_needs.set(if one.is_some() { 1 } else { waits.len() });
        list.extend(waits.iter().enumerate().map(|(i, (id, c))| thing(icon_of(id), &c.title, &c.sub, button(c, i == 0)).upcast()));
        if let Some(c) = checks.get("1-updates").filter(|c| c.level.is_some()) {
            list.push(updates(board, c));
        }
        // not waiting, but good to know: what could not be checked
        list.extend(v.iter().filter(|(id, c)| **id != "1-updates" && !c.waits() && c.unsure).map(|(_, c)| thing("help", &c.title, &c.sub, None).upcast()));
        // (only where nothing more pressing has the room, and until it is pressed or put away)
        if !st.settings.borrow().order_known {
            list.push(moved(&st).upcast());
        }
        if !st.settings.borrow().windows_hidden {
            list.push(from_windows(&st).upcast());
        }
        list.truncate(room);
        widgets::clear(&rows);
        for x in &list {
            rows.append(x);
        }
        told();
        st.set_needs(needs.len());
    };
    // another width has another number of places
    let last: Rc<RefCell<std::rc::Weak<Board>>> = Rc::default();
    let again = last.clone();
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
        let gpu = v.main_gpu().and_then(|g| g.temp.as_ref());
        let now = [(Part::Gpu, gpu), (Part::Cpu, v.cpu.temp.as_ref())].into_iter().find_map(|(p, t)| t.filter(|t| t.heat == Heat::Hot).map(|t| (p, *t)));
        let part = now.as_ref().map(|(p, _)| *p);
        if part != hot.replace(part) {
            widgets::clear(&alarm);
            alarm.set_visible(part.is_some());
            tell();
            bar.replace(now.as_ref().map(|(p, t)| hot_box(&st, *p, t, v.cpu.name.as_deref().unwrap_or_default(), &alarm)));
        }
        if let (Some(f), Some((_, t))) = (bar.borrow().as_ref(), &now) {
            f(t);
        }
    };
    (col.upcast(), Box::new(update))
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
fn hot_box(st: &Rc<Studio>, p: Part, t: &Temp, cpu: &str, into: &gtk::Box) -> Move {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    b.add_css_class("hot-box");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let g = Glyph::new("warn", 24);
    g.set_valign(gtk::Align::Start);
    head.append(&g);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let line = label("", &["need-title"]);
    words.append(&line);
    // the processors that are built to run at their limit under full load
    let by_design = p == Part::Cpu && cpu.contains("Ryzen");
    words.append(&label(tr(if by_design { "sn.hot_amd" } else { "sn.hot_d" }), &["need-sub"]));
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

/// "64 °C, normal"
fn warmth(t: &Temp) -> String {
    let word = match t.heat {
        Heat::Normal => "h7.normal",
        Heat::Warm => "h7.warm",
        Heat::Hot => "h7.hot",
    };
    // (the word goes by the last while, the number is this moment's: a short peak is not called normal)
    if t.heat == Heat::Normal && t.celsius >= t.limit.unwrap_or(95.0) - 20.0 {
        return machine::celsius(t);
    }
    trf("h7.two", &[&machine::celsius(t), &tr(word)])
}

/// How much of a part is in use, and what one wants to know besides. None: this PC has no such part,
/// or nobody can tell anything about it.
fn says(p: Part, v: &Values) -> Option<Say> {
    // nothing at all was read yet: that is no missing answer
    let new = v.memory.used.is_none() && v.cpu.temp.is_none() && v.system_disk().is_none();
    let part = |level: Option<f64>, word: String| Say { value: level.map_or(if new { "…" } else { tr("mach.no_reading") }.into(), machine::percent), level: level.map(|l| (l / 100.0).clamp(0.0, 1.0)), word, alarm: false };
    // (the first load takes a moment longer)
    let soon = |h: &[Point], s: Say| if s.level.is_none() && h.iter().all(|p| p.value.is_none()) && h.len() < 4 { Say { value: "…".into(), ..s } } else { s };
    let warm = |t: Option<&Temp>| (t.map(warmth).unwrap_or_default(), t.is_some_and(|t| t.heat == Heat::Hot));
    let free = |b: String| trf("h7.free", &[&b]);
    Some(match p {
        Part::Cpu => {
            let (word, alarm) = warm(v.cpu.temp.as_ref().filter(|_| !v.cpu.frozen));
            soon(&v.cpu.loads, Say { alarm, ..part(v.cpu.load, word) })
        }
        Part::Gpu => {
            let Some(g) = v.main_gpu() else { return machine::found().gpu.then(|| soon(&[], part(None, String::new()))) };
            if machine::silent(g) {
                return None;
            }
            if g.state == State::Asleep {
                return Some(Say { value: tr("sn.asleep").into(), ..Say::default() });
            }
            let (word, alarm) = warm(g.temp.as_ref());
            soon(&g.loads, Say { alarm, ..part(g.load, word) })
        }
        Part::Ram => {
            let (used, all) = (v.memory.used, machine::installed(&v.memory).filter(|a| *a > 0));
            let both = used.zip(all);
            part(both.map(|(u, a)| u as f64 * 100.0 / a as f64), both.map(|(u, a)| free(machine::memory(a.saturating_sub(u).div_ceil(1 << 30) << 30))).unwrap_or_default())
        }
        Part::Disk => {
            let s = v.system_disk().and_then(|d| d.spaces.first());
            part(s.and_then(|s| s.percent()), s.map(|s| free(machine::space(s.available))).unwrap_or_default())
        }
        Part::Battery => {
            let Some(b) = v.battery.as_ref() else { return machine::found().battery.then(|| soon(&[], part(None, String::new()))) };
            let word = match (b.left, b.power) {
                (Some(d), Some(andalus_core::live::Power::OnBattery)) => {
                    let m = d.as_secs() / 60;
                    if m >= 60 { trf("h7.left_h", &[&widgets::stat_text(&format!("{}:{:02}", m / 60, m % 60))]) } else { trf("h7.left_m", &[&m]) }
                }
                (_, w) => w.map(machine::power_word).unwrap_or_default().to_string(),
            };
            part(b.percent, word)
        }
        Part::Fans => return None,
    })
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

/// The three ways the PC can run, side by side. (Until the shared widget, mode.rs, is there.)
fn modes(st: &Rc<Studio>) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("h7-seg");
    b.set_homogeneous(true);
    let mut all: Vec<(&'static str, gtk::glib::WeakRef<gtk::ToggleButton>)> = vec![];
    let mut group: Option<gtk::ToggleButton> = None;
    for (id, name) in [("power-saver", "mode.quiet"), ("balanced", "mode.balanced"), ("performance", "mode.fast")] {
        let t = gtk::ToggleButton::with_label(tr(name));
        t.set_group(group.as_ref());
        group.get_or_insert_with(|| t.clone());
        let w = Rc::downgrade(st);
        t.connect_clicked(move |t| {
            if let Some(st) = w.upgrade().filter(|_| t.is_active()) {
                st.power.set(&st, id);
            }
        });
        b.append(&t);
        all.push((id, t.downgrade()));
    }
    let me = b.downgrade();
    st.power.watch(move |p| {
        let Some(b) = me.upgrade() else { return false };
        b.set_visible(all.iter().filter(|(id, _)| p.offers(id)).count() > 1);
        for (id, t) in &all {
            if let Some(t) = t.upgrade() {
                t.set_visible(p.offers(id));
                t.set_active(p.active() == *id);
            }
        }
        true
    });
    b.upcast()
}

/// The two last minutes, where there is room for them.
fn minutes() -> (gtk::Widget, machine::Update) {
    let pool = Pool::new(tr("h7.minutes"), &[tr("part.cpu"), tr("part.gpu")], false, "");
    let r = gtk::Box::new(gtk::Orientation::Vertical, 0);
    r.add_css_class("minutes");
    let h = heading(tr("h7.minutes"));
    h.set_wrap(false);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    top.add_css_class("now-top");
    top.append(&h);
    r.append(&top);
    r.append(&pool.widget);
    (r.upcast(), Box::new(move |v| fill(&pool, v)))
}

/// What one opens often. (Each will say how it stands: "state in short", from the pages' owners.)
fn at_hand(st: &Rc<Studio>) -> gtk::Widget {
    let r = room();
    r.add_css_class("hand");
    r.append(&heading(tr("h7.hand")));
    let g = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).homogeneous(true).vexpand(true).build();
    g.set_activate_on_single_click(false);
    for (id, icon) in [("sound", "speaker"), ("net", "net"), ("bluetooth", "headset"), ("night", "moon"), ("mine", "mouse"), ("phone", "phone")] {
        let Some(p) = crate::order::all().map(|x| x.1).find(|p| p.id == id) else { continue };
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line.append(&Glyph::new(icon, 20));
        let l = short(tr(p.name), "thing-title");
        l.set_hexpand(true);
        line.append(&l);
        let b = gtk::Button::builder().child(&line).build();
        b.add_css_class("hand-door");
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.go_part(p);
            }
        });
        g.append(&b);
        if let Some(c) = b.parent() {
            c.set_focusable(false);
        }
    }
    let me = g.downgrade();
    theme::follow(&g, move |w| {
        if let Some(g) = me.upgrade() {
            let n = if w == Width::Small { 3 } else { 1 };
            g.set_max_children_per_line(n);
            g.set_min_children_per_line(n);
        }
    });
    r.append(&g);
    r.upcast()
}

/// What was changed last, the newest first; that one with Undo.
fn changes(st: &Rc<Studio>) -> gtk::Widget {
    let r = room();
    r.add_css_class("lately");
    let h = heading(tr("h7.lately"));
    r.append(&h);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    r.append(&rows);
    let offer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    offer.append(&suggestions(st));
    r.append(&offer);
    // a small window has room for the last change alone
    let (h, offer) = (h.downgrade(), offer.downgrade());
    theme::follow(&r, move |w| {
        if let (Some(h), Some(o)) = (h.upgrade(), offer.upgrade()) {
            h.set_visible(w != Width::Small);
            o.set_visible(w != Width::Small);
        }
    });
    let (weak, st2) = (rows.downgrade(), st.clone());
    st.spawn(async move {
        let runs = engine::bg(|| super::did::latest(6)).await;
        let Some(r) = weak.upgrade() else { return };
        let mut list = vec![];
        for (run, did) in runs {
            let secs = run.parse::<i64>().ok().map(|t| (gtk::glib::real_time() / 1_000_000 - t).max(0));
            let when = secs.map(dashboard::ago).unwrap_or_else(|| widgets::date(&run));
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            row.add_css_class("change");
            let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
            t.set_hexpand(true);
            t.set_valign(gtk::Align::Center);
            let names = super::did::line(&did);
            let l = label(&names, &[]);
            l.set_lines(2);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            l.set_tooltip_text(Some(&names));
            t.append(&l);
            t.append(&short(&when, "thing-sub"));
            row.append(&t);
            if list.is_empty() {
                row.append(&undo(&st2, run));
            }
            r.append(&row);
            list.push(row.upcast::<gtk::Widget>());
        }
        first(&r, list, |w| match w {
            Width::Small => 1,
            Width::Normal => 2,
            Width::Wide => 3,
            Width::Widest => 6,
        });
    });
    r.upcast()
}

fn undo(st: &Rc<Studio>, run: String) -> gtk::Button {
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    inner.append(&Glyph::new("undo", 17));
    inner.append(&gtk::Label::new(Some(tr("home.undo"))));
    let u = gtk::Button::builder().child(&inner).valign(gtk::Align::Center).build();
    u.add_css_class("ledge");
    u.update_property(&[gtk::accessible::Property::Label(tr("home.undo"))]);
    let w = Rc::downgrade(st);
    u.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            super::center::confirm_undo(&st, run.clone());
        }
    });
    u
}

/// A setting that is not on here, now and then (suggest.rs): to look at, to put away for good, or "not
/// now". It is not there when there is nothing to offer.
fn suggestions(st: &Rc<Studio>) -> gtk::Widget {
    let r = gtk::Box::new(gtk::Orientation::Vertical, 0);
    r.add_css_class("offer");
    r.set_vexpand(true);
    r.set_valign(gtk::Align::End);
    r.set_visible(false);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let title = heading(tr("h7.offer"));
    title.set_hexpand(true);
    top.append(&title);
    let later = gtk::Button::with_label(tr("home.sug_later"));
    later.add_css_class("flat");
    later.add_css_class("more-link");
    top.append(&later);
    r.append(&top);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("recs");
    r.append(&row);
    let (w, me) = (Rc::downgrade(st), r.downgrade());
    later.connect_clicked(move |_| {
        if let (Some(st), Some(r)) = (w.upgrade(), me.upgrade()) {
            st.settings.borrow_mut().suggest.later();
            st.settings.borrow().save();
            r.set_visible(false);
        }
    });
    if st.settings.borrow().suggest.off {
        return r.upcast();
    }
    let (weak, rw) = (r.downgrade(), row.downgrade());
    st.with_ctx(move |st, ctx| {
        let (st2, ctx) = (st.clone(), ctx.clone());
        st.spawn(async move {
            let left = super::tweaks::recommended_left(&ctx).await;
            let (Some(r), Some(row)) = (weak.upgrade(), rw.upgrade()) else { return };
            let had = crate::config::last_profile().map(|p| p.tweaks).unwrap_or_default();
            let before = st2.settings.borrow().suggest.clone();
            let offer = st2.settings.borrow_mut().suggest.now(&left, &had, crate::suggest::today());
            if st2.settings.borrow().suggest != before {
                st2.settings.borrow().save();
            }
            if let Some(t) = offer.iter().find_map(|id| ctx.tweak(id)) {
                row.append(&suggestion(&st2, t, &r));
            }
            r.set_visible(row.first_child().is_some());
        });
    });
    r.upcast()
}

fn suggestion(st: &Rc<Studio>, t: &andalus_core::tweaks::Tweak, room: &gtk::Box) -> gtk::Widget {
    let (name, what) = (t.name_in(crate::i18n::lang()), t.description_in(crate::i18n::lang()));
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    inner.append(&Glyph::new("tune", 20));
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_valign(gtk::Align::Center);
    words.set_hexpand(true);
    words.append(&short(&name, "rec-name"));
    words.append(&short(what, "rec-what"));
    inner.append(&words);
    let b = gtk::Button::builder().child(&inner).build();
    b.add_css_class("ledge");
    b.add_css_class("rec");
    b.set_tooltip_text(Some(what));
    b.update_property(&[gtk::accessible::Property::Label(&name), gtk::accessible::Property::Description(what)]);
    let (w, id, title) = (Rc::downgrade(st), t.id.clone(), name.clone());
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            super::tweaks::review(&st, vec![id.clone()], &title);
        }
    });
    let cell = gtk::Overlay::builder().child(&b).build();
    cell.add_css_class("rec-cell");
    let no = gtk::Button::builder().child(&Glyph::new("win-close", 14)).tooltip_text(tr("home.sug_no")).halign(gtk::Align::End).valign(gtk::Align::Center).build();
    no.add_css_class("put-away");
    no.update_property(&[gtk::accessible::Property::Label(&format!("{}: {name}", tr("home.sug_no")))]);
    let (w, id, me, room) = (Rc::downgrade(st), t.id.clone(), cell.downgrade(), room.downgrade());
    no.connect_clicked(move |_| {
        let (Some(st), Some(cell), Some(room)) = (w.upgrade(), me.upgrade(), room.upgrade()) else { return };
        st.settings.borrow_mut().suggest.put_away(&id);
        st.settings.borrow().save();
        // the others stay where they are; with the last one the room goes
        cell.set_opacity(0.0);
        cell.set_sensitive(false);
        cell.set_can_target(false);
        let row = cell.parent();
        let mut next = row.as_ref().and_then(|r| r.first_child());
        let mut any = false;
        while let Some(c) = next {
            any |= c.is_sensitive();
            next = c.next_sibling();
        }
        room.set_visible(any);
    });
    cell.add_overlay(&no);
    cell.upcast()
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let page = Areas::new(GAP, plan);
    page.add_css_class("pg");
    let ((c, court), (p, pool), (g, graph)) = (the_court(st), the_pool(st), minutes());
    page.put("c", &c);
    page.put("p", &p);
    page.put("h", &at_hand(st));
    page.put("g", &g);
    page.put("l", &changes(st));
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
    }
}
