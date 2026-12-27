//! The home page: the court with one headline, what waits for the user with its button, and the
//! water (the temperatures of the last two minutes); around it the rooms: how the PC runs, memory
//! and disk, the machine, the latest changes with Undo, and now and then a few
//! settings to like. Nothing here repeats a place of the rail. Every check is one step away in "All checks"
//! (pages/dashboard.rs, which also does the checking).
use super::dashboard::{self, Board, Check};
use super::machine;
use crate::court::{Areas, Basin, Plan, Pool, Track, Wave, GAP};
use crate::engine::{self, Level};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf, trn};
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::apply;
use andalus_core::live::{Point, Temp, Values};
use andalus_core::sensors::Heat;
use andalus_core::shape::Part;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

/// Moves the hot box's bar.
type Move = Box<dyn Fn(&Temp)>;

/// What the headline is made of.
#[derive(Default)]
struct Says {
    /// the checks have begun
    ready: bool,
    needs: usize,
    failed: bool,
    pending: bool,
    /// a check could not be done
    unsure: bool,
    at: String,
}

impl Says {
    fn title(&self, hot: bool) -> String {
        match self.needs {
            // "your PC is fine, one thing…" only when that is known
            n if n > 0 && !self.failed && (hot || self.unsure) => trn("dash6.attention", n, &[]),
            n if n > 0 => trn(if self.failed { "home.attention" } else { "home.waiting" }, n, &[]),
            _ if self.pending => tr("home.checking").into(),
            _ if self.unsure => tr("home.unsure").into(),
            _ => tr("home.fine").into(),
        }
    }

    fn sub(&self) -> String {
        if self.unsure {
            return tr("home.unsure_d").into();
        }
        let when = if self.at.is_empty() { String::new() } else { trf("home.checked", &[&ltr(&self.at)]) };
        [tr("home.fine_d"), &when].join(" ")
    }
}

// ----------------------------------------------------------------------------- where things are

