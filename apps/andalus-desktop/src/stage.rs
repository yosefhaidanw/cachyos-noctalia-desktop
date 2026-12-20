//! The picker's stage, drawn around the normal UI:
//! - `Backdrop`, under the UI. Wallpapers tab: a near-black "studio" stage. The focused wallpaper
//!   only shows as a restrained ambient light (a soft halo behind the hero card and a pool of light
//!   on the floor under the carousel), cross-fading as you browse; plus a faint top light, a
//!   vignette and a static film grain (which also hides gradient banding). Layouts and Taskbars
//!   tabs (`set_blur`): the focused card itself, blurred and darkened, fills the screen.
//! - `Hero`, above the UI: the focused card growing into the full-screen wallpaper when applied
//!   with Enter (the slant straightens as it grows), and the full-screen peek (hold P).
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, prelude::*};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const BLUR_W: u32 = 240;
const BLUR_H: u32 = 135;
const FADE_US: f64 = 320_000.0;

// Stage look. Fractions are of the backdrop's width (x) / height (y).
/// Near-black base, a hair cool.
const BASE: (f32, f32, f32) = (0.020, 0.020, 0.027);
/// Colour field for the ambient light: tiny and very soft (broad colour regions, never bokeh).
const AMB_W: u32 = 64;
const AMB_H: u32 = 36;
const AMB_BLUR: f32 = 5.0;
/// The field's mean luminance is normalised towards this (bounded gain), so dark and bright
/// wallpapers cast a similar amount of light; saturation is lifted so it reads as colour, not haze.
const AMB_LUMA: f32 = 0.42;
const AMB_GAIN: (f32, f32) = (0.7, 2.2);
const AMB_SAT: f32 = 1.75;
/// Halo behind the hero card: centre, radii, peak strength.
const GLOW: (f32, f32, f32, f32, f32) = (0.5, 0.49, 0.58, 0.56, 0.26);
/// Pool of light on the "floor" just under the carousel.
const FLOOR: (f32, f32, f32, f32, f32) = (0.5, 0.705, 0.36, 0.085, 0.20);
/// Soft cool top light (a studio softbox above the toolbar).
const TOP: (f32, f32, f32, f32, f32) = (0.5, -0.06, 0.42, 0.30, 0.035);
/// Vignette: centre, radii, alpha at the edge of the ellipse.
const VIGNETTE: (f32, f32, f32, f32, f32) = (0.5, 0.48, 0.80, 0.95, 0.60);
/// Film grain: tile size in device pixels and strength.
const GRAIN_N: u32 = 256;
const GRAIN_A: f64 = 0.05;

fn ease_in_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

/// Small, heavily blurred copy of an image (the GPU scales it up smoothly). Runs off the UI thread.
pub fn blurred(path: &Path) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::open(path).ok()?;
    let small = img.resize_to_fill(BLUR_W, BLUR_H, image::imageops::FilterType::Triangle).to_rgb8();
    let b = image::imageops::blur(&small, 7.0);
    Some((b.into_raw(), BLUR_W, BLUR_H))
}

