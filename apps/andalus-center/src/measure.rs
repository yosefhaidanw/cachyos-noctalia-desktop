//! Measures that are drawn: [`Gauge`], a temperature as a mark on a scale, [`Trace`], temperatures over
//! the last two minutes on the same fields, and [`Shares`], a disk as one bar of its parts. (How much of something is in use is water: `court::Basin`.)
use crate::i18n::tr;
use crate::theme;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, pango};
use std::cell::{Cell, RefCell};

fn rect(x: f32, y: f32, w: f32, h: f32) -> graphene::Rect {
    graphene::Rect::new(x, y, w, h)
}

/// Where the fields "normal" and "high" end on every scale, whatever the part's own limits are: so all
/// parts can be compared at a glance.
const HIGH: f64 = 0.6;
const LIMIT: f64 = 0.88;
/// Where the scale begins (0 °C means nothing inside a PC), and how far it goes beyond the limit.
const FROM: f64 = 20.0;
const BEYOND: f64 = 10.0;

/// The place of a temperature on the scale, 0..1.
pub fn place(celsius: f64, warm: f64, hot: f64) -> f64 {
    let on = |a: f64, b: f64, from: f64, to: f64| from + (celsius - a) / (b - a).max(1.0) * (to - from);
    let p = if celsius < warm {
        on(FROM, warm, 0.0, HIGH)
    } else if celsius < hot {
        on(warm, hot, HIGH, LIMIT)
    } else {
        on(hot, hot + BEYOND, LIMIT, 1.0)
    };
    p.clamp(0.0, 1.0)
}

