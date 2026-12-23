//! The machine: the drawing with its live values beside the home page, the performance overview
//! and the pages of the parts. This file joins the readings (andalus_core::live), the drawing
//! (stage/) and the columns (home.rs, part.rs). Nothing here changes anything on the PC.
use super::part;
use crate::column::{Duo, Foot};
use crate::i18n::{tr, trf};
use crate::stage::{Build, Stage, Tag, Tone};
use crate::studio::{Studio, TOP};
use crate::theme::{self, Palette};
use crate::widgets::{ltr, stat_text};
use adw::prelude::*;
use andalus_core::live::{self, Fan, Gpu, Live, Memory, Power, Speed, Temp, Values, Whose};
use andalus_core::sensors::{Heat, State};
use andalus_core::shape::{self, Found, Part, Shape};
use gtk::glib;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::time::Duration;

thread_local! {
    static LIVE: OnceCell<Rc<Live>> = const { OnceCell::new() };
    static FOUND: OnceCell<Found> = const { OnceCell::new() };
    /// pages with the machine that are on the screen now (two while one fades into the other)
    static VIEWERS: Cell<u32> = const { Cell::new(0) };
}

/// The one reader of the window: its two minutes of history last across pages.
fn readings() -> Rc<Live> {
    LIVE.with(|l| l.get_or_init(|| Rc::new(Live::start())).clone())
}

/// Which kind of PC this is, as far as it can be told.
pub fn found() -> Found {
    FOUND.with(|f| f.get_or_init(|| shape::detect(&live::root())).clone())
}

pub fn is_stage(page: &str) -> bool {
    matches!(page, "dashboard" | "perf") || page.starts_with("part-")
}

fn build_of(st: &Studio) -> Build {
    let f = found();
    Build { shape: Shape::from_id(&st.settings.borrow().shape).unwrap_or(f.shape), gpu: f.gpu, gpu_fans: f.gpu_fans, case_fans: f.case_fans }
}

// ---------------------------------------------------------------------------------- in words

pub fn part_name(p: Part) -> &'static str {
    match p {
        Part::Cpu => tr("part.cpu"),
        Part::Gpu => tr("part.gpu"),
        Part::Ram => tr("part.ram"),
        Part::Disk => tr("part.disk"),
        Part::Fans => tr("part.fans"),
        Part::Battery => tr("part.battery"),
    }
}

pub fn part_icon(p: Part) -> &'static str {
    match p {
        Part::Cpu => "cpu",
        Part::Gpu => "gpu",
        Part::Ram => "ram",
        Part::Disk => "ssd",
        Part::Fans => "fan",
        Part::Battery => "bat",
    }
}

/// "46 °C", "23 %", "11.4 GB": left to right inside either language.
pub fn celsius(t: &Temp) -> String {
    stat_text(&format!("{:.0} °C", t.celsius))
}

pub fn percent(v: f64) -> String {
    stat_text(&format!("{v:.0} %"))
}

/// Memory, in the units it is sold in (a "48 GB" kit holds 48 GiB).
pub fn memory(b: u64) -> String {
    let g = b as f64 / (1u64 << 30) as f64;
    stat_text(&if g < 9.95 || (g < 99.95 && (g - g.round()).abs() > 0.05) { format!("{g:.1} GB") } else { format!("{g:.0} GB") })
}

/// What is installed, when the firmware tells; else what the system can use (nothing guessed: the
/// graphics of a handheld may keep several GB of it).
pub fn installed(m: &Memory) -> Option<u64> {
    m.installed.as_ref().map(|i| i.total).or(m.total)
}

/// Space on a disk, in the units disks are sold in.
pub fn space(b: u64) -> String {
    let g = b as f64 / 1e9;
    stat_text(&if g >= 1000.0 { format!("{:.1} TB", g / 1000.0) } else { format!("{g:.0} GB") })
}

/// A disk's name as people read it ("Micron_2400_…" has its spaces back).
pub fn disk_name(model: &str) -> String {
    ltr(&model.replace('_', " "))
}

/// A fan's speed: (value, its unit or "" when the value is a word).
pub fn speed(f: &Fan) -> (String, &'static str) {
    match f.speed {
        None => (tr("mach.no_reading").into(), ""),
        Some(s) if s.stopped() => (tr("sn.stopped").into(), ""),
        Some(Speed::Rpm(v)) => (stat_text(&format!("{v:.0}")), tr("mach.rpm")),
        Some(Speed::Percent(v)) => (percent(v), ""),
    }
}

