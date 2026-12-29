//! Animated wallpaper transitions (swww-style), drawn on the GPU under windows and widgets.
//!
//! Plasma itself can only cross-fade. So for each change a full-screen layer-shell surface is put
//! on the *bottom* layer (on KDE the background layer is under Plasma's desktop; Noctalia's own
//! wallpaper uses bottom too): above the desktop, under every window and panel. It first shows the
//! old wallpaper, pixel-identical to what is on screen, then reveals the new one with an animated
//! mask while Noctalia/Plasma switch the real wallpaper underneath. When Plasma has finished, the
//! surface fades out and is destroyed. Clicks pass through it (empty input region). Both images are
//! decoded and cover-cropped to the screen's size on a worker thread first, so the animation itself
//! only composites two GPU textures.
//!
//! With several screens each one that changes has a surface of its own size and rate, on one time
//! line (`Run`): they start together and the real wallpaper changes once, when all are covered.
//! Screens that keep their picture are not touched. A screen unplugged on the way drops out.
use crate::noctalia::Change;
use crate::screens::{self, Screen};
use crate::{noctalia, pace, settings, visual};
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene, gsk, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// The callback run once a transition has finished.
type Done = Box<dyn FnOnce()>;

/// Every effect; "random" picks one of these each time.
/// (id, English name, Arabic name)
pub const KINDS: &[(&str, &str, &str)] = &[
    ("wipe", "Slanted wipe", "مسح مائل"),
    ("circle", "Growing circle", "دائرة تتسع"),
    ("blinds", "Slanted blinds", "ستائر مائلة"),
    ("split", "Split open", "انفتاح من الوسط"),
    ("wave", "Wave", "موجة"),
    ("tiles", "Tiles", "مربعات"),
    ("zoom", "Zoom dissolve", "تكبير وذوبان"),
    ("fade", "Fade", "تلاشٍ"),
];

// Timeline (measured with ANDALUS_TRACE=1, which logs frame times):
// 1. warm-up: the new surface is shown invisibly until the compositor gives it full-rate frames
//    and the textures are on the GPU (the first 3-4 frames come at 60 Hz);
// 2. fade the surface in (the desktop widgets, on the same layer under it, fade out);
// 3. animate the mask;
// 4. only now switch the real wallpaper: Plasma decodes the image and cross-fades (~1 s), Noctalia
//    and the apps recolour. That busy moment happens behind a still image, not during the effect;
// 5. hold until Plasma is surely done (scaled by how long the image took us to decode); nothing is
//    drawn meanwhile;
// 6. fade out (widgets fade back in).
const WARM_FRAMES: u32 = 5;
const IN_MS: f64 = 240.0;
const OUT_MS: f64 = 420.0;
const FADE_MS: f64 = 420.0; // the other screens, while the picker hands over its own
const PLASMA_FADE_MS: f64 = 1000.0; // org.kde.image ImageStackView: veryLongDuration * 2.5

