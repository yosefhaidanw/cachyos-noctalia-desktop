//! The day on the night light's page: the sky from noon to noon, how the sun stands in it now, and
//! the hours in which the screen is warm, as light. The night is in the middle and whole. It is a
//! measured picture: the sun's way comes from the city's sunrise and sunset.
use super::canvas::{mix, Canvas, Glide};
use crate::i18n::{is_arabic, tr, trf};
use crate::pic::Scene;
use crate::theme::{Look, rem, rgba};
use adw::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const DAY: f64 = 1440.0;
const NOON: f64 = 720.0;
/// The left edge: noon, so that the night is whole.
const START: f64 = NOON;
/// How far a warm evening takes to come and to go in the picture (minutes).
const SOFT: f64 = 70.0;
/// Without a city: a day like in spring.
const USUAL: (f64, f64) = (360.0, 1080.0);

/// The hours the screen is warm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Warm {
    /// it is off; these would be the hours
    Would(f64, f64),
    /// from, to (minutes of the day)
    From(f64, f64),
    AllDay,
}

/// All it needs to know. Minutes of the local day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Today {
    /// sunrise and sunset; None: no city, or the sun does not do both today
    pub sun: Option<(f64, f64)>,
    pub warm: Warm,
    pub kelvin: f64,
    pub now: f64,
}

/// What is painted, all as numbers, so that it can glide.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shown {
    up: f64,
    down: f64,
    from: f64,
    long: f64,
    /// how much of the warmth is there: 0 off, 1 on
    lit: f64,
    kelvin: f64,
    now: f64,
}

impl Shown {
    fn of(t: &Today) -> Shown {
        let (up, down) = t.sun.unwrap_or(USUAL);
        let long = |a: f64, b: f64| if a == b { DAY } else { (b - a).rem_euclid(DAY) };
        let (from, long, lit) = match t.warm {
            Warm::Would(a, b) => (a, long(a, b), 0.0),
            Warm::From(a, b) => (a, long(a, b), 1.0),
            Warm::AllDay => (NOON, DAY, 1.0),
        };
        Shown { up, down, from, long, lit, kelvin: t.kelvin, now: t.now }
    }

    /// The light spreads from where the evening begins, and goes back there.
    fn between(a: &Shown, b: &Shown, t: f64) -> Shown {
        let m = |f: fn(&Shown) -> f64| mix(f(a), f(b), t);
        let (from, long) = match (a.lit > 0.0, b.lit > 0.0) {
            (false, true) => (b.from, b.long * t),
            (true, false) => (a.from, a.long * (1.0 - t)),
            _ => (a.from + turn(b.from - a.from) * t, m(|s| s.long)),
        };
        Shown { up: m(|s| s.up), down: m(|s| s.down), from, long, lit: if a.lit != b.lit { 1.0 } else { b.lit }, kelvin: m(|s| s.kelvin), now: a.now + turn(b.now - a.now) * t }
    }

    /// How high the sun is at `m`: 0 on the horizon, below 0 under it. Highest at noon, and higher
    /// where the day is long.
    fn height(&self, m: f64) -> f64 {
        let half = (self.down - self.up).rem_euclid(DAY) / 2.0;
        let noon = self.up + half;
        let angle = |x: f64| (x / DAY * std::f64::consts::TAU).cos();
        (angle(m - noon) - angle(half)) / 2.0
    }

    /// How warm the screen is at `m`, 0 to 1.
    fn warmth(&self, m: f64) -> f64 {
        if self.long >= DAY - 0.5 {
            return self.lit;
        }
        let into = (m - self.from).rem_euclid(DAY);
        let soft = SOFT.min(self.long / 2.0).max(1.0);
        let edge = if into <= self.long { (into / soft).min((self.long - into) / soft) } else { 0.0 };
        self.lit * smooth(edge)
    }
}

