//! What the courtyard is built from: [`Ground`], the floor with the light that falls on it;
//! [`Water`], the last two minutes of what is measured; [`Basin`], how full something is; and
//! [`Areas`], a page's rooms, arranged for the window's width. Rooms and ledges are classes in
//! frame.css.
use crate::sunset;
use crate::theme::{self, Width};
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use std::cell::{Cell, RefCell};

fn rgb(c: &str) -> [f64; 3] {
    let k = theme::rgba(c);
    [k.red(), k.green(), k.blue()].map(f64::from)
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> graphene::Rect {
    graphene::Rect::new(x, y, w, h)
}

fn faint(c: &str, a: f32) -> gdk::RGBA {
    theme::rgba(c).with_alpha(a)
}

// --------------------------------------------------------------------------------- the ground

/// What the floor's picture depends on.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Floor {
    w: i32,
    h: i32,
    coarse: i32,
    rtl: bool,
    u: f64,
    /// how far down the light reaches, and how wide the lit place is (not more than the window's
    /// height and a quarter)
    reach: f64,
    court: f64,
    /// how low the light stands (0: as the page is drawn)
    low: f64,
    /// the floor near the light and away from it, and where the light falls
    near: [f64; 3],
    far: [f64; 3],
    sun: [f64; 3],
}

/// The floor is soft everywhere: it is painted this much smaller and shown larger. While the light
/// moves it is painted for every frame, twice as small again (nowhere more than one step of 255 off).
const COARSE: i32 = 4;
const MOVING: i32 = 8;

/// The light's picture is this part of the window's width larger at both sides: so far it can move.
const ASIDE: f64 = 0.125;

/// A soft picture: its size, and its pixels (RGBA, the colours times the alpha).
type Painted = (i32, i32, Vec<u8>);

fn byte(v: f64) -> u8 {
    (v * 255.0 + 0.5) as i32 as u8
}

/// The floor without the light.
fn floor(f: &Floor) -> Painted {
    let (w, h) = ((f.w / f.coarse).max(1), (f.h / f.coarse).max(1));
    let (fw, fh) = (f64::from(f.w), f64::from(f.h));
    let by: [f64; 3] = std::array::from_fn(|c| f.far[c] - f.near[c]);
    let mut px = vec![255u8; (w * h * 4) as usize];
    for (j, row) in px.chunks_exact_mut(w as usize * 4).enumerate() {
        let y = (j as f64 + 0.5) * fh / f64::from(h);
        let dy = (y - 0.58 * fh) / (0.85 * fh);
        for (i, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = (i as f64 + 0.5) * fw / f64::from(w);
            // from the side where reading starts
            let s = if f.rtl { fw - x } else { x };
            let dx = (s - 0.38 * fw) / (0.75 * fw);
            let away = (dx * dx + dy * dy).sqrt().min(1.0);
            for c in 0..3 {
                p[c] = byte(f.near[c] + by[c] * away);
            }
        }
    }
    (w, h, px)
}