#[derive(Clone, Copy, Default)]
pub struct Params {
    kind: usize,
    seed: f64,     // 0..1, varies direction / origin
    dir: f64,      // ±1
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct View {
        pub old: RefCell<Option<gdk::Texture>>,
        pub new: RefCell<Option<gdk::Texture>>,
        /// the new picture is not drawn yet (warm-up)
        pub half: Cell<bool>,
        pub t: Cell<f64>,
        pub p: Cell<Params>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for View {
        const NAME: &'static str = "AndalusTransitionView";
        type Type = super::View;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for View {}

    impl WidgetImpl for View {
        fn snapshot(&self, snap: &gtk::Snapshot) {
            self.obj().draw(snap);
        }
    }
}

glib::wrapper! {
    pub struct View(ObjectSubclass<imp::View>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

fn white(a: f32) -> gdk::RGBA {
    gdk::RGBA::new(1.0, 1.0, 1.0, a)
}

fn stops(a: f32, b: f32) -> [gsk::ColorStop; 2] {
    [gsk::ColorStop::new(0.0, white(a)), gsk::ColorStop::new(1.0, white(b))]
}

impl View {
    fn draw(&self, snap: &gtk::Snapshot) {
        let imp = self.imp();
        let (w, h) = (self.width() as f64, self.height() as f64);
        if w < 2.0 || h < 2.0 {
            return;
        }
        let full = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
        if let Some(old) = imp.old.borrow().as_ref() {
            snap.append_texture(old, &full);
        }
        let Some(new) = imp.new.borrow().clone().filter(|_| !imp.half.get()) else { return };
        let e = ease(imp.t.get());
        if e >= 1.0 {
            snap.append_texture(&new, &full);
            return;
        }
        let p = imp.p.get();
        let kind = KINDS.get(p.kind).map(|k| k.0).unwrap_or("fade");
        match kind {
            "fade" => {
                snap.push_opacity(e);
                snap.append_texture(&new, &full);
                snap.pop();
            }
            "zoom" => {
                let s = 1.07 - 0.07 * e;
                snap.push_opacity(e.powf(0.8));
                snap.push_blur((1.0 - e) * 28.0);
                snap.save();
                snap.translate(&graphene::Point::new((w / 2.0) as f32, (h / 2.0) as f32));
                snap.scale(s as f32, s as f32);
                snap.translate(&graphene::Point::new((-w / 2.0) as f32, (-h / 2.0) as f32));
                snap.append_texture(&new, &full);
                snap.restore();
                snap.pop();
                snap.pop();
            }
            _ => {
                snap.push_mask(gsk::MaskMode::Alpha);
                self.mask(snap, kind, e, p, w, h, &full);
                snap.pop();
                snap.append_texture(&new, &full);
                snap.pop();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn mask(&self, snap: &gtk::Snapshot, kind: &str, e: f64, p: Params, w: f64, h: f64, full: &graphene::Rect) {
        let fill = |path: &gsk::Path| snap.append_fill(path, gsk::FillRule::Winding, &white(1.0));
        match kind {
            "wipe" => {
                // a soft, slanted edge sweeping across the screen
                let ang: f64 = if p.dir > 0.0 { 0.0 } else { std::f64::consts::PI };
                let ang = ang + (p.seed - 0.5) * 0.7; // ±20°
                let (dx, dy) = (ang.cos(), ang.sin());
                let proj = [0.0, w * dx, h * dy, w * dx + h * dy];
                let lo = proj.iter().cloned().fold(f64::MAX, f64::min);
                let hi = proj.iter().cloned().fold(f64::MIN, f64::max);
                let f = w * 0.16;
                let edge = lo - f + e * (hi - lo + 2.0 * f);
                let a = graphene::Point::new((dx * (edge - f)) as f32, (dy * (edge - f)) as f32);
                let b = graphene::Point::new((dx * edge) as f32, (dy * edge) as f32);
                snap.append_linear_gradient(full, &a, &b, &stops(1.0, 0.0));
            }
            "circle" => {
                // origin: centre, a lower corner or the bottom middle
                let origins = [(0.5, 0.5), (0.0, 1.0), (1.0, 1.0), (0.5, 1.0), (0.5, 0.0)];
                let o = origins[((p.seed * origins.len() as f64) as usize).min(origins.len() - 1)];
                let (cx, cy) = (o.0 * w, o.1 * h);
                let far = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)]
                    .iter()
                    .map(|(x, y)| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt())
                    .fold(0.0, f64::max);
                let f = h * 0.18;
                let r = e * (far + f);
                if r > 1.0 {
                    let inner = ((r - f) / r).max(0.0) as f32;
                    let st = [gsk::ColorStop::new(inner, white(1.0)), gsk::ColorStop::new(1.0, white(0.0))];
                    snap.append_radial_gradient(
                        full,
                        &graphene::Point::new(cx as f32, cy as f32),
                        r as f32,
                        r as f32,
                        0.0,
                        1.0,
                        &st,
                    );
                }
            }
            "blinds" => {
                // slanted strips like the picker cards, opening one after another
                let n = 9.0;
                let k = h * 0.28 * p.dir;
                let span = w + k.abs();
                let bw = span / n;
                let pb = gsk::PathBuilder::new(); // one path: one mask draw instead of nine
                for i in 0..n as usize {
                    let order = if p.dir > 0.0 { i as f64 } else { n - 1.0 - i as f64 };
                    let local = ease((e * 1.7 - order / n * 0.7).clamp(0.0, 1.0));
                    if local <= 0.0 {
                        continue;
                    }
                    let x0 = -k.max(0.0) + i as f64 * bw;
                    let bwid = bw * local + 1.0;
                    pb.move_to(x0 as f32, h as f32);
                    pb.line_to((x0 + bwid) as f32, h as f32);
                    pb.line_to((x0 + bwid + k) as f32, 0.0);
                    pb.line_to((x0 + k) as f32, 0.0);
                    pb.close();
                }
                fill(&pb.to_path());
            }
            "split" => {
                // a slanted band opening from the middle
                let k = h * 0.30 * p.dir;
                let half = e * (w / 2.0 + k.abs() + 4.0);
                let c = w / 2.0 - k / 2.0;
                let pb = gsk::PathBuilder::new();
                pb.move_to((c - half) as f32, h as f32);
                pb.line_to((c + half) as f32, h as f32);
                pb.line_to((c + half + k) as f32, 0.0);
                pb.line_to((c - half + k) as f32, 0.0);
                pb.close();
                fill(&pb.to_path());
            }
            "wave" => {
                let amp = h * 0.045 * (1.0 - e * 0.6);
                let freq = std::f64::consts::TAU * 1.6 / h;
                let phase = e * 7.0 + p.seed * 6.0;
                let travel = w + 2.0 * amp;
                let edge = -amp + e * (travel + amp);
                let pb = gsk::PathBuilder::new();
                let xs = |y: f64| edge + amp * (y * freq + phase).sin();
                let flip = |x: f64| if p.dir > 0.0 { x } else { w - x };
                pb.move_to(flip(-10.0) as f32, -10.0);
                let mut y = -10.0;
                while y <= h + 10.0 {
                    pb.line_to(flip(xs(y)) as f32, y as f32);
                    y += 12.0;
                }
                pb.line_to(flip(-10.0) as f32, (h + 10.0) as f32);
                pb.close();
                fill(&pb.to_path());
            }
            "tiles" => {
                // rounded tiles popping in, spreading as a diamond from an origin
                let cell = (h / 9.0).round().max(40.0);
                let (cols, rows) = ((w / cell).ceil() as i32, (h / cell).ceil() as i32);
                let (ox, oy) = (p.seed * cols as f64, if p.dir > 0.0 { rows as f64 } else { 0.0 });
                let maxd = (cols + rows) as f64;
                let pb = gsk::PathBuilder::new();
                for r in 0..rows {
                    for c in 0..cols {
                        let d = ((c as f64 + 0.5 - ox).abs() + (r as f64 + 0.5 - oy).abs()) / maxd;
                        let local = ease(((e * 1.8) - d * 0.8).clamp(0.0, 1.0));
                        if local <= 0.0 {
                            continue;
                        }
                        let s = cell * local * 1.04;
                        let x = c as f64 * cell + (cell - s) / 2.0;
                        let y = r as f64 * cell + (cell - s) / 2.0;
                        let rect = graphene::Rect::new(x as f32, y as f32, s as f32, s as f32);
                        let rad = (cell * 0.25 * (1.0 - local)) as f32;
                        pb.add_rounded_rect(&gsk::RoundedRect::from_rect(rect, rad));
                    }
                }
                fill(&pb.to_path());
            }
            _ => snap.append_color(&white(e as f32), full),
        }
    }
}

/// Pixels ready for the GPU. Four bytes each (the fourth unused): with three, GTK has to convert
/// the whole picture on the drawing thread while it is uploaded.
pub struct Pixels {
    bytes: Vec<u8>,
    w: u32,
    h: u32,
    /// how long decoding took
    pub ms: f64,
}

/// `img` cover-cropped to w x h (what Plasma's default "Scaled and Cropped" shows).
fn crop(img: &image::DynamicImage, w: u32, h: u32) -> Pixels {
    let img = if (img.width(), img.height()) == (w, h) {
        img.to_rgba8()
    } else {
        img.resize_to_fill(w, h, image::imageops::FilterType::Triangle).to_rgba8()
    };
    let (w, h) = img.dimensions();
    Pixels { bytes: img.into_raw(), w, h, ms: 0.0 }
}

impl Pixels {
    pub fn texture(self) -> gdk::Texture {
        gdk::MemoryTexture::new(self.w as i32, self.h as i32, gdk::MemoryFormat::R8g8b8x8, &glib::Bytes::from_owned(self.bytes), (self.w * 4) as usize).upcast()
    }
}

/// Is the session locked? (KDE's org.freedesktop.ScreenSaver)
pub fn locked() -> bool {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else { return false };
    bus.call_sync(
        Some("org.freedesktop.ScreenSaver"),
        "/ScreenSaver",
        "org.freedesktop.ScreenSaver",
        "GetActive",
        None,
        Some(glib::VariantTy::new("(b)").unwrap()),
        gio::DBusCallFlags::NONE,
        400,
        None::<&gio::Cancellable>,
    )
    .ok()
    .and_then(|v| v.get::<(bool,)>())
    .map(|(b,)| b)
    .unwrap_or(false)
}

fn pick_kind(setting: &str) -> Option<usize> {
    match setting {
        "off" => None,
        "random" => {
            // never the same effect twice in a row
            static LAST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);
            let n = KINDS.len() - 1; // "fade" is only used when chosen explicitly
            let mut k = glib::random_int_range(0, n as i32) as usize;
            if k == LAST.load(std::sync::atomic::Ordering::Relaxed) {
                k = (k + 1) % n;
            }
            LAST.store(k, std::sync::atomic::Ordering::Relaxed);
            Some(k)
        }
        s => KINDS.iter().position(|k| k.0 == s).or(Some(0)),
    }
}

// The change on screen now, over all its screens.
thread_local!(static RUNNING: RefCell<Option<Rc<Run>>> = const { RefCell::new(None) });
// bumped by every new transition: a cancelled one's watchdog must not set its (older) wallpaper
thread_local!(static GEN: Cell<u64> = const { Cell::new(0) });

// asked for but not made yet (its pictures are being decoded, or its animation still runs)
thread_local!(static WAITING: RefCell<Option<(u64, Change)>> = const { RefCell::new(None) });

/// `change` starts now. One still waiting is replaced by it; returned when it was also for another
/// screen, which must get its picture all the same (at once, without an animation).
fn next_change(change: &Change) -> (u64, Option<Change>) {
    let gen = GEN.with(|g| {
        g.set(g.get() + 1); // an animation still running must not switch after this
        g.get()
    });
    let old = WAITING.with(|w| w.borrow_mut().replace((gen, change.clone())));
    (gen, old.map(|o| o.1).filter(|o| o.left_by(change)))
}

/// The change `gen` is being made: nobody has to look after it any more.
fn made(gen: u64) {
    WAITING.with(|w| {
        let mut w = w.borrow_mut();
        if w.as_ref().is_some_and(|x| x.0 == gen) {
            w.take();
        }
    });
}

/// A new change while one is still animating: drop its surfaces (its wallpaper was set, or the
/// new one replaces it).
fn cancel_running() {
    if let Some(r) = RUNNING.with(|r| r.borrow_mut().take()) {
        r.end();
    }
}

fn ensure_css() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let p = gtk::CssProvider::new();
    p.load_from_string("window.andalus-transition { background: none; }");
    if let Some(d) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

/// A transition is on screen.
pub fn busy() -> bool {
    RUNNING.with(|r| r.borrow().is_some())
}

/// The effect runs on every screen while there are few enough pixels for it (two 1440p screens or
/// one 4K); beyond that only on one, and the others fade, which costs a single picture.
const EFFECT_PX: u64 = 9_000_000;

/// One screen's part: the new picture and, for the effect, the old one under it.
struct Part {
    connector: String,
    old: Option<gdk::Texture>,
    new: gdk::Texture,
    how: How,
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    /// the animated mask, over a copy of the old picture
    Effect,
    /// the new picture fades in over the desktop
    Fade,
    /// shown at once (the picker's card has just grown into it, see `cover`)
    Cover,
}

/// Which screens get the effect: all, or only the leading one when they are too many pixels; none
/// on a machine too slow for it (`plain`, see pace.rs).
fn hows(sizes: &[(u32, u32)], lead: usize, plain: bool) -> Vec<How> {
    if plain {
        return vec![How::Fade; sizes.len()];
    }
    let total: u64 = sizes.iter().map(|(w, h)| *w as u64 * *h as u64).sum();
    (0..sizes.len()).map(|i| if total <= EFFECT_PX || i == lead { How::Effect } else { How::Fade }).collect()
}

/// Decode the pictures of a change: each file once, each size of it once (equal screens share a
/// texture). Returns per screen (old, new), and the slowest decoding time.
#[allow(clippy::type_complexity)]
fn decode_all(want: &[(PathBuf, Option<PathBuf>, (u32, u32))]) -> Option<(Vec<(Option<usize>, usize)>, Vec<Pixels>, f64)> {
    let mut jobs: Vec<(PathBuf, Vec<(u32, u32)>)> = vec![];
    for (new, old, size) in want {
        for p in std::iter::once(new).chain(old.as_ref()) {
            match jobs.iter_mut().find(|j| j.0 == *p) {
                Some(j) if j.1.contains(size) => {}
                Some(j) => j.1.push(*size),
                None => jobs.push((p.clone(), vec![*size])),
            }
        }
    }
    // one file after another: a large picture can need hundreds of MB while it is decoded
    let mut keys = vec![];
    let mut pixels = vec![];
    let mut slowest = 0f64;
    for (p, sizes) in &jobs {
        let t = std::time::Instant::now();
        let Some(img) = crate::library::open_image(p) else { continue };
        for (w, h) in sizes {
            keys.push((p.clone(), (*w, *h)));
            pixels.push(crop(&img, *w, *h));
        }
        if want.iter().any(|x| x.0 == *p) {
            slowest = slowest.max(t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    let at = |p: &PathBuf, size: (u32, u32)| keys.iter().position(|k| k.0 == *p && k.1 == size);
    let parts = want.iter().map(|(n, o, size)| Some((o.as_ref().and_then(|o| at(o, *size)), at(n, *size)?))).collect::<Option<Vec<_>>>()?;
    Some((parts, pixels, slowest))
}

/// Change wallpapers with an animated transition on every screen concerned, each at its own size,
/// then call `done`. A plain change when transitions are off, the screen is locked, nothing would
/// be seen to change, or a picture cannot be read. `lead`: the connector the user looks at (the
/// picker's), else the main screen.
pub fn play(app: &gtk::Application, change: Change, lead: Option<String>, done: impl FnOnce() + 'static) {
    let app = app.clone();
    let hold = app.hold();
    let (gen, left) = next_change(&change);
    let plain = pace::plain_change();
    glib::spawn_future_local(async move {
        // everything that reads files, asks the locker or decodes happens on a worker
        let c = change.clone();
        let ready = gio::spawn_blocking(move || {
            if let Some(l) = left {
                l.set();
            }
            let st = settings::load();
            settings::touch("wall");
            let kind = pick_kind(&st.transition);
            for (s, p) in &c.walls {
                eprintln!("andalus-desktop: wallpaper -> {} on {} (transition {:?})", p.display(), s.connector, kind.map(|k| KINDS[k].0));
            }
            let kind = kind?;
            if locked() {
                return None;
            }
            let l = screens::list();
            let shown = noctalia::wallpapers(&l);
            let moving: Vec<&(Screen, PathBuf)> =
                c.walls.iter().filter(|(s, p)| shown.get(&s.connector).map(PathBuf::from).as_ref() != Some(p)).collect();
            let sizes: Vec<(u32, u32)> = moving.iter().map(|(s, _)| s.px()).collect();
            let at = |f: &dyn Fn(&Screen) -> bool| moving.iter().position(|(s, _)| f(s));
            let first = lead.as_ref().and_then(|c| at(&|s| s.connector == *c)).or_else(|| at(&|s| s.main)).unwrap_or(0);
            let how = hows(&sizes, first, plain);
            let want: Vec<_> = moving
                .iter()
                .zip(&how)
                .zip(&sizes)
                .map(|(((s, p), h), size)| (p.clone(), shown.get(&s.connector).map(PathBuf::from).filter(|_| *h == How::Effect), *size))
                .collect();
            if want.is_empty() {
                return None;
            }
            let (parts, pixels, ms) = decode_all(&want)?;
            let on: Vec<String> = moving.iter().map(|(s, _)| s.connector.clone()).collect();
            Some((on, how, parts, pixels, ms, kind, st.transition_ms.clamp(400, 4000) as f64))
        })
        .await;
        if GEN.with(|g| g.get()) != gen {
            done(); // a newer change was asked for while this one was being decoded
            drop(hold);
            return;
        }
        let Ok(Some((on, how, parts, pixels, dec_ms, kind, ms))) = ready else {
            cancel_running();
            made(gen);
            let _ = gio::spawn_blocking(move || change.set()).await;
            done();
            drop(hold);
            return;
        };
        let tex: Vec<gdk::Texture> = pixels.into_iter().map(Pixels::texture).collect();
        let parts = on
            .into_iter()
            .zip(how)
            .zip(parts)
            .map(|((connector, how), (o, n))| Part { connector, old: o.map(|i| tex[i].clone()), new: tex[n].clone(), how })
            .collect();
        show(&app, change, parts, Some(kind), ms, dec_ms, None, Box::new(done), hold);
    });
}

/// The pictures for the other screens that change together with the picker's (see `cover`).
#[derive(Default)]
pub struct Others {
    /// connector and which of `pixels`; None: the picker's own texture fits
    on: Vec<(String, Option<usize>)>,
    pixels: Vec<Pixels>,
    ms: f64,
}

/// Decode what the screens other than `connector` (`have`: its size) need for `change`, while the
/// picker's card is still growing. Off the GTK thread.
pub fn others(change: &Change, connector: &str, have: (u32, u32)) -> Others {
    let shown = noctalia::wallpapers(&screens::list());
    let path = change.walls.iter().find(|(s, _)| s.connector == connector).map(|(_, p)| p);
    let moving = change.walls.iter().filter(|(s, p)| s.connector != connector && shown.get(&s.connector).map(PathBuf::from).as_ref() != Some(p));
    let (same, own): (Vec<_>, Vec<_>) = moving.partition(|(s, p)| s.px() == have && Some(p) == path);
    let mut on: Vec<(String, Option<usize>)> = same.into_iter().map(|(s, _)| (s.connector.clone(), None)).collect();
    let want: Vec<_> = own.iter().map(|(s, p)| (p.clone(), None, s.px())).collect();
    // (unreadable: that screen changes without a fade)
    let (ix, pixels, ms) = decode_all(&want).unwrap_or_default();
    on.extend(own.iter().zip(ix).map(|((s, _), (_, n))| (s.connector.clone(), Some(n))));
    Others { on, pixels, ms }
}

/// Hand-over from the picker's "card grows into the wallpaper": the picker already shows `tex`
/// (the new wallpaper, screen size) full screen on `connector`. Put the same image on the bottom
/// layer there, call `ready` once it is on screen (the picker can then fade away), switch the real
/// wallpaper under it and fade it out when Plasma is done. The `others` fade over meanwhile.
pub fn cover(app: &gtk::Application, change: Change, connector: String, tex: gdk::Texture, dec_ms: f64, others: Others, ready: impl FnOnce() + 'static) {
    let hold = app.hold();
    let (_, left) = next_change(&change);
    std::thread::spawn(move || {
        if let Some(l) = left {
            l.set();
        }
        settings::touch("wall")
    });
    for (s, p) in &change.walls {
        eprintln!("andalus-desktop: wallpaper -> {} on {} (grow from card)", p.display(), s.connector);
    }
    let ms = dec_ms.max(others.ms);
    let more: Vec<gdk::Texture> = others.pixels.into_iter().map(Pixels::texture).collect();
    let mut parts = vec![Part { connector, old: None, new: tex.clone(), how: How::Cover }];
    parts.extend(others.on.into_iter().map(|(connector, i)| Part {
        connector,
        old: None,
        new: i.map_or(&tex, |i| &more[i]).clone(),
        how: How::Fade,
    }));
    show(app, change, parts, None, 0.0, ms, Some(Box::new(ready)), Box::new(|| {}), hold);
}

/// Texture of a wallpaper for a screen of `size` pixels (cover-cropped like Plasma does). Off the
/// GTK thread.
pub fn screen_texture(path: &Path, size: (u32, u32)) -> Option<Pixels> {
    let t = std::time::Instant::now();
    let mut p = crop(&crate::library::open_image(path)?, size.0, size.1);
    p.ms = t.elapsed().as_secs_f64() * 1000.0;
    Some(p)
}

/// One change on all its screens. Each screen draws at its own rate, on its own frame clock, but
/// they all follow one time line: it starts when every surface has been drawn (`began`), so the
/// screens move together; what must happen once (the real change, the end) is decided here.
struct Run {
    gen: u64,
    change: Change,
    wins: RefCell<Vec<gtk::Window>>,
    /// surfaces drawn often enough to start
    warm: Cell<usize>,
    /// when the last surface was put up (µs); one after another, see `show`
    last_up: Cell<i64>,
    /// start of the time line (frame clock, µs), 0 = not yet
    began: Cell<i64>,
    switched: Cell<bool>,
    ready: RefCell<Option<Done>>,
    done: RefCell<Option<Done>>,
    hold: RefCell<Option<gio::ApplicationHoldGuard>>,
}

impl Run {
    /// The new pictures cover the screens: change the real wallpapers underneath.
    fn switch(&self) {
        if self.switched.get() || GEN.with(|g| g.get()) != self.gen {
            return; // done, or superseded by a newer change
        }
        self.switched.set(true);
        made(self.gen);
        let c = self.change.clone();
        std::thread::spawn(move || c.set());
    }

    fn tell_ready(&self) {
        let f = self.ready.borrow_mut().take();
        if let Some(f) = f {
            f();
        }
    }

    /// Everything is over (or replaced): the surfaces go.
    fn end(&self) {
        visual::hold(None);
        let wins = std::mem::take(&mut *self.wins.borrow_mut());
        for w in wins {
            w.destroy();
        }
        self.tell_ready();
        let d = self.done.borrow_mut().take();
        if let Some(d) = d {
            d();
        }
        self.hold.borrow_mut().take();
    }

    /// A surface has gone, at its end or because its screen was unplugged. The last one ends the
    /// run, and the wallpaper changes even when no screen was left to show it on.
    fn gone(self: &Rc<Self>, w: &gtk::Window) {
        self.wins.borrow_mut().retain(|x| x != w);
        if self.wins.borrow().is_empty() {
            self.finish();
        }
    }

    fn finish(self: &Rc<Self>) {
        self.switch();
        RUNNING.with(|r| {
            let mut r = r.borrow_mut();
            if r.as_ref().is_some_and(|x| Rc::ptr_eq(x, self)) {
                r.take();
            }
        });
        self.end();
        // two pictures of the screen's size were decoded: a daemon that changes the wallpaper by itself
        // kept their 90 MB until the picker was opened and closed
        glib::timeout_add_local_once(Duration::from_millis(1500), || {
            if !busy() {
                pace::give_back();
            }
        });
    }
}

fn surface(app: &gtk::Application, mon: &gdk::Monitor, view: &View) -> gtk::Window {
    let win = gtk::Window::new();
    win.set_application(Some(app));
    win.add_css_class("andalus-transition");
    win.init_layer_shell();
    win.set_monitor(Some(mon));
    win.set_layer(Layer::Bottom); // KDE: Background is under the Plasma desktop
    win.set_namespace(Some("andalus-transition"));
    for e in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        win.set_anchor(e, true);
    }
    win.set_exclusive_zone(-1);
    win.set_keyboard_mode(KeyboardMode::None);
    win.set_child(Some(view));
    win.connect_realize(|w| {
        if let Some(s) = w.surface() {
            s.set_input_region(&gtk::cairo::Region::create());
        }
    });
    win.set_opacity(0.004); // ~0 but still rendered (warm-up)
    win
}

/// `kind` None = the picker's hand-over (see `cover`).
#[allow(clippy::too_many_arguments)]
fn show(app: &gtk::Application, change: Change, parts: Vec<Part>, kind: Option<usize>, ms: f64, dec_ms: f64, ready: Option<Done>, done: Done, hold: gio::ApplicationHoldGuard) {
    ensure_css();
    cancel_running();
    let run = Rc::new(Run {
        gen: GEN.with(|g| g.get()),
        change,
        wins: RefCell::default(),
        warm: Cell::new(0),
        last_up: Cell::new(glib::monotonic_time()),
        began: Cell::new(0),
        switched: Cell::new(false),
        ready: RefCell::new(ready),
        done: RefCell::new(Some(done)),
        hold: RefCell::new(Some(hold)),
    });
    let params = Params {
        kind: kind.unwrap_or(0),
        seed: glib::random_double(),
        dir: if glib::random_int_range(0, 2) == 0 { 1.0 } else { -1.0 },
    };
    // Plasma decodes at screen size too (often faster: JPEG scaled decoding), then fades
    let hold_ms = 250.0 + dec_ms * 1.3 + PLASMA_FADE_MS + 350.0;
    let hand_over = parts.iter().any(|p| p.how == How::Cover);
    let others_fade = parts.iter().any(|p| p.how == How::Fade);
    let effect = parts.iter().any(|p| p.how == How::Effect);
    let t_switch = match (hand_over, others_fade) {
        (true, false) => 0.0,
        (true, true) => FADE_MS,
        _ if !effect => FADE_MS, // a plain fade everywhere
        _ => IN_MS + ms,
    };
    let times = Times { ms, t_switch, t_out: t_switch + hold_ms };
    // (a screen can have gone since the pictures were decoded)
    let views: Vec<(gtk::Window, View, How, String)> = parts
        .into_iter()
        .filter_map(|p| {
            let mon = screens::monitor(&p.connector)?;
            let view: View = glib::Object::new();
            let imp = view.imp();
            *imp.old.borrow_mut() = p.old;
            *imp.new.borrow_mut() = Some(p.new);
            // one picture at a time to the GPU (see `put_up`)
            imp.half.set(imp.old.borrow().is_some());
            imp.t.set(if p.how == How::Effect { 0.0 } else { 1.0 });
            imp.p.set(params);
            Some((surface(app, &mon, &view), view, p.how, p.connector))
        })
        .collect();
    if views.is_empty() {
        run.finish();
        return;
    }
    RUNNING.with(|r| *r.borrow_mut() = Some(run.clone()));
    *run.wins.borrow_mut() = views.iter().map(|v| v.0.clone()).collect();
    let n = views.len();
    visual::hold(Some(&views.iter().map(|v| v.3.clone()).collect::<Vec<_>>()));
    for (win, ..) in &views {
        // the compositor closes the surfaces of a screen that is unplugged
        let r = Rc::downgrade(&run);
        win.connect_destroy(move |w| {
            if let Some(r) = r.upgrade() {
                r.gone(w);
            }
        });
    }
    put_up(&run, views.into_iter(), times, n);
    // if the compositor stops sending frames (a surface fully covered by windows), the wallpaper
    // still changes on time and the surfaces go
    let after = |ms: f64, f: fn(&Rc<Run>)| {
        let r = Rc::downgrade(&run);
        glib::timeout_add_local_once(Duration::from_millis(ms as u64), move || {
            if let Some(r) = r.upgrade() {
                f(&r);
            }
        });
    };
    if hand_over {
        after(500.0, |r| {
            for w in r.wins.borrow().iter().take(1) {
                w.set_opacity(1.0);
            }
            r.tell_ready();
        });
    }
    after(t_switch + 800.0, |r| r.switch());
    after(times.t_out + OUT_MS + 1500.0, |r| r.finish());
}

/// Show the surfaces one after another. A picture of the screen's size keeps the drawing thread busy
/// for some 40 ms when it is drawn first (2560x1440); the old one, the new one and those of screens
/// of another size, all in one frame, were a visible stop of the picker. Nothing is seen of them yet.
fn put_up(run: &Rc<Run>, mut rest: std::vec::IntoIter<(gtk::Window, View, How, String)>, t: Times, n: usize) {
    let Some((win, view, how, name)) = rest.next() else { return };
    if !run.wins.borrow().contains(&win) {
        // its screen has gone meanwhile, or the run is over
        return put_up(run, rest, t, n);
    }
    run.last_up.set(glib::monotonic_time());
    win.present();
    // the next one once this one has been drawn; a surface that gets no frames is not waited for
    let next = {
        let (r, rest) = (Rc::downgrade(run), Cell::new(Some(rest)));
        Rc::new(move || {
            if let (Some(rest), Some(r)) = (rest.take(), r.upgrade()) {
                put_up(&r, rest, t, n);
            }
        })
    };
    let (after, drawn) = (next.clone(), Cell::new(0u8));
    view.add_tick_callback(move |_, _| {
        drawn.set(drawn.get() + 1);
        if drawn.get() < 4 {
            return glib::ControlFlow::Continue;
        }
        let after = after.clone();
        glib::idle_add_local_once(move || after());
        glib::ControlFlow::Break
    });
    glib::timeout_add_local_once(Duration::from_millis(150), move || next());
    animate(run, win, view, how, name, t, n);
}

#[derive(Clone, Copy)]
struct Times {
    /// length of the effect
    ms: f64,
    /// every screen shows the new picture: the real change
    t_switch: f64,
    /// the surfaces fade out
    t_out: f64,
}

/// One screen's surface along the run's time line.
fn animate(run: &Rc<Run>, win: gtk::Window, view: View, how: How, name: String, t: Times, n: usize) {
    let trace = std::env::var_os("ANDALUS_TRACE").is_some();
    let t0 = glib::monotonic_time();
    let warm = Cell::new(0u32);
    let warm_at = Cell::new(0i64);
    let shown = Cell::new(false);
    let frames: Rc<RefCell<Vec<(f64, f64)>>> = Rc::default();
    let prev = Cell::new(0i64);
    let (played, late, longest) = (Cell::new(0usize), Cell::new(0usize), Cell::new(0i64));
    let run = Rc::downgrade(run);
    let w = win.downgrade();
    let f2 = frames.clone();
    view.add_tick_callback(move |v, clock| {
        let (Some(run), Some(win)) = (run.upgrade(), w.upgrade()) else { return glib::ControlFlow::Break };
        let now = clock.frame_time();
        if warm.get() < WARM_FRAMES {
            // invisible but rendered, so the textures are uploaded before anything shows
            warm.set(warm.get() + 1);
            v.imp().half.set(v.imp().half.get() && warm.get() < 3);
            if warm.get() == WARM_FRAMES {
                run.warm.set(run.warm.get() + 1);
                warm_at.set(now);
            }
            v.queue_draw();
            return glib::ControlFlow::Continue;
        }
        if how == How::Cover && run.ready.borrow().is_some() {
            // the picker waits for this screen alone: shown now, told on the next frame
            if shown.replace(true) {
                run.tell_ready();
            } else {
                win.set_opacity(1.0);
            }
            v.queue_draw();
        }
        if run.began.get() == 0 {
            // together, unless one of the screens is not being drawn (off, or covered by windows)
            if run.warm.get() < n && now - warm_at.get().max(run.last_up.get()) < 200_000 {
                v.queue_draw();
                return glib::ControlFlow::Continue;
            }
            run.began.set(now);
            if trace {
                eprintln!("trace: {name}: {n} screen(s), first tick {:.1} ms after present", (glib::monotonic_time() - t0) as f64 / 1000.0);
            }
        }
        // (the screens' clocks are the same clock; one may be a frame before the start)
        let el = ((now - run.began.get()) as f64 / 1000.0).max(0.0);
        let last = prev.replace(now);
        if last != 0 && now > last {
            let r = pace::refresh(clock);
            crate::trace::frame(if how == How::Effect { "wallpaper effect" } else { "wallpaper fade" }, now - last, r);
            if how == How::Effect {
                played.set(played.get() + 1);
                longest.set(longest.get().max(now - last));
                late.set(late.get() + pace::is_late(now - last, r) as usize);
            }
            if trace {
                f2.borrow_mut().push((el, (now - last) as f64 / 1000.0));
            }
        }
        match how {
            How::Effect => {
                win.set_opacity(if el < IN_MS { ease(el / IN_MS).max(0.004) } else { 1.0 });
                v.imp().t.set(((el - IN_MS) / t.ms).clamp(0.0, 1.0));
            }
            // over the whole length of the effect elsewhere, so it is done when they are
            How::Fade => win.set_opacity(ease(el / t.t_switch.max(1.0)).max(0.004)),
            How::Cover => win.set_opacity(1.0),
        }
        v.queue_draw();
        if el < t.t_switch {
            return glib::ControlFlow::Continue;
        }
        if how == How::Effect {
            pace::change_played(played.get(), late.get(), longest.get());
        }
        run.switch();
        // from here on the picture stands still: nothing is drawn, on any screen, until the end
        let left = (t.t_out - el).max(1.0);
        let (r, w, f3, name) = (Rc::downgrade(&run), win.downgrade(), f2.clone(), name.clone());
        glib::timeout_add_local_once(Duration::from_millis(left as u64), move || {
            if let (Some(_), Some(w)) = (r.upgrade(), w.upgrade()) {
                visual::hold(None); // they show through again
                fade_out(&w, move || {
                    if trace {
                        report(&name, &f3.borrow(), t);
                    }
                });
            }
        });
        glib::ControlFlow::Break
    });
}

fn report(name: &str, f: &[(f64, f64)], t: Times) {
    let mut d: Vec<f64> = f.iter().map(|x| x.1).collect();
    d.sort_by(|a, b| a.total_cmp(b));
    let med = d.get(d.len() / 2).copied().unwrap_or(0.0);
    let late: Vec<String> = f.iter().filter(|(_, dt)| *dt > med * 1.8).map(|(el, dt)| format!("{}@{el:.0}:{dt:.1}", if *el < IN_MS { "in" } else { "anim" })).collect();
    eprintln!("trace: {name}: {} frames of the change, still for {:.0} ms, median {med:.2} ms, late {}", f.len(), t.t_out - t.t_switch, late.join(" "));
}

/// The surface fades away and is destroyed (which tells the run).
fn fade_out(win: &gtk::Window, done: impl Fn() + 'static) {
    let start = Cell::new(0i64);
    win.add_tick_callback(move |w, clock| {
        let now = clock.frame_time();
        if start.get() == 0 {
            start.set(now);
        }
        let el = (now - start.get()) as f64 / 1000.0;
        w.set_opacity(1.0 - ease(el / OUT_MS));
        if el < OUT_MS {
            return glib::ControlFlow::Continue;
        }
        done();
        w.destroy();
        glib::ControlFlow::Break
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_many_pixels_leave_the_effect_to_one_screen() {
        let q = (2560, 1440);
        let k4 = (3840, 2160);
        assert!(hows(&[q], 0, false) == [How::Effect]);
        assert!(hows(&[k4], 0, false) == [How::Effect]);
        assert!(hows(&[q, q], 0, false) == [How::Effect; 2]);
        assert!(hows(&[(1920, 1080); 4], 0, false) == [How::Effect; 4]);
        assert!(hows(&[k4, q, q], 1, false) == [How::Fade, How::Effect, How::Fade]);
        assert!(hows(&[], 0, false).is_empty());
        assert!(hows(&[q, k4], 0, true) == [How::Fade; 2]);
    }

    #[test]
    fn each_picture_is_decoded_once_per_size() {
        let d = std::env::current_exe().unwrap().with_file_name("scratch-transition");
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.png"), d.join("b.png"));
        image::RgbImage::from_pixel(64, 36, image::Rgb([10, 20, 30])).save(&a).unwrap();
        image::RgbImage::from_pixel(64, 36, image::Rgb([200, 0, 0])).save(&b).unwrap();
        let want = [(a.clone(), Some(b.clone()), (32, 18)), (a.clone(), Some(b.clone()), (32, 18)), (a.clone(), None, (18, 32))];
        let (parts, px, _) = decode_all(&want).unwrap();
        assert_eq!(px.len(), 3, "a twice (two sizes), b once");
        assert_eq!(parts[0], parts[1], "equal screens share");
        assert_eq!((px[parts[2].1].w, px[parts[2].1].h), (18, 32));
        assert_eq!(px[parts[0].1].bytes.len(), 32 * 18 * 4);
        // the old picture cannot be read: the effect starts without it; the new one: no transition
        let (parts, _, _) = decode_all(&[(a.clone(), Some(d.join("none.png")), (8, 8))]).unwrap();
        assert_eq!(parts[0].0, None);
        assert!(decode_all(&[(d.join("none.png"), None, (8, 8))]).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