/// c: the court, m: modes, s: memory and disk, e: the machine, h: changes, b: suggestions.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Fr(1.0), Auto, Auto], map: &[&["c"], &["m"], &["s"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(23.5)], rows: &[Fr(1.24), Fr(1.0), Rem(10.6)], map: &[&["c", "m"], &["c", "s"], &["b", "h"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(23.0), Rem(26.0)], rows: &[Fr(1.1), Fr(1.0), Rem(9.6)], map: &[&["c", "m", "e"], &["c", "s", "h"], &["b", "b", "b"]] };
    const X: Plan = Plan { cols: &[Fr(1.0), Rem(23.0), Rem(32.0), Rem(24.0)], rows: &[Fr(1.1), Fr(1.0), Rem(9.6)], map: &[&["c", "m", "e", "h"], &["c", "s", "e", "h"], &["b", "b", "b", "b"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide => &W,
        Width::Widest => &X,
    }
}

/// How wide the court is in a window of this width: the light falls on it.
pub fn court(window: i32) -> i32 {
    plan(theme::width()).lit(window, GAP)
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

/// How many lines the court shows (fewer in a smaller window); the headline counts all, and "All checks" has them.
const MOST: usize = 4;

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
    b.append(&no);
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

fn fill(pool: &Pool, v: &Values) {
    let load = |l: Option<f64>| l.map(machine::percent).unwrap_or_default();
    pool.read(0, &machine::line(Part::Cpu, v).value, &load(v.cpu.load));
    let mut lines = vec![waves(&v.cpu.history)];
    match v.main_gpu() {
        // (graphics in the processor that report nothing are not worth a "no reading" here)
        Some(g) if machine::silent(g) => pool.read(1, "", ""),
        Some(g) => {
            pool.read(1, &machine::line(Part::Gpu, v).value, &load(g.load));
            lines.push(waves(&g.history));
        }
        None => pool.read(1, "", ""),
    }
    pool.set(lines);
}

fn the_court(st: &Rc<Studio>) -> (gtk::Widget, machine::Update) {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    col.add_css_class("court");
    let title = label(tr("home.checking"), &["home-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    let sub = label("", &["home-sub"]);
    sub.set_visible(false);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rows.add_css_class("things");
    rows.set_visible(false);
    // an overheated part comes before everything else
    let alarm = gtk::Box::new(gtk::Orientation::Vertical, 0);
    alarm.set_visible(false);
    let more = gtk::Button::builder().label(tr("home.all")).halign(gtk::Align::Start).build();
    more.add_css_class("flat");
    more.add_css_class("more-link");
    let w = Rc::downgrade(st);
    more.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go("status");
        }
    });
    // one line of quiet ways on, each with its third of it: a count that changes moves nothing
    let (net, news) = (super::updates::link(st, tr("page.safety"), "safety"), super::updates::link(st, tr("page.updates"), "updates"));
    let links = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    links.set_homogeneous(true);
    for b in [&more, &net, &news] {
        links.append(b);
    }
    // until what is installed is known (or the error, when it cannot be read)
    let load = gtk::Box::new(gtk::Orientation::Vertical, 0);
    title.set_visible(false);
    links.set_visible(false);
    let pool = Pool::new(tr("part.chart_heat"), &[tr("part.cpu"), tr("part.gpu")], false, "");
    let water = pool.widget.clone();
    for x in [alarm.upcast_ref::<gtk::Widget>(), load.upcast_ref(), title.upcast_ref(), sub.upcast_ref(), rows.upcast_ref(), links.upcast_ref(), water.upcast_ref()] {
        col.append(x);
    }

    // one headline at a time: beside "very hot" nothing is called fine
    let hot = Rc::new(Cell::new(false));
    let say: Rc<RefCell<Says>> = Rc::default();
    let head: Rc<dyn Fn()> = {
        let (title, sub, rows, more, water, hot, say) = (title.clone(), sub.clone(), rows.clone(), more.clone(), water.downgrade(), hot.clone(), say.clone());
        Rc::new(move || {
            let (s, hot) = (say.borrow(), hot.get());
            title.set_text(&s.title(hot));
            title.set_visible(s.ready && !(hot && s.needs == 0));
            title.set_css_classes(if hot { &["home-title", "second"] } else { &["home-title"] });
            sub.set_text(&s.sub());
            sub.set_visible(s.ready && s.needs == 0 && !s.pending && !hot);
            // beside the box of a hot part there is room for the headline and "All checks" only
            rows.set_visible(!hot && rows.first_child().is_some());
            // (the headline counts those without a place here too)
            let left = if hot { 0 } else { s.needs.saturating_sub(places(theme::width())) };
            more.set_label(&if left > 0 { trf("home.all_n", &[&left]) } else { tr("home.all").to_string() });
            if let Some(w) = water.upgrade() {
                w.set_visible(!(hot && theme::width() == Width::Small));
            }
        })
    };
    let again = head.clone();
    theme::follow(&col, move |_| again());
    let (w, tell) = (Rc::downgrade(st), head.clone());
    let show = move |board: &Rc<Board>, checks: &BTreeMap<&'static str, Check>| {
        let Some(st) = w.upgrade() else { return };
        let mut v: Vec<(&&str, &Check)> = checks.iter().collect();
        v.sort_by_key(|(_, c)| dashboard::place(c));
        let needs: Vec<_> = v.iter().filter(|(_, c)| c.waits()).collect();
        let pending = v.iter().any(|(_, c)| c.level.is_none());
        let failed = needs.iter().any(|(_, c)| c.level == Some(Level::Fail));
        let unsure = v.iter().any(|(_, c)| c.unsure);
        say.replace(Says { ready: true, needs: needs.len(), failed, pending, unsure, at: board.checked_at() });
        widgets::clear(&rows);
        let mut list: Vec<gtk::Widget> = vec![];
        for (i, (id, c)) in needs.iter().enumerate() {
            let b = c.act.as_ref().and_then(|a| board.button(a));
            if let Some(b) = b.as_ref().filter(|_| i == 0) {
                b.add_css_class("suggested-action");
            }
            list.push(thing(icon_of(id), &c.title, &c.sub, b).upcast());
        }
        // not waiting, but good to know: what could not be checked
        list.extend(v.iter().filter(|(_, c)| !c.waits() && c.unsure).map(|(_, c)| thing("help", &c.title, &c.sub, None).upcast()));
        news.set_label(&board.updates_link());
        list.truncate(MOST);
        // (only where nothing more pressing has the room)
        // (first, and only until it is pressed or put away: whoever does not find things looks here)
        if !st.settings.borrow().order_known {
            list.insert(0, moved(&st).upcast());
            list.truncate(MOST);
        }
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
            list.insert(0, thing("prof", &crate::i18n::trn("wait.changes", chosen, &[]), tr("wait.nothing_yet"), Some(go)).upcast());
            list.truncate(MOST);
        }
        if list.len() < MOST && !st.settings.borrow().windows_hidden {
            list.push(from_windows(&st).upcast());
        }
        first(&rows, list.clone(), places);
        for x in &list {
            rows.append(x);
        }
        tell();
        st.set_needs(needs.len());
    };
    // the context first (what is installed, the drivers), then the checks
    st.fill_when_ready(&load, move |st, ctx, _| {
        links.set_visible(true);
        let b = dashboard::checks(st, ctx, Box::new(show));
        st.keep(b);
    });
    let (w, shown) = (Rc::downgrade(st), Cell::new(None::<Part>));
    let bar: RefCell<Option<Move>> = RefCell::default();
    let update = move |v: &Values| {
        fill(&pool, v);
        let Some(st) = w.upgrade() else { return };
        let gpu = v.main_gpu().and_then(|g| g.temp.as_ref());
        let now = [(Part::Gpu, gpu), (Part::Cpu, v.cpu.temp.as_ref())].into_iter().find_map(|(p, t)| t.filter(|t| t.heat == Heat::Hot).map(|t| (p, *t)));
        let part = now.as_ref().map(|(p, _)| *p);
        if part != shown.replace(part) {
            widgets::clear(&alarm);
            alarm.set_visible(part.is_some());
            hot.set(part.is_some());
            head();
            bar.replace(now.as_ref().map(|(p, t)| hot_box(&st, *p, t, v.cpu.name.as_deref().unwrap_or_default(), &alarm)));
        }
        if let (Some(f), Some((_, t))) = (bar.borrow().as_ref(), &now) {
            f(t);
        }
    };
    (col.upcast(), Box::new(update))
}

