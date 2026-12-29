//! The overview of this PC: the machine in the court and what state it is in, a room for every part
//! with the number it has in the drawing, what it is called and how much of it is in use, and the
//! water with the load of the last two minutes. A room or a part opens the part's own page.
use super::home::short;
use super::machine::{self, line, memory, part_icon, part_name, parts, percent, Update};
use crate::basins::Vessel;
use crate::court::{Areas, Plan, Pool, Track, Wave, GAP};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf};
use crate::stage::Stage;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{label, ltr, stat_text};
use adw::prelude::*;
use andalus_core::health::{self, About, Checked, Reports, Weight, What};
use andalus_core::live::{self, Point, Values};
use andalus_core::sensors::State;
use andalus_core::shape::{Part, Why};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// c: the court with the machine, r: the rooms, p: the water.
fn plan(w: Width) -> &'static Plan {
    use Track::{Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0), Rem(26.0)], rows: &[Fr(1.0), Rem(6.4)], map: &[&["c", "r"], &["p", "p"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(31.0)], rows: &[Fr(1.0), Rem(8.5)], map: &[&["c", "r"], &["p", "p"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(34.0)], rows: &[Fr(1.0), Rem(9.0)], map: &[&["c", "r"], &["p", "p"]] };
    const X: Plan = Plan { cols: &[Fr(1.0), Rem(42.0)], rows: &[Fr(1.0), Rem(17.0)], map: &[&["c", "r"], &["p", "r"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide => &W,
        Width::Widest => &X,
    }
}

pub fn court(window: i32) -> i32 {
    plan(theme::width()).lit(window, GAP)
}

/// The court of a page with the machine: the words above it; `beside` it in a wide window, where
/// something else takes the height.
pub(super) fn scene(head: &gtk::Box, stage: &impl IsA<gtk::Widget>, beside: bool) -> Areas {
    use Track::{Auto, Fr, Rem};
    const TALL: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Fr(1.0)], map: &[&["t"], &["e"]] };
    const LONG: Plan = Plan { cols: &[Rem(22.0), Fr(1.0)], rows: &[Fr(1.0)], map: &[&["t", "e"]] };
    head.add_css_class("scene-head");
    let a = Areas::new(0.6, if beside { |w| if matches!(w, Width::Small | Width::Normal) { &TALL } else { &LONG } } else { |w| if w == Width::Widest { &LONG } else { &TALL } });
    a.add_css_class("scene");
    a.put("t", head);
    a.put("e", stage);
    a
}

/// A share of the whole, 0..1.
pub(super) fn waves(h: &[Point]) -> Wave {
    h.iter().map(|p| (p.ago.as_secs_f64(), p.value.map(|v| (v / 100.0).clamp(0.0, 1.0)))).collect()
}

/// The heading: what the PC's state is, and one line under it that says what that rests on.
fn verdict(v: &Values, disks: &Reports, machine: bool) -> (String, String) {
    let found = health::findings(v, disks);
    let mut loud = found.iter().filter(|f| f.weight > Weight::Note).map(|f| f.what.clone());
    if let Some(first) = loud.next() {
        let (title, d) = said(&first);
        let rest: Vec<String> = loud.map(|w| said(&w).0).collect();
        return (title, if rest.is_empty() { d } else { trf("pc.more", &[&d, &rest.join(" · ")]) });
    }
    if machine {
        return (tr("pc.virtual").into(), tr("pc.virtual_d").into());
    }
    let c = health::checked(v, disks);
    let has = |x: Checked| c.contains(&x);
    let ok = match (has(Checked::Heat), has(Checked::Space), has(Checked::Disks)) {
        (true, true, true) => "pc.ok_hsd",
        (true, true, false) => "pc.ok_hs",
        (false, true, true) => "pc.ok_sd",
        (true, false, true) => "pc.ok_hd",
        (true, false, false) => "pc.ok_h",
        (false, true, false) => "pc.ok_s",
        (false, false, true) => "pc.ok_d",
        (false, false, false) => return (tr("pc.parts").into(), tr("perf.sub").into()),
    };
    (tr("pc.fine").into(), tr(ok).into())
}

