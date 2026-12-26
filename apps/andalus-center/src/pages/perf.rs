//! The Performance page: the machine in the court, a room for every part with the number it has in
//! the drawing, and the water with the load of the last two minutes (the temperatures' water is on
//! the home page, and so are the power modes). A room or a part opens the part's own page.
use super::home::short;
use super::machine::{self, celsius, line, part_icon, part_name, parts, percent, Line, Update};
use crate::court::{Areas, Basin, Plan, Pool, Track, Wave, GAP};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf};
use crate::stage::Stage;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{label, stat_text};
use adw::prelude::*;
use andalus_core::live::{Point, Temp, Values};
use andalus_core::sensors::{Heat, State};
use andalus_core::shape::Part;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// c: the court with the machine, r: the rooms, p: the water.
fn plan(w: Width) -> &'static Plan {
    use Track::{Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0), Rem(26.0)], rows: &[Fr(1.0), Rem(8.6)], map: &[&["c", "r"], &["p", "p"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(31.0)], rows: &[Fr(1.0), Rem(12.0)], map: &[&["c", "r"], &["p", "p"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(34.0)], rows: &[Fr(1.0), Rem(12.5)], map: &[&["c", "r"], &["p", "p"]] };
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
pub(super) fn scene(head: &gtk::Box, stage: &Stage, beside: bool) -> Areas {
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

/// The temperatures that have a say here, with their parts.
fn temps(v: &Values) -> impl Iterator<Item = (Part, &Temp)> {
    [(Part::Cpu, v.cpu.temp.as_ref().filter(|_| !v.cpu.frozen)), (Part::Gpu, v.main_gpu().and_then(|g| g.temp.as_ref())), (Part::Disk, v.system_disk().and_then(|d| d.temp.as_ref()))].into_iter().filter_map(|(p, t)| t.map(|t| (p, t)))
}

/// So many degrees below its limit a part is close to it.
const CLOSE: f64 = 10.0;

/// One sentence about the temperatures that were read; none about them without the processor's.
fn headline(v: &Values) -> String {
    match temps(v).map(|(p, t)| (t.heat, p)).max_by_key(|(h, _)| *h) {
        Some((Heat::Hot, p)) => trf("sn.hot", &[&part_name(p)]),
        Some((Heat::Warm, p)) => trf("sn.warm", &[&part_name(p)]),
        // (a value counts as warm when it lasts; until then a part close to its limit is not called normal)
        _ if v.cpu.temp.as_ref().is_some_and(|t| t.limit.is_some()) && !v.cpu.frozen && temps(v).all(|(_, t)| t.limit.is_none_or(|l| l - t.celsius > CLOSE)) => tr("home.heat_ok").into(),
        _ => tr("perf.parts").into(),
    }
}

/// Which part is nearest to its limit, and how near.
fn nearest(v: &Values) -> Option<String> {
    let left = |t: &Temp| t.limit.map(|l| l - t.celsius);
    let (p, t) = temps(v).filter(|(_, t)| t.limit.is_some()).min_by(|a, b| left(a.1).unwrap_or(f64::MAX).total_cmp(&left(b.1).unwrap_or(f64::MAX)))?;
    Some(trf("perf.near", &[&part_name(p), &celsius(t), &stat_text(&format!("{:.0} °C", t.limit?))]))
}

fn of_limit(t: Option<&Temp>) -> Option<f64> {
    t.and_then(|t| Some(t.celsius / t.limit?))
}

/// What a room shows: its line, and how full its basin is (none: nothing to compare with).
fn room_of(p: Part, v: &Values) -> (Line, Option<f64>) {
    let l = line(p, v);
    let share = |a: Option<u64>, b: Option<u64>| a.zip(b).filter(|x| x.1 > 0).map(|(a, b)| a as f64 / b as f64);
    let limit = |l: Line, t: Option<&Temp>| match t.and_then(|t| t.limit) {
        Some(x) if !l.word => Line { sub: trf("mach.limit", &[&stat_text(&format!("{x:.0} °C"))]), ..l },
        _ => l,
    };
    match p {
        Part::Cpu => {
            let t = v.cpu.temp.as_ref().filter(|_| !v.cpu.frozen);
            (limit(l, t), of_limit(t))
        }
        Part::Gpu => {
            let t = v.main_gpu().filter(|g| g.state != State::Asleep).and_then(|g| g.temp.as_ref());
            (limit(l, t), of_limit(t))
        }
        Part::Ram => (l, share(v.memory.used, machine::installed(&v.memory))),
        Part::Disk => (l, v.system_disk().and_then(|d| d.spaces.first()).and_then(|s| share(Some(s.used), Some(s.size)))),
        Part::Fans => (l, None),
        Part::Battery => (l, v.battery.as_ref().and_then(|b| b.percent).map(|p| p / 100.0)),
    }
}

/// The room of a part: its number in the drawing, its value, its basin. All of it is the button.
struct Door {
    part: Part,
    button: gtk::Button,
    inner: gtk::Box,
    words: gtk::Box,
    chip: gtk::Label,
    icon: Glyph,
    value: gtk::Label,
    sub: gtk::Label,
    basin: Basin,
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
        let (value, sub) = (gtk::Label::new(None), short("", "thing-sub"));
        value.set_xalign(0.0);
        words.append(&head);
        words.append(&sub);
        let basin = Basin::new(name);
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        inner.append(&words);
        inner.append(&value);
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
        Door { part: p, button, inner, words, chip, icon, value, sub, basin }
    }

    /// Low: the value beside the words; high: between the name and the small print.
    fn lay(&self, low: bool) {
        if let Some(b) = self.value.parent().and_downcast::<gtk::Box>() {
            b.remove(&self.value);
        }
        if low {
            self.inner.insert_child_after(&self.value, Some(&self.words));
            self.button.add_css_class("low");
        } else {
            self.words.insert_child_after(&self.value, self.words.first_child().as_ref());
            self.button.remove_css_class("low");
        }
    }

    fn set(&self, v: &Values, number: Option<u32>) {
        let (l, full) = room_of(self.part, v);
        self.chip.set_visible(number.is_some());
        self.icon.set_visible(number.is_none());
        self.chip.set_text(&number.map(|n| n.to_string()).unwrap_or_default());
        let hot = temps(v).any(|(p, t)| p == self.part && t.heat == Heat::Hot);
        for w in [&self.chip, &self.value] {
            if hot { w.add_css_class("hot") } else { w.remove_css_class("hot") }
        }
        self.value.set_text(&l.value);
        self.value.remove_css_class(if l.word { "door-n" } else { "door-w" });
        self.value.add_css_class(if l.word { "door-w" } else { "door-n" });
        self.sub.set_text(&l.sub);
        self.sub.set_tooltip_text(Some(&l.sub).filter(|s| !s.is_empty()).map(|s| s.as_str()));
        self.sub.set_visible(!l.sub.is_empty());
        self.basin.set(full);
        // nothing to compare with: no empty basin, its place stays
        self.basin.set_opacity(if full.is_some() { 1.0 } else { 0.0 });
        self.button.update_property(&[gtk::accessible::Property::Description(&format!("{} {}", l.value, l.sub))]);
    }
}

/// So many rooms, or a low window: each value stands beside the words, not below them.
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
    let more = adw::WrapBox::builder().child_spacing(18).build();
    for (name, page) in [(tr("perf.sensors"), "sensors"), (tr("page.startup"), "startup")] {
        let b = gtk::Button::builder().label(name).build();
        b.add_css_class("flat");
        b.add_css_class("more-link");
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.go(page);
            }
        });
        more.append(&b);
    }
    for x in [title.upcast_ref::<gtk::Widget>(), sub.upcast_ref(), more.upcast_ref()] {
        head.append(x);
    }

    let rooms = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rooms.add_css_class("doors");
    rooms.set_homogeneous(true);
    let pool = Pool::new(tr("perf.load"), &[tr("part.cpu"), tr("part.gpu")], false, tr("perf.load"));

    let page = Areas::new(GAP, plan);
    page.add_css_class("pg");
    page.put("c", &scene(&head, &stage, true));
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
    let update = move |v: &Values| {
        let Some(st) = weak.upgrade() else { return };
        title.set_text(&headline(v));
        sub.set_text(&nearest(v).unwrap_or_else(|| tr("perf.sub").into()));
        let have = parts(v, &machine::found());
        if !doors.borrow().iter().map(|d| d.part).eq(have.iter().copied()) {
            crate::widgets::clear(&rooms);
            let list: Vec<Door> = have.iter().map(|p| Door::new(&st, *p, &drawn)).collect();
            for d in &list {
                d.lay(low(list.len(), theme::width()));
                rooms.append(&d.button);
            }
            doors.replace(list);
        }
        // the parts that can be seen in the drawing have numbers, in the order of the rooms
        let marks: Vec<(Part, u32)> = have.iter().filter(|p| drawn.shows(**p)).zip(1..).map(|(p, n)| (*p, n)).collect();
        for d in doors.borrow().iter() {
            d.set(v, marks.iter().find(|m| m.0 == d.part).map(|m| m.1));
        }
        drawn.set_marks(&marks);
        let load = |l: Option<f64>| l.map_or_else(|| tr("mach.no_reading").to_string(), percent);
        pool.read(0, &load(v.cpu.load), &v.cpu.ghz.map(|g| stat_text(&format!("{g:.1} GHz"))).unwrap_or_default());
        let mut lines = vec![waves(&v.cpu.loads)];
        match v.main_gpu() {
            Some(g) if machine::silent(g) => pool.read(1, "", ""),
            Some(g) => {
                pool.read(1, &if g.state == State::Asleep { tr("sn.asleep").to_string() } else { load(g.load) }, "");
                lines.push(waves(&g.loads));
            }
            None => pool.read(1, "", ""),
        }
        pool.set(lines);
    };
    (sc.upcast(), stage, Box::new(update))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(celsius: f64, limit: Option<f64>) -> Option<Temp> {
        Some(Temp { celsius, limit, heat: Heat::Normal })
    }

    #[test]
    fn the_nearest_to_its_limit_is_not_the_hottest() {
        let mut v = Values::default();
        assert_eq!(nearest(&v), None);
        v.cpu.temp = at(60.0, None);
        assert_eq!(nearest(&v), None, "no limit is known: nothing is said about one");
        v.cpu.temp = at(60.0, Some(95.0));
        assert!(nearest(&v).unwrap().contains(part_name(Part::Cpu)));
        assert_eq!(headline(&v), tr("home.heat_ok"));
        v.cpu.temp = at(92.0, Some(95.0));
        assert_ne!(headline(&v), tr("home.heat_ok"), "three degrees below its limit");
        v.cpu.frozen = true;
        assert_eq!(nearest(&v), None, "a sensor that stands still says nothing");
    }

    #[test]
    fn a_basin_is_only_filled_when_the_whole_is_known() {
        let mut v = Values::default();
        for p in Part::ALL {
            assert_eq!(room_of(p, &v).1, None);
        }
        v.cpu.temp = at(47.5, Some(95.0));
        assert_eq!(room_of(Part::Cpu, &v).1, Some(0.5));
        v.cpu.temp = at(47.5, None);
        assert_eq!(room_of(Part::Cpu, &v).1, None);
    }
}