/// Colour field for the backdrop's ambient light (see `AMB_*`). Runs off the UI thread.
pub fn ambient(path: &Path) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::open(path).ok()?;
    let small = img.resize_to_fill(AMB_W, AMB_H, image::imageops::FilterType::Triangle).to_rgb8();
    let b = image::imageops::blur(&small, AMB_BLUR);
    let px: Vec<[f32; 3]> = b.pixels().map(|p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]).collect();
    let luma = |c: &[f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let mean = px.iter().map(luma).sum::<f32>() / px.len().max(1) as f32;
    let gain = (AMB_LUMA / mean.max(1e-3)).clamp(AMB_GAIN.0, AMB_GAIN.1);
    let mut out = Vec::with_capacity(px.len() * 3);
    for c in &px {
        let c = [c[0] * gain, c[1] * gain, c[2] * gain];
        let l = luma(&c);
        for v in c {
            out.push(((l + (v - l) * AMB_SAT).clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        }
    }
    Some((out, AMB_W, AMB_H))
}

/// Static monochrome film grain, zero-mean: white or black pixels with a triangular-distributed
/// alpha (straight alpha), tiled over the whole stage.
fn grain_texture() -> gdk::Texture {
    fn hash(mut x: u32) -> u32 {
        x ^= x >> 16;
        x = x.wrapping_mul(0x7feb_352d);
        x ^= x >> 15;
        x = x.wrapping_mul(0x846c_a68b);
        x ^ (x >> 16)
    }
    let n = GRAIN_N as usize;
    let mut b = Vec::with_capacity(n * n * 4);
    for i in 0..(n * n) as u32 {
        let u = |k: u32| hash(i.wrapping_mul(2).wrapping_add(k).wrapping_add(0x9e37_79b9)) as f32 / u32::MAX as f32;
        let v = u(0) - u(1); // triangular in -1..1
        let (g, a) = if v >= 0.0 { (255u8, v) } else { (0u8, -v) };
        // the strength is baked in: GSK's renderer did not apply an opacity node over the repeat
        b.extend_from_slice(&[g, g, g, (a as f64 * GRAIN_A * 255.0).round() as u8]);
    }
    gdk::MemoryTexture::new(n as i32, n as i32, gdk::MemoryFormat::R8g8b8a8, &glib::Bytes::from_owned(b), n * 4).upcast()
}

/// Smooth bell from `peak` at the centre to exactly 0 at the ellipse's edge.
fn bell(peak: f32, c: (f32, f32, f32)) -> Vec<gsk::ColorStop> {
    let e3 = (-3.0f32).exp();
    (0..=10)
        .map(|i| {
            let t = i as f32 / 10.0;
            let a = peak * ((-3.0 * t * t).exp() - e3) / (1.0 - e3);
            gsk::ColorStop::new(t, gdk::RGBA::new(c.0, c.1, c.2, a.max(0.0)))
        })
        .collect()
}

/// Elliptical radial gradient over `full` from a (cx, cy, rx, ry) spec in fractions of w/h.
fn radial(snap: &gtk::Snapshot, full: &graphene::Rect, spec: (f32, f32, f32, f32), stops: &[gsk::ColorStop]) {
    let (w, h) = (full.width(), full.height());
    let centre = graphene::Point::new(spec.0 * w, spec.1 * h);
    snap.append_radial_gradient(full, &centre, spec.2 * w, spec.3 * h, 0.0, 1.0, stops);
}

fn rgb_texture(b: Vec<u8>, w: u32, h: u32) -> gdk::Texture {
    gdk::MemoryTexture::new(w as i32, h as i32, gdk::MemoryFormat::R8g8b8, &glib::Bytes::from_owned(b), (w * 3) as usize)
        .upcast()
}

// ───────────────────────────── Backdrop

mod bimp {
    use super::*;

    #[derive(Default)]
    pub struct Backdrop {
        pub cur: RefCell<Option<gdk::Texture>>,
        pub prev: RefCell<Option<gdk::Texture>>,
        pub start: Cell<i64>,
        pub mix: Cell<f64>,
        pub want: RefCell<Option<PathBuf>>,
        pub cache: RefCell<HashMap<PathBuf, gdk::Texture>>,
        pub ticking: Cell<bool>,
        pub grain: RefCell<Option<gdk::Texture>>,
        pub blur: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Backdrop {
        const NAME: &'static str = "AndalusBackdrop";
        type Type = super::Backdrop;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Backdrop {}

    impl WidgetImpl for Backdrop {
        fn snapshot(&self, snap: &gtk::Snapshot) {
            self.obj().draw(snap);
        }
    }
}

glib::wrapper! {
    pub struct Backdrop(ObjectSubclass<bimp::Backdrop>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Backdrop {
    fn default() -> Self {
        let b: Self = glib::Object::new();
        b.set_can_target(false);
        b.set_hexpand(true);
        b.set_vexpand(true);
        b
    }
}

impl Backdrop {
    /// Light the stage with the image at `thumb` (as ambient colour). Cached; decoded on a worker
    /// the first time.
    pub fn show_image(&self, thumb: Option<PathBuf>) {
        let imp = self.imp();
        // the blurred and the ambient version of one image are cached apart
        let blur = imp.blur.get();
        let thumb = thumb.map(|p| if blur { PathBuf::from(format!("{}#blur", p.display())) } else { p });
        if *imp.want.borrow() == thumb {
            return;
        }
        imp.want.replace(thumb.clone());
        let Some(p) = thumb else {
            self.set_texture(None);
            return;
        };
        if let Some(t) = imp.cache.borrow().get(&p).cloned() {
            self.set_texture(Some(t));
            return;
        }
        let this = self.downgrade();
        glib::spawn_future_local(async move {
            let q = p.clone();
            let Ok(Some((b, w, h))) = gtk::gio::spawn_blocking(move || match q.to_str().and_then(|s| s.strip_suffix("#blur")) {
                Some(src) => blurred(Path::new(src)),
                None => ambient(&q),
            })
            .await
            else {
                return;
            };
            let Some(this) = this.upgrade() else { return };
            let t = rgb_texture(b, w, h);
            let imp = this.imp();
            {
                let mut c = imp.cache.borrow_mut();
                if c.len() > 64 {
                    c.clear();
                }
                c.insert(p.clone(), t.clone());
            }
            // only if still wanted (fast browsing skips the ones passed by)
            if imp.want.borrow().as_ref() == Some(&p) {
                this.set_texture(Some(t));
            }
        });
    }

    fn set_texture(&self, t: Option<gdk::Texture>) {
        let imp = self.imp();
        if imp.cur.borrow().as_ref() == t.as_ref() {
            return;
        }
        let shown = imp.cur.borrow().clone();
        imp.prev.replace(shown);
        imp.cur.replace(t);
        imp.start.set(0);
        imp.mix.set(0.0);
        if imp.ticking.replace(true) {
            return;
        }
        self.add_tick_callback(|w, clock| {
            let imp = w.imp();
            let now = clock.frame_time();
            if imp.start.get() == 0 {
                imp.start.set(now);
            }
            let m = ((now - imp.start.get()) as f64 / FADE_US).min(1.0);
            imp.mix.set(m);
            w.queue_draw();
            if m >= 1.0 {
                imp.ticking.set(false);
                imp.prev.replace(None);
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    /// Stage (false, Wallpapers tab) or the blurred focused card (true, Layouts and Taskbars).
    /// Switching starts from the bare base and fades the next image in.
    pub fn set_blur(&self, on: bool) {
        let imp = self.imp();
        if imp.blur.replace(on) != on {
            imp.cur.replace(None);
            imp.prev.replace(None);
            imp.want.replace(None);
            self.queue_draw();
        }
    }

    /// Free GPU memory while hidden.
    pub fn clear(&self) {
        let imp = self.imp();
        imp.cur.replace(None);
        imp.prev.replace(None);
        imp.want.replace(None);
        imp.cache.borrow_mut().clear();
    }

    fn draw(&self, snap: &gtk::Snapshot) {
        let imp = self.imp();
        let (w, h) = (self.width() as f32, self.height() as f32);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let full = graphene::Rect::new(0.0, 0.0, w, h);
        snap.append_color(&gdk::RGBA::new(BASE.0, BASE.1, BASE.2, 1.0), &full);
        if imp.blur.get() {
            self.draw_blur(snap, &full);
            return;
        }

        // ambient light: the focused wallpaper's colour field, seen only through the halo and the
        // floor pool (a mask), cross-fading between wallpapers
        let (prev, cur) = (imp.prev.borrow().clone(), imp.cur.borrow().clone());
        if prev.is_some() || cur.is_some() {
            let e = ease_in_out(imp.mix.get());
            snap.push_mask(gsk::MaskMode::Alpha);
            if let Some(p) = prev.as_ref() {
                // fading to nothing (e.g. into Layouts): the old light dims out instead of popping
                let o = if cur.is_some() { 1.0 } else { 1.0 - e };
                snap.push_opacity(o);
                snap.append_scaled_texture(p, gsk::ScalingFilter::Linear, &full);
                snap.pop();
            }
            if let Some(c) = cur.as_ref() {
                snap.push_opacity(e);
                snap.append_scaled_texture(c, gsk::ScalingFilter::Linear, &full);
                snap.pop();
            }
            snap.pop();
            let white = (1.0, 1.0, 1.0);
            radial(snap, &full, (GLOW.0, GLOW.1, GLOW.2, GLOW.3), &bell(GLOW.4, white));
            radial(snap, &full, (FLOOR.0, FLOOR.1, FLOOR.2, FLOOR.3), &bell(FLOOR.4, white));
            snap.pop();
        }

        // studio top light, then the vignette that sinks the edges back into black
        radial(snap, &full, (TOP.0, TOP.1, TOP.2, TOP.3), &bell(TOP.4, (0.86, 0.89, 1.0)));
        let k = BASE;
        let vig = [
            gsk::ColorStop::new(0.0, gdk::RGBA::new(k.0, k.1, k.2, 0.0)),
            gsk::ColorStop::new(0.45, gdk::RGBA::new(k.0, k.1, k.2, 0.0)),
            gsk::ColorStop::new(0.65, gdk::RGBA::new(k.0, k.1, k.2, VIGNETTE.4 * 0.2)),
            gsk::ColorStop::new(0.85, gdk::RGBA::new(k.0, k.1, k.2, VIGNETTE.4 * 0.62)),
            gsk::ColorStop::new(1.0, gdk::RGBA::new(k.0, k.1, k.2, VIGNETTE.4)),
        ];
        radial(snap, &full, (VIGNETTE.0, VIGNETTE.1, VIGNETTE.2, VIGNETTE.3), &vig);

        // static film grain, one texel per device pixel
        let grain = imp.grain.borrow_mut().get_or_insert_with(grain_texture).clone();
        let scale = self.native().and_then(|n| n.surface()).map_or(self.scale_factor() as f64, |s| s.scale());
        let tile = (GRAIN_N as f64 / scale.max(1.0)) as f32;
        let tile_rect = graphene::Rect::new(0.0, 0.0, tile, tile);
        snap.push_repeat(&full, Some(&tile_rect));
        snap.append_scaled_texture(&grain, gsk::ScalingFilter::Nearest, &tile_rect);
        snap.pop();
    }
}

impl Backdrop {
    /// Layouts / Taskbars: the focused card blurred over the whole screen, darkened for contrast
    /// (a little more at the top and bottom, where the toolbar and the caption are).
    fn draw_blur(&self, snap: &gtk::Snapshot, full: &graphene::Rect) {
        let imp = self.imp();
        let (w, h) = (full.width(), full.height());
        // slightly larger than the screen: the blurred edges never show
        let big = graphene::Rect::new(-w * 0.04, -h * 0.04, w * 1.08, h * 1.08);
        let e = ease_in_out(imp.mix.get()) as f32;
        if let Some(p) = imp.prev.borrow().as_ref() {
            snap.append_scaled_texture(p, gsk::ScalingFilter::Linear, &big);
        }
        if let Some(c) = imp.cur.borrow().as_ref() {
            snap.push_opacity(e as f64);
            snap.append_scaled_texture(c, gsk::ScalingFilter::Linear, &big);
            snap.pop();
        }
        snap.append_color(&gdk::RGBA::new(0.02, 0.02, 0.04, 0.46), full);
        let st = [
            gsk::ColorStop::new(0.0, gdk::RGBA::new(0.0, 0.0, 0.0, 0.35)),
            gsk::ColorStop::new(0.22, gdk::RGBA::new(0.0, 0.0, 0.0, 0.0)),
            gsk::ColorStop::new(0.78, gdk::RGBA::new(0.0, 0.0, 0.0, 0.0)),
            gsk::ColorStop::new(1.0, gdk::RGBA::new(0.0, 0.0, 0.0, 0.45)),
        ];
        snap.append_linear_gradient(full, &graphene::Point::new(0.0, 0.0), &graphene::Point::new(0.0, h), &st);
    }
}

// ───────────────────────────── Hero

#[derive(Clone, Copy, PartialEq, Default)]
pub enum HeroMode {
    #[default]
    Off,
    /// card (x, bottom y, width, height, slant) → full screen
    Grow([f64; 5]),
    Peek,
}

mod himp {
    use super::*;

    #[derive(Default)]
    pub struct Hero {
        pub tex: RefCell<Option<gdk::Texture>>,
        pub mode: Cell<HeroMode>,
        pub start: Cell<i64>,
        pub t: Cell<f64>,
        pub dur_us: Cell<f64>,
        pub reverse: Cell<bool>,
        pub done: RefCell<Option<Box<dyn FnOnce()>>>,
        pub tick: RefCell<Option<gtk::TickCallbackId>>,
        pub linked: RefCell<Option<gtk::Widget>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Hero {
        const NAME: &'static str = "AndalusHero";
        type Type = super::Hero;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Hero {}

    impl WidgetImpl for Hero {
        fn snapshot(&self, snap: &gtk::Snapshot) {
            self.obj().draw(snap);
        }
    }
}

glib::wrapper! {
    pub struct Hero(ObjectSubclass<himp::Hero>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Hero {
    fn default() -> Self {
        let h: Self = glib::Object::new();
        h.set_can_target(false);
        h.set_hexpand(true);
        h.set_vexpand(true);
        h
    }
}

impl Hero {
    /// The UI under the hero: it fades out as the hero comes in (and back).
    pub fn link(&self, w: &impl IsA<gtk::Widget>) {
        self.imp().linked.replace(Some(w.as_ref().clone()));
    }

    fn sync_linked(&self) {
        let imp = self.imp();
        if let Some(l) = imp.linked.borrow().as_ref() {
            let t = imp.t.get();
            l.set_opacity(match imp.mode.get() {
                HeroMode::Off => 1.0,
                HeroMode::Peek => 1.0 - ease_out(t),
                HeroMode::Grow(_) => 1.0 - ease_in_out((t / 0.45).min(1.0)),
            });
        }
    }

    pub fn mode(&self) -> HeroMode {
        self.imp().mode.get()
    }

    /// Progress of the current animation, 0..1 (eased).
    pub fn progress(&self) -> f64 {
        self.imp().t.get()
    }

    /// Replace the image (e.g. the full-size one arrives while growing from the thumbnail).
    pub fn set_texture(&self, t: gdk::Texture) {
        self.imp().tex.replace(Some(t));
        self.queue_draw();
    }

    /// Animate `mode` in (or out with `reverse`) over `ms`; `done` runs at the end.
    pub fn run(&self, mode: HeroMode, tex: Option<gdk::Texture>, ms: f64, reverse: bool, done: impl FnOnce() + 'static) {
        let imp = self.imp();
        if let Some(t) = tex {
            imp.tex.replace(Some(t));
        }
        let taken = imp.tick.borrow_mut().take();
        if let Some(id) = taken {
            id.remove();
        }
        imp.mode.set(mode);
        imp.start.set(0);
        imp.dur_us.set(ms * 1000.0);
        imp.reverse.set(reverse);
        imp.done.replace(Some(Box::new(done)));
        let id = self.add_tick_callback(|w, clock| {
            let imp = w.imp();
            let now = clock.frame_time();
            if imp.start.get() == 0 {
                imp.start.set(now);
            }
            let raw = ((now - imp.start.get()) as f64 / imp.dur_us.get()).min(1.0);
            imp.t.set(if imp.reverse.get() { 1.0 - raw } else { raw });
            w.sync_linked();
            w.queue_draw();
            if raw >= 1.0 {
                imp.tick.borrow_mut().take();
                let taken = imp.done.borrow_mut().take();
        if let Some(d) = taken {
                    d();
                }
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
        imp.tick.replace(Some(id));
    }

    pub fn reset(&self) {
        let imp = self.imp();
        let taken = imp.tick.borrow_mut().take();
        if let Some(id) = taken {
            id.remove();
        }
        imp.done.replace(None);
        imp.mode.set(HeroMode::Off);
        imp.tex.replace(None);
        imp.t.set(0.0);
        self.sync_linked();
        self.queue_draw();
    }

    fn draw(&self, snap: &gtk::Snapshot) {
        let imp = self.imp();
        let Some(tex) = imp.tex.borrow().clone() else { return };
        let (w, h) = (self.width() as f64, self.height() as f64);
        match imp.mode.get() {
            HeroMode::Off => {}
            HeroMode::Peek => {
                let e = ease_out(imp.t.get());
                snap.push_opacity(e);
                snap.append_scaled_texture(&tex, gsk::ScalingFilter::Trilinear, &graphene::Rect::new(0.0, 0.0, w as f32, h as f32));
                snap.pop();
            }
            HeroMode::Grow([cx, cyb, cw, ch, ck]) => {
                let e = ease_in_out(imp.t.get());
                let lerp = |a: f64, b: f64| a + (b - a) * e;
                // bounding box of the card -> the screen; the slant straightens as it grows
                let (l, r) = (lerp(cx, 0.0), lerp(cx + cw + ck, w));
                let (t, b) = (lerp(cyb - ch, 0.0), lerp(cyb, h));
                let k = ck * (1.0 - e);
                let pb = gsk::PathBuilder::new();
                pb.move_to(l as f32, b as f32);
                pb.line_to((r - k) as f32, b as f32);
                pb.line_to(r as f32, t as f32);
                pb.line_to((l + k) as f32, t as f32);
                pb.close();
                let path = pb.to_path();
                // soft shadow under the growing card, gone at full screen
                if e < 0.98 {
                    snap.push_opacity(0.55 * (1.0 - e));
                    snap.push_blur(30.0);
                    snap.append_fill(&path, gsk::FillRule::Winding, &gdk::RGBA::new(0.0, 0.0, 0.0, 1.0));
                    snap.pop();
                    snap.pop();
                }
                snap.push_fill(&path, gsk::FillRule::Winding);
                // the image cover-fits the box as it grows, exactly like the card did
                let (bw, bh) = (r - l, b - t);
                let (tw, th) = (tex.width() as f64, tex.height() as f64);
                let s = (bw / tw).max(bh / th);
                let (dw, dh) = (tw * s, th * s);
                let rect = graphene::Rect::new((l + (bw - dw) / 2.0) as f32, (t + (bh - dh) / 2.0) as f32, dw as f32, dh as f32);
                snap.append_scaled_texture(&tex, gsk::ScalingFilter::Trilinear, &rect);
                snap.pop();
            }
        }
    }
}
