//! The home page: the court with one headline, what waits for the user with its button, and the
//! water (the temperatures of the last two minutes); around it the rooms: how the PC runs, memory
//! and disk, the machine, the latest changes with Undo, and the recommended settings that are not
//! on. Nothing here repeats a place of the rail. Every check is one step away in "All checks"
//! (pages/dashboard.rs, which also does the checking).
use super::dashboard::{self, Act, Board, Check};
use super::machine;
use crate::court::{Areas, Basin, Plan, Track, Water, Wave};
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

const GAP: f64 = 1.1;
/// The page's space at both sides (as in frame.css).
const SIDE: f64 = 1.75;

/// c: the court, m: modes, s: memory and disk, e: the machine, h: changes, b: recommended.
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
    let p = plan(theme::width());
    let rooms: f64 = p.cols.iter().map(|t| if let Track::Rem(v) = t { v + GAP } else { 0.0 }).sum();
    window - theme::rem(crate::rail::WIDTH + 2.0 * SIDE + rooms)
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

fn heading(text: &str) -> gtk::Label {
    let l = label(text, &["room-h"]);
    l.set_accessible_role(gtk::AccessibleRole::Heading);
    l
}

fn room() -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Vertical, 0);
    r.add_css_class("room");
    r
}

/// One line that is cut when there is no room for it, whole in its tooltip.
fn short(text: &str, class: &str) -> gtk::Label {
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
        "1-updates" | "1-updates-imp" => "up",
        "3-snapshots" => "snap",
        "4-disk" => "ssd",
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

/// The water with its two readings.
struct Pool {
    water: Water,
    cpu: gtk::Label,
    cpu_load: gtk::Label,
    gpu: gtk::Box,
    gpu_temp: gtk::Label,
    gpu_load: gtk::Label,
}

fn pool() -> (gtk::Overlay, Pool) {
    let water = Water::new(tr("part.chart_heat"));
    water.set_vexpand(true);
    let over = gtk::Overlay::new();
    over.add_css_class("pool");
    over.set_overflow(gtk::Overflow::Visible);
    over.set_child(Some(&water));
    let tops = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tops.add_css_class("reads");
    tops.set_valign(gtk::Align::Start);
    let read = |name: &str, class: &str| {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.add_css_class("read");
        if class == "line-2" {
            b.add_css_class("second");
        }
        let n = gtk::Label::new(Some(name));
        n.add_css_class(class);
        n.set_valign(gtk::Align::Baseline);
        let (t, l) = (gtk::Label::new(None), gtk::Label::new(None));
        t.add_css_class("read-n");
        t.set_valign(gtk::Align::Baseline);
        l.set_valign(gtk::Align::Baseline);
        for x in [&n, &t, &l] {
            b.append(x);
        }
        tops.append(&b);
        (b, t, l)
    };
    let (_, cpu, cpu_load) = read(tr("part.cpu"), "line-1");
    let (gpu, gpu_temp, gpu_load) = read(tr("part.gpu"), "line-2");
    gpu.set_visible(false);
    over.add_overlay(&tops);
    // time runs left to right in both languages
    let times = gtk::CenterBox::new();
    times.set_direction(gtk::TextDirection::Ltr);
    times.add_css_class("times");
    times.set_valign(gtk::Align::End);
    times.set_start_widget(Some(&gtk::Label::new(Some(tr("part.two_min")))));
    times.set_end_widget(Some(&gtk::Label::new(Some(tr("part.now")))));
    over.add_overlay(&times);
    for o in [tops.upcast_ref::<gtk::Widget>(), times.upcast_ref()] {
        over.set_measure_overlay(o, true);
        o.set_can_target(false);
    }
    (over, Pool { water, cpu, cpu_load, gpu, gpu_temp, gpu_load })
}

/// The history on the water's scale: 25 °C is its surface, 95 °C the top.
fn waves(h: &[Point]) -> Wave {
    h.iter().map(|p| (p.ago.as_secs_f64(), p.value.map(|v| ((v - 25.0) / 70.0).clamp(0.0, 1.0)))).collect()
}

impl Pool {
    fn set(&self, v: &Values) {
        let temp = |p: Part| machine::line(p, v).value;
        let load = |l: Option<f64>| l.map(machine::percent).unwrap_or_default();
        self.cpu.set_text(&temp(Part::Cpu));
        self.cpu_load.set_text(&load(v.cpu.load));
        let mut lines = vec![waves(&v.cpu.history)];
        self.gpu.set_visible(v.main_gpu().is_some());
        if let Some(g) = v.main_gpu() {
            self.gpu_temp.set_text(&temp(Part::Gpu));
            self.gpu_load.set_text(&load(g.load));
            lines.push(waves(&g.history));
        }
        self.water.set(lines);
    }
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
    // until what is installed is known (or the error, when it cannot be read)
    let load = gtk::Box::new(gtk::Orientation::Vertical, 0);
    title.set_visible(false);
    more.set_visible(false);
    let (water, pool) = pool();
    for x in [alarm.upcast_ref::<gtk::Widget>(), load.upcast_ref(), title.upcast_ref(), sub.upcast_ref(), rows.upcast_ref(), more.upcast_ref(), water.upcast_ref()] {
        col.append(x);
    }

    // one headline at a time: beside "very hot" nothing is called fine
    let hot = Rc::new(Cell::new(false));
    let say: Rc<RefCell<Says>> = Rc::default();
    let head: Rc<dyn Fn()> = {
        let (title, sub, rows, water, hot, say) = (title.clone(), sub.clone(), rows.clone(), water.downgrade(), hot.clone(), say.clone());
        Rc::new(move || {
            let (s, hot) = (say.borrow(), hot.get());
            title.set_text(&s.title(hot));
            title.set_visible(s.ready && !(hot && s.needs == 0));
            title.set_css_classes(if hot { &["home-title", "second"] } else { &["home-title"] });
            sub.set_text(&s.sub());
            sub.set_visible(s.ready && s.needs == 0 && !s.pending && !hot);
            // beside the box of a hot part there is room for the headline and "All checks" only
            rows.set_visible(!hot && rows.first_child().is_some());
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
        // not waiting, but good to know: ordinary updates, and what could not be checked
        for (id, c) in v.iter().filter(|(_, c)| !c.waits()) {
            if **id == "1-updates" && c.act == Some(Act::Update) {
                list.push(thing("up", &c.title, &c.sub, board.button(&Act::Update)).upcast());
            } else if c.unsure {
                list.push(thing("help", &c.title, &c.sub, None).upcast());
            }
        }
        list.truncate(MOST);
        first(&rows, list.clone(), |w| match w {
            Width::Small => 2,
            Width::Normal => 3,
            _ => MOST,
        });
        for x in &list {
            rows.append(x);
        }
        tell();
        st.set_needs(needs.len());
    };
    // the context first (what is installed, the drivers), then the checks
    let links = more.clone();
    st.fill_when_ready(&load, move |st, ctx, _| {
        links.set_visible(true);
        let b = dashboard::checks(st, ctx, Box::new(show));
        st.keep(b);
    });
    let (w, shown) = (Rc::downgrade(st), Cell::new(None::<Part>));
    let bar: RefCell<Option<Move>> = RefCell::default();
    let update = move |v: &Values| {
        pool.set(v);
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
    stage.set_plain(true);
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

/// The recommended settings that are not on here; the room goes when none is left.
fn recommended(st: &Rc<Studio>) -> gtk::Widget {
    let r = room();
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let title = heading(tr("home.checking"));
    title.set_hexpand(true);
    top.append(&title);
    r.append(&top);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("recs");
    row.set_homogeneous(true);
    row.set_vexpand(true);
    r.append(&row);
    let (weak, tw, rw) = (r.downgrade(), title.downgrade(), row.downgrade());
    st.with_ctx(move |st, ctx| {
        let (st2, ctx) = (st.clone(), ctx.clone());
        st.spawn(async move {
            let left = super::tweaks::recommended_left(&ctx).await;
            let (Some(r), Some(title), Some(row)) = (weak.upgrade(), tw.upgrade(), rw.upgrade()) else { return };
            r.set_visible(!left.is_empty());
            if left.is_empty() {
                return;
            }
            let text = trn("home.rec", left.len(), &[]);
            title.set_text(&text);
            let review = |b: &gtk::Button, ids: Vec<String>, name: String| {
                let w = Rc::downgrade(&st2);
                b.connect_clicked(move |_| {
                    if let Some(st) = w.upgrade() {
                        super::tweaks::review(&st, ids.clone(), &name);
                    }
                });
            };
            let all = gtk::Button::with_label(tr("home.rec_all"));
            all.add_css_class("flat");
            all.add_css_class("more-link");
            review(&all, left.clone(), text);
            top.append(&all);
            let mut list = vec![];
            for t in left.iter().take(5).filter_map(|id| ctx.tweak(id)) {
                let name = t.name_in(crate::i18n::lang());
                let what = t.description_in(crate::i18n::lang());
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
                review(&b, vec![t.id.clone()], name);
                row.append(&b);
                list.push(b.upcast());
            }
            first(&r, list, |w| match w {
                Width::Small | Width::Normal => 3,
                Width::Wide => 4,
                Width::Widest => 5,
            });
        });
    });
    r.upcast()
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
    page.put("b", &recommended(st));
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
