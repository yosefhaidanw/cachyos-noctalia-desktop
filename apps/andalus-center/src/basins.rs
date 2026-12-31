//! One long pool of cut stone, divided into basins: each is as full as what it measures is in use, and
//! the per cent carved into the stone above it says the same. The light of the court falls across all of
//! it. A battery has a stone of its own: its water is what is left.
//!
//! The same water for every page: [`slab`], [`basin`] and [`graph`] draw into a snapshot at any place
//! and size (from 5 x 4 rem up); [`Slab`], [`Vessel`] and [`Graph`] are the widgets of them, and
//! [`two_minutes`] is the ready graph with its names and times.
//!
//! What it means: the level is the per cent in use, the number beside it says the same; a battery's is
//! what is left. Heat is never water. A graph is dry where nothing was measured, and has water under
//! its first curve only; a second one is a line.
//!
//! Everything is drawn from plain render nodes in the same order by day and by night, so that
//! `relight` can carry one into the other.
use crate::court::{curve, pieces, Wave};
use crate::i18n::tr;
use crate::theme;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use std::cell::{Cell, OnceCell, RefCell};
use std::time::{Duration, Instant};

/// Some readings take a moment (a load is the difference of two): water that is known this soon after
/// the first still comes in with it.
const COMING: Duration = Duration::from_secs(6);

/// The stone's colours; the water's and the letters' are the theme's.
struct Stone {
    /// the slab, from above to below, and its front edge
    top: &'static str,
    foot: &'static str,
    edge: &'static str,
    /// the wall inside a basin, in the shade and lower down
    deep: &'static str,
    wall: &'static str,
    /// where the light meets an edge
    glint: &'static str,
    /// how strong the beam is on the stone and in the basins, and the net of light in the water
    beam: [f32; 2],
    net: f64,
}

const DAY: Stone = Stone { top: "#f0dfca", foot: "#d9c2a9", edge: "#a58569", deep: "#8f7259", wall: "#c5aa91", glint: "rgba(255, 252, 244, 0.95)", beam: [0.42, 0.17], net: 0.42 };
const NIGHT: Stone = Stone { top: "#37475f", foot: "#232f44", edge: "#0b111b", deep: "#0a0f18", wall: "#1b2536", glint: "rgba(176, 202, 240, 0.34)", beam: [0.10, 0.09], net: 0.26 };
const EMBER: Stone = Stone { top: "#242428", foot: "#17171a", edge: "#000000", deep: "#050506", wall: "#101012", glint: "rgba(255, 255, 255, 0.20)", beam: [0.035, 0.03], net: 0.10 };
const PERIDOT: Stone = Stone { top: "#222521", foot: "#161815", edge: "#000000", deep: "#050605", wall: "#0f110e", glint: "rgba(255, 255, 255, 0.20)", beam: [0.035, 0.03], net: 0.10 };

/// What a basin says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Say {
    /// 0..1; none: it is dry (asleep, or no reading)
    pub level: Option<f64>,
    /// the same in letters ("82 %"), or a word where there is no number
    pub value: String,
    /// what one wants to know besides ("170 GB free")
    pub word: String,
    pub alarm: bool,
}

/// The measures of the stone, in rem.
const COPING: f32 = 0.62;
const BAR: f32 = 0.55;
const APART: f32 = 0.9;
/// room below for its front edge and its shadow
const FRONT: f32 = 0.42;
/// how far the light leans for every step down (as on the floor)
const LEAN: f32 = 0.46;
/// where the beam begins on the pool's upper edge, and how wide it is with the thin one beside it
const BEAM: (f32, f32) = (0.30, 0.40);
/// the part of that which is the wide one
const WIDE: f32 = 0.64;

struct Door {
    button: gtk::Button,
    words: gtk::Box,
    name: String,
    value: gtk::Label,
    word: gtk::Label,
    line: gtk::Box,
    say: RefCell<Say>,
    /// the level that is seen; it goes to the one that is said
    at: Cell<f64>,
    /// a stone of its own
    alone: bool,
}