/// How many things there is room for.
fn places(w: Width) -> usize {
    match w {
        Width::Small => 2,
        Width::Normal => 3,
        _ => MOST,
    }
}

/// "The graphics card is very hot", how near its limit it is, and what helps. Returns what moves
/// the bar with the next readings.
fn hot_box(st: &Rc<Studio>, p: Part, t: &Temp, cpu: &str, into: &gtk::Box) -> Move {
    let title = label(tr(if p == Part::Gpu { "hot.gpu" } else { "hot.cpu" }), &["home-title", "hot-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    into.append(&title);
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

/// Memory and the system's disk, each with its basin; a click opens the part's page.
fn store(st: &Rc<Studio>) -> (gtk::Widget, machine::Update) {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    r.add_css_class("room");
    r.add_css_class("store");
    r.set_homogeneous(true);
    let one = |p: Part| {
        let name = machine::part_name(p);
        let basin = Basin::new(name);
        let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
        words.set_valign(gtk::Align::Center);
        let h = label(name, &["room-h"]);
        let (value, sub) = (label("", &["store-n"]), label("", &["thing-sub"]));
        words.append(&value);
        words.append(&sub);
        let inner = gtk::Box::new(gtk::Orientation::Vertical, 0);
        inner.append(&h);
        inner.append(&basin);
        inner.append(&words);
        let b = gtk::Button::builder().child(&inner).build();
        b.add_css_class("store-part");
        b.update_property(&[gtk::accessible::Property::Label(name)]);
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.go(&format!("part-{}", p.id()));
            }
        });
        // in a small window the basin stands beside the words, else between the name and them
        let (iw, bw, hw, ww) = (inner.downgrade(), basin.downgrade(), h.downgrade(), words.downgrade());
        theme::follow(&b, move |w| {
            let (Some(inner), Some(basin), Some(h), Some(words)) = (iw.upgrade(), bw.upgrade(), hw.upgrade(), ww.upgrade()) else { return };
            let small = w == Width::Small;
            if let Some(b) = h.parent().and_downcast::<gtk::Box>() {
                b.remove(&h);
            }
            if small { words.prepend(&h) } else { inner.prepend(&h) }
            basin.set_vexpand(!small);
            inner.set_orientation(if small { gtk::Orientation::Horizontal } else { gtk::Orientation::Vertical });
        });
        r.append(&b);
        (basin, value, sub)
    };
    let (ram, disk) = (one(Part::Ram), one(Part::Disk));
    let update = move |v: &Values| {
        let share = |a: Option<u64>, b: Option<u64>| a.zip(b).filter(|x| x.1 > 0).map(|(a, b)| a as f64 / b as f64);
        let space = v.system_disk().and_then(|d| d.spaces.first());
        for (p, (basin, value, sub), full) in [
            (Part::Ram, &ram, share(v.memory.used, machine::installed(&v.memory))),
            (Part::Disk, &disk, share(space.map(|s| s.used), space.map(|s| s.size))),
        ] {
            let l = machine::line(p, v);
            basin.set(full);
            value.set_text(&l.value);
            sub.set_text(&l.sub);
        }
    };
    (r.upcast(), Box::new(update))
}

