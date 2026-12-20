//! The picker's stage, drawn around the normal UI:
//! - `Backdrop`, under the UI: the focused wallpaper, blurred and darkened, cross-fading as you
//!   browse (instead of a flat dark veil over the desktop).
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
    /// Show the image at `thumb` (blurred). Cached; decoded on a worker the first time.
    pub fn show_image(&self, thumb: Option<PathBuf>) {
        let imp = self.imp();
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
            let Ok(Some((b, w, h))) = gtk::gio::spawn_blocking(move || blurred(&q)).await else { return };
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
        let full = graphene::Rect::new(0.0, 0.0, w, h);
        // slightly larger than the screen: the blurred edges never show
        let big = graphene::Rect::new(-w * 0.04, -h * 0.04, w * 1.08, h * 1.08);
        snap.append_color(&gdk::RGBA::new(0.03, 0.03, 0.05, 1.0), &full);
        if let Some(p) = imp.prev.borrow().as_ref() {
            snap.append_scaled_texture(p, gsk::ScalingFilter::Linear, &big);
        }
        if let Some(c) = imp.cur.borrow().as_ref() {
            snap.push_opacity(ease_in_out(imp.mix.get()));
            snap.append_scaled_texture(c, gsk::ScalingFilter::Linear, &big);
            snap.pop();
        }
        // darken for contrast, a little more at the top and bottom where the text is
        snap.append_color(&gdk::RGBA::new(0.02, 0.02, 0.04, 0.46), &full);
        let st = [
            gsk::ColorStop::new(0.0, gdk::RGBA::new(0.0, 0.0, 0.0, 0.35)),
            gsk::ColorStop::new(0.22, gdk::RGBA::new(0.0, 0.0, 0.0, 0.0)),
            gsk::ColorStop::new(0.78, gdk::RGBA::new(0.0, 0.0, 0.0, 0.0)),
            gsk::ColorStop::new(1.0, gdk::RGBA::new(0.0, 0.0, 0.0, 0.45)),
        ];
        snap.append_linear_gradient(&full, &graphene::Point::new(0.0, 0.0), &graphene::Point::new(0.0, h), &st);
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