thread_local! {
    /// when the water came in: once since the program began
    static RISEN: Cell<Option<Instant>> = const { Cell::new(None) };
    static NET: OnceCell<gdk::Texture> = const { OnceCell::new() };
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> graphene::Rect {
    graphene::Rect::new(x, y, w, h)
}

fn at(x: f32, y: f32) -> graphene::Point {
    graphene::Point::new(x, y)
}

fn white(a: f32) -> gdk::RGBA {
    gdk::RGBA::new(1.0, 1.0, 1.0, a)
}

/// A colour from above to below.
fn down(sn: &gtk::Snapshot, r: &graphene::Rect, stops: &[(f32, gdk::RGBA)]) {
    let stops: Vec<_> = stops.iter().map(|(o, c)| gsk::ColorStop::new(*o, *c)).collect();
    sn.append_linear_gradient(r, &at(0.0, r.y()), &at(0.0, r.y() + r.height()), &stops);
}

/// One rem in pixels.
fn unit() -> f32 {
    16.0 * theme::u() as f32
}

fn chance(i: i32, j: i32, salt: f64) -> f64 {
    ((f64::from(i) * 127.1 + f64::from(j) * 311.7 + salt * 74.7).sin() * 43758.5453).rem_euclid(1.0)
}

/// The net of light that sun and small waves throw into water: bright where the cells of an uneven
/// grid meet, weaker with the depth. White, and as strong as its alpha.
fn net() -> gdk::Texture {
    const W: i32 = 960;
    const H: i32 = 96;
    const CELL: f64 = 34.0;
    let mut px = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        let depth = f64::from(y) / f64::from(H);
        for x in 0..W {
            let (fx, fy) = (f64::from(x), f64::from(y));
            // the cells are wider than high, and bent
            let u = (fx + 7.0 * (fy / 9.0 + fx / 41.0).sin() + 3.0 * (fy / 4.7 - fx / 19.0).sin()) / CELL;
            let v = (fy + 4.0 * (fx / 15.0).sin() + 2.0 * (fx / 6.3 + fy / 8.0).sin()) / (CELL * 0.42);
            let (ci, cj) = (u.floor() as i32, v.floor() as i32);
            let (mut a, mut b) = (9.0f64, 9.0f64);
            for j in cj - 1..=cj + 1 {
                for i in ci - 1..=ci + 1 {
                    let d = (u - f64::from(i) - chance(i, j, 1.0)).hypot(v - f64::from(j) - chance(i, j, 2.0));
                    if d < a {
                        (a, b) = (d, a);
                    } else if d < b {
                        b = d;
                    }
                }
            }
            // a soft edge with a bright middle, as light through waves has
            let line = 0.55 * (-(b - a) * 3.6).exp() + 0.45 * (-(b - a) * 11.0).exp();
            let patch = 0.55 + 0.45 * (fx / 61.0 + fy / 30.0).sin() * (fx / 23.0 + 1.0).sin();
            let l = (line * patch * (1.0 - depth).powf(2.2)).clamp(0.0, 1.0);
            px.extend([(l * 255.0).round() as u8; 4]);
        }
    }
    gdk::MemoryTexture::new(W, H, gdk::MemoryFormat::R8g8b8a8Premultiplied, &glib::Bytes::from_owned(px), W as usize * 4).upcast()
}

/// From where to where something is.
type Span = (f32, f32);

/// Where the basins stand (their numbers and spans, from where reading starts), and each stone's span.
/// `seen`: the number of each basin that is there, and whether it stands alone.
fn columns(w: f32, r: f32, seen: &[(usize, bool)]) -> (Vec<(usize, Span)>, Vec<Span>) {
    if seen.is_empty() {
        return (vec![], vec![]);
    }
    let gaps = seen.windows(2).filter(|p| p[0].1 != p[1].1).count() as f32;
    let stone = (seen.len() as f32 - 1.0 - gaps) * BAR + (gaps + 1.0) * 2.0 * COPING + gaps * APART;
    let each = (w - stone * r) / seen.len() as f32;
    let (mut cols, mut stones) = (vec![], vec![]);
    let (mut x, mut from) = (COPING * r, 0.0);
    for (n, (i, alone)) in seen.iter().enumerate() {
        cols.push((*i, (x, each)));
        x += each;
        match seen.get(n + 1) {
            Some((_, a)) if a == alone => x += BAR * r,
            next => {
                x += COPING * r;
                stones.push((from, x - from));
                if next.is_some() {
                    from = x + APART * r;
                    x = from + COPING * r;
                }
            }
        }
    }
    (cols, stones)
}

/// The court's light: one beam over a whole stone, whatever is carved into it. The slab and all its
/// basins get the same one.
#[derive(Debug, Clone, Copy)]
pub struct Beam {
    x: f32,
    y: f32,
    wide: f32,
    rtl: bool,
}

impl Beam {
    /// Over this stone (or over a lone basin); it comes from the side where reading starts.
    pub fn over(r: &graphene::Rect) -> Beam {
        Beam { x: r.x(), y: r.y(), wide: r.width(), rtl: gtk::Widget::default_direction() == gtk::TextDirection::Rtl }
    }

