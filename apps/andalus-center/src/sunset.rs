//! What a surface, a letter and a shadow look like at any moment between day (0) and night (1), as
//! if the sunset were filmed (or between two other looks: the darker one is the night here): only numbers here. `relight` puts them on what the window shows, and
//! `court` on the floor and its light; `sky` lets the time pass. At 0 and 1 everything is exactly
//! the colour it is given.
use gtk::gdk::RGBA;
use crate::theme::{self, Look};
use std::cell::Cell;

/// What passes over the colours on their way.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Tone {
    /// between day and night: gold, then dusk
    #[default]
    Sun,
    /// between day and embers: gold, then red
    Fire,
    /// between night and embers: a little red
    Embers,
    /// between day and the green stone: gold, then green
    Leaf,
    /// between night and the green stone: a little green
    Leaves,
    /// between the two black ones, or from the middle of another way: it was warm enough already
    None,
}

impl Tone {
    pub fn between(a: Look, b: Look) -> Tone {
        if a.black() && b.black() {
            return Tone::None;
        }
        let day = a == Look::Day || b == Look::Day;
        if a == Look::Peridot || b == Look::Peridot {
            return if day { Tone::Leaf } else { Tone::Leaves };
        }
        match (a == Look::Ember || b == Look::Ember, day) {
            (true, true) => Tone::Fire,
            (true, false) => Tone::Embers,
            _ => Tone::Sun,
        }
    }
}

/// The floor's colours: near the light, away from it, and where it falls.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bed {
    pub near: [f32; 3],
    pub far: [f32; 3],
    pub sun: [f32; 3],
}

impl Bed {
    pub fn of(look: Look) -> Bed {
        let k = theme::colors(look);
        let [near, far, sun] = [k.floor, k.floor2, k.sun].map(|c| {
            let c = theme::rgba(c);
            [c.red(), c.green(), c.blue()]
        });
        Bed { near, far, sun }
    }
}

/// The light now, as far as it differs from the page's own by day or by night.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Light {
    /// day and night change now: how far the night is (none: it is the one or the other)
    pub night: Option<f64>,
    /// the colours change in their place: no light and no shadow moves
    pub still: bool,
    pub tone: Tone,
    /// it began in the middle of another way: how low the light was then, and at which end this way began
    pub fell: Option<(f64, f64)>,
    /// the floor by "day" and by "night" (the lighter look and the darker one)
    pub beds: [Bed; 2],
    /// how much lower (or higher: below 0) the sun stands for a moment, because the page changed
    pub dip: f64,
    /// how far the lit place is from the page's own: its reach (share of the height), its width (px)
    pub reach: f64,
    pub court: f64,
}

thread_local! {
    static NOW: Cell<Light> = Cell::new(Light::default());
    /// the floor as it was painted last
    static SEEN: Cell<Bed> = Cell::new(Bed::default());
}

pub fn seen() -> Bed {
    SEEN.get()
}

pub fn set_seen(b: Bed) {
    SEEN.set(b);
}

pub fn now() -> Light {
    NOW.get()
}

pub fn set(l: Light) {
    NOW.set(l);
}

impl Light {
    fn sunk(self) -> f64 {
        let p = self.night.filter(|_| !self.still);
        p.map_or(0.0, |p| self.fell.map_or_else(|| sunk(p), |(low, from)| low * (1.0 - rise(0.0, 0.8, (p - from).abs()))))
    }

    /// How low the sun (or the moon) stands: 0 as the page is drawn, 1 as low as it gets.
    pub fn low(self) -> f64 {
        (self.sunk() + self.dip).clamp(-0.6, 1.0)
    }
}

/// The light sinks towards dusk, and the moon's comes from as low to the same place.
pub fn sunk(p: f64) -> f64 {
    let s = (p.clamp(0.0, 1.0) * std::f64::consts::PI).sin();
    s * s
}