pub fn power_word(p: Power) -> &'static str {
    match p {
        Power::Charging => tr("bat.charging"),
        Power::OnBattery => tr("bat.on"),
        Power::Full => tr("bat.full"),
        Power::Held => tr("bat.held"),
    }
}

/// The parts this PC has, in the order of the overview.
pub fn parts(v: &Values, f: &Found) -> Vec<Part> {
    let mut p = vec![Part::Cpu];
    if f.gpu || v.main_gpu().is_some() {
        p.push(Part::Gpu);
    }
    p.extend([Part::Ram, Part::Disk, Part::Fans]);
    if v.battery.is_some() || f.battery {
        p.push(Part::Battery);
    }
    p
}

/// A part in one line: its value, what stands beside it, whether the value is a word.
pub struct Line {
    pub value: String,
    pub word: bool,
    pub sub: String,
}

fn hot(t: Option<&Temp>) -> bool {
    t.is_some_and(|t| t.heat == Heat::Hot)
}

fn load_text(l: Option<f64>) -> Option<String> {
    l.map(|l| trf("mach.load", &[&percent(l)]))
}

fn inside(g: &Gpu) -> bool {
    g.separate == Some(false)
}

/// The fans that are not the graphics card's.
fn own_fans(v: &Values) -> impl Iterator<Item = &Fan> {
    v.fans.list.iter().filter(|f| f.whose != Whose::Graphics && !f.maybe_empty)
}

pub fn line(p: Part, v: &Values) -> Line {
    let no = || Line { value: tr("mach.no_reading").into(), word: true, sub: String::new() };
    match p {
        Part::Cpu => Line { sub: v.cpu.name.as_deref().map(ltr).unwrap_or_default(), ..v.cpu.temp.as_ref().filter(|_| !v.cpu.frozen).map_or_else(no, |t| Line { value: celsius(t), word: false, sub: String::new() }) },
        Part::Gpu => {
            let Some(g) = v.main_gpu() else { return no() };
            let sub = if inside(g) { tr("mach.in_cpu").to_string() } else { g.name.as_deref().map(ltr).unwrap_or_default() };
            match (&g.state, &g.temp) {
                (State::Asleep, _) => Line { value: tr("sn.asleep").into(), word: true, sub },
                (_, Some(t)) => Line { value: celsius(t), word: false, sub },
                _ => Line { sub, ..no() },
            }
        }
        Part::Ram => match (v.memory.used, installed(&v.memory)) {
            (Some(u), Some(t)) => Line { value: memory(u), word: false, sub: trf("mach.used_of", &[&memory(t)]) },
            _ => no(),
        },
        Part::Disk => match v.system_disk().and_then(|d| d.spaces.first()) {
            Some(s) => Line { value: space(s.used), word: false, sub: trf("mach.used_of", &[&space(s.size)]) },
            None => no(),
        },
        Part::Fans => match own_fans(v).find(|f| f.speed.is_some()) {
            Some(f) => {
                let (value, unit) = speed(f);
                Line { value, word: unit.is_empty(), sub: if unit.is_empty() { String::new() } else { unit.into() } }
            }
            // connectors that all read 0 are a report too
            None => Line { sub: tr(if v.fans.case_reported == Some(true) { "mach.fans_zero" } else { "mach.fans_untold" }).into(), ..no() },
        },
        Part::Battery => match v.battery.as_ref().and_then(|b| b.percent.map(|p| (b, p))) {
            Some((b, p)) => Line { value: percent(p), word: false, sub: b.power.map(power_word).unwrap_or_default().into() },
            None => no(),
        },
    }
}

