//! The water of a basin that is filling: small waves on it, which grow while it rises, and white
//! bubbles that come up through it, more of them the fuller it is. Only for the eye: it moves while
//! the work runs and lies still again afterwards, and where the desktop asks for no animations, or no
//! graphics card draws, it does not move at all (see [`crate::sky::moves`]).
use crate::theme;
use adw::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use std::cell::{Cell, OnceCell};
use std::f64::consts::TAU;

/// Not drawn more often than this (µs): enough for slow water, also on a 180 Hz screen.
const APART: i64 = 15_000;
/// The most bubbles at once, in a full basin.
const MOST: usize = 16;

#[derive(Default)]
pub struct Swell {
    /// the work runs
    pub on: Cell<bool>,
    /// how much of the movement is there, 0..1: it comes and goes slowly
    much: Cell<f64>,
    /// what the rising water adds, 0..1
    push: Cell<f64>,
    last: Cell<i64>,
    ticking: Cell<bool>,
}

thread_local!(static BUBBLE: OnceCell<gdk::Texture> = const { OnceCell::new() });

/// A bubble: a thin white rim, a breath of white inside, and a glint at its upper left.
fn bubble() -> gdk::Texture {
    const N: usize = 32;
    let mut px = Vec::with_capacity(N * N * 4);
    for j in 0..N {
        for i in 0..N {
            let (x, y) = ((i as f64 + 0.5) / N as f64 * 2.0 - 1.0, (j as f64 + 0.5) / N as f64 * 2.0 - 1.0);
            let r = x.hypot(y);
            let inside = ((0.97 - r) / 0.12).clamp(0.0, 1.0);
            let rim = (1.0 - ((r - 0.76) / 0.26).abs()).clamp(0.0, 1.0);
            let glint = (1.0 - (x + 0.32).hypot(y + 0.34) / 0.26).clamp(0.0, 1.0);
            let a = (inside * (0.3 + 0.7 * rim)).max(glint);
            px.extend([(a * 255.0).round() as u8; 4]);
        }
    }
    gdk::MemoryTexture::new(N as i32, N as i32, gdk::MemoryFormat::R8g8b8a8Premultiplied, &glib::Bytes::from_owned(px), N * 4).upcast()
}

/// A number 0..1 that belongs to bubble `i`.
fn chance(i: usize, salt: f64) -> f64 {
    ((i as f64 * 12.9898 + salt * 78.233).sin() * 43758.5453).rem_euclid(1.0)
}

/// How high the water stands at `x` (0..1 of the width) at the time `t`, -1..1.
pub(crate) fn wave(x: f64, t: f64) -> f64 {
    0.62 * (TAU * (1.35 * x - 0.36 * t)).sin() + 0.38 * (TAU * (2.3 * x + 0.27 * t) + 1.3).sin()
}

/// The number of bubbles at this level.
fn bubbles(full: f64) -> usize {
    (3.0 + full * (MOST as f64 - 3.0)).round() as usize
}

impl Swell {
    /// The level went up by this much: the waves grow.
    pub fn rose(&self, by: f64) {
        if self.on.get() && by > 0.0 {
            self.push.set((self.push.get() + by * 14.0).min(1.0));
        }
    }

    /// It is moving now (else the basin draws its still water).
    pub fn there(&self) -> bool {
        self.much.get() > 0.0
    }

    /// Begin or end. `now`: at once, for a basin that takes the place of a moving one.
    pub fn run(&self, w: &crate::court::Basin, on: bool, now: bool) {
        self.on.set(on);
        if now {
            self.much.set(f64::from(u8::from(on && crate::sky::moves(w))));
        }
        if !on && !self.there() || self.ticking.replace(true) {
            return;
        }
        self.last.set(0);
        w.add_tick_callback(|w, clock| w.swell().tick(w, clock.frame_time()));
    }

    fn tick(&self, w: &crate::court::Basin, now: i64) -> glib::ControlFlow {
        let gone = now - self.last.get();
        if gone < APART {
            return glib::ControlFlow::Continue;
        }
        self.last.set(now);
        // (after a pause, being hidden for example, it goes on from where it was)
        let s = (gone as f64 / 1e6).min(0.05);
        let to = f64::from(u8::from(self.on.get() && crate::sky::moves(w)));
        let much = self.much.get();
        self.much.set(if to > much { (much + s / 0.8).min(to) } else { (much - s / 1.4).max(to) });
        self.push.set(self.push.get() * (-s / 0.9).exp());
        if self.on.get() || self.there() {
            if much > 0.0 || self.there() {
                w.queue_draw();
            }
            return glib::ControlFlow::Continue;
        }
        self.ticking.set(false);
        w.queue_draw();
        glib::ControlFlow::Break
    }

