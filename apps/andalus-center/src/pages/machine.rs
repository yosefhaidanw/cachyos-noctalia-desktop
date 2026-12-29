//! The machine: the readings of this PC in words (andalus_core::live), its drawing (stage/), and what
//! joins them on the pages that show it (home.rs, perf.rs, part.rs). Nothing here changes anything
//! on the PC.
use super::{part, perf};
use crate::i18n::{tr, trf};
use crate::stage::{Build, Stage, Tag};
use crate::theme;
use crate::studio::Studio;
use crate::widgets::{ltr, stat_text};
use adw::prelude::*;
use andalus_core::health;
use andalus_core::live::{self, Fan, Gpu, Live, Memory, Point, Power, Speed, Temp, Values, Whose};
use andalus_core::sensors::State;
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
pub(super) fn readings() -> Rc<Live> {
    LIVE.with(|l| l.get_or_init(|| Rc::new(Live::start())).clone())
}

/// Which kind of PC this is, as far as it can be told.
pub fn found() -> Found {
    FOUND.with(|f| f.get_or_init(|| shape::detect(&live::root())).clone())
}

/// Used with a finger: a handheld, or a screen that feels one.
pub fn touch() -> bool {
    let feels = gtk::gdk::Display::default().and_then(|d| d.default_seat()).is_some_and(|s| s.capabilities().contains(gtk::gdk::SeatCapabilities::TOUCH));
    feels || found().shape == shape::Shape::Handheld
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

/// "3:05 h left", "45 min left".
fn time_left(min: u64) -> String {
    match min / 60 {
        0 => trf("pc.min_left", &[&min]),
        h => trf("pc.h_left", &[&ltr(&format!("{h}:{:02}", min % 60))]),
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

/// (a Ryzen at its limit is no alarm: it is made to run there)
fn hot(t: Option<&Temp>) -> bool {
    t.is_some_and(health::too_hot)
}

/// So long a load is the mean of: the large number does not flicker.
const STEADY: Duration = Duration::from_secs(5);

fn steady(now: Option<f64>, h: &[Point]) -> Option<f64> {
    let last: Vec<f64> = h.iter().filter(|p| p.ago <= STEADY).filter_map(|p| p.value).collect();
    if last.is_empty() { now } else { now.map(|_| last.iter().sum::<f64>() / last.len() as f64) }
}

/// How much of the whole is in use (battery: is left), per cent. It is what the water shows and the
/// large number beside it says, on every page.
pub fn in_use(p: Part, v: &Values) -> Option<f64> {
    match p {
        Part::Cpu => steady(v.cpu.load, &v.cpu.loads),
        Part::Gpu => v.main_gpu().filter(|g| g.state != State::Asleep).and_then(|g| steady(g.load, &g.loads)),
        Part::Ram => v.memory.used.zip(v.memory.total).filter(|m| m.1 > 0).map(|(u, t)| u as f64 / t as f64 * 100.0),
        Part::Disk => v.system_disk().and_then(|d| d.spaces.first()).and_then(|s| s.percent()),
        Part::Fans => None,
        Part::Battery => v.battery.as_ref().and_then(|b| b.percent),
    }
    .map(|p| p.clamp(0.0, 100.0))
}

/// "64 °C, normal": a temperature with its word, when its limits are known. High up it is "fine" for a
/// part that is made to run there. One word: there is no room for two beside the number.
pub fn heat_words(t: &Temp) -> String {
    let Some(hot) = t.limit else { return celsius(t) };
    let word = match crate::measure::field(t.celsius, t.warm.unwrap_or(hot), hot) {
        1.. if t.by_design => "pc.t_fine",
        0 | 1 => "pc.t_normal",
        _ => "pc.t_limit",
    };
    trf(word, &[&celsius(t)])
}

/// What else one wants to know, the smaller line beside that number: the temperature, or what is free.
pub fn besides(p: Part, v: &Values) -> String {
    match p {
        Part::Cpu => v.cpu.temp.as_ref().filter(|_| !v.cpu.frozen).map(heat_words),
        Part::Gpu => v.main_gpu().filter(|g| g.state != State::Asleep).and_then(|g| g.temp.as_ref()).map(heat_words),
        Part::Ram => v.memory.used.zip(v.memory.total).map(|(u, t)| trf("pc.free", &[&memory(t.saturating_sub(u))])),
        Part::Disk => v.system_disk().and_then(|d| d.spaces.first()).map(|s| trf("pc.free", &[&space(s.available)])),
        Part::Fans => None,
        Part::Battery => v.battery.as_ref().and_then(|b| match (b.power?, b.left) {
            (Power::OnBattery, Some(l)) => Some(time_left(l.as_secs() / 60)),
            (w, _) => Some(power_word(w).to_string()),
        }),
    }
    .unwrap_or_default()
}

/// Graphics that are part of the processor. (A virtual machine's are neither that nor a card: None.)
pub(super) fn inside(g: &Gpu) -> bool {
    g.separate == Some(false)
}

/// Not a card, and nothing to read from it.
pub(super) fn silent(g: &Gpu) -> bool {
    g.separate != Some(true) && g.temp.is_none() && g.load.is_none() && g.state != State::Asleep
}

/// The fans that are not the graphics card's.
pub(super) fn own_fans(v: &Values) -> impl Iterator<Item = &Fan> {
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

/// What the parts say in the drawing.
pub(super) fn tags(v: &Values) -> Vec<Tag> {
    let of = |p: Part| {
        let l = line(p, v);
        let alarm = match p {
            Part::Cpu => hot(v.cpu.temp.as_ref()),
            Part::Gpu => hot(v.main_gpu().and_then(|g| g.temp.as_ref())),
            _ => false,
        };
        let text = [part_name(p), &l.value, &l.sub].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        Tag { part: p, text, full: v.battery.as_ref().filter(|_| p == Part::Battery).and_then(|b| b.percent).map(|p| (p / 100.0).clamp(0.0, 1.0)), quiet: l.word, alarm }
    };
    parts(v, &found()).into_iter().map(of).collect()
}

// -------------------------------------------------------------------------------------- page

/// What a column does with new readings.
pub type Update = Box<dyn Fn(&Values)>;

/// Keeps the drawing in the window's colours for as long as the page lives.
struct Look(Cell<Option<glib::SignalHandlerId>>);

impl Look {
    fn follow(stage: &Stage) -> Rc<Look> {
        let m = adw::StyleManager::default();
        stage.set_dark(m.is_dark());
        let s = stage.clone();
        Rc::new(Look(Cell::new(Some(m.connect_dark_notify(move |m| s.set_dark(m.is_dark()))))))
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        if let Some(id) = self.0.take() {
            adw::StyleManager::default().disconnect(id);
        }
    }
}

/// This PC, drawn in the window's colours; a part opens its page.
pub(super) fn drawing(st: &Rc<Studio>) -> Stage {
    let stage = Stage::new();
    stage.set_build(build_of(st));
    st.keep(Look::follow(&stage));
    let w = Rc::downgrade(st);
    stage.connect_part(move |p| {
        if let Some(st) = w.upgrade() {
            st.go(&format!("part-{}", p.id()));
        }
    });
    stage
}

pub fn build(st: &Rc<Studio>, page: &str) -> gtk::Widget {
    if page == "dashboard" {
        return super::home::build(st);
    }
    let (w, stage, update) = match page.strip_prefix("part-").and_then(Part::from_id) {
        Some(p) => part::build(st, p),
        None => perf::build(st),
    };
    let live = readings();
    // (what depends on the kind of this PC stands from the first picture on)
    update(&live.latest());
    watch(st, &w, live, move |v| {
        stage.set_tags(&tags(v));
        update(v);
    });
    w
}

/// Give `f` the readings of this PC while `page` is on the screen.
pub(super) fn follow(st: &Rc<Studio>, page: &impl IsA<gtk::Widget>, f: impl Fn(&Values) + 'static) {
    watch(st, page, readings(), f);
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

fn picture(b: Build) -> gtk::Widget {
    let s = Stage::new();
    s.set_build(b);
    s.set_dark(adw::StyleManager::default().is_dark());
    s.set_picture(true);
    s.set_can_focus(false);
    // the drawing takes the size of the card, never the other way round
    let size = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let weak = size.downgrade();
    theme::follow(&size, move |w| {
        // (on a wide window as high as the rooms beside it need)
        let h = match w {
            theme::Width::Small => 5.0,
            theme::Width::Normal => 5.9,
            _ => 9.0,
        };
        if let Some(b) = weak.upgrade() {
            b.set_size_request(theme::rem(4.6), theme::rem(h));
        }
    });
    let w = gtk::Overlay::new();
    w.set_child(Some(&size));
    w.add_overlay(&s);
    w.add_css_class("ground-now");
    w.set_overflow(gtk::Overflow::Hidden);
    w.set_accessible_role(gtk::AccessibleRole::Presentation);
    // light and dark change while the settings are open
    let weak = s.downgrade();
    let id = Cell::new(Some(adw::StyleManager::default().connect_dark_notify(move |m| {
        if let Some(s) = weak.upgrade() {
            s.set_dark(m.is_dark());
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

pub fn shape_picture(s: Shape) -> gtk::Widget {
    let f = found();
    // another shape than the one found: the drawing's usual parts
    let b = if s == f.shape { Build { shape: s, gpu: f.gpu, gpu_fans: f.gpu_fans, case_fans: f.case_fans } } else { Build { shape: s, gpu: s == Shape::Tower, gpu_fans: 2, case_fans: if s == Shape::Tower { 3 } else { 1 } } };
    picture(b)
}