    fn cast(&self, sn: &gtk::Snapshot, r: &graphene::Rect, a: f32) {
        let (x0, wide) = (self.wide * BEAM.0, self.wide * BEAM.1);
        // measured across the light, not along the ground: the beam leans
        let n = 1.0 + LEAN * LEAN;
        let p = |x: f32, y: f32| at(self.x + if self.rtl { self.wide - x } else { x }, self.y + y);
        let stops = [(0.0, 0.0), (0.05, 1.0), (WIDE - 0.05, 0.8), (WIDE, 0.0), (0.76, 0.0), (0.80, 0.55), (0.90, 0.5), (0.94, 0.0), (1.0, 0.0)].map(|(o, s)| gsk::ColorStop::new(o, white(a * s)));
        sn.append_linear_gradient(r, &p(x0, 0.0), &p(x0 + wide / n, -wide * LEAN / n), &stops);
    }
}

/// The water of one basin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Fill {
    /// 0..1
    pub level: f64,
    /// how far it still is from where it goes, 0..1: so high are its waves
    pub away: f64,
    /// seconds, for the waves
    pub time: f64,
    pub alarm: bool,
}

fn stone() -> &'static Stone {
    theme::look().of([&DAY, &NIGHT, &EMBER, &PERIDOT])
}

/// A raised stone; its front edge is within `r`, the lowest [`FRONT`] rem.
///
/// ```ignore
/// let r = graphene::Rect::new(0.0, 0.0, w, h);
/// basins::slab(sn, &r, &Beam::over(&r));
/// ```
pub fn slab(sn: &gtk::Snapshot, b: &graphene::Rect, beam: &Beam) {
    let (r, k) = (unit(), stone());
    let front = FRONT * r;
    let body = gsk::RoundedRect::from_rect(rect(b.x(), b.y(), b.width(), b.height() - front), 0.7 * r * theme::look().corner() as f32);
    let edge = gsk::RoundedRect::from_rect(rect(b.x(), b.y() + front * 0.6, b.width(), b.height() - front), 0.7 * r * theme::look().corner() as f32);
    sn.append_outset_shadow(&edge, &theme::rgba(theme::now().dim), 0.0, 0.45 * r, -0.25 * r, 1.3 * r);
    sn.push_rounded_clip(&edge);
    sn.append_color(&theme::rgba(k.edge), edge.bounds());
    sn.pop();
    sn.push_rounded_clip(&body);
    down(sn, body.bounds(), &[(0.0, theme::rgba(k.top)), (1.0, theme::rgba(k.foot))]);
    beam.cast(sn, body.bounds(), k.beam[0]);
    sn.pop();
    sn.append_inset_shadow(&body, &theme::rgba(k.glint), 0.0, (0.09 * r).max(1.0), 0.0, 0.0);
}

/// A carved basin and what stands in it; none: it is dry. `hover`: the pointer is on it.
///
/// ```ignore
/// let r = graphene::Rect::new(0.0, 0.0, w, h);
/// basins::basin(sn, &r, Some(Fill { level: 0.42, ..Fill::default() }), false, &Beam::over(&r));
/// ```
pub fn basin(sn: &gtk::Snapshot, b: &graphene::Rect, fill: Option<Fill>, hover: bool, beam: &Beam) {
    carved(sn, b, hover, beam, |sn| {
        if let Some(f) = fill {
            water(sn, b, f, beam);
        }
    });
}