/// The values on the drawing.
fn tags(v: &Values, b: &Build) -> Vec<Tag> {
    let mut out = vec![];
    for p in parts(v, &found()) {
        let l = line(p, v);
        let mut t = Tag { part: p, name: part_name(p).into(), value: l.value, sub: vec![], bar: None, tone: if l.word { Tone::Quiet } else { Tone::Live } };
        match p {
            Part::Cpu => {
                t.bar = v.cpu.load.map(|l| l / 100.0);
                if hot(v.cpu.temp.as_ref()) {
                    t.tone = Tone::Alarm;
                    t.sub = vec![tr("mach.hot").into()];
                } else {
                    t.sub = [Some(l.sub).filter(|s| !s.is_empty()), load_text(v.cpu.load)].into_iter().flatten().collect();
                }
            }
            Part::Gpu => {
                let Some(g) = v.main_gpu() else { continue };
                if hot(g.temp.as_ref()) {
                    t.tone = Tone::Alarm;
                    t.sub = vec![tr("mach.hot").into()];
                } else if inside(g) && b.shape == Shape::Tower {
                    // no card to point at: say where the picture comes from
                    t.value = tr("mach.in_cpu").into();
                    t.tone = Tone::Word;
                    t.sub = vec![tr("mach.no_card").into()];
                } else if inside(g) {
                    // the small shapes draw one chip for both
                    continue;
                } else if g.state == State::Asleep {
                    t.sub = vec![l.sub, tr("mach.asleep_d").into()];
                } else {
                    t.bar = g.load.map(|l| l / 100.0);
                    t.sub = [Some(l.sub).filter(|s| !s.is_empty()), load_text(g.load)].into_iter().flatten().collect();
                }
            }
            Part::Ram => {
                t.name = tr("mach.ram_used").into();
                let total = installed(&v.memory);
                t.sub = total.map(|x| trf("mach.of", &[&memory(x)])).into_iter().collect();
                t.bar = v.memory.used.zip(total).map(|(u, t)| u as f64 / t.max(1) as f64);
            }
            Part::Disk => {
                if let Some(d) = v.system_disk() {
                    let s = d.spaces.first();
                    t.sub = [d.model.as_deref().map(disk_name), s.map(|s| trf("mach.of", &[&space(s.size)]))].into_iter().flatten().collect();
                    t.bar = s.map(|s| s.used as f64 / s.size.max(1) as f64);
                }
            }
            Part::Fans => {
                // a tower's fans speak for themselves; without a reading its label says nothing new
                if l.word && b.shape == Shape::Tower && own_fans(v).next().is_none() {
                    continue;
                }
                if l.word && own_fans(v).any(|f| f.stopped) {
                    t.tone = Tone::Word;
                }
                t.sub = Some(l.sub).filter(|s| !s.is_empty()).into_iter().collect();
            }
            Part::Battery => {
                t.bar = v.battery.as_ref().and_then(|b| b.percent).map(|p| p / 100.0);
                t.sub = Some(l.sub).filter(|s| !s.is_empty()).into_iter().collect();
            }
        }
        t.bar = t.bar.map(|b| b.clamp(0.0, 1.0));
        out.push(t);
    }
    out
}

// -------------------------------------------------------------------------------------- page

/// What a column does with new readings.
pub type Update = Box<dyn Fn(&Values)>;

/// Keeps the drawing in the window's colours for as long as the page lives.
struct Look(Cell<Option<glib::SignalHandlerId>>);

impl Look {
    fn follow(stage: &Stage) -> Rc<Look> {
        let m = adw::StyleManager::default();
        stage.set_look(theme::current(), m.is_dark());
        let s = stage.clone();
        Rc::new(Look(Cell::new(Some(m.connect_dark_notify(move |m| s.set_look(theme::current(), m.is_dark()))))))
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        if let Some(id) = self.0.take() {
            adw::StyleManager::default().disconnect(id);
        }
    }
}

pub fn build(st: &Rc<Studio>, page: &str) -> gtk::Widget {
    let here = page.strip_prefix("part-").and_then(Part::from_id);
    let b = build_of(st);
    let stage = Stage::new();
    stage.set_build(b);
    stage.set_light(!st.settings.borrow().lamp_off);
    stage.set_inset_top(TOP);
    stage.set_focus(here);
    st.keep(Look::follow(&stage));
    let w = Rc::downgrade(st);
    stage.connect_part(move |p| {
        if let Some(st) = w.upgrade() {
            st.go(&format!("part-{}", p.id()));
        }
    });

    let over = gtk::Overlay::new();
    over.set_child(Some(stage.upcast_ref::<gtk::Widget>()));
    if here.is_none() {
        stage.reserve_bottom(104);
        // (where there is no room for the link beside the switch, the settings have it all the same)
        let link = (page == "dashboard").then(|| not_mine(st).upcast::<gtk::Widget>());
        let foot = Foot::new(&st.power.switch(st, false), &st.power.switch(st, true), link.as_ref());
        foot.set_valign(gtk::Align::End);
        foot.set_margin_bottom(24);
        foot.set_margin_start(14);
        foot.set_margin_end(14);
        over.add_overlay(&foot);
    }

    let live = readings();
    let first = live.latest();
    let (side, update): (gtk::Widget, Update) = match (page, here) {
        ("dashboard", _) => {
            let s = stage.clone();
            super::home::column(st, Rc::new(move |m| s.set_marks(m)))
        }
        (_, Some(p)) => part::page(st, p, &first),
        _ => part::overview(st, &first, stage.clone()),
    };
    let duo = Duo::new(&side, &over);
    watch(st, &duo, live, move |v| {
        stage.set_tags(&tags(v, &b));
        update(v);
    });
    duo.upcast()
}