/// A finding as a heading and its line.
pub(super) fn said(w: &What) -> (String, String) {
    match w {
        What::Disk(name) => (tr("pc.disk").into(), trf("pc.disk_d", &[&machine::disk_name(name)])),
        What::Full(p, left) => (tr(if *p >= 97.0 { "pc.full" } else { "pc.nearly" }).into(), trf("pc.left", &[&machine::space(*left)])),
        What::Hot(p) => (trf("pc.hot", &[&part_name(*p)]), tr("pc.hot_d").into()),
        What::Still(p) => (trf("pc.still", &[&part_name(*p)]), tr("pc.still_d").into()),
        What::Worn(h) => (tr("pc.worn").into(), trf("pc.worn_d", &[&percent(*h)])),
    }
}

/// What a room shows. The large value is the per cent of its water; a part that does not tell how
/// busy it is shows its temperature there, and has no water.
#[derive(Debug, Default, PartialEq)]
struct Row {
    value: String,
    /// the value is a word, not a figure
    word: bool,
    model: String,
    more: String,
    /// that line is about something wrong
    need: bool,
    full: Option<f64>,
    /// nothing to measure: the room is low
    slim: bool,
}

fn row_of(p: Part, v: &Values, disks: &Reports) -> Row {
    let used = machine::in_use(p, v);
    let model = model(p, v);
    let l = line(p, v);
    if p == Part::Fans {
        let known = machine::own_fans(v).any(|f| f.speed.is_some());
        let (value, more) = if known { (l.value, l.sub) } else if v.battery.is_none() && v.fans.case_reported != Some(true) { (tr("pc.fans_board").into(), String::new()) } else { (l.sub, String::new()) };
        return Row { value, word: l.word, more, slim: !known, ..Row::default() };
    }
    let mut r = match used {
        Some(u) => Row { value: percent(u), more: machine::besides(p, v), full: Some(u / 100.0), model, ..Row::default() },
        None => Row { value: l.value, word: l.word, model, ..Row::default() },
    };
    let hot = |t: Option<&andalus_core::live::Temp>| t.is_some_and(health::too_hot);
    r.need = match p {
        Part::Cpu => hot(v.cpu.temp.as_ref().filter(|_| !v.cpu.frozen)),
        Part::Gpu => hot(v.main_gpu().and_then(|g| g.temp.as_ref())),
        Part::Disk => v.system_disk().is_some_and(|d| disks.get(&d.dev) == Some(&true)),
        _ => false,
    };
    if r.need && p == Part::Disk {
        r.more = tr("pc.disk_bad").into();
    }
    r
}

/// What is wrong with a part, in the overview's words.
pub(super) fn need(p: Part, v: &Values) -> Option<String> {
    let r = row_of(p, v, &crate::disks::reports(v));
    r.need.then_some(r.more)
}