    /// The water from `top` down, in a basin of `w` x `h` that is `full`.
    pub fn draw(&self, sn: &gtk::Snapshot, [w, h, top]: [f32; 3], full: f64) {
        let (k, u) = (theme::now(), theme::u() as f32);
        let t = self.last.get() as f64 / 1e6;
        let much = self.much.get() as f32;
        // shallow water has low waves, and none stands out of a full basin
        let high = ((1.5 + 3.4 * self.push.get() as f32) * u).min((h - top) * 0.45) * much;
        let mid = top.max(high + 1.0);
        let crest = |t: f64, x0: f64, high: f32, y: f32, closed: bool| {
            let p = gsk::PathBuilder::new();
            let n = (w / (4.0 * u)).ceil().max(8.0) as i32;
            for i in 0..=n {
                let x = f64::from(i) / f64::from(n);
                let (px, py) = (x as f32 * w, y + high * wave(x + x0, t) as f32);
                if i == 0 { p.move_to(px, py) } else { p.line_to(px, py) }
            }
            if closed {
                p.line_to(w, y + high.ceil() + 1.0);
                p.line_to(0.0, y + high.ceil() + 1.0);
                p.close();
            }
            p.to_path()
        };
        // the wave behind: paler, the other way
        sn.append_fill(&crest(-0.8 * t, 0.4, high * 1.1, mid - 1.2 * u * much, true), gsk::FillRule::Winding, &theme::rgba(k.water0).with_alpha(0.45));
        // the water itself: its waves, and the plain depth below them
        sn.append_fill(&crest(t, 0.0, high, mid, true), gsk::FillRule::Winding, &theme::rgba(k.water0));
        let deep = mid + high.ceil();
        let stops = [gsk::ColorStop::new(0.0, theme::rgba(k.water0)), gsk::ColorStop::new(1.0, theme::rgba(k.water1))];
        sn.append_linear_gradient(&graphene::Rect::new(0.0, deep, w, (h - deep).max(0.0)), &graphene::Point::new(0.0, deep), &graphene::Point::new(0.0, h), &stops);
        sn.append_stroke(&crest(t, 0.0, high, mid + 0.8 * u, false), &gsk::Stroke::new(1.7 * u), &theme::rgba(k.line));
        // the bubbles: each on its own way up, swaying, gone at the surface
        let depth = h - mid;
        let pic = BUBBLE.with(|b| b.get_or_init(bubble).clone());
        for i in 0..bubbles(full) {
            let life = 2.6 + 2.8 * chance(i, 1.0);
            let way = t / life + chance(i, 2.0);
            // (another place on every way up)
            let turn = way.floor().rem_euclid(97.0) as usize * MOST + i;
            let up = way.rem_euclid(1.0);
            let size = ((2.4 + 4.4 * chance(i, 3.0).powi(2)) * f64::from(u) * (0.7 + 0.3 * up)) as f32;
            let sway = (TAU * (up * 2.0 + chance(i, 4.0))).sin() * 2.2 * f64::from(u);
            let x = (0.05 + 0.9 * chance(turn, 5.0)) as f32 * w + sway as f32;
            let y = h + size - (up as f32) * (depth + size);
            let seen = (up / 0.12).min((1.0 - up) / 0.1).clamp(0.0, 1.0) * f64::from(much) * 0.95;
            if y - size < mid + high || seen < 0.02 {
                continue;
            }
            sn.push_opacity(seen);
            sn.append_scaled_texture(&pic, gsk::ScalingFilter::Trilinear, &graphene::Rect::new(x - size, y - size, 2.0 * size, 2.0 * size));
            sn.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waves_stay_within_their_height_and_a_fuller_basin_has_more_bubbles() {
        for i in 0..2000 {
            let v = wave(f64::from(i % 50) / 50.0, f64::from(i) * 0.37);
            assert!((-1.0..=1.0).contains(&v));
        }
        assert!((0..500).all(|i| (0.0..1.0).contains(&chance(i, 5.0))));
        assert_eq!((bubbles(0.0), bubbles(1.0)), (3, MOST));
        assert!(bubbles(0.5) > bubbles(0.1));
    }
}
