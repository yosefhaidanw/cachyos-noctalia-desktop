//! Animated wallpaper transitions (swww-style), drawn on the GPU under windows and widgets.
//!
//! Plasma itself can only cross-fade. So for each change a full-screen layer-shell surface is put
//! on the *bottom* layer (on KDE the background layer is under Plasma's desktop; Noctalia's own
//! wallpaper uses bottom too): above the desktop, under every window and panel. It first shows the
//! old wallpaper, pixel-identical to what is on screen, then reveals the new one with an animated
//! mask while Noctalia/Plasma switch the real wallpaper underneath. When Plasma has finished, the
//! surface fades out and is destroyed. Clicks pass through it (empty input region). Both images are decoded and cover-cropped to the screen size
//! on a worker thread first, so the animation itself only composites two GPU textures.
use crate::{noctalia, settings};
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene, gsk, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// Every effect; "random" picks one of these each time.
pub const KINDS: &[(&str, &str)] = &[
    ("wipe", "Slanted wipe"),
    ("circle", "Growing circle"),
    ("blinds", "Slanted blinds"),
    ("split", "Split open"),
    ("wave", "Wave"),
    ("tiles", "Tiles"),
    ("zoom", "Zoom dissolve"),
    ("fade", "Fade"),
];

// Timeline: fade the surface in (the desktop widgets, which live on the same layer under it, fade
// out), switch the real wallpaper, animate, hold until Plasma's own ~1 s cross-fade underneath
// has surely finished, fade out (widgets fade back in).
const IN_MS: f64 = 260.0;
const PLASMA_MS: f64 = 1900.0; // wallpaper-set -> Plasma finished, measured ~1.5 s
const OUT_MS: f64 = 360.0;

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
        let Some(new) = imp.new.borrow().clone() else { return };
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
                for i in 0..n as usize {
                    let order = if p.dir > 0.0 { i as f64 } else { n - 1.0 - i as f64 };
                    let local = ease((e * 1.7 - order / n * 0.7).clamp(0.0, 1.0));
                    if local <= 0.0 {
                        continue;
                    }
                    let x0 = -k.max(0.0) + i as f64 * bw;
                    let bwid = bw * local + 1.0;
                    let pb = gsk::PathBuilder::new();
                    pb.move_to(x0 as f32, h as f32);
                    pb.line_to((x0 + bwid) as f32, h as f32);
                    pb.line_to((x0 + bwid + k) as f32, 0.0);
                    pb.line_to((x0 + k) as f32, 0.0);
                    pb.close();
                    fill(&pb.to_path());
                }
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
                        let rr = gsk::RoundedRect::from_rect(rect, rad);
                        let pb = gsk::PathBuilder::new();
                        pb.add_rounded_rect(&rr);
                        fill(&pb.to_path());
                    }
                }
            }
            _ => snap.append_color(&white(e as f32), full),
        }
    }
}

/// Decode `path` and cover-crop it to w x h (what Plasma's default "Scaled and Cropped" shows).
fn decode(path: &Path, w: u32, h: u32) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::open(path).ok()?;
    let img = img.resize_to_fill(w, h, image::imageops::FilterType::Triangle).to_rgb8();
    let (iw, ih) = img.dimensions();
    Some((img.into_raw(), iw, ih))
}

fn texture((bytes, w, h): (Vec<u8>, u32, u32)) -> gdk::Texture {
    gdk::MemoryTexture::new(
        w as i32,
        h as i32,
        gdk::MemoryFormat::R8g8b8,
        &glib::Bytes::from_owned(bytes),
        (w * 3) as usize,
    )
    .upcast()
}

fn screen_px() -> (u32, u32) {
    let Some(d) = gdk::Display::default() else { return (2560, 1440) };
    let Some(m) = d.monitors().item(0).and_downcast::<gdk::Monitor>() else { return (2560, 1440) };
    let g = m.geometry();
    let s = m.scale().max(1.0);
    ((g.width() as f64 * s).round() as u32, (g.height() as f64 * s).round() as u32)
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
            thread_local!(static LAST: Cell<usize> = const { Cell::new(usize::MAX) });
            let n = KINDS.len() - 1; // "fade" is only used when chosen explicitly
            let mut k = glib::random_int_range(0, n as i32) as usize;
            LAST.with(|l| {
                if k == l.get() {
                    k = (k + 1) % n;
                }
                l.set(k);
            });
            Some(k)
        }
        s => KINDS.iter().position(|k| k.0 == s).or(Some(0)),
    }
}

thread_local!(static RUNNING: RefCell<Option<gtk::Window>> = const { RefCell::new(None) });

