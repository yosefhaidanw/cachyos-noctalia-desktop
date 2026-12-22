//! The picker's stage, drawn around the normal UI:
//! - `Backdrop`, under the UI: a wallpaper softly blurred over the whole screen and lightly
//!   dimmed (more for bright pictures, a little more at the top and bottom where the toolbar and
//!   the caption are), cross-fading when it changes, with a faint film grain against banding.
//!   Wallpapers tab: the focused wallpaper (a live preview while browsing: it starts as the one
//!   on the desktop now, so the picker opens as a frosted pane over your own desktop). Layouts
//!   and Taskbars tabs: the focused card.
//! - `Hero`, above the UI: the focused card growing into the full-screen wallpaper when applied
//!   with Enter (the slant straightens as it grows), and the full-screen peek (hold P).
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, prelude::*};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Size of the blurred copy (the GPU scales it up; the blur hides the low resolution).
const BLUR_W: u32 = 320;
const BLUR_H: u32 = 180;
/// Blur radius (sigma, in pixels of the copy) of the backdrop: soft, the picture stays legible.
const BACKDROP_SIGMA: f32 = 6.0;
const FADE_US: f64 = 320_000.0;
/// Shown under the picture while it loads, and around it.
const BASE: (f32, f32, f32) = (0.035, 0.035, 0.045);
/// Dimming: the picture's mean luminance is brought down towards `DIM_LUMA` (bright pictures are
/// dimmed more, dark ones hardly at all), within `DIM_RANGE` (alpha of a near-black layer).
const DIM_LUMA: f32 = 0.34;
const DIM_RANGE: (f32, f32) = (0.12, 0.55);
/// Extra shade behind the toolbar (top) and the caption and key hints (bottom).
const SHADE_TOP: f32 = 0.30;
const SHADE_BOTTOM: f32 = 0.50;
/// Film grain: tile size in device pixels and strength.
const GRAIN_N: u32 = 256;
const GRAIN_A: f64 = 0.035;

fn ease_in_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

fn blur_rgb(path: &Path, sigma: f32) -> Option<image::RgbImage> {
    let img = crate::library::open_image(path)?;
    let small = img.resize_to_fill(BLUR_W, BLUR_H, image::imageops::FilterType::Triangle).to_rgb8();
    Some(image::imageops::blur(&small, sigma))
}

/// Small, heavily blurred copy of an image (the glass clock refracts it). Runs off the UI thread.
pub fn blurred(path: &Path) -> Option<(Vec<u8>, u32, u32)> {
    let b = blur_rgb(path, 9.0)?;
    Some((b.into_raw(), BLUR_W, BLUR_H))
}

/// The backdrop's copy of an image and how much to dim it (see `DIM_*`). Off the UI thread.
pub fn backdrop_image(path: &Path) -> Option<(Vec<u8>, u32, u32, f32)> {
    let b = blur_rgb(path, BACKDROP_SIGMA)?;
    let lin = |v: u8| (v as f32 / 255.0).powf(2.2);
    let n = (b.width() * b.height()).max(1) as f32;
    let mean = b.pixels().map(|p| 0.2126 * lin(p[0]) + 0.7152 * lin(p[1]) + 0.0722 * lin(p[2])).sum::<f32>() / n;
    // in perceived lightness (gamma back), so the result looks equally bright for any picture
    let l = mean.powf(1.0 / 2.2);
    let dim = (1.0 - DIM_LUMA / l.max(1e-3)).clamp(DIM_RANGE.0, DIM_RANGE.1);
    Some((b.into_raw(), BLUR_W, BLUR_H, dim))
}

/// The last desktop backdrop, kept on disk (~170 KB): the next open shows it at once, before the
/// current wallpaper is decoded, and when no wallpaper can be found or read at all.
fn persisted_file() -> PathBuf {
    crate::paths::cache_dir().join("backdrop.bin")
}

fn save_persisted(b: &[u8], w: u32, h: u32, dim: f32) {
    let mut out = Vec::with_capacity(16 + b.len());
    out.extend_from_slice(b"ABD1");
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&dim.to_le_bytes());
    out.extend_from_slice(b);
    let f = persisted_file();
    // the same backdrop as on disk (the usual case: the desktop's wallpaper did not change): no
    // rewrite of the ~170 KB file at each open of the picker
    use std::hash::{Hash, Hasher};
    let hash = |d: &[u8]| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        d.hash(&mut h);
        h.finish()
    };
    static SAVED: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);
    let mut saved = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    let h = hash(&out);
    if saved.is_none() {
        *saved = std::fs::read(&f).ok().map(|d| hash(&d));
    }
    if *saved == Some(h) && f.exists() {
        return;
    }
    let _ = std::fs::create_dir_all(crate::paths::cache_dir());
    let tmp = f.with_extension("tmp");
    if std::fs::write(&tmp, out).is_ok() && std::fs::rename(tmp, &f).is_ok() {
        *saved = Some(h);
    }
}