/// 0 → 1 between `a` and `b`, softly.
pub fn rise(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Up from `a`, at its height at `m`, gone at `b`.
fn hump(a: f64, m: f64, b: f64, x: f64) -> f64 {
    if x < m { rise(a, m, x) } else { 1.0 - rise(m, b, x) }
}

// ------------------------------------------------------------------------------- the colours

/// OKLab (Björn Ottosson): equal steps look equal, and what lies between two colours is not muddy.
pub type Lab = [f64; 3];

pub fn lab(c: &RGBA) -> Lab {
    let f = |v: f32| {
        let v = f64::from(v);
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (f(c.red()), f(c.green()), f(c.blue()));
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_994_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s, 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s, 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s]
}

pub fn rgb([l, a, b]: Lab) -> [f64; 3] {
    let c = |v: f64| v * v * v;
    let x = c(l + 0.396_337_777_4 * a + 0.215_803_757_3 * b);
    let y = c(l - 0.105_561_345_8 * a - 0.063_854_172_8 * b);
    let z = c(l - 0.089_484_177_5 * a - 1.291_485_548 * b);
    [4.076_741_662_1 * x - 3.307_711_591_3 * y + 0.230_969_929_2 * z, -1.268_438_004_6 * x + 2.609_757_401_1 * y - 0.341_319_396_5 * z, -0.004_196_086_3 * x - 0.703_418_614_7 * y + 1.707_614_700_9 * z].map(|v| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
    })
}

fn rgba(c: Lab, a: f64) -> RGBA {
    let [r, g, b] = rgb(c).map(|v| v as f32);
    RGBA::new(r, g, b, a as f32)
}

/// How a colour goes from the day to the night.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Way {
    /// a surface: it is what the light falls on
    Surface,
    /// letters and signs: those that go against the light (dark by day, light by night) cross it
    /// quickly, at the moment when both are equally clear
    Ink,
    /// a shadow, and thin lines: only from the one to the other
    Plain,
    /// the same all the time
    Still,
}

/// How dark it has become: slowly at first and at last, quickly through the dusk (where neither
/// dark nor light letters are at their best).
pub fn fallen(p: f64) -> f64 {
    mix(rise(0.0, 1.0, p), rise(0.2, 0.84, p), 0.5)
}

/// When letters cross the light, and how long they take (parts of the whole way).
const CROSS: (f64, f64) = (0.50, 0.07);

fn crossed(p: f64) -> f64 {
    rise(CROSS.0 - CROSS.1 / 2.0, CROSS.0 + CROSS.1 / 2.0, p)
}

/// What the low sun, and then the dusk, lay over a colour (OKLab's a and b).
fn glow(p: f64, tone: Tone) -> [f64; 2] {
    if tone == Tone::None {
        return [0.0; 2];
    }
    if tone == Tone::Embers {
        let red = hump(0.0, 0.5, 1.0, p);
        return [0.026 * red, 0.012 * red];
    }
    if tone == Tone::Leaves {
        let green = hump(0.0, 0.5, 1.0, p);
        return [-0.014 * green, 0.018 * green];
    }
    let (gold, dusk) = (hump(0.0, 0.34, 0.68, p), hump(0.34, 0.62, 1.0, p));
    let to = match tone {
        Tone::Fire => [0.040, 0.016],
        Tone::Leaf => [-0.018, 0.026],
        _ => [0.024, -0.004],
    };
    [0.021 * gold + to[0] * dusk, 0.034 * gold + to[1] * dusk]
}

fn surface(d: Lab, n: Lab, p: f64, tone: Tone) -> Lab {
    let (f, g) = (fallen(p), glow(p, tone));
    let l = mix(d[0], n[0], f);
    let (a, b) = (mix(d[1], n[1], f), mix(d[2], n[2], f));
    // (what is dark takes less of the glow, and so do water and what else is blue or green by day and
    // by night: warm light on them would only be grey)
    let cool = rise(0.01, 0.05, -d[1]) * rise(0.01, 0.05, -n[1]);
    let k = (l * 1.25).min(1.0) * (1.0 - 0.75 * cool);
    [l, a + g[0] * k, b + g[1] * k]
}

/// The colour at the moment `p`, on its way from `day` to `night`.
pub fn colour(way: Way, day: &RGBA, night: &RGBA, p: f64, tone: Tone) -> RGBA {
    if p <= 0.0 || way == Way::Still {
        return *day;
    }
    if p >= 1.0 {
        return *night;
    }
    // (what cannot be seen has no colour of its own)
    let (mut d, mut n) = (lab(day), lab(night));
    if day.alpha() == 0.0 {
        d = n;
    } else if night.alpha() == 0.0 {
        n = d;
    }
    // letters that cross are as dark as can be just before, and as light just after
    if way == Way::Ink && n[0] - d[0] > 0.12 {
        let more = hump(0.12, CROSS.0, 0.88, p);
        d[0] = mix(d[0], d[0].min(0.20), more);
        n[0] = mix(n[0], n[0].max(0.985), more);
    }
    let to = |t: f64| (std::array::from_fn(|i| mix(d[i], n[i], t)), t);
    let (c, t) = match way {
        Way::Surface => (surface(d, n, p, tone), fallen(p)),
        Way::Ink if (n[0] - d[0]).abs() > 0.12 => to(crossed(p)),
        _ => to(fallen(p)),
    };
    rgba(c, mix(f64::from(day.alpha()), f64::from(night.alpha()), t))
}