/// A new change while one is still animating: drop the old surface (its wallpaper was set).
fn cancel_running() {
    if let Some(w) = RUNNING.with(|r| r.borrow_mut().take()) {
        w.destroy();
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

/// Change the wallpaper to `new` with an animated transition, then call `done`.
/// Falls back to a plain change when transitions are off, the screen is locked, or decoding fails.
pub fn play(app: &gtk::Application, new: PathBuf, done: impl FnOnce() + 'static) {
    let st = settings::load();
    settings::touch("wall");
    let kind = pick_kind(&st.transition);
    eprintln!("andalus-studio: wallpaper -> {} (transition {:?})", new.display(), kind.map(|k| KINDS[k].0));
    let old = noctalia::current_wallpaper().map(PathBuf::from);
    if kind.is_none() || locked() || old.as_deref() == Some(new.as_path()) {
        std::thread::spawn(move || {
            noctalia::set_wallpaper(&new);
        });
        done();
        return;
    }
    let (sw, sh) = screen_px();
    let ms = st.transition_ms.clamp(400, 4000) as f64;
    let app = app.clone();
    let hold = app.hold();
    glib::spawn_future_local(async move {
        let newp = new.clone();
        let decoded = gio::spawn_blocking(move || {
            let n = decode(&newp, sw, sh);
            let o = old.and_then(|o| decode(&o, sw, sh));
            (o, n)
        })
        .await;
        let Ok((o, Some(n))) = decoded else {
            std::thread::spawn(move || {
                noctalia::set_wallpaper(&new);
            });
            drop(hold);
            done();
            return;
        };
        let view: View = glib::Object::new();
        *view.imp().old.borrow_mut() = o.map(texture);
        *view.imp().new.borrow_mut() = Some(texture(n));
        view.imp().p.set(Params {
            kind: kind.unwrap_or(0),
            seed: glib::random_double(),
            dir: if glib::random_int_range(0, 2) == 0 { 1.0 } else { -1.0 },
        });
        ensure_css();
        cancel_running();
        let win = gtk::Window::new();
        win.set_application(Some(&app));
        win.add_css_class("andalus-transition");
        win.init_layer_shell();
        win.set_layer(Layer::Bottom); // KDE: Background is under the Plasma desktop
        win.set_namespace(Some("andalus-transition"));
        for e in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            win.set_anchor(e, true);
        }
        win.set_exclusive_zone(-1);
        win.set_keyboard_mode(KeyboardMode::None);
        win.set_child(Some(&view));
        win.connect_realize(|w| {
            if let Some(s) = w.surface() {
                s.set_input_region(&gtk::cairo::Region::create());
            }
        });
        win.set_opacity(0.0);
        win.present();
        RUNNING.with(|r| *r.borrow_mut() = Some(win.clone()));
        let started: Cell<i64> = Cell::new(0);
        let hold_ms = (PLASMA_MS - ms).max(250.0);
        let (t_anim, t_out) = (IN_MS, IN_MS + ms + hold_ms);
        let total = t_out + OUT_MS;
        // switch and finish are shared with watchdog timers: if the compositor stops sending
        // frames (surface fully covered by windows), the wallpaper still changes on time
        let switched = Rc::new(Cell::new(false));
        let switch = {
            let switched = switched.clone();
            move || {
                if !switched.replace(true) {
                    let p = new.clone();
                    std::thread::spawn(move || {
                        noctalia::set_wallpaper(&p);
                    });
                }
            }
        };
        let done: Rc<RefCell<Option<Box<dyn FnOnce()>>>> = Rc::new(RefCell::new(Some(Box::new(done))));
        let hold = Rc::new(RefCell::new(Some(hold)));
        let finish = {
            let weak = win.downgrade();
            move || {
                if let Some(w) = weak.upgrade() {
                    RUNNING.with(|r| {
                        if r.borrow().as_ref() == Some(&w) {
                            r.borrow_mut().take();
                        }
                    });
                    w.destroy();
                }
                if let Some(d) = done.borrow_mut().take() {
                    d();
                }
                hold.borrow_mut().take();
            }
        };
        {
            let switch = switch.clone();
            glib::timeout_add_local_once(Duration::from_millis((t_anim + 600.0) as u64), switch);
            let finish = finish.clone();
            glib::timeout_add_local_once(Duration::from_millis((total + 1500.0) as u64), finish);
        }
        view.add_tick_callback(move |v, clock| {
            let now = clock.frame_time();
            if started.get() == 0 {
                started.set(now);
            }
            let el = (now - started.get()) as f64 / 1000.0;
            let win = v.root().and_downcast::<gtk::Window>();
            if el < t_anim {
                if let Some(w) = &win {
                    w.set_opacity(ease(el / IN_MS));
                }
            } else if !switched.get() {
                // the old image now fully covers the desktop: switch the real wallpaper underneath
                if let Some(w) = &win {
                    w.set_opacity(1.0);
                }
                switch();
            }
            v.imp().t.set(((el - t_anim) / ms).clamp(0.0, 1.0));
            if el > t_out {
                if let Some(w) = &win {
                    w.set_opacity(1.0 - ease((el - t_out) / OUT_MS));
                }
            }
            v.queue_draw();
            if el > total {
                finish();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    });
}