/// The same basin over time, `span` seconds of it, now at its right end: water stands under the first
/// line (as [`Wave`]: seconds ago and 0..1, oldest first), the second is a line. Dry where there is no
/// reading. Time runs from left to right in every language.
///
/// ```ignore
/// let r = graphene::Rect::new(0.0, 0.0, w, h);
/// basins::graph(sn, &r, &[perf::waves(&v.cpu.loads)], court::SPAN, false, &Beam::over(&r));
/// ```
pub fn graph(sn: &gtk::Snapshot, b: &graphene::Rect, lines: &[Wave], span: f64, alarm: bool, beam: &Beam) {
    let (r, t) = (unit(), theme::now());
    let foot = b.y() + b.height();
    let points = |part: &[(f64, f64)]| -> Vec<(f32, f32)> { part.iter().map(|(ago, v)| (b.x() + b.width() * (1.0 - (ago / span) as f32), foot - (*v as f32 * b.height()).clamp(0.12 * r, (b.height() - 0.2 * r).max(0.12 * r)))).collect() };
    let thick = (0.13 * r).max(1.5);
    let stroke = |w: f32| {
        let s = gsk::Stroke::new(w);
        s.set_line_join(gsk::LineJoin::Round);
        s
    };
    carved(sn, b, false, beam, |sn| {
        for part in lines.first().into_iter().flat_map(|l| pieces(l)) {
            let pts = points(&part);
            // (where it stands most of the time: one peak must not make all the rest look deep)
            let top = pts.iter().map(|p| p.1).sum::<f32>() / pts.len() as f32;
            sn.push_fill(&curve(&pts, Some(foot)), gsk::FillRule::Winding);
            // (what rises above that has the colour of the surface)
            sn.append_color(&theme::rgba(t.water0), &rect(b.x(), b.y(), b.width(), top - b.y() + 1.0));
            depth(sn, b, top, beam);
            sn.pop();
            sn.append_stroke(&curve(&pts, None), &stroke(thick), &theme::rgba(if alarm { t.hot } else { t.line }));
        }
        for part in lines.get(1).into_iter().flat_map(|l| pieces(l)) {
            let path = curve(&points(&part), None);
            // (dark around it: it crosses light stone and dark water)
            sn.append_stroke(&path, &stroke(thick * 2.2), &theme::rgba(t.water2).with_alpha(0.55));
            sn.append_stroke(&path, &stroke(thick), &theme::rgba(t.line2));
        }
    });
}

/// The hollow in the stone, with what `inside` draws between its wall and its shade.
fn carved(sn: &gtk::Snapshot, b: &graphene::Rect, hover: bool, beam: &Beam, inside: impl FnOnce(&gtk::Snapshot)) {
    let (r, t, k) = (unit(), theme::now(), stone());
    let round = gsk::RoundedRect::from_rect(*b, 0.34 * r * theme::look().corner() as f32);
    // its lower edge catches the light
    sn.append_outset_shadow(&round, &theme::rgba(k.glint), 0.0, (0.1 * r).max(1.0), 0.0, 0.0);
    sn.push_rounded_clip(&round);
    down(sn, b, &[(0.0, theme::rgba(k.deep)), (0.55, theme::rgba(k.wall)), (1.0, theme::rgba(k.wall))]);
    // the courses of the wall: a quarter each, so that a level can be read
    for i in 1..4 {
        let y = (b.y() + b.height() * i as f32 / 4.0).round();
        sn.append_color(&theme::rgba(t.dim2), &rect(b.x(), y, b.width(), 1.0));
        sn.append_color(&theme::rgba(k.glint).with_alpha(0.16), &rect(b.x(), y + 1.0, b.width(), 1.0));
    }
    inside(sn);
    // light crosses the wall and the water alike
    beam.cast(sn, b, k.beam[1]);
    if hover {
        sn.append_color(&white(0.07), b);
    }
    sn.pop();
    sn.append_inset_shadow(&round, &theme::rgba(t.dim), 0.0, 0.34 * r, 0.0, 0.8 * r);
    sn.append_inset_shadow(&round, &theme::rgba(t.dim2), 0.0, 0.0, 1.0, 0.0);
}

/// The depth of the water below `top`, and the net of light in it: one net for the whole stone.
fn depth(sn: &gtk::Snapshot, b: &graphene::Rect, top: f32, beam: &Beam) {
    let (r, t) = (unit(), theme::now());
    let [w0, w1, w2] = [t.water0, t.water1, t.water2].map(theme::rgba);
    down(sn, &rect(b.x(), top, b.width(), (b.y() + b.height() - top).max(5.0 * r)), &[(0.0, w0), (0.5, w1), (1.0, w2)]);
    let net = NET.with(|n| n.get_or_init(net).clone());
    sn.push_opacity(stone().net);
    // (never drawn out of shape by a narrow stone: it is at least so wide)
    let wide = beam.wide.max(30.0 * r);
    sn.append_scaled_texture(&net, gsk::ScalingFilter::Linear, &rect(beam.x, top, wide, 5.2 * r));
    sn.pop();
}