/// Where the light falls: the floor's own colour there, and what the light adds to it. The day's
/// light becomes golden and goes out; the night's comes up in its place.
pub fn lit(floor: [&RGBA; 2], light: [&RGBA; 2], p: f64, tone: Tone) -> [f64; 3] {
    let [fd, fn_] = floor.map(lab);
    let [ld, ln] = light.map(lab);
    let f = surface(fd, fn_, p, tone);
    let (sun, moon) = (1.0 - rise(0.18, 0.60, p), rise(0.56, 1.0, p));
    let warm = hump(0.0, 0.40, 0.70, p);
    let add = |i: usize| (ld[i] - fd[i]) * sun + (ln[i] - fn_[i]) * moon;
    let w = match tone {
        Tone::None => [0.0; 3],
        Tone::Embers => [0.010, 0.020, 0.010],
        Tone::Leaves => [0.010, -0.010, 0.016],
        _ => [0.035, 0.030, 0.050],
    };
    rgb(std::array::from_fn(|i| f[i] + add(i) + w[i] * warm))
}

// ------------------------------------------------------------------------------- the shadows

/// What the light's height does to a shadow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cast {
    sin: f64,
    cos: f64,
    long: f64,
    soft: f64,
    strong: f64,
}

/// `rtl`: the light comes from the other side.
pub fn cast(l: Light, rtl: bool) -> Cast {
    let low = l.low();
    let turn = 0.9 * low * if rtl { -1.0 } else { 1.0 };
    Cast { sin: turn.sin(), cos: turn.cos(), long: 1.0 + 1.4 * low, soft: 1.0 + 0.35 * low.max(0.0), strong: 1.0 - 0.15 * l.sunk() }
}

/// A shadow with an edge as hard as this, or as near, is a line: it stays.
pub fn moves(dx: f32, dy: f32, blur: f32) -> bool {
    blur > 3.0 && dx.hypot(dy) > 1.5
}