/// What it is called.
fn model(p: Part, v: &Values) -> String {
    match p {
        Part::Cpu => v.cpu.name.as_deref().map(ltr).unwrap_or_default(),
        Part::Gpu => match v.main_gpu() {
            Some(g) if machine::inside(g) => tr("mach.in_cpu").into(),
            Some(g) => g.name.as_deref().map(ltr).unwrap_or_default(),
            None => String::new(),
        },
        Part::Ram => {
            let kind = v.memory.installed.as_ref().and_then(|i| i.kind.as_deref()).unwrap_or_default();
            machine::installed(&v.memory).map(|t| [memory(t), ltr(kind)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")).unwrap_or_default()
        }
        Part::Disk => v.system_disk().and_then(|d| d.model.as_deref()).map(machine::disk_name).unwrap_or_default(),
        Part::Fans => String::new(),
        Part::Battery => v.battery.as_ref().and_then(|b| b.health).map(|h| trf("pc.holds", &[&percent(h)])).unwrap_or_default(),
    }
}

/// What is in this PC, for a chat or a shop: models and sizes, no serial number and nobody's name.
fn list(v: &Values, a: &About) -> String {
    let mut out: Vec<(&str, String)> = vec![];
    if let Some(m) = &a.machine {
        out.push((tr(if a.board { "pc.l_board" } else { "pc.l_machine" }), m.clone()));
    }
    out.extend(v.cpu.name.iter().map(|n| (part_name(Part::Cpu), n.clone())));
    for g in &v.gpus {
        let name = g.name.clone().unwrap_or_else(|| tr("mach.in_cpu").into());
        out.push((part_name(Part::Gpu), g.driver.as_ref().map_or(name.clone(), |d| format!("{name} ({})", trf("pc.l_driver", &[d])))));
    }
    out.push((part_name(Part::Ram), model(Part::Ram, v)));
    for d in &v.disks {
        out.push((tr("pc.l_disk"), [d.model.clone().map(|m| m.replace('_', " ")), d.size.map(machine::space)].into_iter().flatten().collect::<Vec<_>>().join(", ")));
    }
    let system = [a.system.clone(), a.linux.as_ref().map(|l| format!("Linux {l}"))].into_iter().flatten().collect::<Vec<_>>().join(", ");
    out.push((tr("pc.l_system"), system));
    let text: String = out.into_iter().filter(|(_, t)| !t.is_empty()).map(|(n, t)| format!("{n}: {t}\n")).collect();
    // (the marks that keep figures left to right are for our window)
    text.chars().filter(|c| !matches!(c, '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}')).map(|c| if c == '\u{a0}' { ' ' } else { c }).collect()
}

/// The room of a part: its number in the drawing, its value, its basin. All of it is the button.
struct Door {
    part: Part,
    button: gtk::Button,
    chip: gtk::Label,
    icon: Glyph,
    value: gtk::Label,
    model: gtk::Label,
    more: gtk::Label,
    basin: Vessel,
}

impl Door {
    fn new(st: &Rc<Studio>, p: Part, stage: &Stage) -> Door {
        let name = part_name(p);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        head.add_css_class("door-head");
        let chip = gtk::Label::new(None);
        chip.add_css_class("chip-n");
        chip.set_valign(gtk::Align::Center);
        let icon = Glyph::new(part_icon(p), 20);
        head.append(&chip);
        head.append(&icon);
        head.append(&label(name, &["room-h"]));
        head.append(&Glyph::new("chev", 16));
        let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
        words.set_valign(gtk::Align::Center);
        words.set_hexpand(true);
        let model = short("", "door-model");
        words.append(&head);
        words.append(&model);
        // the number stands at its water, and what else one wants to know under it
        let nums = gtk::Box::new(gtk::Orientation::Vertical, 0);
        nums.add_css_class("door-nums");
        nums.set_valign(gtk::Align::Center);
        let (value, more) = (gtk::Label::new(None), gtk::Label::new(None));
        more.add_css_class("door-more");
        for l in [&value, &more] {
            l.set_xalign(1.0);
            nums.append(l);
        }
        let basin = Vessel::new(name);
        basin.set_valign(gtk::Align::Center);
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        inner.append(&words);
        inner.append(&nums);
        inner.append(&basin);
        let button = gtk::Button::builder().child(&inner).build();
        button.add_css_class("room");
        button.add_css_class("door");
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        let w = Rc::downgrade(st);
        button.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.go(&format!("part-{}", p.id()));
            }
        });
        // pointing at a room lights the part in the drawing
        let on = Rc::new(Cell::new((false, false)));
        let stage = stage.downgrade();
        let light = move |hover: Option<bool>, focus: Option<bool>| {
            let (h, f) = on.get();
            on.set((hover.unwrap_or(h), focus.unwrap_or(f)));
            let (h, f) = on.get();
            if let Some(s) = stage.upgrade() {
                s.highlight((h || f).then(|| s.place_of(p)));
            }
        };
        let m = gtk::EventControllerMotion::new();
        let l = light.clone();
        m.connect_enter(move |_, _, _| l(Some(true), None));
        let l = light.clone();
        m.connect_leave(move |_| l(Some(false), None));
        button.add_controller(m);
        let f = gtk::EventControllerFocus::new();
        let l = light.clone();
        f.connect_enter(move |_| l(None, Some(true)));
        f.connect_leave(move |_| light(None, Some(false)));
        button.add_controller(f);
        Door { part: p, button, chip, icon, value, model, more, basin }
    }

    fn lay(&self, low: bool) {
        if low { self.button.add_css_class("low") } else { self.button.remove_css_class("low") }
        let (w, h) = match (low, theme::width()) {
            (true, Width::Small) => (4.4, 2.1),
            (true, _) => (7.5, 3.2),
            _ => (8.5, 3.6),
        };
        self.basin.least(w, h);
    }

    fn set(&self, r: &Row, number: Option<u32>) {
        self.chip.set_visible(number.is_some());
        self.icon.set_visible(number.is_none());
        self.chip.set_text(&number.map(|n| n.to_string()).unwrap_or_default());
        let class = |w: &gtk::Widget, c: &str, on: bool| if on { w.add_css_class(c) } else { w.remove_css_class(c) };
        class(self.chip.upcast_ref(), "hot", r.need);
        class(self.more.upcast_ref(), "need", r.need);
        class(self.value.upcast_ref(), "door-n", !r.word);
        class(self.value.upcast_ref(), "door-w", r.word);
        class(self.button.upcast_ref(), "slim", r.slim);
        self.button.set_vexpand(!r.slim);
        self.value.set_text(&r.value);
        self.model.set_text(&r.model);
        self.model.set_tooltip_text(Some(r.model.as_str()).filter(|s| !s.is_empty()));
        self.model.set_visible(!r.model.is_empty());
        self.more.set_text(&r.more);
        self.more.set_visible(!r.more.is_empty());
        self.basin.set(r.full, false);
        // nothing to compare with: no empty basin, its place stays, so that the numbers do too
        self.basin.set_opacity(if r.full.is_some() { 1.0 } else { 0.0 });
        self.basin.set_visible(!r.slim);
        let says = [&r.value, &r.more, &r.model].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", ");
        self.button.update_property(&[gtk::accessible::Property::Description(&says)]);
    }
}