/// The place of every piece: (from, to) in shares of the whole. A piece that is there can be seen.
fn laid(shares: &[f64; 6], least: f64) -> [(f64, f64); 6] {
    let mut at = 0.0;
    shares.map(|s| {
        let w = if s > 0.0 { s.max(least) } else { 0.0 };
        let p = (at, (at + w).min(1.0));
        at = p.1;
        p
    })
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Gauge {
        /// (now, the highest so far), 0..1 on the scale
        pub at: Cell<Option<(f64, Option<f64>)>>,
        /// only the names of the fields, for the line under several
        pub words: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Gauge {
        const NAME: &'static str = "AndalusGauge";
        type Type = super::Gauge;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("gauge");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Gauge {}

    impl Gauge {
        fn layouts(&self) -> [pango::Layout; 3] {
            ["me.normal", "me.high", "me.limit"].map(|k| self.obj().create_pango_layout(Some(tr(k))))
        }
    }

    impl WidgetImpl for Gauge {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                return (theme::rem(9.0), theme::rem(20.0), -1, -1);
            }
            let h = if self.words.get() { self.layouts()[0].pixel_size().1 } else { theme::rem(1.5) };
            (h, h, -1, -1)
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let k = theme::now();
            let u = theme::u() as f32;
            let w = self.obj().width() as f32;
            let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
            let row = theme::rem(1.5) as f32;
            let (h, r) = ((0.62 * 16.0 * u).round(), 0.56 * 16.0 * u);
            let top = ((row - h) / 2.0).round();
            // the mark never leaves the groove
            let x = |p: f64| {
                let x = p as f32 * w;
                if rtl { w - x } else { x }
            };
            let edges = [0.0, HIGH, LIMIT, 1.0];
            if self.words.get() {
                for (i, l) in self.layouts().iter().enumerate() {
                    let wide = l.pixel_size().0 as f32;
                    let mid = x((edges[i] + edges[i + 1]) / 2.0);
                    sn.save();
                    sn.translate(&graphene::Point::new((mid - wide / 2.0).clamp(0.0, (w - wide).max(0.0)).round(), 0.0));
                    sn.append_layout(l, &self.obj().color());
                    sn.restore();
                }
                return;
            }
            let groove = gsk::RoundedRect::from_rect(rect(0.0, top, w, h), h / 2.0);
            sn.push_rounded_clip(&groove);
            for (i, c) in k.heat.iter().enumerate() {
                let (a, b) = (x(edges[i]).round(), x(edges[i + 1]).round());
                sn.append_color(&theme::rgba(c), &rect(a.min(b), top, (b - a).abs(), h));
            }
            let line = theme::rgba(k.ink);
            let thick = (1.6 * u).round().max(1.0);
            for p in [HIGH, LIMIT] {
                sn.append_color(&line, &rect((x(p) - thick / 2.0).round(), top, thick, h));
            }
            sn.pop();
            // carved: a shadow inside its upper edge, and a line around it that is seen on every ground
            sn.append_inset_shadow(&groove, &theme::rgba(k.dim), 0.0, 1.5 * u, 0.0, 3.0 * u);
            sn.append_border(&groove, &[1.0; 4], &[line.with_alpha(0.55); 4]);
            if let Some((now, most)) = self.at.get() {
                if let Some(m) = most.filter(|m| (m - now).abs() * f64::from(w) > f64::from(r)) {
                    // the highest: a thin line that stands out above and below
                    let (o, t) = ((3.5 * u).round(), (2.0 * u).round().max(1.0));
                    sn.append_color(&line, &rect((x(m).clamp(t, w - t) - t / 2.0).round(), top - o, t, h + 2.0 * o));
                }
                let cx = x(now).clamp(r + 1.0, w - r - 1.0);
                let stone = gsk::RoundedRect::from_rect(rect(cx - r, row / 2.0 - r, 2.0 * r, 2.0 * r), r);
                sn.append_outset_shadow(&stone, &theme::rgba(k.ledge_sh), 0.0, 1.5 * u, 0.0, 3.5 * u);
                sn.push_rounded_clip(&stone);
                let stops = [gsk::ColorStop::new(0.0, theme::rgba(k.knob0)), gsk::ColorStop::new(1.0, theme::rgba(k.knob1))];
                sn.append_linear_gradient(stone.bounds(), &graphene::Point::new(0.0, row / 2.0 - r), &graphene::Point::new(0.0, row / 2.0 + r), &stops);
                sn.pop();
                sn.append_border(&stone, &[(2.0 * u).round(); 4], &[theme::rgba(k.knob_ink); 4]);
                // a grain in its middle: which spot is meant
                let d = 1.9 * u;
                let dot = gsk::RoundedRect::from_rect(rect(cx - d, row / 2.0 - d, 2.0 * d, 2.0 * d), d);
                sn.push_rounded_clip(&dot);
                sn.append_color(&theme::rgba(k.knob_ink), dot.bounds());
                sn.pop();
            }
        }
    }

    #[derive(Default)]
    pub struct Trace {
        /// each with its name; (seconds ago, 0..1 on the scale), oldest first
        pub lines: RefCell<Vec<(String, crate::court::Wave)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Trace {
        const NAME: &'static str = "AndalusTrace";
        type Type = super::Trace;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("trace");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Trace {}

    impl WidgetImpl for Trace {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            // (its smallest height is in the stylesheet)
            if o == gtk::Orientation::Horizontal { (60, 200, -1, -1) } else { (0, 0, -1, -1) }
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let o = self.obj();
            let k = theme::now();
            let u = theme::u() as f32;
            let (w, all) = (o.width() as f32, o.height() as f32);
            let rtl = o.direction() == gtk::TextDirection::Rtl;
            let ink = theme::rgba(k.ink);
            let stroke = |i: usize, more: f32| {
                let s = gsk::Stroke::new((2.4 + more) * u);
                s.set_line_join(gsk::LineJoin::Round);
                s.set_line_cap(gsk::LineCap::Round);
                // the second one is told by its form, not by a colour
                if i == 1 && more == 0.0 {
                    s.set_dash(&[1.0 * u, 5.0 * u]);
                }
                s
            };
            // the names, each with a piece of its line
            let lines = self.lines.borrow();
            let mut at = 0.0;
            let mut names = 0.0f32;
            for (i, (name, _)) in lines.iter().enumerate() {
                let l = o.create_pango_layout(Some(name));
                let (lw, lh) = (l.pixel_size().0 as f32, l.pixel_size().1 as f32);
                names = names.max(lh);
                let (piece, gap) = (22.0 * u, 8.0 * u);
                let from = if rtl { w - at - piece } else { at };
                let b = gsk::PathBuilder::new();
                b.move_to(from + 2.0 * u, lh / 2.0);
                b.line_to(from + piece - 2.0 * u, lh / 2.0);
                sn.append_stroke(&b.to_path(), &stroke(i, 0.0), &ink);
                sn.save();
                sn.translate(&graphene::Point::new(if rtl { from - gap - lw } else { from + piece + gap }.round(), 0.0));
                sn.append_layout(&l, &o.color());
                sn.restore();
                at += piece + gap + lw + 18.0 * u;
            }
            let time = |t: &str| o.create_pango_layout(Some(t));
            let (then, now) = (time(tr("part.two_min")), time(tr("part.now")));
            let top = names + 7.0 * u;
            let h = all - top - then.pixel_size().1 as f32 - 4.0 * u;
            if w < 2.0 || h < 2.0 {
                return;
            }
            let y = |p: f64| top + h * (1.0 - p as f32);
            let groove = gsk::RoundedRect::from_rect(rect(0.0, top, w, h), 0.4 * 16.0 * u * theme::look().corner() as f32);
            sn.push_rounded_clip(&groove);
            let edges = [0.0, HIGH, LIMIT, 1.0];
            for (i, c) in k.heat.iter().enumerate() {
                let (a, b) = (y(edges[i + 1]).round(), y(edges[i]).round());
                sn.append_color(&theme::rgba(c), &rect(0.0, a, w, b - a));
            }
            for p in [HIGH, LIMIT] {
                sn.append_color(&ink.with_alpha(0.55), &rect(0.0, y(p).round(), w, 1.0));
            }
            for (i, (_, line)) in lines.iter().enumerate() {
                for part in crate::court::pieces(line) {
                    let b = gsk::PathBuilder::new();
                    for (n, (ago, v)) in part.iter().enumerate() {
                        // time runs left to right in both languages
                        let (px, py) = (w * (1.0 - (*ago / SPAN) as f32), y(v.clamp(0.02, 0.98)));
                        if n == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
                    }
                    let path = b.to_path();
                    // (set off from the field behind it, whatever that is)
                    sn.append_stroke(&path, &stroke(i, 3.0), &theme::rgba(k.heat[0]));
                    sn.append_stroke(&path, &stroke(i, 0.0), &ink);
                }
            }
            sn.pop();
            sn.append_inset_shadow(&groove, &theme::rgba(k.dim), 0.0, 1.5 * u, 0.0, 3.0 * u);
            sn.append_border(&groove, &[1.0; 4], &[ink.with_alpha(0.55); 4]);
            for (l, x) in [(&then, 0.0), (&now, w - now.pixel_size().0 as f32)] {
                sn.save();
                sn.translate(&graphene::Point::new(x.round(), (top + h + 4.0 * u).round()));
                sn.append_layout(l, &o.color());
                sn.restore();
            }
        }
    }

    #[derive(Default)]
    pub struct Shares {
        /// what is shown now, where it came from, and where it goes
        pub now: Cell<[f64; 6]>,
        pub from: Cell<[f64; 6]>,
        pub to: Cell<[f64; 6]>,
        pub began: Cell<i64>,
        pub moves: Cell<bool>,
        pub lifted: Cell<Option<usize>>,
        pub pointed: RefCell<Option<super::Pointed>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Shares {
        const NAME: &'static str = "AndalusShares";
        type Type = super::Shares;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("shares");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Shares {
        fn constructed(&self) {
            self.parent_constructed();
            let m = gtk::EventControllerMotion::new();
            let o = self.obj().downgrade();
            let tell = move |p: Option<f64>| {
                let Some(o) = o.upgrade() else { return };
                let i = p.and_then(|x| o.piece_at(x));
                if i != o.imp().lifted.get() {
                    o.lift(i);
                    if let Some(f) = o.imp().pointed.borrow().as_ref() {
                        f(i);
                    }
                }
            };
            let t = tell.clone();
            m.connect_motion(move |_, x, _| t(Some(x)));
            m.connect_leave(move |_| tell(None));
            self.obj().add_controller(m);
        }
    }

    impl WidgetImpl for Shares {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let v = theme::rem(if o == gtk::Orientation::Horizontal { 14.0 } else { 3.6 });
            (v, v, -1, -1)
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let k = theme::now();
            let u = theme::u() as f32;
            let (w, h) = (self.obj().width() as f32, self.obj().height() as f32);
            let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
            // room for a piece that is lifted
            let up = (3.0 * u).round();
            let (y, bar) = (up, h - 2.0 * up);
            let ink = theme::rgba(k.ink);
            let line = (1.6 * u).round().max(1.0);
            let round = 0.45 * 16.0 * u * theme::look().corner() as f32;
            let groove = gsk::RoundedRect::from_rect(rect(0.0, y, w, bar), round);
            sn.push_rounded_clip(&groove);
            sn.append_color(&theme::rgba(k.well), &rect(0.0, y, w, bar));
            sn.pop();
            sn.append_inset_shadow(&groove, &theme::rgba(k.dim), 0.0, 2.5 * u, 0.0, 6.0 * u);
            let places = laid(&self.now.get(), 5.0 / f64::from(w.max(1.0)));
            let across = |(a, b): (f64, f64)| {
                let (a, b) = ((a as f32 * w).round(), (b as f32 * w).round());
                if rtl { (w - b, w - a) } else { (a, b) }
            };
            let piece = |i: usize, y: f32, bar: f32| {
                let (a, b) = across(places[i]);
                let c = theme::rgba(k.family[i]);
                // stone in the light: a little lighter at its upper edge
                let lit = |v: f32| v + (1.0 - v) * 0.13;
                let top = gdk::RGBA::new(lit(c.red()), lit(c.green()), lit(c.blue()), 1.0);
                sn.append_linear_gradient(&rect(a, y, b - a, bar), &graphene::Point::new(0.0, y), &graphene::Point::new(0.0, y + bar), &[gsk::ColorStop::new(0.0, top), gsk::ColorStop::new(0.55, c)]);
            };
            sn.push_rounded_clip(&groove);
            for (i, p) in places.iter().enumerate() {
                let (a, b) = across(*p);
                if b > a {
                    piece(i, y, bar);
                    // the line to the next one: colour alone does not tell them apart
                    let end = if rtl { a } else { b - line };
                    sn.append_color(&ink, &rect(end, y, line, bar));
                }
            }
            sn.pop();
            sn.append_border(&groove, &[line; 4], &[ink; 4]);
            if let Some(i) = self.lifted.get().filter(|i| places[*i].1 > places[*i].0) {
                let (a, b) = across(places[i]);
                let (a, b) = ((a - line).max(0.0), b);
                let r = gsk::RoundedRect::from_rect(rect(a, 0.0, b - a, h), 0.3 * 16.0 * u);
                sn.append_outset_shadow(&r, &theme::rgba(k.ledge_sh), 0.0, 2.0 * u, 0.0, 6.0 * u);
                sn.push_rounded_clip(&r);
                piece(i, 0.0, h);
                sn.append_color(&theme::rgba(k.family[i]), &rect(a, h * 0.55, line, h));
                sn.pop();
                sn.append_border(&r, &[line * 1.5; 4], &[ink; 4]);
            }
        }
    }
}

glib::wrapper! {
    pub struct Gauge(ObjectSubclass<imp::Gauge>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Gauge {
    pub fn new(name: &str) -> Gauge {
        let o: Gauge = glib::Object::new();
        o.update_property(&[gtk::accessible::Property::Label(name)]);
        o
    }

    /// Only the names of the three fields: once, under the last of several scales as wide as this one.
    pub fn words() -> Gauge {
        let o: Gauge = glib::Object::new();
        o.imp().words.set(true);
        o.set_accessible_role(gtk::AccessibleRole::Presentation);
        o
    }

    /// The temperature and the highest so far, with the part's own limits; None: no reading.
    pub fn set(&self, celsius: Option<(f64, Option<f64>)>, warm: f64, hot: f64) {
        let at = celsius.map(|(c, m)| (place(c, warm, hot), m.map(|m| place(m, warm, hot))));
        if self.imp().at.replace(at) != at {
            self.queue_draw();
        }
        let says = celsius.map(|(c, _)| format!("{c:.0} °C, {}, {} {hot:.0} °C", tr(word(c, warm, hot)), tr("me.limit"))).unwrap_or_default();
        self.update_property(&[gtk::accessible::Property::Description(&says)]);
    }
}

glib::wrapper! {
    pub struct Trace(ObjectSubclass<imp::Trace>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// The seconds its width stands for.
const SPAN: f64 = 120.0;

impl Trace {
    pub fn new(name: &str) -> Trace {
        let o: Trace = glib::Object::new();
        o.update_property(&[gtk::accessible::Property::Label(name)]);
        o
    }

    /// At most two lines with their names, on the scale ([`place`]).
    pub fn set(&self, lines: Vec<(String, crate::court::Wave)>) {
        self.imp().lines.replace(lines);
        self.queue_draw();
    }
}

/// The field a temperature is in: 0 normal, 1 high, 2 at the limit. (As it is shown: rounded.)
pub fn field(c: f64, warm: f64, hot: f64) -> usize {
    usize::from(c.round() >= warm) + usize::from(c.round() >= hot)
}

fn word(c: f64, warm: f64, hot: f64) -> &'static str {
    ["me.normal", "me.high", "me.limit"][field(c, warm, hot)]
}

/// Told which piece the pointer is on.
type Pointed = Box<dyn Fn(Option<usize>)>;

glib::wrapper! {
    pub struct Shares(ObjectSubclass<imp::Shares>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// The time a piece takes to its new size (µs).
const DRAINS: f64 = 600_000.0;

impl Shares {
    pub fn new(name: &str) -> Shares {
        let o: Shares = glib::Object::new();
        o.update_property(&[gtk::accessible::Property::Label(name)]);
        o
    }

    /// The pieces as shares of the whole (`andalus_core::space::pieces`): the five families, then what
    /// was not counted; what is left is free. `says`: the same in words.
    pub fn set(&self, shares: [f64; 6], says: &str) {
        self.update_property(&[gtk::accessible::Property::Description(says)]);
        let i = self.imp();
        if i.to.replace(shares) == shares {
            return;
        }
        if !self.is_mapped() || !crate::sky::moves(self) {
            i.now.set(shares);
            self.queue_draw();
            return;
        }
        i.from.set(i.now.get());
        i.began.set(0);
        if i.moves.replace(true) {
            return;
        }
        self.add_tick_callback(|o, clock| {
            let i = o.imp();
            if i.began.get() == 0 {
                i.began.set(clock.frame_time());
            }
            let t = ((clock.frame_time() - i.began.get()) as f64 / DRAINS).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - t).powi(3);
            let (a, b) = (i.from.get(), i.to.get());
            i.now.set(std::array::from_fn(|n| a[n] + (b[n] - a[n]) * e));
            o.queue_draw();
            if t < 1.0 {
                return glib::ControlFlow::Continue;
            }
            i.moves.set(false);
            glib::ControlFlow::Break
        });
    }

    /// Lift one piece: its row is pointed at.
    pub fn lift(&self, i: Option<usize>) {
        if self.imp().lifted.replace(i) != i {
            self.queue_draw();
        }
    }

    pub fn connect_pointed(&self, f: impl Fn(Option<usize>) + 'static) {
        self.imp().pointed.replace(Some(Box::new(f)));
    }

    fn piece_at(&self, x: f64) -> Option<usize> {
        let w = f64::from(self.width().max(1));
        let x = if self.direction() == gtk::TextDirection::Rtl { w - x } else { x } / w;
        laid(&self.imp().now.get(), 5.0 / w).iter().position(|(a, b)| x >= *a && x < *b)
    }
}

/// The colour of a piece beside its row.
pub fn swatch(i: usize) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.set_css_classes(&["swatch", &format!("family-{i}")]);
    b.set_valign(gtk::Align::Center);
    b
}

/// Every measure in every state, with made-up values: `--page measures` with ANDALUS_KIT=1 (for looking
/// at them; no page leads there).
pub fn samples(st: &std::rc::Rc<crate::studio::Studio>) -> gtk::Widget {
    use crate::widgets::label;
    use andalus_core::space::Family;
    let page = gtk::Box::new(gtk::Orientation::Vertical, 22);
    page.add_css_class("pg");
    let room = |title: &str| {
        let r = gtk::Box::new(gtk::Orientation::Vertical, 6);
        r.add_css_class("room");
        r.append(&label(title, &["room-h"]));
        page.append(&r);
        r
    };
    let r = room("Gauge");
    let list = [("Processor", 64.0, Some(79.0), 85.0, 95.0), ("Processor, working", 89.0, None, 85.0, 95.0), ("Graphics card", 34.0, Some(37.0), 80.0, 95.0), ("Disk", 71.0, None, 70.0, 82.0), ("Laptop", 99.0, None, 90.0, 100.0), ("Too hot", 104.0, None, 85.0, 95.0)];
    for (name, c, most, warm, hot) in list {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        let n = label(name, &[]);
        n.set_width_chars(20);
        b.append(&n);
        let g = Gauge::new(name);
        g.set(Some((c, most)), warm, hot);
        g.set_hexpand(true);
        b.append(&g);
        let v = label(&crate::widgets::stat_text(&format!("{c:.0} °C")), &["store-n"]);
        v.set_width_chars(7);
        v.set_valign(gtk::Align::Start);
        b.append(&v);
        r.append(&b);
    }
    let r = room("Shares");
    let bar = Shares::new("Disk");
    bar.set([0.223, 0.043, 0.101, 0.148, 0.015, 0.063 + 0.228], "");
    r.append(&bar);
    let keys = adw::WrapBox::builder().child_spacing(20).line_spacing(6).build();
    for i in 0..6 {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        b.append(&swatch(i));
        b.append(&label(Family::ALL.get(i).map_or_else(|| tr("sp.f_system"), |f| crate::i18n::try_tr(&format!("sp.f_{}", f.id())).unwrap_or("")), &[]));
        keys.append(&b);
    }
    r.append(&keys);
    for (s, lift) in [([0.0, 0.0, 0.0, 0.0, 0.0, 0.82], None), ([0.40, 0.09, 0.2, 0.18, 0.002, 0.1], Some(2))] {
        let bar = Shares::new("Disk");
        bar.set(s, "");
        bar.lift(lift);
        r.append(&bar);
    }
    page.append(&crate::mode::room(st));
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&page).build().upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_stand_at_the_same_place_for_every_part() {
        for (warm, hot) in [(85.0, 95.0), (80.0, 95.0), (70.0, 82.0), (60.0, 80.0)] {
            assert!((place(warm, warm, hot) - HIGH).abs() < 1e-9 && (place(hot, warm, hot) - LIMIT).abs() < 1e-9);
            assert_eq!((place(5.0, warm, hot), place(hot + 30.0, warm, hot)), (0.0, 1.0));
            // hotter is always further
            let p: Vec<f64> = (20..=(hot as i32 + 10)).map(|c| place(f64::from(c), warm, hot)).collect();
            assert!(p.windows(2).all(|w| w[1] > w[0]));
        }
        // a sensor that names one limit twice
        assert!(place(70.0, 70.0, 70.0).is_finite());
        assert_eq!([word(84.4, 85.0, 95.0), word(85.0, 85.0, 95.0), word(95.0, 85.0, 95.0)], ["me.normal", "me.high", "me.limit"]);
    }

    #[test]
    fn a_small_piece_can_be_seen_and_all_stay_inside() {
        let p = laid(&[0.5, 0.0, 0.0001, 0.3, 0.0, 0.1999], 0.01);
        assert_eq!(p[1].0, p[1].1);
        assert!((p[2].1 - p[2].0 - 0.01).abs() < 1e-9);
        assert!(p.iter().all(|x| x.1 <= 1.0) && p.windows(2).all(|w| w[0].1 == w[1].0));
    }
}