fn water(sn: &gtk::Snapshot, b: &graphene::Rect, f: Fill, beam: &Beam) {
    let (r, t, k) = (unit(), theme::now(), stone());
    let (x, w, h) = (b.x(), b.width(), b.height());
    // still water lies on whole pixels
    let top = b.y() + h - (h * f.level.clamp(0.0, 1.0) as f32).clamp(0.2 * r, (h - 0.45 * r).max(0.2 * r));
    let top = if f.away > 0.0 { top } else { top.round() };
    let line = theme::rgba(if f.alarm { t.hot } else { t.line });
    let w0 = theme::rgba(t.water0);
    // the surface, seen a little from above: farther away it is paler
    let far = rect(x, top - 0.42 * r, w, 0.42 * r);
    down(sn, &far, &[(0.0, w0.with_alpha(0.55)), (1.0, w0)]);
    down(sn, &far, &[(0.0, line.with_alpha(0.16)), (1.0, line.with_alpha(0.5))]);
    depth(sn, b, top, beam);
    let thick = (0.13 * r).max(1.5);
    let high = (f.away as f32 * h * 0.22).min(0.16 * r);
    if high > 0.3 {
        let p = gsk::PathBuilder::new();
        for i in 0..=40 {
            let along = i as f32 / 40.0;
            let y = top + high * crate::swell::wave(f64::from(along), f.time) as f32;
            if i == 0 { p.move_to(x, y) } else { p.line_to(x + along * w, y) }
        }
        sn.append_stroke(&p.to_path(), &gsk::Stroke::new(thick), &line);
    } else {
        sn.append_color(&line, &rect(x, top - thick / 2.0, w, thick));
    }
    // where the beam meets the surface, it glitters
    let (from, long) = (beam.wide * BEAM.0 + LEAN * (top - beam.y), beam.wide * BEAM.1 * WIDE);
    let from = beam.x + if beam.rtl { beam.wide - from - long } else { from };
    let stops = [(0.0, 0.0), (0.25, 1.0), (0.75, 1.0), (1.0, 0.0)].map(|(o, s)| gsk::ColorStop::new(o, white(k.beam[1] * 3.4 * s)));
    sn.append_linear_gradient(&rect(x, top - 0.2 * r, w, 0.3 * r), &at(from, 0.0), &at(from + long, 0.0), &stops);
}