/// "Not the shape of my PC?", to the place where it is chosen.
fn not_mine(st: &Rc<Studio>) -> gtk::Button {
    let unsure = found().sure == shape::Sure::Low && st.settings.borrow().shape.is_empty();
    let l = gtk::Label::new(Some(if unsure { tr("home.unknown") } else { tr("home.not_mine") }));
    let b = gtk::Button::builder().child(&l).valign(gtk::Align::Center).build();
    b.add_css_class("flat");
    b.add_css_class("quiet-link");
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go_at("settings", Some("shape".into()));
        }
    });
    b
}

/// Give `f` the readings while the page is on the screen; nothing is read while nobody looks.
fn watch(st: &Rc<Studio>, page: &impl IsA<gtk::Widget>, live: Rc<Live>, f: impl Fn(&Values) + 'static) {
    let count = |d: i32| VIEWERS.with(|v| v.set(v.get().saturating_add_signed(d)));
    page.connect_map(move |_| count(1));
    page.connect_unmap({
        let live = live.clone();
        move |_| {
            count(-1);
            if VIEWERS.with(Cell::get) == 0 {
                live.set_visible(false);
            }
        }
    });
    let (win, weak) = (st.win.downgrade(), page.as_ref().downgrade());
    let last: RefCell<Option<Values>> = RefCell::default();
    let tick = move || {
        let Some(page) = weak.upgrade() else { return glib::ControlFlow::Break };
        if !page.is_mapped() {
            return glib::ControlFlow::Continue;
        }
        let seen = win.upgrade().is_some_and(|w| w.is_mapped() && !w.is_suspended());
        live.set_visible(seen);
        if seen {
            let v = live.latest();
            // the first answers come within milliseconds: no "no reading" before them
            if !(last.borrow().is_none() && v.cpu.temp.is_none() && v.memory.used.is_none() && live.pending()) && last.borrow().as_ref() != Some(&v) {
                f(&v);
                last.replace(Some(v));
            }
        }
        glib::ControlFlow::Continue
    };
    glib::timeout_add_local(Duration::from_millis(500), tick);
}

// ------------------------------------------------------------------------- the settings' pictures

fn picture(p: Palette, b: Build, ground: &str) -> gtk::Widget {
    let s = Stage::new();
    s.set_build(b);
    s.set_look(p, adw::StyleManager::default().is_dark());
    s.set_picture(true);
    s.set_can_target(false);
    s.set_can_focus(false);
    // the drawing takes the size of the card, never the other way round
    let size = gtk::Box::new(gtk::Orientation::Vertical, 0);
    size.set_size_request(180, 180);
    let w = gtk::Overlay::new();
    w.set_child(Some(&size));
    w.add_overlay(&s);
    w.add_css_class(ground);
    w.set_accessible_role(gtk::AccessibleRole::Presentation);
    // light and dark change while the settings are open
    let weak = s.downgrade();
    let id = Cell::new(Some(adw::StyleManager::default().connect_dark_notify(move |m| {
        if let Some(s) = weak.upgrade() {
            s.set_look(p, m.is_dark());
        }
    })));
    // (not "unrealize": a section that was never opened is never realized)
    w.connect_destroy(move |_| {
        if let Some(id) = id.take() {
            adw::StyleManager::default().disconnect(id);
        }
    });
    w.upcast()
}

pub fn palette_picture(p: Palette) -> gtk::Widget {
    let f = found();
    picture(p, Build { shape: f.shape, gpu: f.gpu, gpu_fans: f.gpu_fans, case_fans: f.case_fans }, &format!("ground-{}", p.id()))
}

pub fn shape_picture(s: Shape) -> gtk::Widget {
    let f = found();
    // another shape than the one found: the drawing's usual parts
    let b = if s == f.shape { Build { shape: s, gpu: f.gpu, gpu_fans: f.gpu_fans, case_fans: f.case_fans } } else { Build { shape: s, gpu: s == Shape::Tower, gpu_fans: 2, case_fans: if s == Shape::Tower { 3 } else { 1 } } };
    picture(theme::current(), b, "ground-now")
}