fn load_persisted() -> Option<(Vec<u8>, u32, u32, f32)> {
    let d = std::fs::read(persisted_file()).ok()?;
    if d.len() < 16 || &d[..4] != b"ABD1" {
        return None;
    }
    let u = |i: usize| u32::from_le_bytes(d[i..i + 4].try_into().unwrap());
    let (w, h) = (u(4), u(8));
    let dim = f32::from_le_bytes(d[12..16].try_into().ok()?);
    (d.len() == 16 + (w * h * 3) as usize && w > 0 && h > 0).then(|| (d[16..].to_vec(), w, h, dim))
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

fn rgb_texture(b: Vec<u8>, w: u32, h: u32) -> gdk::Texture {
    gdk::MemoryTexture::new(w as i32, h as i32, gdk::MemoryFormat::R8g8b8, &glib::Bytes::from_owned(b), (w * 3) as usize)
        .upcast()
}

/// A blurred picture and its dimming.
type Shot = (gdk::Texture, f32);

// ───────────────────────────── Backdrop

mod bimp {
    use super::*;

    pub type WidthFn = Rc<dyn Fn(i32)>;

    #[derive(Default)]
    pub struct Backdrop {
        pub cur: RefCell<Option<Shot>>,
        pub prev: RefCell<Option<Shot>>,
        pub start: Cell<i64>,
        pub mix: Cell<f64>,
        pub want: RefCell<Option<PathBuf>>,
        pub cache: RefCell<HashMap<PathBuf, Shot>>,
        /// pictures being decoded by `prefetch`
        pub loading: RefCell<std::collections::HashSet<PathBuf>>,
        pub ticking: Cell<bool>,
        pub grain: RefCell<Option<gdk::Texture>>,
        /// called (from idle) when the stage's width changes: the toolbar fits itself to it
        pub on_width: RefCell<Option<WidthFn>>,
        pub width: Cell<i32>,
        /// the pictures shown are the desktop's: keep the last one on disk (see `persisted_file`)
        pub persist: Cell<bool>,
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

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            if self.width.replace(width) != width {
                if let Some(f) = self.on_width.borrow().clone() {
                    // not during the allocation itself: the callback changes what is visible
                    glib::idle_add_local_once(move || f(width));
                }
            }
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
    /// Show the image at `path` (a thumbnail or the wallpaper itself), blurred and dimmed.
    /// Cached; decoded on a worker the first time.
    pub fn show_image(&self, path: Option<PathBuf>) {
        self.show(path, self.imp().persist.get());
    }

    /// Show a wallpaper the user is only looking at (the live preview while browsing): like
    /// `show_image`, but never kept as the desktop's last backdrop.
    pub fn show_preview(&self, path: Option<PathBuf>) {
        self.show(path, false);
    }

    /// Decode pictures into the cache without showing them (the neighbours of the focused card,
    /// so moving on shows them at once). At most a few at a time; already cached ones are skipped.
    pub fn prefetch(&self, paths: Vec<PathBuf>) {
        let imp = self.imp();
        for p in paths {
            if imp.cache.borrow().contains_key(&p) || !imp.loading.borrow_mut().insert(p.clone()) {
                continue;
            }
            let this = self.downgrade();
            glib::spawn_future_local(async move {
                let q = p.clone();
                let res = gtk::gio::spawn_blocking(move || backdrop_image(&q)).await;
                let Some(this) = this.upgrade() else { return };
                this.imp().loading.borrow_mut().remove(&p);
                if let Ok(Some((b, w, h, dim))) = res {
                    this.remember(p.clone(), (rgb_texture(b, w, h), dim));
                    if this.imp().want.borrow().as_ref() == Some(&p) {
                        let s = this.imp().cache.borrow().get(&p).cloned();
                        this.set_shot(s);
                    }
                }
            });
        }
    }

    fn remember(&self, p: PathBuf, s: Shot) {
        let mut c = self.imp().cache.borrow_mut();
        if c.len() > 64 {
            c.clear();
        }
        c.insert(p, s);
    }

    fn show(&self, path: Option<PathBuf>, persist: bool) {
        let imp = self.imp();
        if *imp.want.borrow() == path && (path.is_some() || imp.cur.borrow().is_some()) {
            return;
        }
        imp.want.replace(path.clone());
        let Some(p) = path else {
            // no picture found: the desktop's last one rather than nothing
            self.set_shot(if persist { self.persisted() } else { None });
            return;
        };
        if let Some(s) = imp.cache.borrow().get(&p).cloned() {
            self.set_shot(Some(s));
            return;
        }
        if imp.loading.borrow().contains(&p) {
            return; // a prefetch is decoding it: shown when it lands (it checks `want`)
        }
        if persist && imp.cur.borrow().is_none() {
            // the last desktop backdrop while this one is decoded (the same picture, usually)
            if let Some(s) = self.persisted() {
                self.set_shot(Some(s));
            }
        }
        let this = self.downgrade();
        glib::spawn_future_local(async move {
            let q = p.clone();
            let res = gtk::gio::spawn_blocking(move || {
                let r = backdrop_image(&q);
                if let (Some((b, w, h, dim)), true) = (r.as_ref(), persist) {
                    save_persisted(b, *w, *h, *dim);
                }
                r
            })
            .await;
            let Ok(Some((b, w, h, dim))) = res else {
                // unreadable picture: keep what is shown (the last backdrop), never black
                if let Some(this) = this.upgrade() {
                    if this.imp().cur.borrow().is_none() && persist {
                        this.set_shot(this.persisted());
                    }
                }
                return;
            };
            let Some(this) = this.upgrade() else { return };
            let s = (rgb_texture(b, w, h), dim);
            let imp = this.imp();
            this.remember(p.clone(), s.clone());
            // only if still wanted (fast browsing skips the ones passed by)
            if imp.want.borrow().as_ref() == Some(&p) {
                this.set_shot(Some(s));
            }
        });
    }

    fn set_shot(&self, s: Option<Shot>) {
        let imp = self.imp();
        if imp.cur.borrow().as_ref().map(|c| &c.0) == s.as_ref().map(|c| &c.0) {
            return;
        }
        let shown = imp.cur.borrow().clone();
        imp.prev.replace(shown);
        imp.cur.replace(s);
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

    /// A picture is shown or on its way.
    pub fn has_picture(&self) -> bool {
        self.imp().want.borrow().is_some() || self.imp().cur.borrow().is_some()
    }

    /// Keep the shown pictures as the desktop's last backdrop (the Wallpapers tab), or not.
    pub fn set_persist(&self, on: bool) {
        self.imp().persist.set(on);
    }

    fn persisted(&self) -> Option<Shot> {
        let (b, w, h, dim) = load_persisted()?;
        Some((rgb_texture(b, w, h), dim))
    }

    /// Call `f` with the stage's width whenever it changes (the screen's width: it fills it).
    pub fn connect_width(&self, f: impl Fn(i32) + 'static) {
        self.imp().on_width.replace(Some(Rc::new(f)));
    }

    /// Free GPU memory while hidden.
    pub fn clear(&self) {
        let imp = self.imp();
        imp.cur.replace(None);
        imp.prev.replace(None);
        imp.want.replace(None);
        imp.cache.borrow_mut().clear();
        imp.loading.borrow_mut().clear();
    }

    fn draw(&self, snap: &gtk::Snapshot) {
        let (w, h) = (self.width() as f32, self.height() as f32);
        let scale = self.native().and_then(|n| n.surface()).map_or(self.scale_factor() as f64, |s| s.scale());
        let imp = self.imp();
        let (prev, cur) = (imp.prev.borrow().clone(), imp.cur.borrow().clone());
        let grain = imp.grain.borrow_mut().get_or_insert_with(grain_texture).clone();
        paint(snap, w, h, scale, prev.as_ref(), cur.as_ref(), ease_in_out(imp.mix.get()) as f32, &grain);
    }
}

/// The backdrop: `prev` fading into `cur` (`e` = 0..1), the dimming, the shades, the grain.
#[allow(clippy::too_many_arguments)]
fn paint(snap: &gtk::Snapshot, w: f32, h: f32, scale: f64, prev: Option<&Shot>, cur: Option<&Shot>, e: f32, grain: &gdk::Texture) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let full = graphene::Rect::new(0.0, 0.0, w, h);
    snap.append_color(&gdk::RGBA::new(BASE.0, BASE.1, BASE.2, 1.0), &full);
    // no picture at all (no wallpaper found): a calm neutral gradient instead of plain black,
    // a soft light from the top left
    if prev.is_none() && cur.is_none() {
        let calm = [
            gsk::ColorStop::new(0.0, gdk::RGBA::new(0.20, 0.21, 0.24, 1.0)),
            gsk::ColorStop::new(0.55, gdk::RGBA::new(0.09, 0.095, 0.11, 1.0)),
            gsk::ColorStop::new(1.0, gdk::RGBA::new(BASE.0, BASE.1, BASE.2, 1.0)),
        ];
        snap.append_radial_gradient(&full, &graphene::Point::new(w * 0.3, h * 0.15), w * 0.9, h * 1.1, 0.0, 1.0, &calm);
    }
    // slightly larger than the screen: the blurred edges never show
    let big = graphene::Rect::new(-w * 0.03, -h * 0.03, w * 1.06, h * 1.06);
    // fading to nothing: the old picture dims out instead of popping
    let po = if cur.is_some() { 1.0 } else { 1.0 - e };
    for (s, o) in [(prev, po), (cur, e)] {
        let Some((t, _)) = s else { continue };
        snap.push_opacity(o as f64);
        snap.append_scaled_texture(t, gsk::ScalingFilter::Linear, &big);
        snap.pop();
    }
    // the dimming follows the pictures' cross-fade
    let dim_of = |s: Option<&Shot>| s.map_or(0.0, |s| s.1);
    let dim = match (prev, cur) {
        (Some(_), Some(_)) => dim_of(prev) + (dim_of(cur) - dim_of(prev)) * e,
        (None, Some(_)) => dim_of(cur),
        (Some(_), None) => dim_of(prev),
        (None, None) => 0.0,
    };
    let k = (0.015, 0.015, 0.025);
    snap.append_color(&gdk::RGBA::new(k.0, k.1, k.2, dim), &full);
    let shade = [
        gsk::ColorStop::new(0.0, gdk::RGBA::new(k.0, k.1, k.2, SHADE_TOP)),
        gsk::ColorStop::new(0.16, gdk::RGBA::new(k.0, k.1, k.2, 0.0)),
        gsk::ColorStop::new(0.66, gdk::RGBA::new(k.0, k.1, k.2, 0.0)),
        gsk::ColorStop::new(0.86, gdk::RGBA::new(k.0, k.1, k.2, SHADE_BOTTOM * 0.7)),
        gsk::ColorStop::new(1.0, gdk::RGBA::new(k.0, k.1, k.2, SHADE_BOTTOM)),
    ];
    snap.append_linear_gradient(&full, &graphene::Point::new(0.0, 0.0), &graphene::Point::new(0.0, h), &shade);
    // a light vignette keeps the eye in the middle
    let vig = [
        gsk::ColorStop::new(0.0, gdk::RGBA::new(k.0, k.1, k.2, 0.0)),
        gsk::ColorStop::new(0.6, gdk::RGBA::new(k.0, k.1, k.2, 0.0)),
        gsk::ColorStop::new(1.0, gdk::RGBA::new(k.0, k.1, k.2, 0.28)),
    ];
    let centre = graphene::Point::new(w * 0.5, h * 0.5);
    snap.append_radial_gradient(&full, &centre, w * 0.75, h * 0.85, 0.0, 1.0, &vig);
    // static film grain, one texel per device pixel
    let tile = (GRAIN_N as f64 / scale.max(1.0)) as f32;
    let tile_rect = graphene::Rect::new(0.0, 0.0, tile, tile);
    snap.push_repeat(&full, Some(&tile_rect));
    snap.append_scaled_texture(grain, gsk::ScalingFilter::Nearest, &tile_rect);
    snap.pop();
}

/// Offscreen render of the backdrop for one picture (CLI `render-backdrop`, for checking the look).
pub fn render_png(img: &Path, out: &Path, w: u32, h: u32) -> Result<(), String> {
    gtk::init().map_err(|e| e.to_string())?;
    let (b, bw, bh, dim) = backdrop_image(img).ok_or("cannot read the image")?;
    let shot = (rgb_texture(b, bw, bh), dim);
    let snap = gtk::Snapshot::new();
    paint(&snap, w as f32, h as f32, 1.0, None, Some(&shot), 1.0, &grain_texture());
    let node = snap.to_node().ok_or("empty")?;
    let r = gsk::CairoRenderer::new();
    r.realize_for_display(&gdk::Display::default().ok_or("no display")?).map_err(|e| e.to_string())?;
    let tex = r.render_texture(&node, Some(&graphene::Rect::new(0.0, 0.0, w as f32, h as f32)));
    r.unrealize();
    tex.save_to_png(out).map_err(|e| e.to_string())?;
    println!("dim {dim:.2}");
    Ok(())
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