/// One step of water on its way from `at` to `to`; the same as `to`: it is there.
fn step(at: f64, to: f64, dt: f64) -> f64 {
    let next = to + (at - to) * (-4.6 * dt).exp();
    if (next - to).abs() < 0.002 { to } else { next }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Basins {
        pub(super) doors: RefCell<Vec<Door>>,
        ticking: Cell<bool>,
        last: Cell<i64>,
        time: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Basins {
        const NAME: &'static str = "AndalusBasins";
        type Type = super::Basins;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("basins");
        }
    }

    impl ObjectImpl for Basins {
        fn dispose(&self) {
            for d in self.doors.take() {
                d.button.unparent();
            }
        }
    }

    impl Basins {
        fn rtl(&self) -> bool {
            self.obj().direction() == gtk::TextDirection::Rtl
        }

        /// As [`columns`], from the left.
        fn places(&self, w: f32) -> (Vec<(usize, Span)>, Vec<Span>) {
            let seen: Vec<(usize, bool)> = self.doors.borrow().iter().enumerate().filter(|(_, d)| d.button.get_visible()).map(|(i, d)| (i, d.alone)).collect();
            let (mut cols, mut stones) = columns(w, unit(), &seen);
            if self.rtl() {
                for s in cols.iter_mut().map(|c| &mut c.1).chain(&mut stones) {
                    s.0 = w - s.0 - s.1;
                }
            }
            (cols, stones)
        }

        fn words_high(&self) -> i32 {
            self.doors.borrow().iter().filter(|d| d.button.get_visible()).map(|d| d.words.measure(gtk::Orientation::Vertical, -1).1).max().unwrap_or(0)
        }

        /// Let the water go to its levels.
        pub(super) fn flow(&self) {
            let far = self.doors.borrow().iter().any(|d| d.say.borrow().level.is_some_and(|l| l != d.at.get()));
            if !far || self.ticking.replace(true) {
                return;
            }
            self.last.set(0);
            self.obj().add_tick_callback(|o, clock| {
                let i = o.imp();
                let now = clock.frame_time();
                let was = i.last.replace(now);
                let dt = if was == 0 { 0.0 } else { ((now - was) as f64 / 1e6).min(0.034) };
                i.time.set(i.time.get() + dt);
                let on = crate::sky::moves(o);
                let mut far = false;
                for d in i.doors.borrow().iter() {
                    let Some(to) = d.say.borrow().level else { continue };
                    d.at.set(if on { step(d.at.get(), to, dt) } else { to });
                    far |= d.at.get() != to;
                }
                o.queue_draw();
                if far {
                    return glib::ControlFlow::Continue;
                }
                i.ticking.set(false);
                glib::ControlFlow::Break
            });
        }
    }

    impl WidgetImpl for Basins {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                let n = self.doors.borrow().iter().filter(|d| d.button.get_visible()).count() as i32;
                return (theme::rem(5.0) * n, theme::rem(13.0) * n, -1, -1);
            }
            let stone = self.words_high() + theme::rem(f64::from(COPING + FRONT));
            (stone + theme::rem(2.6), stone + theme::rem(7.0), -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let (cols, _) = self.places(w as f32);
            let doors = self.doors.borrow();
            for (i, (x, cw)) in cols {
                let b = &doors[i].button;
                let _ = (b.measure(gtk::Orientation::Horizontal, -1), b.measure(gtk::Orientation::Vertical, -1));
                b.size_allocate(&gtk::Allocation::new(x.round() as i32, 0, cw.round() as i32, h - ((FRONT + COPING) * unit()) as i32), -1);
            }
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let (w, h) = (self.obj().width() as f32, self.obj().height() as f32);
            // one light over all the stones
            let beam = Beam::over(&rect(0.0, 0.0, w, h));
            let (cols, slabs) = self.places(w);
            for (x, wide) in slabs {
                slab(sn, &rect(x, 0.0, wide, h), &beam);
            }
            let top = self.words_high() as f32;
            let deep = (h - (FRONT + COPING) * unit() - top).round();
            if deep > 2.0 {
                let doors = self.doors.borrow();
                for (i, (x, cw)) in cols {
                    let (d, say) = (&doors[i], doors[i].say.borrow());
                    let fill = say.level.map(|to| Fill { level: d.at.get(), away: (to - d.at.get()).abs(), time: self.time.get(), alarm: say.alarm });
                    basin(sn, &rect(x.round(), top, cw.round(), deep), fill, d.button.state_flags().contains(gtk::StateFlags::PRELIGHT), &beam);
                }
            }
            self.parent_snapshot(sn);
        }
    }

    #[derive(Default)]
    pub struct Slab;

    #[glib::object_subclass]
    impl ObjectSubclass for Slab {
        const NAME: &'static str = "AndalusSlab";
        type Type = super::Slab;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("slab");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Slab {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Slab {
        fn snapshot(&self, sn: &gtk::Snapshot) {
            let r = rect(0.0, 0.0, self.obj().width() as f32, self.obj().height() as f32);
            slab(sn, &r, &Beam::over(&r));
            self.parent_snapshot(sn);
        }
    }

    #[derive(Default)]
    pub struct Vessel {
        /// its least size (rem), where it stands in a row
        pub(super) least: Cell<Option<(f64, f64)>>,
        pub(super) level: Cell<Option<f64>>,
        pub(super) alarm: Cell<bool>,
        pub(super) at: Cell<f64>,
        time: Cell<f64>,
        last: Cell<i64>,
        ticking: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Vessel {
        const NAME: &'static str = "AndalusVessel";
        type Type = super::Vessel;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("vessel");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Vessel {}

    impl Vessel {
        pub(super) fn flow(&self) {
            if self.level.get().is_none_or(|l| l == self.at.get()) || self.ticking.replace(true) {
                return;
            }
            self.last.set(0);
            self.obj().add_tick_callback(|o, clock| {
                let i = o.imp();
                let now = clock.frame_time();
                let was = i.last.replace(now);
                let dt = if was == 0 { 0.0 } else { ((now - was) as f64 / 1e6).min(0.034) };
                i.time.set(i.time.get() + dt);
                let to = i.level.get().unwrap_or(i.at.get());
                i.at.set(if crate::sky::moves(o) { step(i.at.get(), to, dt) } else { to });
                o.queue_draw();
                if i.at.get() != to {
                    return glib::ControlFlow::Continue;
                }
                i.ticking.set(false);
                glib::ControlFlow::Break
            });
        }
    }

    impl WidgetImpl for Vessel {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let (w, h) = self.least.get().unwrap_or((5.0, 4.0));
            let n = theme::rem(if o == gtk::Orientation::Horizontal { w } else { h });
            (n, n, -1, -1)
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let r = rect(0.0, 0.0, self.obj().width() as f32, self.obj().height() as f32);
            let fill = self.level.get().map(|to| Fill { level: self.at.get(), away: (to - self.at.get()).abs(), time: self.time.get(), alarm: self.alarm.get() });
            basin(sn, &r, fill, false, &Beam::over(&r));
        }
    }

    #[derive(Default)]
    pub struct Graph {
        pub(super) lines: RefCell<Vec<Wave>>,
        pub(super) span: Cell<f64>,
        pub(super) alarm: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Graph {
        const NAME: &'static str = "AndalusGraph";
        type Type = super::Graph;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("graph");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Graph {}

    impl WidgetImpl for Graph {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let n = theme::rem(if o == gtk::Orientation::Horizontal { 5.0 } else { 4.0 });
            (n, n, -1, -1)
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let r = rect(0.0, 0.0, self.obj().width() as f32, self.obj().height() as f32);
            graph(sn, &r, &self.lines.borrow(), self.span.get(), self.alarm.get(), &Beam::over(&r));
        }
    }
}

glib::wrapper! {
    /// A raised stone around one child (which keeps its distance by the class `slab-in`).
    pub struct Slab(ObjectSubclass<imp::Slab>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Slab {
    pub fn new(child: &impl IsA<gtk::Widget>) -> Slab {
        let o: Slab = glib::Object::new();
        child.add_css_class("slab-in");
        child.set_parent(&o);
        o
    }
}

glib::wrapper! {
    /// One basin with nothing written on it, for a room that says the number itself.
    pub struct Vessel(ObjectSubclass<imp::Vessel>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Vessel {
    pub fn new(name: &str) -> Vessel {
        let o: Vessel = glib::Object::new();
        o.update_property(&[gtk::accessible::Property::Label(name)]);
        o
    }

    /// At least so large (rem), else 5 by 4.
    pub fn least(&self, w: f64, h: f64) {
        if self.imp().least.replace(Some((w, h))) != Some((w, h)) {
            self.queue_resize();
        }
    }

    /// How full, 0..1; none: dry. The first level is there at once, a later one flows.
    pub fn set(&self, level: Option<f64>, alarm: bool) {
        let i = self.imp();
        let was = i.level.replace(level.map(|l| l.clamp(0.0, 1.0)));
        if let Some(l) = i.level.get().filter(|_| was.is_none() || !self.is_mapped()) {
            i.at.set(l);
        }
        i.alarm.set(alarm);
        i.flow();
        self.queue_draw();
    }
}

glib::wrapper! {
    /// The basin over time with nothing written on it.
    pub struct Graph(ObjectSubclass<imp::Graph>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Graph {
    /// `span`: the seconds it shows.
    pub fn new(name: &str, span: f64) -> Graph {
        let o: Graph = glib::Object::new();
        o.imp().span.set(span.max(1.0));
        o.update_property(&[gtk::accessible::Property::Label(name)]);
        o
    }

    /// The seconds the whole width stands for.
    pub fn set_span(&self, seconds: f64) {
        self.imp().span.set(seconds.max(1.0));
    }

    /// One line or two, each as (seconds ago, 0..1), oldest first.
    pub fn set(&self, lines: Vec<Wave>, alarm: bool) {
        self.imp().lines.replace(lines);
        self.imp().alarm.set(alarm);
        self.queue_draw();
    }
}

/// The last two minutes in a stone: the names of its lines above (the first is the water), the graph,
/// and the times below. `name`: for a screen reader; the page shows it as its heading.
pub fn two_minutes(name: &str, lines: &[&str]) -> (Slab, Graph) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let keys = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    keys.add_css_class("graph-keys");
    for (i, n) in lines.iter().enumerate() {
        let k = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let mark = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        mark.add_css_class(if i == 0 { "key-water" } else { "key-line" });
        mark.set_valign(gtk::Align::Center);
        k.append(&mark);
        k.append(&gtk::Label::new(Some(n)));
        keys.append(&k);
    }
    b.append(&keys);
    let g = Graph::new(name, crate::court::SPAN);
    g.set_vexpand(true);
    b.append(&g);
    // time runs from left to right in both languages
    let times = gtk::CenterBox::new();
    times.set_direction(gtk::TextDirection::Ltr);
    times.add_css_class("graph-times");
    times.set_start_widget(Some(&gtk::Label::new(Some(tr("part.two_min")))));
    times.set_end_widget(Some(&gtk::Label::new(Some(tr("part.now")))));
    b.append(&times);
    (Slab::new(&b), g)
}

glib::wrapper! {
    pub struct Basins(ObjectSubclass<imp::Basins>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Basins {
    pub fn new() -> Basins {
        let o: Basins = glib::Object::new();
        let me = o.downgrade();
        theme::follow(&o, move |_| {
            if let Some(o) = me.upgrade() {
                o.arrange();
            }
        });
        o
    }

    /// One basin more, at the end; a press opens what it measures. `alone`: in a stone of its own.
    pub fn add(&self, name: &str, alone: bool, open: impl Fn() + 'static) {
        let one = |c: &str, text: &str| {
            let l = gtk::Label::new(Some(text));
            l.add_css_class(c);
            l.set_xalign(0.0);
            l
        };
        let (title, value, word) = (one("basin-name", name), one("basin-n", ""), one("basin-word", ""));
        for l in [&title, &word] {
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        }
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        for l in [&value, &word] {
            l.set_valign(gtk::Align::Baseline);
            line.append(l);
        }
        let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
        words.add_css_class("basin-words");
        words.set_valign(gtk::Align::Start);
        words.append(&title);
        words.append(&line);
        line.set_baseline_position(gtk::BaselinePosition::Bottom);
        let button = gtk::Button::builder().child(&words).build();
        button.add_css_class("basin-door");
        button.connect_clicked(move |_| open());
        let o = self.downgrade();
        button.connect_state_flags_changed(move |_, _| {
            if let Some(o) = o.upgrade() {
                o.queue_draw();
            }
        });
        button.set_parent(self);
        self.imp().doors.borrow_mut().push(Door { button, words, name: name.into(), value, word, line, say: RefCell::default(), at: Cell::new(0.0), alone });
    }

    /// What each says now, in the order they were added; none: that basin is not there.
    pub fn set(&self, says: Vec<Option<Say>>) {
        let moves = self.is_mapped() && crate::sky::moves(self);
        let first = moves && RISEN.get().is_none_or(|t| t.elapsed() < COMING);
        for (d, s) in self.imp().doors.borrow().iter().zip(says) {
            d.button.set_visible(s.is_some());
            let Some(s) = s else { continue };
            if *d.say.borrow() == s {
                continue;
            }
            d.value.set_text(&s.value);
            d.word.set_text(&s.word);
            d.word.set_tooltip_text(Some(&s.word));
            if s.level.is_none() { d.value.add_css_class("dry") } else { d.value.remove_css_class("dry") }
            if s.alarm { d.button.add_css_class("alarm") } else { d.button.remove_css_class("alarm") }
            let all = [d.name.as_str(), &s.value, &s.word].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
            d.button.update_property(&[gtk::accessible::Property::Label(&all)]);
            // it comes in once; what is read for the first time later is there at once
            let dry = d.say.borrow().level.is_none();
            if let Some(l) = s.level.filter(|_| !moves || (dry && !first)) {
                d.at.set(l);
            }
            d.say.replace(s);
        }
        if moves && RISEN.get().is_none() && self.imp().doors.borrow().iter().any(|d| d.say.borrow().level.is_some()) {
            RISEN.set(Some(Instant::now()));
        }
        self.arrange();
        self.imp().flow();
        self.queue_draw();
    }

    /// Where the basins are narrow, what stands beside the number goes under it, in all of them.
    fn arrange(&self) {
        let doors = self.imp().doors.borrow();
        let n = doors.iter().filter(|d| d.button.get_visible()).count();
        let narrow = n > 4 || theme::width() == theme::Width::Wide;
        for d in doors.iter() {
            d.line.set_orientation(if narrow { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_basins_fill_the_stone_and_a_battery_stands_apart() {
        let end = |s: Span| s.0 + s.1;
        for seen in [vec![(0, false)], vec![(0, false), (1, false), (2, false), (3, false)], vec![(0, true), (1, false), (3, false)]] {
            let (cols, stones) = columns(800.0, 16.0, &seen);
            assert_eq!(cols.iter().map(|c| c.0).collect::<Vec<_>>(), seen.iter().map(|s| s.0).collect::<Vec<_>>());
            assert_eq!(stones.len(), if seen[0].1 { 2 } else { 1 });
            assert!((end(stones[stones.len() - 1]) - 800.0).abs() < 0.01);
            assert!((end(cols[cols.len() - 1].1) - (800.0 - COPING * 16.0)).abs() < 0.01);
            assert!(cols.windows(2).all(|p| p[1].1 .0 > end(p[0].1)));
            // each basin stands within a stone
            assert!(cols.iter().all(|c| stones.iter().any(|s| c.1 .0 > s.0 && end(c.1) < end(*s))));
        }
        assert!(columns(800.0, 16.0, &[]).0.is_empty());
    }

    #[test]
    fn water_goes_to_its_level_and_stays_there() {
        let (mut at, mut n) = (0.1, 0);
        while at != 0.6 {
            let next = step(at, 0.6, 0.016);
            assert!(next > at && next <= 0.6);
            (at, n) = (next, n + 1);
            assert!(n < 200, "it never comes to rest");
        }
        assert_eq!(step(0.6, 0.6, 0.016), 0.6);
    }

    #[test]
    fn its_colours_can_be_read() {
        for s in [&DAY, &NIGHT] {
            for c in [s.top, s.foot, s.edge, s.deep, s.wall, s.glint] {
                assert!(gdk::RGBA::parse(c).is_ok(), "{c}");
            }
        }
    }
}