/// The machine itself: a part opens its page.
fn pc(st: &Rc<Studio>) -> gtk::Widget {
    let r = room();
    r.append(&heading(tr("home.pc")));
    let stage = machine::drawing(st);
    stage.set_vexpand(true);
    r.append(&stage);
    r.upcast()
}

/// What was changed last, the newest first; that one with Undo.
fn changes(st: &Rc<Studio>) -> gtk::Widget {
    let r = room();
    r.append(&heading(tr("home.hist")));
    let (weak, st2) = (r.downgrade(), st.clone());
    st.spawn(async move {
        let (runs, journal, (undos, undone)) = engine::bg(|| (apply::runs(), apply::read_journal(), apply::undo_records())).await;
        let Some(r) = weak.upgrade() else { return };
        let mut list = vec![];
        for run in runs.into_iter().filter(|r| !undos.contains(r) && !undone.contains(r)) {
            let mut seen = HashSet::new();
            let what: Vec<_> = journal.iter().filter(|e| e.run == run && seen.insert((e.kind.as_str(), e.key.as_str()))).collect();
            if what.is_empty() {
                continue;
            }
            let secs = run.parse::<i64>().ok().map(|t| (gtk::glib::real_time() / 1_000_000 - t).max(0));
            let when = secs.map(dashboard::ago).unwrap_or_else(|| widgets::date(&run));
            let mut kinds: Vec<&str> = vec![];
            for k in what.iter().map(|e| super::center::kind_name(&e.kind)) {
                if !kinds.contains(&k) {
                    kinds.push(k);
                }
            }
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            row.add_css_class("change");
            let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
            t.set_hexpand(true);
            t.set_valign(gtk::Align::Center);
            t.append(&label(&trn("home.changes", what.len(), &[]), &[]));
            let sep = if crate::i18n::is_arabic() { "، " } else { ", " };
            t.append(&short(&format!("{when}{sep}{}", kinds.join(sep)), "thing-sub"));
            row.append(&t);
            if list.is_empty() {
                row.append(&undo(&st2, run));
            }
            r.append(&row);
            list.push(row.upcast::<gtk::Widget>());
            if list.len() == 6 {
                break;
            }
        }
        r.set_visible(!list.is_empty());
        first(&r, list, |w| match w {
            Width::Small | Width::Normal => 1,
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

/// A few settings that are not on here, now and then (suggest.rs): one to look at, to put away for
/// good, or all of them "not now". The room is not there when there is nothing to offer.
fn suggestions(st: &Rc<Studio>) -> gtk::Widget {
    let r = room();
    r.set_visible(false);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let title = heading(tr("home.sug"));
    title.set_hexpand(true);
    top.append(&title);
    let later = gtk::Button::with_label(tr("home.sug_later"));
    later.add_css_class("flat");
    later.add_css_class("more-link");
    top.append(&later);
    r.append(&top);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("recs");
    row.set_homogeneous(true);
    row.set_vexpand(true);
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
            for t in offer.iter().filter_map(|id| ctx.tweak(id)) {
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
    let ((c, water), (s, basins)) = (the_court(st), store(st));
    page.put("c", &c);
    page.put("m", &st.power.room(st));
    page.put("s", &s);
    page.put("e", &pc(st));
    page.put("h", &changes(st));
    page.put("b", &suggestions(st));
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&page).build();
    machine::follow(st, &sc, move |v| {
        water(v);
        basins(v);
    });
    sc.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fine_is_only_said_when_it_is_known() {
        let fine = tr("home.fine");
        assert_eq!(Says { ready: true, ..Says::default() }.title(false), fine);
        assert_ne!(Says { ready: true, unsure: true, ..Says::default() }.title(false), fine);
        assert_eq!(Says { ready: true, unsure: true, at: "11:02".into(), ..Says::default() }.sub(), tr("home.unsure_d"), "no time of a check that failed");
        // "Your PC is fine, one thing needs you" neither beside a hot part nor after a failed check
        let calm = Says { ready: true, needs: 1, ..Says::default() }.title(false);
        for (hot, unsure) in [(true, false), (false, true)] {
            assert_ne!(Says { ready: true, needs: 1, unsure, ..Says::default() }.title(hot), calm);
        }
    }
}