impl Cast {
    /// A shadow's offset, its softness and its strength.
    pub fn shadow(&self, dx: f32, dy: f32, blur: f32) -> (f32, f32, f32, f32) {
        if !moves(dx, dy, blur) {
            return (dx, dy, blur, 1.0);
        }
        let (x, y) = (f64::from(dx) * self.long, f64::from(dy) * self.long);
        ((x * self.cos + y * self.sin) as f32, (y * self.cos - x * self.sin) as f32, (f64::from(blur) * self.soft) as f32, self.strong as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{colors, rgba as hex};

    /// Every way there is, from the lighter look to the darker.
    const WAYS: [(Look, Look); 6] = [(Look::Day, Look::Night), (Look::Day, Look::Ember), (Look::Night, Look::Ember), (Look::Day, Look::Peridot), (Look::Night, Look::Peridot), (Look::Ember, Look::Peridot)];

    fn lum(c: &RGBA) -> f64 {
        let f = |x: f32| {
            let x = f64::from(x);
            if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.red()) + 0.7152 * f(c.green()) + 0.0722 * f(c.blue())
    }

    fn contrast(a: &RGBA, b: &RGBA) -> f64 {
        let (a, b) = (lum(a), lum(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn at(way: Way, c: [&str; 2], p: f64, tone: Tone) -> RGBA {
        colour(way, &hex(c[0]), &hex(c[1]), p, tone)
    }

    const STEPS: usize = 400;

    #[test]
    fn the_ends_are_the_looks_themselves() {
        for (from, to) in WAYS {
            let (d, n, tone) = (colors(from), colors(to), Tone::between(from, to));
            for (a, b) in [(d.floor, n.floor), (d.ink, n.ink), (d.dim, n.dim), (d.dim2, n.dim2), (d.act, n.act), (d.ledge_ink, n.ledge_ink)] {
                for way in [Way::Surface, Way::Ink, Way::Plain] {
                    assert_eq!(at(way, [a, b], 0.0, tone), hex(a));
                    assert_eq!(at(way, [a, b], 1.0, tone), hex(b));
                    // and nothing jumps there
                    for (p, e) in [(0.001, a), (0.999, b)] {
                        let c = at(way, [a, b], p, tone);
                        let e = hex(e);
                        assert!((c.red() - e.red()).abs() + (c.green() - e.green()).abs() + (c.blue() - e.blue()).abs() < 0.004, "{way:?} {a} {b} {p}");
                    }
                }
            }
        }
    }

    #[test]
    fn it_only_gets_darker_and_in_small_steps() {
        for (from, to) in WAYS {
            let (d, n, tone) = (colors(from), colors(to), Tone::between(from, to));
            for c in [[d.floor, n.floor], [d.floor2, n.floor2], [d.room0, n.room0], [d.room1, n.room1], [d.rail, n.rail], [d.ledge0, n.ledge0], [d.card, n.card]] {
                let mut was = lab(&hex(c[0]));
                for i in 1..=STEPS {
                    let l = lab(&at(Way::Surface, c, i as f64 / STEPS as f64, tone));
                    assert!(l[0] <= was[0] + 1e-4, "{c:?} lighter again at {i}");
                    let step = (0..3).map(|k| (l[k] - was[k]).powi(2)).sum::<f64>().sqrt();
                    assert!(step < 0.007, "{c:?} {step} at {i}");
                    was = l;
                }
            }
        }
    }

    #[test]
    fn letters_stay_readable_but_for_the_moment_they_cross() {
        for (from, to) in WAYS {
            let (d, n, tone) = (colors(from), colors(to), Tone::between(from, to));
            for (ink, grounds) in [
                ([d.ink, n.ink], vec![[d.floor, n.floor], [d.floor2, n.floor2], [d.rail, n.rail], [d.room0, n.room0], [d.room1, n.room1], [d.card, n.card]]),
                ([d.ink2, n.ink2], vec![[d.floor, n.floor], [d.room1, n.room1]]),
                ([d.ledge_ink, n.ledge_ink], vec![[d.ledge0, n.ledge0], [d.ledge1, n.ledge1]]),
            ] {
                for g in grounds {
                    let c: Vec<f64> = (0..=STEPS).map(|i| i as f64 / STEPS as f64).map(|p| contrast(&at(Way::Ink, ink, p, tone), &at(Way::Surface, g, p, tone))).collect();
                    let below = |v: f64| c.iter().filter(|x| **x < v).count() as f64 / STEPS as f64;
                    eprintln!("{from:?} {to:?} {} on {}: below 4.5 for {:.3}, below 3 for {:.3}, below 2 for {:.3} of the way", ink[0], g[0], below(4.5), below(3.0), below(2.0));
                    assert!(below(3.0) < 0.09, "{ink:?} {g:?} {}", below(3.0));
                    assert!(below(2.0) < 0.04, "{ink:?} {g:?} {}", below(2.0));
                }
            }
        }
    }

    #[test]
    fn where_nothing_moves_only_the_colours_go() {
        for p in [0.2, 0.5, 0.8] {
            let l = Light { night: Some(p), still: true, ..Light::default() };
            assert_eq!(l.low(), 0.0);
            assert_eq!(cast(l, false).shadow(0.0, 9.0, 16.0), (0.0, 9.0, 16.0, 1.0));
        }
    }

    #[test]
    fn from_the_middle_of_another_way_the_light_only_goes_back() {
        for from in [0.0, 1.0] {
            let at = |t: f64| Light { night: Some((from - t).abs()), fell: Some((0.7, from)), ..Light::default() }.low();
            assert!((at(0.0) - 0.7).abs() < 1e-9 && at(1.0) == 0.0);
            assert!((1..=20).all(|i| at(f64::from(i) / 20.0) <= at(f64::from(i - 1) / 20.0)));
        }
    }

    #[test]
    fn shadows_bend_and_come_back() {
        let still = cast(Light::default(), false);
        assert_eq!(still.shadow(0.0, 9.0, 16.0), (0.0, 9.0, 16.0, 1.0));
        let low = cast(Light { night: Some(0.5), ..Light::default() }, false).shadow(0.0, 9.0, 16.0);
        assert!(low.0 > 3.0 && low.0.hypot(low.1) > 12.0);
        // mirrored for right to left
        assert!((cast(Light { night: Some(0.5), ..Light::default() }, true).shadow(0.0, 9.0, 16.0).0 + low.0).abs() < 1e-6);
        // lines stay
        assert_eq!(cast(Light { dip: 0.5, ..Light::default() }, false).shadow(0.0, 1.5, 0.0), (0.0, 1.5, 0.0, 1.0));
        for p in [0.0, 1.0] {
            assert!(Light { night: Some(p), ..Light::default() }.low() < 1e-9);
        }
    }
}