/// The shorter way round the clock.
fn turn(d: f64) -> f64 {
    (d + DAY / 2.0).rem_euclid(DAY) - DAY / 2.0
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where a minute of the day is on the width, 0 to 1. In Arabic the day runs the other way.
fn place(m: f64, arabic: bool) -> f64 {
    let t = (m - START).rem_euclid(DAY) / DAY;
    if arabic { 1.0 - t } else { t }
}

struct Sky {
    day: gdk::RGBA,
    dusk: gdk::RGBA,
    night: gdk::RGBA,
    ground: [&'static str; 2],
    path: &'static str,
}

fn sky(look: Look) -> Sky {
    if look == Look::Peridot {
        Sky { day: rgba("#52574e"), dusk: rgba("#2a3517"), night: rgba("#0b0c0a"), ground: ["#181a17", "#0f110e"], path: "rgba(242,244,239,.38)" }
    } else if look == Look::Ember {
        Sky { day: rgba("#55535a"), dusk: rgba("#3a2124"), night: rgba("#0c0c0e"), ground: ["#19191c", "#101012"], path: "rgba(244,242,241,.38)" }
    } else if look == Look::Night {
        Sky { day: rgba("#5f8794"), dusk: rgba("#5a5f7c"), night: rgba("#141f33"), ground: ["#1b2f39", "#122029"], path: "rgba(239,226,207,.34)" }
    } else {
        Sky { day: rgba("#cfe0dc"), dusk: rgba("#a9b3c4"), night: rgba("#3d5570"), ground: ["#6f9390", "#466968"], path: "rgba(255,250,240,.55)" }
    }
}

fn blend(a: &gdk::RGBA, b: &gdk::RGBA, t: f64) -> gdk::RGBA {
    let m = |x: f32, y: f32| x + (y - x) * t as f32;
    gdk::RGBA::new(m(a.red(), b.red()), m(a.green(), b.green()), m(a.blue(), b.blue()), m(a.alpha(), b.alpha()))
}

/// The colour warm hours have: pale at a light setting, deep orange at a strong one.
fn glow(kelvin: f64) -> gdk::RGBA {
    let t = ((6500.0 - kelvin) / 4500.0).clamp(0.0, 1.0);
    blend(&rgba("#f6e6cc"), &rgba("#ee8f3c"), t.sqrt())
}

fn paint(sn: &gtk::Snapshot, of: &gtk::Widget, s: &Shown, no_sun: bool, w: f64, h: f64) {
    let (k, scene, arabic) = (sky(crate::theme::look()), Scene::on(sn, of), is_arabic());
    let u = f64::from(rem(1.0));
    let ground = 1.75 * u;
    // the horizon stands where both the longest day and the longest night have room
    let line = (h - ground) * 0.6;
    let x = |m: f64| w * place(m, arabic);
    let y = |v: f64| if v >= 0.0 { line - v.powf(0.7) * (line - 0.9 * u) / 0.95 } else { line - v * (h - ground - line - 0.2 * u) / 0.93 };
    let all = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
    sn.push_rounded_clip(&gsk::RoundedRect::from_rect(all, (0.55 * u) as f32));

    // the sky, hour by hour
    let warm = glow(s.kelvin);
    let stops: Vec<gsk::ColorStop> = (0..=96)
        .map(|i| {
            let t = f64::from(i) / 96.0;
            let m = START + DAY * if arabic { 1.0 - t } else { t };
            let v = s.height(m);
            let base = if v > 0.0 { blend(&k.dusk, &k.day, smooth(v / 0.3)) } else { blend(&k.dusk, &k.night, smooth(-v / 0.26)) };
            gsk::ColorStop::new(t as f32, blend(&base, &warm, 0.8 * s.warmth(m)))
        })
        .collect();
    let (l, r) = (graphene::Point::new(0.0, 0.0), graphene::Point::new(w as f32, 0.0));
    sn.append_linear_gradient(&all, &l, &r, &stops);
    // lighter towards the horizon
    let haze = |a: f32| gdk::RGBA::new(1.0, 0.98, 0.94, a);
    sn.append_linear_gradient(&all, &graphene::Point::new(0.0, 0.0), &graphene::Point::new(0.0, line as f32), &[gsk::ColorStop::new(0.0, haze(0.0)), gsk::ColorStop::new(1.0, haze(0.2))]);

    // the sun's way over the day
    let way = |from: f64, to: f64| {
        let b = gsk::PathBuilder::new();
        for i in 0..=120 {
            let m = mix(from, to, f64::from(i) / 120.0);
            let p = (w * if arabic { 1.0 - (m - START) / DAY } else { (m - START) / DAY }, y(s.height(m)));
            if i == 0 { b.move_to(p.0 as f32, p.1 as f32) } else { b.line_to(p.0 as f32, p.1 as f32) }
        }
        b.to_path()
    };
    let dots = gsk::Stroke::new((0.11 * u) as f32);
    dots.set_line_cap(gsk::LineCap::Round);
    dots.set_dash(&[0.01, (0.42 * u) as f32]);
    sn.append_stroke(&way(START, START + DAY), &dots, &rgba(k.path));

    // the light of this hour: the sun's, or by night the moon's, high when the sun is deepest. Only
    // light, no disc.
    let v = s.height(s.now);
    let (cx, sunny) = (x(s.now), smooth(v / 0.06 + 0.5));
    if !no_sun {
        for (part, at, c, big) in [(sunny, v.max(-0.02), "#fff3cf", 5.2), (1.0 - sunny, (-v * 1.5 + 0.12).min(0.8), "#e8f1ff", 3.4)] {
            if part > 0.01 {
                let c = rgba(c);
                let spot = |r: f64, a: f64| {
                    let c0 = graphene::Point::new(cx as f32, y(at) as f32);
                    let bounds = graphene::Rect::new((cx - r) as f32, (y(at) - r) as f32, (2.0 * r) as f32, (2.0 * r) as f32);
                    let stop = |o: f32, a: f64| gsk::ColorStop::new(o, c.with_alpha((a * part) as f32));
                    sn.append_radial_gradient(&bounds, &c0, r as f32, r as f32, 0.0, 1.0, &[stop(0.0, a), stop(0.25, a * 0.55), stop(0.6, a * 0.14), stop(1.0, 0.0)]);
                };
                spot(big * u, 0.75);
                spot(1.25 * u, 0.95);
            }
        }
    }

    // the land, over the lower half of every light
    let hill = |lift: f64, a: f64, b: f64| format!("M0 {}C{} {} {} {} {} {}S{} {} {} {}V{h}H0Z", line + lift, w * 0.16, line + lift - a, w * 0.3, line + lift + b, w * 0.5, line + lift, w * 0.84, line + lift + a, w, line + lift - b);
    scene.fill(&hill(0.35 * u, 0.7 * u, 0.5 * u), k.ground[0]);
    scene.fill(&hill(0.95 * u, -0.3 * u, 0.3 * u), k.ground[1]);

    // the hours where it begins and ends
    let two = |m: f64| {
        let m = m.rem_euclid(DAY).round() as u32 % 1440;
        format!("{:02}:{:02}", m / 60, m % 60)
    };
    let font = "IBM Plex Sans, IBM Plex Sans Arabic";
    let light = "#fffaf0";
    if s.long < DAY - 0.5 && s.long > 0.5 {
        for m in [s.from, s.from + s.long] {
            let ink = rgba(light);
            let b = gsk::PathBuilder::new();
            b.move_to(x(m) as f32, (0.5 * u) as f32);
            b.line_to(x(m) as f32, (line + 0.5 * u) as f32);
            let st = gsk::Stroke::new((0.09 * u) as f32);
            if s.lit < 0.5 {
                st.set_dash(&[(0.25 * u) as f32, (0.3 * u) as f32]);
            }
            sn.append_stroke(&b.to_path(), &st, &ink.with_alpha(0.7));
            scene.rect(x(m) - 0.045 * u, h - ground - 0.3 * u, 0.09 * u, 0.3 * u, 0.0, light);
            scene.text(x(m).clamp(1.8 * u, w - 1.8 * u), h - ground / 2.0, &two(m), font, 0.92 * u, light);
        }
    }
    // the present moment: a line on the ground's edge and its hour above the light
    let word = trf("in.now", &[&two(s.now)]);
    let tx = cx.clamp(3.2 * u, w - 3.2 * u);
    let near = s.long < DAY - 0.5 && [s.from, s.from + s.long].into_iter().any(|m| (x(m).clamp(1.8 * u, w - 1.8 * u) - tx).abs() < 5.4 * u);
    scene.rect(cx - 0.09 * u, h - ground - 0.55 * u, 0.18 * u, 0.55 * u, 0.09 * u, light);
    let ty = if near { h - ground - 1.2 * u } else { h - ground / 2.0 };
    scene.text(tx, ty, &word, font, 0.92 * u, light);
    sn.pop();
}

/// The picture in its room.
pub struct Scenery {
    pub canvas: Canvas,
    shown: Rc<Glide<Shown>>,
    today: Rc<Cell<Today>>,
    no_sun: Rc<Cell<bool>>,
    clock: Rc<RefCell<Option<glib::SourceId>>>,
}

/// The minute of the local day.
pub fn minute() -> f64 {
    glib::DateTime::now_local().map_or(NOON, |d| f64::from(d.hour() * 60 + d.minute()))
}

thread_local!(static ROSE: Cell<bool> = const { Cell::new(false) });

impl Scenery {
    pub fn new(first: Today, height: f64) -> Rc<Scenery> {
        let (shown, no_sun) = (Glide::new(Shown::of(&first)), Rc::new(Cell::new(false)));
        let (s2, n2) = (shown.clone(), no_sun.clone());
        let canvas = Canvas::new(16.0, height, move |sn, of, w, h| paint(sn, of, &s2.now(), n2.get(), w, h));
        canvas.set_hexpand(true);
        let me = Rc::new(Scenery { canvas, shown, today: Rc::new(Cell::new(first)), no_sun, clock: Rc::default() });
        me.tell();
        // the hour goes on while it is seen, and only then
        let w = Rc::downgrade(&me);
        me.canvas.connect_map(move |_| {
            let Some(me) = w.upgrade() else { return };
            me.rise();
            let w = w.clone();
            let old = me.clock.replace(Some(glib::timeout_add_local(Duration::from_secs(60), move || {
                let Some(me) = w.upgrade() else { return glib::ControlFlow::Break };
                me.show(Today { now: minute(), ..me.today.get() });
                glib::ControlFlow::Continue
            })));
            if let Some(t) = old {
                t.remove();
            }
        });
        let c = me.clock.clone();
        me.canvas.connect_unmap(move |_| {
            if let Some(t) = c.take() {
                t.remove();
            }
        });
        me
    }

    /// Once in a run: the light comes along its way to the present hour.
    fn rise(&self) {
        if ROSE.replace(true) || !crate::sky::moves(&self.canvas) {
            return;
        }
        let to = self.shown.now();
        let from = Shown { now: to.now - 200.0, ..to };
        self.shown.go(&self.canvas, from, 0, |_, b, _| *b);
        self.shown.go(&self.canvas, to, 700, Shown::between);
    }

    /// Something was chosen, or the time went on.
    pub fn show(&self, t: Today) {
        self.today.set(t);
        self.shown.go(&self.canvas, Shown::of(&t), 500, Shown::between);
        self.tell();
    }

    /// While the slider moves: at once.
    pub fn tint(&self, kelvin: f64) {
        let t = Today { kelvin, ..self.today.get() };
        self.today.set(t);
        self.shown.go(&self.canvas, Shown::of(&t), 0, |_, b, _| *b);
    }

    /// The sun does not rise or not set there today.
    pub fn no_sunset(&self, yes: bool) {
        self.no_sun.set(yes);
        self.canvas.queue_draw();
    }

    fn tell(&self) {
        let t = self.today.get();
        let at = |m: f64| crate::widgets::ltr(&format!("{:02}:{:02}", m as u32 / 60 % 24, m as u32 % 60));
        let mut v = vec![];
        if let Some((up, down)) = t.sun {
            v.push(trf("in.day_sun", &[&at(down), &at(up)]));
        }
        v.push(match t.warm {
            Warm::Would(a, b) => trf("in.day_would", &[&at(a), &at(b)]),
            Warm::From(a, b) => trf("in.day_warm", &[&at(a), &at(b)]),
            Warm::AllDay => tr("in.day_all").into(),
        });
        v.push(trf("in.now", &[&at(t.now)]));
        self.canvas.say(&v.join(". "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today(warm: Warm) -> Today {
        Today { sun: Some((400.0, 1040.0)), warm, kelvin: 4500.0, now: 600.0 }
    }

    #[test]
    fn the_sun_stands_where_the_clock_says() {
        let s = Shown::of(&today(Warm::From(1040.0, 400.0)));
        assert!(s.height(400.0).abs() < 1e-9 && s.height(1040.0).abs() < 1e-9, "on the horizon at both");
        assert!(s.height(720.0) > 0.3 && s.height(0.0) < -0.3);
        assert!(s.height(720.0) >= s.height(600.0) && s.height(500.0) > 0.0 && s.height(300.0) < 0.0);
        let long = Shown { up: 240.0, down: 1260.0, ..s };
        assert!(long.height(750.0) > s.height(720.0), "higher in summer");
    }

    #[test]
    fn the_night_is_whole_and_in_the_middle() {
        assert_eq!([place(720.0, false), place(0.0, false), place(1080.0, false)], [0.0, 0.5, 0.25]);
        assert_eq!([place(0.0, true), place(1080.0, true)], [0.5, 0.75]);
        let s = Shown::of(&today(Warm::From(1040.0, 400.0)));
        assert_eq!((s.warmth(0.0), s.warmth(720.0)), (1.0, 0.0));
        assert_eq!(place(s.from, false).max(place(s.from + s.long, false)), place(400.0, false), "one piece");
    }

    #[test]
    fn off_all_day_and_odd_hours() {
        assert_eq!(Shown::of(&today(Warm::Would(1040.0, 400.0))).warmth(0.0), 0.0);
        let all = Shown::of(&today(Warm::AllDay));
        assert!([0.0, 400.0, 720.0].iter().all(|m| all.warmth(*m) == 1.0));
        // from and to the same: all day, as KDE has it, and a short time is not lost
        assert_eq!(Shown::of(&today(Warm::From(600.0, 600.0))).long, DAY);
        let short = Shown::of(&today(Warm::From(600.0, 620.0)));
        assert!(short.warmth(610.0) > 0.9 && short.warmth(640.0) == 0.0);
        assert_eq!(turn(1400.0), -40.0);
        // half-way from off to on: half of the hours, from the evening on
        let half = Shown::between(&Shown::of(&today(Warm::Would(1040.0, 400.0))), &Shown::of(&today(Warm::From(1040.0, 400.0))), 0.5);
        assert_eq!((half.from, half.long, half.lit), (1040.0, 400.0, 1.0));
    }
}