/// So many rooms, or a low window: smaller figures and basins.
/// In place of a value, so that the name stays.
const BLANK: &str = "\u{2009}";

/// The value nearest to so many seconds ago.
fn then(h: &[Point], ago: f64) -> Option<f64> {
    let off = |p: &Point| (p.ago.as_secs_f64() - ago).abs();
    h.iter().min_by(|a, b| off(a).total_cmp(&off(b))).filter(|p| off(p) < 6.0)?.value
}

fn low(rooms: usize, w: Width) -> bool {
    theme::short() || matches!(w, Width::Small | Width::Normal) || rooms > if w == Width::Widest { 6 } else { 5 }
}

pub fn build(st: &Rc<Studio>) -> (gtk::Widget, Stage, Update) {
    let stage = machine::drawing(st);
    stage.set_silent(true);
    let head = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let title = label(tr("perf.checking"), &["scene-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    let sub = label(tr("perf.sub"), &["home-sub"]);
    let about = Rc::new(health::about(&live::root()));
    let shown: Rc<RefCell<Values>> = Rc::default();
    let icon = Glyph::new("copy", 16);
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    inner.append(&icon);
    inner.append(&gtk::Label::new(Some(tr("pc.copy"))));
    let copy = gtk::Button::builder().child(&inner).halign(gtk::Align::Start).tooltip_text(tr("pc.copy_d")).build();
    copy.add_css_class("flat");
    copy.add_css_class("more-link");
    copy.update_property(&[gtk::accessible::Property::Label(tr("pc.copy"))]);
    let (w, a, s) = (Rc::downgrade(st), about.clone(), shown.clone());
    copy.connect_clicked(move |b| {
        if let Some(st) = w.upgrade() {
            b.clipboard().set_text(&list(&s.borrow(), &a));
            st.toast(tr("pc.copied"));
        }
    });
    for x in [title.upcast_ref::<gtk::Widget>(), sub.upcast_ref(), copy.upcast_ref()] {
        head.append(x);
    }
    // under the machine: what it is as a whole
    let court = gtk::Box::new(gtk::Orientation::Vertical, 0);
    stage.set_vexpand(true);
    court.append(&stage);
    let whole = [about.machine.as_ref().map(|m| if about.board { trf("pc.board", &[&ltr(m)]) } else { ltr(m) }), about.system.as_deref().map(ltr), about.linux.as_ref().map(|l| ltr(&format!("Linux {l}")))];
    let whole = whole.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let pc = short(&whole, "pc-line");
    pc.set_xalign(0.5);
    court.append(&pc);
    let weak = pc.downgrade();
    theme::follow(&pc, move |w| {
        if let Some(l) = weak.upgrade() {
            l.set_visible(w != Width::Small && !l.text().is_empty());
        }
    });
    let machine = machine::found().why == Why::Virtual;

    let rooms = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rooms.add_css_class("doors");
    let pool = Pool::new(tr("perf.load"), &[tr("part.cpu"), tr("part.gpu")], tr("perf.load"));

    let page = Areas::new(GAP, plan);
    page.add_css_class("pg");
    page.put("c", &scene(&head, &court, true));
    page.put("r", &rooms);
    page.put("p", &pool.widget);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&page).build();

    let doors: Rc<RefCell<Vec<Door>>> = Rc::default();
    // and pointing at a part lights its room
    let d = Rc::downgrade(&doors);
    stage.connect_pointed(move |p| {
        let Some(d) = d.upgrade() else { return };
        for x in d.borrow().iter() {
            if Some(x.part) == p { x.button.add_css_class("lit") } else { x.button.remove_css_class("lit") }
        }
    });
    let d = doors.clone();
    theme::follow(&rooms, move |w| {
        let d = d.borrow();
        d.iter().for_each(|x| x.lay(low(d.len(), w)));
    });
    let (weak, drawn) = (Rc::downgrade(st), stage.clone());
    let pointed: Rc<Cell<Option<f64>>> = Rc::default();
    let (at, last) = (pointed.clone(), shown.clone());
    let graph = pool.graph.clone();
    let fill = move |v: &Values| {
        let Some(st) = weak.upgrade() else { return };
        let disks = crate::disks::reports(v);
        let (t, s) = verdict(v, &disks, machine);
        title.set_text(&t);
        sub.set_text(&s);
        shown.replace(v.clone());
        let have = parts(v, &machine::found());
        if !doors.borrow().iter().map(|d| d.part).eq(have.iter().copied()) {
            crate::widgets::clear(&rooms);
            let list: Vec<Door> = have.iter().map(|p| Door::new(&st, *p, &drawn)).collect();
            for d in &list {
                d.lay(low(list.len(), theme::width()));
                rooms.append(&d.button);
            }
            if list.len() > 5 { rooms.add_css_class("many") } else { rooms.remove_css_class("many") }
            doors.replace(list);
        }
        // the parts that can be seen in the drawing have numbers, in the order of the rooms
        let marks: Vec<(Part, u32)> = have.iter().filter(|p| drawn.shows(**p)).zip(1..).map(|(p, n)| (*p, n)).collect();
        for d in doors.borrow().iter() {
            d.set(&row_of(d.part, v, &disks), marks.iter().find(|m| m.0 == d.part).map(|m| m.1));
        }
        drawn.set_marks(&marks);
        // (the rooms above have the values of now: here a value comes with the pointer, for its moment)
        let ghz = v.cpu.ghz.map(|g| stat_text(&format!("{g:.1} GHz")));
        let point = |h: &[Point], or: String| match pointed.get() {
            Some(ago) => then(h, ago).map(percent).unwrap_or_else(|| "–".into()),
            None => or,
        };
        let when = pointed.get().map(|a| trf("pc.ago", &[&format!("{a:.0}")])).unwrap_or_default();
        pool.read(0, &point(&v.cpu.loads, ghz.unwrap_or_else(|| BLANK.into())), &when);
        let mut lines = vec![waves(&v.cpu.loads)];
        match v.main_gpu() {
            Some(g) if machine::silent(g) => pool.read(1, "", ""),
            Some(g) => {
                pool.read(1, &point(&g.loads, if g.state == State::Asleep { tr("sn.asleep") } else { BLANK }.into()), "");
                lines.push(waves(&g.loads));
            }
            None => pool.read(1, "", ""),
        }
        pool.set(lines);
    };
    let fill = Rc::new(fill);
    let m = gtk::EventControllerMotion::new();
    let again = {
        let (p, f, s) = (at, Rc::downgrade(&fill), last);
        move |ago: Option<f64>| {
            let Some(f) = f.upgrade().filter(|_| p.replace(ago) != ago) else { return };
            let v = s.borrow().clone();
            f(&v);
        }
    };
    let a = again.clone();
    m.connect_motion(move |m, x, _| {
        let w = m.widget().map_or(1, |w| w.width()).max(1);
        // time runs left to right in both languages
        a(Some(((1.0 - x / f64::from(w)).clamp(0.0, 1.0) * 120.0).round()));
    });
    m.connect_leave(move |_| again(None));
    graph.add_controller(m);
    (sc.upcast(), stage, Box::new(move |v| fill(v)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::live::{Disk, Installed, Space, Temp};
    use andalus_core::sensors::Heat;

    fn at(celsius: f64, limit: Option<f64>, heat: Heat, by_design: bool) -> Option<Temp> {
        Some(Temp { celsius, warm: limit.map(|l| l - 10.0), limit, by_design, heat })
    }

    fn disk() -> Disk {
        let s = Space { mount: "/".into(), fs: "ext4".into(), size: 1_000_000_000_000, used: 820_000_000_000, available: 180_000_000_000 };
        Disk { dev: "nvme0n1".into(), model: Some("Sample_1TB".into()), size: Some(1_000_000_000_000), ssd: Some(true), system: true, spaces: vec![s], temp: None, health: None }
    }

    #[test]
    fn the_large_number_is_the_per_cent_of_the_water() {
        let none = Reports::new();
        let mut v = Values::default();
        for p in Part::ALL {
            assert_eq!(row_of(p, &v, &none).full, None, "nothing was read");
        }
        v.cpu.load = Some(12.0);
        v.cpu.temp = at(64.0, Some(95.0), Heat::Normal, true);
        v.memory.total = Some(48 << 30);
        v.memory.used = Some(12 << 30);
        v.disks = vec![disk()];
        for (p, n) in [(Part::Cpu, 12.0), (Part::Ram, 25.0), (Part::Disk, 82.0)] {
            let r = row_of(p, &v, &none);
            assert_eq!((r.full.map(|f| (f * 100.0).round()), r.value), (Some(n), percent(n)));
            assert!(!r.more.is_empty());
        }
        // no load is told: the temperature, and no water
        v.cpu.load = None;
        let r = row_of(Part::Cpu, &v, &none);
        assert_eq!((r.full, r.value), (None, stat_text("64 °C")));
    }

    #[test]
    fn a_ryzen_at_its_limit_is_not_coloured() {
        let mut v = Values::default();
        v.cpu.load = Some(100.0);
        v.cpu.temp = at(95.0, Some(95.0), Heat::Hot, true);
        assert!(!row_of(Part::Cpu, &v, &Reports::new()).need);
        v.cpu.temp = at(100.0, Some(100.0), Heat::Hot, false);
        assert!(row_of(Part::Cpu, &v, &Reports::new()).need);
        v.disks = vec![disk()];
        let r = row_of(Part::Disk, &v, &Reports::from([("nvme0n1".into(), true)]));
        assert!(r.need && r.more == tr("pc.disk_bad"));
    }

    #[test]
    fn the_heading_names_only_what_was_looked_at() {
        let mut v = Values::default();
        assert_eq!(verdict(&v, &Reports::new(), false).0, tr("pc.parts"));
        assert_eq!(verdict(&v, &Reports::new(), true).0, tr("pc.virtual"));
        v.disks = vec![disk()];
        assert_eq!(verdict(&v, &Reports::new(), false), (tr("pc.fine").into(), tr("pc.ok_s").into()));
        let ok = Reports::from([("nvme0n1".into(), false)]);
        v.cpu.temp = at(64.0, Some(95.0), Heat::Normal, true);
        assert_eq!(verdict(&v, &ok, false).1, tr("pc.ok_hsd"));
        v.cpu.temp = at(101.0, Some(100.0), Heat::Hot, false);
        assert_eq!(verdict(&v, &ok, false).0, trf("pc.hot", &[&part_name(Part::Cpu)]));
        let (t, d) = verdict(&v, &Reports::from([("nvme0n1".into(), true)]), false);
        assert!(t == tr("pc.disk") && d.contains(part_name(Part::Cpu)), "{d}");
    }

    #[test]
    fn the_list_can_be_pasted() {
        let mut v = Values::default();
        v.cpu.name = Some("Sample 7".into());
        v.memory.installed = Some(Installed { total: 32 << 30, modules: vec![], slots: 2, kind: Some("DDR5".into()), speed: None });
        v.disks = vec![disk()];
        let t = list(&v, &About { machine: Some("B1".into()), board: true, system: Some("CachyOS".into()), linux: Some("7.4".into()) });
        assert_eq!(t.lines().count(), 5, "{t}");
        assert!(t.contains("32 GB DDR5") && t.contains("Sample 1TB, 1.0 TB") && t.contains("CachyOS, Linux 7.4"), "{t}");
        assert!(!t.chars().any(|c| matches!(c, '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{a0}')));
    }
}