/// The light that falls on it: a wide beam from the corner beside the rail and a thin one next to
/// it, both leaning into the page; the lower it stands, the farther they lean, the softer they are.
/// A picture of its own, so that it can move with the scrolling without being painted again.
fn beam(f: &Floor) -> Painted {
    let (fw, fh) = (f64::from(f.w), f64::from(f.h));
    let wide = fw * (1.0 + 2.0 * ASIDE);
    let (w, h) = (((wide / f64::from(f.coarse)) as i32).max(1), (f.h / f.coarse).max(1));
    let rail = 6.25 * 16.0 * f.u;
    let long = f.court;
    let end = fh * f.reach * (1.0 + 0.10 * f.low);
    let (first, soft) = (long * 0.56 * (1.0 + 0.12 * f.low), 18.0 * f.u * (1.0 + 2.2 * f.low.max(0.0)));
    let lean = 0.46 * (1.0 + 1.15 * f.low);
    let (bw, bh) = (first + (end + 40.0) * lean + 40.0, end + 40.0);
    // 0 → 1 over an edge
    let edge = |d: f64| {
        let t = (d / soft * 0.5 + 0.5).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let mut px = vec![0u8; (w * h * 4) as usize];
    // where a column is, from the rail on
    let at = |i: f64| {
        let x = (i + 0.5) * wide / f64::from(w) - fw * ASIDE;
        if f.rtl { fw - x - rail } else { x - rail }
    };
    let mut row = vec![0f64; w as usize];
    for (j, line) in px.chunks_exact_mut(w as usize * 4).enumerate() {
        let y = (j as f64 + 0.5) * fh / f64::from(h);
        let below = edge(end - y);
        if below <= 0.0 {
            break;
        }
        let side = first + (y + 40.0) * lean;
        let down = (y + 40.0) / bh;
        let fade = |d: f64| {
            let t = (((d + 40.0) / bw - 0.1) * 0.65 + down) / 1.4225;
            if t < 0.62 { 1.0 - 0.1 * (t / 0.62).max(0.0) } else { 0.9 - 0.7 * ((t - 0.62) / 0.38).min(1.0) }
        };
        // before its edge the light is whole, behind the thin beam there is none: most of the floor
        let (whole, none) = (side - soft / 0.91, side + long * 0.155 + soft / 0.91);
        for (i, l) in row.iter_mut().enumerate() {
            let d = at(i as f64);
            *l = if d <= whole {
                below * fade(d)
            } else if d >= none {
                0.0
            } else {
                let wide = edge((side - d) * 0.91) * below * fade(d);
                let thin = edge((d - side - long * 0.1) * 0.91) * edge((side + long * 0.155 - d) * 0.91) * below * 0.5;
                1.0 - (1.0 - wide) * (1.0 - thin)
            };
        }
        for (p, l) in line.as_chunks_mut::<4>().0.iter_mut().zip(&row) {
            for c in 0..3 {
                p[c] = byte(f.sun[c] * l);
            }
            p[3] = byte(*l);
        }
    }
    (w, h, px)
}

fn texture((w, h, px): Painted) -> gdk::Texture {
    gdk::MemoryTexture::new(w, h, gdk::MemoryFormat::R8g8b8a8Premultiplied, &glib::Bytes::from_owned(px), w as usize * 4).upcast()
}

/// How low the sun is when a page is scrolled so far down (px): quickly at first, never below 1.
fn lowered(by: f64) -> f64 {
    1.0 - (-by.max(0.0) / (45.0 * 16.0 * theme::u())).exp()
}

type Sized = Box<dyn Fn(i32, i32)>;
/// The lit place's width in a window of that width.
type Court = fn(i32) -> i32;
/// (seconds ago, 0..1; none: no reading), oldest first.
pub type Wave = Vec<(f64, Option<f64>)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Ground {
        pub reach: Cell<f64>,
        pub court: Cell<Option<Court>>,
        pub heard: RefCell<Option<Sized>>,
        pub seen: Cell<(i32, i32)>,
        pub(super) paint: RefCell<Option<(super::Floor, gdk::Texture)>>,
        pub(super) light: RefCell<Option<(super::Floor, gdk::Texture)>>,
        /// how low the sun is (0..1: the page is scrolled down), and how low it will be
        pub sun: Cell<f64>,
        pub to: Cell<f64>,
        pub sky: glib::WeakRef<crate::sky::Sky>,
        pub tick: RefCell<Option<gtk::TickCallbackId>>,
        /// what is scrolled on the page, and whether it was looked for already
        pub scrolls: RefCell<Vec<glib::WeakRef<gtk::Adjustment>>>,
        pub looking: Cell<bool>,
        pub dark: Cell<Option<glib::SignalHandlerId>>,
    }

    impl Ground {
        fn put(&self, sn: &gtk::Snapshot, t: &gdk::Texture, w: f32, h: f32) {
            let away = if self.obj().direction() == gtk::TextDirection::Rtl { -1.0 } else { 1.0 };
            // lower: the light falls farther into the page
            let x = (self.sun.get() * 0.45) as f32 * away * w * super::ASIDE as f32;
            let long = 1.0 + 0.12 * self.sun.get() as f32;
            let side = w * super::ASIDE as f32;
            sn.append_scaled_texture(t, gsk::ScalingFilter::Linear, &rect(x - side, 0.0, w + 2.0 * side, h * long));
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Ground {
        const NAME: &'static str = "AndalusGround";
        type Type = super::Ground;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("ground");
        }
    }

    impl ObjectImpl for Ground {
        fn constructed(&self) {
            self.parent_constructed();
            self.reach.set(0.96);
            let o = self.obj().downgrade();
            self.dark.set(Some(adw::StyleManager::default().connect_dark_notify(move |_| {
                if let Some(o) = o.upgrade() {
                    o.queue_draw();
                }
            })));
        }

        fn dispose(&self) {
            if let Some(id) = self.dark.take() {
                adw::StyleManager::default().disconnect(id);
            }
            if let Some(t) = self.tick.take() {
                t.remove();
            }
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Ground {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            self.obj().first_child().map_or(gtk::SizeRequestMode::ConstantSize, |c| c.request_mode())
        }

        fn measure(&self, o: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let m = self.obj().first_child().map_or((0, 0, -1, -1), |c| c.measure(o, for_size));
            (m.0, m.1, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            if let Some(c) = self.obj().first_child() {
                c.size_allocate(&gtk::Allocation::new(0, 0, w, h), -1);
            }
            if self.seen.replace((w, h)) != (w, h) {
                if let Some(f) = self.heard.borrow().as_ref() {
                    f(w, h);
                }
            }
            self.obj().look_for_scrolls();
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let o = self.obj();
            let (w, h) = (o.width(), o.height());
            let l = sunset::now();
            let (d, n) = (theme::colors(false), theme::colors(true));
            let p = l.night.unwrap_or_else(|| f64::from(u8::from(adw::StyleManager::default().is_dark())));
            let [near, far] = [[d.floor, n.floor], [d.floor2, n.floor2]].map(|c| c.map(theme::rgba)).map(|[a, b]| {
                let c = sunset::colour(sunset::Way::Surface, &a, &b, p);
                [c.red(), c.green(), c.blue()].map(f64::from)
            });
            let sun = match l.night {
                None => super::rgb(theme::now().sun),
                Some(p) => sunset::lit([&theme::rgba(d.floor), &theme::rgba(n.floor)], [&theme::rgba(d.sun), &theme::rgba(n.sun)], p),
            };
            let f = super::Floor {
                w,
                h,
                coarse: if l == sunset::Light::default() { super::COARSE } else { super::MOVING },
                rtl: o.direction() == gtk::TextDirection::Rtl,
                u: theme::u(),
                reach: self.reach.get() + l.reach,
                court: (f64::from(self.court.get().map_or(w, |f| f(w))).min(f64::from(h) * 1.25) + l.court).max(1.0),
                low: l.low(),
                near,
                far,
                sun,
            };
            // (the floor itself is the same whatever the light does)
            let still = super::Floor { reach: 0.0, court: 0.0, low: 0.0, sun: [0.0; 3], ..f };
            if self.paint.borrow().as_ref().is_none_or(|(old, _)| *old != still) {
                self.paint.replace(Some((still, super::texture(super::floor(&still)))));
            }
            if self.light.borrow().as_ref().is_none_or(|(old, _)| *old != f) {
                self.light.replace(Some((f, super::texture(super::beam(&f)))));
            }
            let (fw, fh) = (w as f32, h as f32);
            let own = gtk::Snapshot::new();
            own.push_clip(&rect(0.0, 0.0, fw, fh));
            if let Some((_, t)) = self.paint.borrow().as_ref() {
                own.append_scaled_texture(t, gsk::ScalingFilter::Linear, &rect(0.0, 0.0, fw, fh));
            }
            if let Some((_, t)) = self.light.borrow().as_ref() {
                self.put(&own, t, fw, fh);
            }
            own.pop();
            // (`relight` leaves what has this name as it is)
            if let Some(n) = own.to_node() {
                sn.append_node(gsk::DebugNode::new(n, crate::relight::FLOOR.into()));
            }
            self.parent_snapshot(sn);
        }
    }

    pub struct Water {
        /// the first one lies on top
        pub lines: RefCell<Vec<Wave>>,
        /// the seconds the whole width stands for
        pub span: Cell<f64>,
        /// what the readings over it need at the top (rem)
        pub free: Cell<f64>,
    }

    impl Default for Water {
        fn default() -> Self {
            Water { lines: RefCell::default(), span: Cell::new(super::SPAN), free: Cell::new(3.3) }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Water {
        const NAME: &'static str = "AndalusWater";
        type Type = super::Water;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("water");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Water {}

    impl WidgetImpl for Water {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            // (its smallest height is in the stylesheet)
            if o == gtk::Orientation::Horizontal { (60, 200, -1, -1) } else { (0, 0, -1, -1) }
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let o = self.obj();
            let k = theme::now();
            let u = theme::u() as f32;
            let (w, h) = (o.width() as f32, o.height() as f32);
            if w < 2.0 || h < 2.0 {
                return;
            }
            let all = gsk::RoundedRect::from_rect(rect(0.0, 0.0, w, h), 0.4 * 16.0 * u);
            sn.push_rounded_clip(&all);
            let mid = h * 0.66;
            // the readings stand above the highest wave
            let up = (mid - self.free.get() as f32 * 16.0 * u).max(mid * 0.28);
            for (line, color, a) in self.lines.borrow().iter().zip([(k.line, 1.0f32), (k.line2, 0.72)]).rev().map(|(l, (c, a))| (l, c, a)) {
                for part in super::pieces(line) {
                    let pts: Vec<(f32, f32)> = part.iter().map(|(ago, v)| (w * (1.0 - (*ago / self.span.get()) as f32), (*v as f32).clamp(0.02, 1.0) * up)).collect();
                    let low = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min) * 0.55;
                    let above: Vec<_> = pts.iter().map(|p| (p.0, mid - p.1)).collect();
                    let under: Vec<_> = pts.iter().map(|p| (p.0, mid + 7.0 * u + (3.0 * u).max((p.1 - low) * 0.62))).collect();
                    let stops = [gsk::ColorStop::new(0.0, faint(k.line, 0.28 * a)), gsk::ColorStop::new(1.0, faint(k.line, 0.0))];
                    sn.push_fill(&super::curve(&under, Some(mid + 4.0 * u)), gsk::FillRule::Winding);
                    sn.append_linear_gradient(&rect(0.0, mid, w, h - mid), &graphene::Point::new(0.0, mid), &graphene::Point::new(0.0, h), &stops);
                    sn.pop();
                    sn.append_fill(&super::curve(&above, Some(mid)), gsk::FillRule::Winding, &faint(color, 0.17 * a));
                    let st = gsk::Stroke::new(2.4 * u);
                    st.set_line_join(gsk::LineJoin::Round);
                    st.set_line_cap(gsk::LineCap::Round);
                    sn.append_stroke(&super::curve(&above, None), &st, &faint(color, a));
                }
            }
            sn.append_color(&faint(k.line, 0.35), &rect(0.0, mid + 2.0 * u, w, 1.0));
            // the light of the court passes over the water too
            for (x0, x1, y0, y1, a) in [(0.42, 1.0, 0.34, 1.0, 0.075), (0.3, 0.345, 0.22, 0.265, 0.055)] {
                let b = gsk::PathBuilder::new();
                b.move_to(w * x0, 0.0);
                b.line_to(w * x1, 0.0);
                b.line_to(w * y1, h);
                b.line_to(w * y0, h);
                b.close();
                sn.append_fill(&b.to_path(), gsk::FillRule::Winding, &gdk::RGBA::new(1.0, 1.0, 1.0, a));
            }
            sn.pop();
        }
    }

    #[derive(Default)]
    pub struct Basin {
        /// how full, 0..1; none: not known
        pub full: Cell<Option<f64>>,
        /// its waves and bubbles while it fills
        pub swell: crate::swell::Swell,
        /// its corners in rem, where the stylesheet gives it others than .3
        pub round: Cell<Option<f64>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Basin {
        const NAME: &'static str = "AndalusBasin";
        type Type = super::Basin;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("basin");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Basin {}

    impl WidgetImpl for Basin {
        fn snapshot(&self, sn: &gtk::Snapshot) {
            let Some(full) = self.full.get() else { return };
            let k = theme::now();
            let (w, h) = (self.obj().width() as f32, self.obj().height() as f32);
            let top = (h * (1.0 - full.clamp(0.0, 1.0) as f32)).round().min(h - 3.0);
            sn.push_rounded_clip(&gsk::RoundedRect::from_rect(rect(0.0, 0.0, w, h), (self.round.get().unwrap_or(0.3) * 16.0 * theme::u()) as f32));
            if self.swell.there() {
                // (not rounded to whole pixels: it rises evenly)
                self.swell.draw(sn, [w, h, (h * (1.0 - full.clamp(0.0, 1.0) as f32)).min(h - 3.0)], full);
                sn.pop();
                return;
            }
            let stops = [gsk::ColorStop::new(0.0, theme::rgba(k.water0)), gsk::ColorStop::new(1.0, theme::rgba(k.water1))];
            sn.append_linear_gradient(&rect(0.0, top, w, h - top), &graphene::Point::new(0.0, top), &graphene::Point::new(0.0, h), &stops);
            sn.append_color(&theme::rgba(k.line), &rect(0.0, top, w, (1.7 * theme::u() as f32).round()));
            sn.pop();
        }
    }

    /// The words, what follows them, and what stands beside both.
    #[derive(Default)]
    pub struct Beside {
        pub kids: RefCell<Option<[gtk::Widget; 3]>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Beside {
        const NAME: &'static str = "AndalusBeside";
        type Type = super::Beside;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("beside");
        }
    }

    impl ObjectImpl for Beside {
        fn dispose(&self) {
            for k in self.kids.take().into_iter().flatten() {
                k.unparent();
            }
        }
    }

    impl Beside {
        /// How wide the thing beside the words is in this width (0: no room for it).
        fn aside(w: i32) -> i32 {
            if theme::width() == Width::Small { 0 } else { (w * 39 / 100).min(theme::rem(30.0)) }
        }
    }

    impl WidgetImpl for Beside {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, o: gtk::Orientation, w: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                return (200, 600, -1, -1);
            }
            let w = if w < 0 { 600 } else { w };
            let kids = self.kids.borrow();
            let Some([head, body, _]) = kids.as_ref() else { return (0, 0, -1, -1) };
            let side = Self::aside(w);
            let left = if side > 0 { w - side - theme::rem(1.5) } else { w };
            let h = head.measure(o, w).1 + body.measure(o, left.max(body.measure(gtk::Orientation::Horizontal, -1).0)).1;
            (h, h, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            use gtk::Orientation::{Horizontal, Vertical};
            let kids = self.kids.borrow();
            let Some([head, body, thing]) = kids.as_ref() else { return };
            let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
            let gap = theme::rem(1.5);
            let side = Self::aside(w);
            let left = if side > 0 { w - side - gap } else { w };
            let put = |c: &gtk::Widget, x: i32, y: i32, cw: i32, ch: i32| c.size_allocate(&gtk::Allocation::new(if rtl { w - x - cw } else { x }, y, cw, ch), -1);
            // the headline never gives way: where it is long, the thing stands below it
            let long = head.measure(Horizontal, -1).1;
            let hh = head.measure(Vertical, w).1;
            put(head, 0, 0, w, hh);
            let _ = body.measure(Vertical, left);
            put(body, 0, hh, left, (h - hh).max(body.measure(Vertical, left).0));
            thing.set_child_visible(side > 0);
            if side > 0 {
                let y = if long <= left { 0 } else { hh };
                let _ = (thing.measure(Horizontal, -1), thing.measure(Vertical, side));
                put(thing, w - side, y, side, (h - y).max(1));
            }
        }
    }

    pub struct Areas {
        pub kids: RefCell<Vec<(&'static str, gtk::Widget)>>,
        pub pick: Cell<fn(Width) -> &'static Plan>,
        pub gap: Cell<f64>,
    }

    impl Default for Areas {
        fn default() -> Self {
            const NONE: Plan = Plan { cols: &[Track::Fr(1.0)], rows: &[], map: &[] };
            Areas { kids: RefCell::default(), pick: Cell::new(|_| &NONE), gap: Cell::new(1.1) }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Areas {
        const NAME: &'static str = "AndalusAreas";
        type Type = super::Areas;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("areas");
        }
    }

    impl ObjectImpl for Areas {
        fn dispose(&self) {
            self.kids.take();
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    /// A room and where it is: columns and rows from..to.
    type Placed = (gtk::Widget, [usize; 2], [usize; 2]);

    impl Areas {
        /// The rooms with their cells, and those that have none now.
        fn placed(&self, plan: &Plan) -> (Vec<Placed>, Vec<gtk::Widget>) {
            let kids = self.kids.borrow();
            let there = |n: &str| kids.iter().any(|(k, w)| *k == n && w.is_visible());
            let map = settle(plan.map, &there);
            let (mut on, mut off) = (vec![], vec![]);
            for (n, w) in kids.iter() {
                let cells: Vec<(usize, usize)> = map.iter().enumerate().flat_map(|(r, l)| l.iter().enumerate().filter(|(_, x)| *x == n).map(move |(c, _)| (c, r))).collect();
                if cells.is_empty() || !w.is_visible() {
                    off.push(w.clone());
                    continue;
                }
                let span = |f: fn(&(usize, usize)) -> usize| [cells.iter().map(f).min().unwrap_or(0), cells.iter().map(f).max().unwrap_or(0) + 1];
                on.push((w.clone(), span(|c| c.0), span(|c| c.1)));
            }
            (on, off)
        }

        fn columns(&self, plan: &Plan, w: i32) -> Vec<i32> {
            let gap = theme::rem(self.gap.get());
            let fixed: Vec<Option<i32>> = plan.cols.iter().map(|t| if let Track::Rem(v) = t { Some(theme::rem(*v)) } else { None }).collect();
            let left = w - gap * (plan.cols.len() as i32 - 1) - fixed.iter().flatten().sum::<i32>();
            share(left, plan.cols, &fixed, &vec![0; plan.cols.len()])
        }

        /// The rows' heights: what the rooms need, and in `height` pixels, when there are more, all of it.
        fn lines(&self, plan: &Plan, on: &[Placed], cols: &[i32], height: Option<i32>) -> Vec<i32> {
            let gap = theme::rem(self.gap.get());
            let mut least: Vec<i32> = plan.rows.iter().map(|t| if let Track::Rem(v) = t { theme::rem(*v) } else { 0 }).collect();
            let needs = |w: &gtk::Widget, c: &[usize; 2], auto: bool| {
                let m = w.measure(gtk::Orientation::Vertical, extent(cols, c, gap));
                if auto { m.1 } else { m.0 }
            };
            for (w, c, r) in on.iter().filter(|x| x.2[1] - x.2[0] == 1) {
                let i = r[0];
                least[i] = least[i].max(needs(w, c, matches!(plan.rows[i], Track::Auto)));
            }
            for (w, c, r) in on.iter().filter(|x| x.2[1] - x.2[0] > 1) {
                let more = needs(w, c, false) - extent(&least, r, gap);
                if more > 0 {
                    // the free rows share what is missing by their weight, else the last one takes it
                    let free: Vec<usize> = (r[0]..r[1]).filter(|i| matches!(plan.rows[*i], Track::Fr(_))).collect();
                    if free.is_empty() {
                        least[r[1] - 1] += more;
                    } else {
                        let of = |l: &[i32]| free.iter().map(|i| l[*i]).collect::<Vec<_>>();
                        let tracks: Vec<Track> = free.iter().map(|i| plan.rows[*i]).collect();
                        let now = of(&least);
                        for (i, v) in free.iter().zip(share(now.iter().sum::<i32>() + more, &tracks, &vec![None; free.len()], &now)) {
                            least[*i] = v;
                        }
                    }
                }
            }
            let Some(h) = height else { return least };
            let fixed: Vec<Option<i32>> = plan.rows.iter().zip(&least).map(|(t, l)| if matches!(t, Track::Fr(_)) { None } else { Some(*l) }).collect();
            let left = h - gap * (plan.rows.len() as i32 - 1).max(0) - fixed.iter().flatten().sum::<i32>();
            share(left, plan.rows, &fixed, &least)
        }
    }

    impl WidgetImpl for Areas {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, o: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                return (200, 800, -1, -1);
            }
            let plan = (self.pick.get())(theme::width());
            let (on, _) = self.placed(plan);
            // (asked for a width nobody will give it, it answers for one that can be)
            let cols = self.columns(plan, if for_size < 0 { 800 } else { for_size.max(600) });
            let rows = self.lines(plan, &on, &cols, None);
            let h = rows.iter().sum::<i32>() + theme::rem(self.gap.get()) * (rows.len() as i32 - 1).max(0);
            (h, h, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let plan = (self.pick.get())(theme::width());
            let gap = theme::rem(self.gap.get());
            let (on, off) = self.placed(plan);
            for c in off {
                c.set_child_visible(false);
            }
            let cols = self.columns(plan, w);
            let rows = self.lines(plan, &on, &cols, Some(h));
            let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
            for (c, x, y) in on {
                let (cw, ch) = (extent(&cols, &x, gap), extent(&rows, &y, gap));
                let from = |l: &[i32], n: usize| l[..n].iter().sum::<i32>() + gap * n as i32;
                let at = from(&cols, x[0]);
                c.set_child_visible(true);
                let _ = (c.measure(gtk::Orientation::Horizontal, -1), c.measure(gtk::Orientation::Vertical, cw));
                c.size_allocate(&gtk::Allocation::new(if rtl { w - at - cw } else { at }, from(&rows, y[0]), cw, ch), -1);
            }
        }
    }
}

glib::wrapper! {
    pub struct Ground(ObjectSubclass<imp::Ground>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Ground {
    pub fn new(child: &impl IsA<gtk::Widget>) -> Ground {
        let o: Ground = glib::Object::new();
        child.as_ref().set_parent(&o);
        o
    }

    /// Hear the window's size when it changes.
    pub fn on_size(&self, f: impl Fn(i32, i32) + 'static) {
        self.imp().heard.replace(Some(Box::new(f)));
    }

    /// How far down the light reaches (0..1), and how wide the lit place is in a window of that
    /// width (none: all of it).
    pub fn set_light(&self, reach: f64, court: Option<Court>) {
        let i = self.imp();
        let w = self.width();
        let wide = |c: Option<Court>| f64::from(c.map_or(w, |f| f(w))).min(f64::from(self.height()) * 1.25);
        let far = (i.reach.replace(reach) - reach, wide(i.court.replace(court)) - wide(court));
        self.lower(0.0);
        // another page: its light comes to its place from where it is now
        if let Some(s) = i.sky.upgrade() {
            s.glide(far.0, far.1);
        }
        self.queue_draw();
    }

    pub fn set_sky(&self, s: &crate::sky::Sky) {
        self.imp().sky.set(Some(s));
    }

    /// Something on the page was scrolled so far down: the sun is a little lower.
    fn scrolled(&self, by: f64) {
        if crate::sky::moves(self) {
            self.lower(lowered(by));
        }
    }

    /// Let the sun go to that height: softly, also when a mouse wheel scrolls in steps.
    fn lower(&self, to: f64) {
        let i = self.imp();
        if i.to.replace(to) == to || i.tick.borrow().is_some() {
            return;
        }
        if !crate::sky::moves(self) || !self.is_mapped() {
            i.sun.set(to);
            self.queue_draw();
            return;
        }
        let last = Cell::new(0i64);
        i.tick.replace(Some(self.add_tick_callback(move |o, clock| {
            let i = o.imp();
            let now = clock.frame_time();
            let was = last.replace(now);
            let dt = if was == 0 { 0.0 } else { ((now - was) as f64 / 1e6).min(0.034) };
            let (at, to) = (i.sun.get(), i.to.get());
            let new = to + (at - to) * (-9.0 * dt).exp();
            let there = (new - to).abs() < 0.002;
            i.sun.set(if there { to } else { new });
            o.queue_draw();
            if there {
                i.tick.take();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        })));
    }

    /// Hear of the scrolling of all that is on the page, also of what came to it later.
    fn look_for_scrolls(&self) {
        if self.imp().looking.replace(true) {
            return;
        }
        let o = self.downgrade();
        glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
            let Some(o) = o.upgrade() else { return };
            o.imp().looking.set(false);
            let mut all = vec![];
            fn under(w: &gtk::Widget, all: &mut Vec<gtk::Adjustment>) {
                if let Some(s) = w.downcast_ref::<gtk::ScrolledWindow>() {
                    all.push(s.vadjustment());
                }
                let mut c = w.first_child();
                while let Some(x) = c {
                    under(&x, all);
                    c = x.next_sibling();
                }
            }
            under(o.upcast_ref(), &mut all);
            let mut known = o.imp().scrolls.borrow_mut();
            known.retain(|k| k.upgrade().is_some());
            for a in all {
                if !known.iter().any(|k| k.upgrade().as_ref() == Some(&a)) {
                    let g = o.downgrade();
                    a.connect_value_changed(move |a| {
                        if let Some(g) = g.upgrade() {
                            g.scrolled(a.value());
                        }
                    });
                    known.push(a.downgrade());
                }
            }
        });
    }
}

// ---------------------------------------------------------------------------------- the water

/// The seconds the water shows.
pub const SPAN: f64 = 120.0;

/// The line without its gaps.
pub(crate) fn pieces(line: &[(f64, Option<f64>)]) -> Vec<Vec<(f64, f64)>> {
    line.split(|p| p.1.is_none()).filter(|p| p.len() > 1).map(|p| p.iter().filter_map(|(a, v)| v.map(|v| (*a, v))).collect()).collect()
}

/// A calm line through the points; `base`: closed down (or up) to there.
fn curve(p: &[(f32, f32)], base: Option<f32>) -> gsk::Path {
    let b = gsk::PathBuilder::new();
    let at = |i: isize| p[i.clamp(0, p.len() as isize - 1) as usize];
    b.move_to(p[0].0, p[0].1);
    for i in 0..p.len() as isize - 1 {
        let (a, c, d, e) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        b.cubic_to(c.0 + (d.0 - a.0) / 6.0, c.1 + (d.1 - a.1) / 6.0, d.0 - (e.0 - c.0) / 6.0, d.1 - (e.1 - c.1) / 6.0, d.0, d.1);
    }
    if let Some(y) = base {
        b.line_to(p[p.len() - 1].0, y);
        b.line_to(p[0].0, y);
        b.close();
    }
    b.to_path()
}

glib::wrapper! {
    pub struct Water(ObjectSubclass<imp::Water>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Water {
    pub fn new(name: &str) -> Water {
        let o: Water = glib::Object::new();
        // time runs left to right in both languages
        o.set_direction(gtk::TextDirection::Ltr);
        o.update_property(&[gtk::accessible::Property::Label(name)]);
        o
    }

    /// At most two lines, each as (seconds ago, 0..1), oldest first.
    pub fn set(&self, lines: Vec<Wave>) {
        self.imp().lines.replace(lines);
        self.queue_draw();
    }
}

/// One reading over the water: its name, the value, and something smaller after it.
struct Read(gtk::Box, gtk::Label, gtk::Label);

/// The water in its basin, with the readings above the waves and the time below them.
pub struct Pool {
    pub widget: gtk::Overlay,
    water: Water,
    reads: Vec<Read>,
    start: gtk::Label,
}

impl Pool {
    /// `reads`: the names; the first two have the colours of the two lines. `stacked`: each value
    /// above its name (a narrow pool). `note`: what the lines show, when the readings do not say it.
    pub fn new(name: &str, reads: &[&str], stacked: bool, note: &str) -> Pool {
        let water = Water::new(name);
        water.set_vexpand(true);
        let over = gtk::Overlay::new();
        over.add_css_class("pool");
        over.set_overflow(gtk::Overflow::Visible);
        over.set_child(Some(&water));
        let tops = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tops.add_css_class("reads");
        if stacked {
            tops.add_css_class("stacked");
            tops.set_homogeneous(true);
            water.imp().free.set(4.7);
        }
        tops.set_valign(gtk::Align::Start);
        let list = reads.iter().enumerate().map(|(i, name)| {
            let b = gtk::Box::new(if stacked { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal }, 0);
            b.add_css_class("read");
            let n = gtk::Label::new(Some(name));
            n.add_css_class(if i == 1 { "line-2" } else { "line-1" });
            let (t, l) = (gtk::Label::new(None), gtk::Label::new(None));
            t.add_css_class("read-n");
            for x in if stacked { [&t, &n, &l] } else { [&n, &t, &l] } {
                if stacked {
                    x.set_xalign(0.0);
                } else {
                    x.set_valign(gtk::Align::Baseline);
                }
                b.append(x);
            }
            l.set_visible(false);
            tops.append(&b);
            Read(b, t, l)
        });
        let reads = list.collect();
        if !note.is_empty() {
            let l = gtk::Label::new(Some(note));
            l.set_hexpand(true);
            l.set_halign(gtk::Align::End);
            l.set_valign(gtk::Align::Baseline);
            tops.append(&l);
        }
        over.add_overlay(&tops);
        // time runs left to right in both languages
        let times = gtk::CenterBox::new();
        times.set_direction(gtk::TextDirection::Ltr);
        times.add_css_class("times");
        times.set_valign(gtk::Align::End);
        let start = gtk::Label::new(Some(crate::i18n::tr("part.two_min")));
        times.set_start_widget(Some(&start));
        times.set_end_widget(Some(&gtk::Label::new(Some(crate::i18n::tr("part.now")))));
        over.add_overlay(&times);
        for o in [tops.upcast_ref::<gtk::Widget>(), times.upcast_ref()] {
            over.set_measure_overlay(o, true);
            o.set_can_target(false);
        }
        Pool { widget: over, water, reads, start }
    }

    /// One reading; an empty value takes it away.
    pub fn read(&self, i: usize, value: &str, after: &str) {
        let Read(b, v, l) = &self.reads[i];
        b.set_visible(!value.is_empty());
        v.set_text(value);
        l.set_text(after);
        l.set_visible(!after.is_empty());
    }

    /// Only what the lines are, without their readings (these stand elsewhere on the page).
    pub fn name(&self, i: usize, on: bool) {
        self.reads[i].0.set_visible(on);
    }

    pub fn set(&self, lines: Vec<Wave>) {
        self.water.set(lines);
    }

    /// The seconds the width stands for, and the words at its beginning.
    pub fn set_span(&self, seconds: f64, words: &str) {
        self.water.imp().span.set(seconds.max(1.0));
        self.start.set_text(words);
    }
}

glib::wrapper! {
    pub struct Basin(ObjectSubclass<imp::Basin>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Basin {
    pub fn new(name: &str) -> Basin {
        let o: Basin = glib::Object::new();
        o.update_property(&[gtk::accessible::Property::Label(name)]);
        o
    }

    /// Corners of another size; the stylesheet has to say the same.
    pub fn round(&self, rem: f64) {
        self.imp().round.set(Some(rem));
    }

    pub fn full(&self) -> Option<f64> {
        self.imp().full.get()
    }

    pub(crate) fn swell(&self) -> &crate::swell::Swell {
        &self.imp().swell
    }

    /// The work it shows runs: waves and bubbles, until it ends.
    pub fn filling(&self, on: bool) {
        self.swell().run(self, on, false);
    }

    pub fn set(&self, full: Option<f64>) {
        let was = self.imp().full.replace(full);
        if was != full {
            self.swell().rose(full.unwrap_or(0.0) - was.unwrap_or(0.0));
            self.queue_draw();
        }
    }
}

glib::wrapper! {
    pub struct Beside(ObjectSubclass<imp::Beside>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// A headline over all the width, what follows it, and something large at the end side: that gives way
/// before the headline has to break.
impl Beside {
    pub fn new() -> Beside {
        glib::Object::new()
    }

    pub fn put(&self, head: &impl IsA<gtk::Widget>, body: &impl IsA<gtk::Widget>, thing: &impl IsA<gtk::Widget>) {
        // (what stands beside is behind the words, should they meet)
        for w in [thing.upcast_ref::<gtk::Widget>(), head.upcast_ref(), body.upcast_ref()] {
            w.set_parent(self);
        }
        self.imp().kids.replace(Some([head.clone().upcast(), body.clone().upcast(), thing.clone().upcast()]));
    }
}

// ---------------------------------------------------------------------------------- the rooms

/// The size of a column or a row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Track {
    /// a share of what is left
    Fr(f64),
    Rem(f64),
    /// as high as what is in it (rows)
    Auto,
}

/// Where the rooms of a page are: a name in every cell, as in CSS's grid-template-areas.
pub struct Plan {
    pub cols: &'static [Track],
    pub rows: &'static [Track],
    pub map: &'static [&'static [&'static str]],
}

/// From..to with the gaps between.
fn extent(l: &[i32], at: &[usize; 2], gap: i32) -> i32 {
    l[at[0]..at[1]].iter().sum::<i32>() + gap * (at[1] - at[0]) as i32 - gap
}

/// `left` pixels among the free tracks by their weight, none below its least.
fn share(left: i32, tracks: &[Track], fixed: &[Option<i32>], least: &[i32]) -> Vec<i32> {
    let mut out: Vec<Option<i32>> = fixed.to_vec();
    let mut left = left;
    loop {
        let open: Vec<(usize, f64)> = tracks.iter().enumerate().filter(|(i, _)| out[*i].is_none()).map(|(i, t)| (i, if let Track::Fr(f) = t { *f } else { 1.0 })).collect();
        let sum: f64 = open.iter().map(|o| o.1).sum();
        let part = |f: f64| (f64::from(left.max(0)) * f / sum) as i32;
        if let Some((i, _)) = open.iter().find(|(i, f)| part(*f) < least[*i]) {
            out[*i] = Some(least[*i]);
            left -= least[*i];
            continue;
        }
        let mut rest = left.max(0);
        for (n, (i, f)) in open.iter().enumerate() {
            let v = if n + 1 == open.len() { rest } else { part(*f) };
            out[*i] = Some(v);
            rest -= v;
        }
        return out.into_iter().map(|v| v.unwrap_or(0)).collect();
    }
}

/// The map without the rooms that are not there: the room below takes the place, or the one above.
fn settle(map: &[&[&'static str]], there: &dyn Fn(&str) -> bool) -> Vec<Vec<&'static str>> {
    let mut m: Vec<Vec<&'static str>> = map.iter().map(|r| r.to_vec()).collect();
    for c in 0..m.first().map_or(0, Vec::len) {
        for r in (0..m.len()).rev().chain(0..m.len()) {
            if there(m[r][c]) {
                continue;
            }
            for n in [r.checked_add(1).filter(|n| *n < m.len()), r.checked_sub(1)].into_iter().flatten() {
                // (one that spans several columns would no longer be a rectangle)
                if there(m[n][c]) && m[n].iter().filter(|x| **x == m[n][c]).count() == 1 {
                    m[r][c] = m[n][c];
                    break;
                }
            }
        }
    }
    m
}

glib::wrapper! {
    pub struct Areas(ObjectSubclass<imp::Areas>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Plan {
    /// How wide the free columns are in a window of this width: the light falls on them.
    pub fn lit(&self, window: i32, gap: f64) -> i32 {
        let rooms: f64 = self.cols.iter().map(|t| if let Track::Rem(v) = t { v + gap } else { 0.0 }).sum();
        window - theme::rem(crate::rail::WIDTH + 2.0 * SIDE + rooms)
    }
}

/// The page's space at both sides (as in frame.css), and between its rooms.
const SIDE: f64 = 1.75;
pub const GAP: f64 = 1.1;

impl Areas {
    /// `pick`: the plan for a window of this width.
    pub fn new(gap: f64, pick: fn(Width) -> &'static Plan) -> Areas {
        let o: Areas = glib::Object::new();
        o.imp().gap.set(gap);
        o.imp().pick.set(pick);
        o
    }

    /// Another plan for the same rooms.
    pub fn arrange(&self, pick: fn(Width) -> &'static Plan) {
        // (which one it was cannot be told: functions have no lasting address)
        self.imp().pick.set(pick);
        self.queue_resize();
    }

    pub fn put(&self, name: &'static str, w: &impl IsA<gtk::Widget>) {
        w.as_ref().set_parent(self);
        self.imp().kids.borrow_mut().push((name, w.as_ref().clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Track::{Fr, Rem};

    #[test]
    fn free_tracks_share_what_is_left() {
        assert_eq!(share(300, &[Fr(1.0), Rem(1.0), Fr(2.0)], &[None, Some(50), None], &[0, 0, 0]), [100, 50, 200]);
        // one that needs more gets it, the others share the rest
        assert_eq!(share(300, &[Fr(1.0), Fr(1.0), Fr(1.0)], &[None; 3], &[200, 0, 0]), [200, 50, 50]);
        assert_eq!(share(-5, &[Fr(1.0)], &[None], &[40]), [40]);
    }

    #[test]
    fn a_missing_room_leaves_no_hole() {
        let map: &[&[&'static str]] = &[&["c", "m"], &["c", "s"], &["b", "h"]];
        let without = |gone: &'static str| settle(map, &move |n: &str| n != gone);
        assert_eq!(without("m"), [["c", "s"], ["c", "s"], ["b", "h"]]);
        assert_eq!(without("b"), [["c", "m"], ["c", "s"], ["c", "h"]]);
        assert_eq!(without("h"), [["c", "m"], ["c", "s"], ["b", "s"]]);
        // a room over the whole width does not grow into one column
        let wide: &[&[&'static str]] = &[&["c", "m", "e"], &["c", "s", "h"], &["b", "b", "b"]];
        assert_eq!(settle(wide, &|n: &str| n != "h"), [["c", "m", "e"], ["c", "s", "e"], ["b", "b", "b"]]);
    }

    #[test]
    fn a_gap_in_the_readings_stays_a_gap() {
        let p = pieces(&[(5.0, Some(1.0)), (4.0, Some(2.0)), (3.0, None), (2.0, Some(1.0)), (1.0, Some(1.0)), (0.0, Some(3.0))]);
        assert_eq!(p.iter().map(Vec::len).collect::<Vec<_>>(), [2, 3]);
    }
}
