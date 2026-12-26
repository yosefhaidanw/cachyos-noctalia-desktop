//! What a surface, a letter and a shadow look like at any moment between day (0) and night (1), as
//! if the sunset were filmed: only numbers here. `relight` puts them on what the window shows, and
//! `court` on the floor and its light; `sky` lets the time pass. At 0 and 1 everything is exactly
//! the colour it is given.
use gtk::gdk::RGBA;
use std::cell::Cell;

/// The light now, as far as it differs from the page's own by day or by night.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Light {
    /// day and night change now: how far the night is (none: it is the one or the other)
    pub night: Option<f64>,
    /// how much lower (or higher: below 0) the sun stands for a moment, because the page changed
    pub dip: f64,
    /// how far the lit place is from the page's own: its reach (share of the height), its width (px)
    pub reach: f64,
    pub court: f64,
}

thread_local! {
    static NOW: Cell<Light> = const { Cell::new(Light { night: None, dip: 0.0, reach: 0.0, court: 0.0 }) };
}

pub fn now() -> Light {
    NOW.get()
}

pub fn set(l: Light) {
    NOW.set(l);
}

impl Light {
    /// How low the sun (or the moon) stands: 0 as the page is drawn, 1 as low as it gets.
    pub fn low(self) -> f64 {
        (self.night.map_or(0.0, sunk) + self.dip).clamp(-0.6, 1.0)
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
fn glow(p: f64) -> [f64; 2] {
    let (gold, dusk) = (hump(0.0, 0.34, 0.68, p), hump(0.34, 0.62, 1.0, p));
    [0.021 * gold + 0.024 * dusk, 0.034 * gold - 0.004 * dusk]
}

fn surface(d: Lab, n: Lab, p: f64) -> Lab {
    let (f, g) = (fallen(p), glow(p));
    let l = mix(d[0], n[0], f);
    let (a, b) = (mix(d[1], n[1], f), mix(d[2], n[2], f));
    // (what is dark takes less of the glow, and so do water and what else is blue or green by day and
    // by night: warm light on them would only be grey)
    let cool = rise(0.01, 0.05, -d[1]) * rise(0.01, 0.05, -n[1]);
    let k = (l * 1.25).min(1.0) * (1.0 - 0.75 * cool);
    [l, a + g[0] * k, b + g[1] * k]
}

/// The colour at the moment `p`, on its way from `day` to `night`.
pub fn colour(way: Way, day: &RGBA, night: &RGBA, p: f64) -> RGBA {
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
        Way::Surface => (surface(d, n, p), fallen(p)),
        Way::Ink if (n[0] - d[0]).abs() > 0.12 => to(crossed(p)),
        _ => to(fallen(p)),
    };
    rgba(c, mix(f64::from(day.alpha()), f64::from(night.alpha()), t))
}

/// Where the light falls: the floor's own colour there, and what the light adds to it. The day's
/// light becomes golden and goes out; the night's comes up in its place.
pub fn lit(floor: [&RGBA; 2], light: [&RGBA; 2], p: f64) -> [f64; 3] {
    let [fd, fn_] = floor.map(lab);
    let [ld, ln] = light.map(lab);
    let f = surface(fd, fn_, p);
    let (sun, moon) = (1.0 - rise(0.18, 0.60, p), rise(0.56, 1.0, p));
    let warm = hump(0.0, 0.40, 0.70, p);
    let add = |i: usize| (ld[i] - fd[i]) * sun + (ln[i] - fn_[i]) * moon;
    rgb([f[0] + add(0) + 0.035 * warm, f[1] + add(1) + 0.030 * warm, f[2] + add(2) + 0.050 * warm])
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
    let turn = 0.85 * low * if rtl { -1.0 } else { 1.0 };
    Cast { sin: turn.sin(), cos: turn.cos(), long: 1.0 + 0.8 * low, soft: 1.0 + 0.45 * low.max(0.0), strong: 1.0 - 0.4 * l.night.map_or(0.0, sunk) }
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
    use crate::theme::{colors, rgba as hex, LEDGE_INK2};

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

    fn at(way: Way, c: [&str; 2], p: f64) -> RGBA {
        colour(way, &hex(c[0]), &hex(c[1]), p)
    }

    const STEPS: usize = 400;

    #[test]
    fn the_ends_are_the_looks_themselves() {
        let (d, n) = (colors(false), colors(true));
        for (a, b) in [(d.floor, n.floor), (d.ink, n.ink), (d.dim, n.dim), (d.act, n.act)] {
            for way in [Way::Surface, Way::Ink, Way::Plain] {
                assert_eq!(at(way, [a, b], 0.0), hex(a));
                assert_eq!(at(way, [a, b], 1.0), hex(b));
                // and nothing jumps there
                for (p, e) in [(0.001, a), (0.999, b)] {
                    let c = at(way, [a, b], p);
                    let e = hex(e);
                    assert!((c.red() - e.red()).abs() + (c.green() - e.green()).abs() + (c.blue() - e.blue()).abs() < 0.004, "{way:?} {a} {b} {p}");
                }
            }
        }
    }

    #[test]
    fn it_only_gets_darker_and_in_small_steps() {
        let (d, n) = (colors(false), colors(true));
        for c in [[d.floor, n.floor], [d.floor2, n.floor2], [d.room0, n.room0], [d.room1, n.room1], [d.rail, n.rail], [d.ledge0, n.ledge0], [d.card, n.card]] {
            let mut was = lab(&hex(c[0]));
            for i in 1..=STEPS {
                let l = lab(&at(Way::Surface, c, i as f64 / STEPS as f64));
                assert!(l[0] <= was[0] + 1e-4, "{c:?} lighter again at {i}");
                let step = (0..3).map(|k| (l[k] - was[k]).powi(2)).sum::<f64>().sqrt();
                assert!(step < 0.006, "{c:?} {step} at {i}");
                was = l;
            }
        }
    }

    #[test]
    fn letters_stay_readable_but_for_the_moment_they_cross() {
        let (d, n) = (colors(false), colors(true));
        for (ink, grounds) in [([d.ink, n.ink], vec![[d.floor, n.floor], [d.floor2, n.floor2], [d.rail, n.rail], [d.room0, n.room0], [d.room1, n.room1], [d.card, n.card]]), ([d.ink2, n.ink2], vec![[d.floor, n.floor], [d.room1, n.room1]])] {
            for g in grounds {
                let c: Vec<f64> = (0..=STEPS).map(|i| i as f64 / STEPS as f64).map(|p| contrast(&at(Way::Ink, ink, p), &at(Way::Surface, g, p))).collect();
                let below = |v: f64| c.iter().filter(|x| **x < v).count() as f64 / STEPS as f64;
                eprintln!("{} on {}: below 4.5 for {:.3}, below 3 for {:.3}, below 2 for {:.3} of the way", ink[0], g[0], below(4.5), below(3.0), below(2.0));
                assert!(below(3.0) < 0.09, "{ink:?} {g:?} {}", below(3.0));
                assert!(below(2.0) < 0.04, "{ink:?} {g:?} {}", below(2.0));
            }
        }
        // letters on a ledge do not change sides
        for i in 0..=STEPS {
            let p = i as f64 / STEPS as f64;
            assert!(contrast(&hex(LEDGE_INK2), &at(Way::Surface, [d.ledge1, n.ledge1], p)) > 4.5);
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
