//! The sun between day and night. When the colours change, the look as it was is one picture that
//! lies over the new one; the sun goes over the window (up for the day, down for the night) and
//! takes that picture away with it, while a shaft of its light turns. Only textures that are moved,
//! faded and masked: nothing is laid out or painted again for it, nothing runs when it is over, and
//! where the desktop asks for no animations, or no graphics card draws, there is none.
use crate::court::Ground;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use std::cell::{Cell, RefCell};

/// How long the sun takes (µs).
const LONG: f64 = 850_000.0;
/// The old picture's pixels at most (4 bytes each: 14 MB); in a larger window it is a little softer.
const MOST: f64 = 3_700_000.0;
/// The light leans into the page like the floor's beam.
const LEAN: f64 = 0.46;

thread_local! {
    /// it was not smooth here: not again in this run
    static SLOW: Cell<bool> = const { Cell::new(false) };
}

/// Movements that are only for the eye: the desktop wants them, and a graphics card draws them.
pub fn moves(w: &impl IsA<gtk::Widget>) -> bool {
    static CARD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let card = *CARD.get_or_init(|| {
        let node = std::fs::read_dir("/dev/dri").is_ok_and(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with("renderD")));
        node && std::env::var_os("LIBGL_ALWAYS_SOFTWARE").is_none_or(|v| v == "0" || v == "false")
    });
    card && !SLOW.get() && gtk::Settings::default().is_some_and(|s| s.is_gtk_enable_animations()) && w.native().and_then(|n| n.renderer()).is_some_and(|r| r.type_().name() != "GskCairoRenderer")
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn picture(w: usize, h: usize, at: impl Fn(f64, f64) -> [f64; 4]) -> gdk::Texture {
    let mut px = Vec::with_capacity(w * h * 4);
    for j in 0..h {
        for i in 0..w {
            let [r, g, b, a] = at((i as f64 + 0.5) / w as f64, (j as f64 + 0.5) / h as f64);
            px.extend([r * a, g * a, b * a, a].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
        }
    }
    gdk::MemoryTexture::new(w as i32, h as i32, gdk::MemoryFormat::R8g8b8a8Premultiplied, &glib::Bytes::from_owned(px), w * 4).upcast()
}

/// The sun: a small bright disc in a wide glow.
fn sun() -> gdk::Texture {
    picture(128, 128, |x, y| {
        let r = ((x - 0.5).hypot(y - 0.5) * 2.0).min(1.0);
        let disc = 1.0 - smooth((r - 0.15) / 0.035);
        let glow = (1.0 - r).powi(3) * 0.62;
        let a = disc + (1.0 - disc) * glow;
        [1.0, mix(0.76, 0.93, disc), mix(0.42, 0.74, disc), a]
    })
}

/// Its shaft: from the middle of the upper edge, wider and weaker downwards.
fn shaft() -> gdk::Texture {
    picture(96, 96, |x, y| {
        let half = 0.05 + 0.36 * y;
        let side = 1.0 - smooth(((x - 0.5).abs() - half * 0.55) / (half * 0.45));
        [1.0, 0.84, 0.56, side * (1.0 - y).powf(1.3) * smooth(y / 0.1)]
    })
}

/// What stays of the old picture: a soft leaning edge, all on one side of it, nothing on the other.
struct Edge {
    strip: f64,
    aside: f64,
    mask: gdk::Texture,
}

fn edge(w: f64, h: f64, dark: bool, rtl: bool) -> Edge {
    let soft = 0.42 * w;
    let strip = LEAN * h + soft;
    let aside = w + strip;
    let long = 2.0 * aside + strip;
    let mask = picture(512, 48, |x, y| {
        let s = if rtl { 1.0 - x } else { x } * long - aside;
        let v = smooth((s - LEAN * h * y) / soft);
        [1.0, 1.0, 1.0, if dark { v } else { 1.0 - v }]
    });
    Edge { strip, aside, mask }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Sky {
        pub(super) old: RefCell<Option<(gdk::Texture, Edge)>>,
        pub(super) lights: RefCell<Option<(gdk::Texture, gdk::Texture)>>,
        pub dark: Cell<bool>,
        /// how much of the way is done
        pub part: Cell<f64>,
        pub tick: RefCell<Option<gtk::TickCallbackId>>,
        pub ground: glib::WeakRef<Ground>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Sky {
        const NAME: &'static str = "AndalusSky";
        type Type = super::Sky;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("sky");
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Sky {}

    impl WidgetImpl for Sky {
        fn snapshot(&self, sn: &gtk::Snapshot) {
            let o = self.obj();
            self.draw(sn, f64::from(o.width()), f64::from(o.height()), true);
        }
    }

    impl Sky {
        /// How far the sun is from the side where reading starts (0..1).
        pub fn way(&self) -> f64 {
            let e = smooth(self.part.get());
            if self.dark.get() { e } else { 1.0 - e }
        }

        pub(super) fn draw(&self, sn: &gtk::Snapshot, w: f64, h: f64, lights: bool) {
            let old = self.old.borrow();
            let Some((old, edge)) = old.as_ref() else { return };
            let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
            let at = self.way();
            let all = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
            sn.push_clip(&all);
            let from = mix(-edge.strip, w, at) - edge.aside;
            let long = 2.0 * edge.aside + edge.strip;
            let x = if rtl { w - from - long } else { from };
            sn.push_mask(gsk::MaskMode::Alpha);
            sn.append_scaled_texture(&edge.mask, gsk::ScalingFilter::Linear, &graphene::Rect::new(x as f32, 0.0, long as f32, h as f32));
            sn.pop();
            sn.append_scaled_texture(old, gsk::ScalingFilter::Linear, &all);
            sn.pop();
            // it comes and goes with the movement: nothing is left to vanish at the end
            let shine = (self.part.get() * std::f64::consts::PI).sin().max(0.0).powf(0.8);
            if let Some((sun, shaft)) = self.lights.borrow().as_ref().filter(|_| lights && shine > 0.004) {
                let s = mix(0.07, 0.93, at) * w;
                let (sx, sy) = (if rtl { w - s } else { s }, h * (0.09 + 0.62 * at.powf(2.2)));
                let turn = mix(-34.0, 78.0, at) * if rtl { -1.0 } else { 1.0 };
                let (long, big) = ((h * 1.25) as f32, (h * 0.62) as f32);
                sn.save();
                sn.translate(&graphene::Point::new(sx as f32, sy as f32));
                sn.push_opacity(shine * 0.5);
                sn.save();
                sn.rotate(turn as f32);
                sn.append_scaled_texture(shaft, gsk::ScalingFilter::Linear, &graphene::Rect::new(-long / 2.0, 0.0, long, long));
                sn.restore();
                sn.pop();
                sn.push_opacity(shine);
                sn.append_scaled_texture(sun, gsk::ScalingFilter::Linear, &graphene::Rect::new(-big / 2.0, -big / 2.0, big, big));
                sn.pop();
                sn.restore();
            }
            sn.pop();
        }
    }
}

glib::wrapper! {
    pub struct Sky(ObjectSubclass<imp::Sky>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Sky {
    pub fn new(ground: &Ground) -> Sky {
        let o: Sky = glib::Object::new();
        o.set_can_target(false);
        o.set_can_focus(false);
        o.set_visible(false);
        o.imp().ground.set(Some(ground));
        o
    }

    /// Everything as it was drawn last, in one texture: what lies beside the sky, and what the sky
    /// itself still had of the look before (without its lights).
    fn before(&self) -> Option<gdk::Texture> {
        let root = self.parent()?;
        let (w, h) = (f64::from(root.width()), f64::from(root.height()));
        if w < 1.0 || h < 1.0 || !root.is_mapped() {
            return None;
        }
        let native = root.native()?;
        let scale = native.surface()?.scale().min((MOST / (w * h)).sqrt());
        let sn = gtk::Snapshot::new();
        sn.scale(scale as f32, scale as f32);
        let mut c = root.first_child();
        while let Some(x) = c {
            c = x.next_sibling();
            if x == *self.upcast_ref::<gtk::Widget>() || !x.is_mapped() {
                continue;
            }
            let b = x.compute_bounds(&root)?;
            sn.save();
            sn.translate(&graphene::Point::new(b.x(), b.y()));
            gtk::WidgetPaintable::new(Some(&x)).snapshot(&sn, f64::from(b.width()), f64::from(b.height()));
            sn.restore();
        }
        if self.is_mapped() {
            self.imp().draw(&sn, w, h, false);
        }
        let node = sn.to_node()?;
        Some(native.renderer()?.render_texture(&node, Some(&graphene::Rect::new(0.0, 0.0, (w * scale).ceil() as f32, (h * scale).ceil() as f32))))
    }

    /// The colours change now: to be called while the window still has the ones before.
    pub fn turn(&self, dark: bool) {
        if !self.parent().is_some_and(|p| moves(&p)) {
            self.end();
            return;
        }
        let i = self.imp();
        // on its way already: from where it is, back (the same place on the way the other way round)
        let done = if i.tick.borrow().is_some() { if i.dark.get() == dark { return } else { 1.0 - i.part.get() } } else { 0.0 };
        if !self.lay(dark, done) {
            self.end();
            return;
        }
        let ticks = Cell::new(0u32);
        let (start, last) = (Cell::new(0i64), Cell::new(0i64));
        let id = self.add_tick_callback(move |o, clock| {
            let now = clock.frame_time();
            let n = ticks.replace(ticks.get() + 1);
            // (the first picture has the new colours to work out: the clock starts after it)
            if n < 2 {
                start.set(now);
                last.set(now);
                return glib::ControlFlow::Continue;
            }
            // not smooth on this PC: over at once, and not again
            if n == 8 && now - start.get() > 7 * 34_000 {
                SLOW.set(true);
                o.imp().tick.take();
                o.end();
                return glib::ControlFlow::Break;
            }
            last.set(now);
            let part = done + (now - start.get()) as f64 / LONG;
            if part >= 1.0 {
                // (not `remove`: this one ends itself)
                o.imp().tick.take();
                o.end();
                return glib::ControlFlow::Break;
            }
            o.at(part, done);
            glib::ControlFlow::Continue
        });
        if let Some(was) = i.tick.replace(Some(id)) {
            was.remove();
        }
    }

    /// Lay the old look over the new one; false: there is none.
    pub fn lay(&self, dark: bool, done: f64) -> bool {
        let i = self.imp();
        let Some(root) = self.parent() else { return false };
        let Some(t) = self.before() else { return false };
        let rtl = self.direction() == gtk::TextDirection::Rtl;
        i.old.replace(Some((t, edge(f64::from(root.width()), f64::from(root.height()), dark, rtl))));
        if i.lights.borrow().is_none() {
            i.lights.replace(Some((sun(), shaft())));
        }
        i.dark.set(dark);
        self.set_visible(true);
        self.at(done, done);
        true
    }

    /// The sun so far on its way (it began at `from`); the new floor's light comes to its place.
    pub fn at(&self, part: f64, from: f64) {
        self.imp().part.set(part);
        if let Some(g) = self.imp().ground.upgrade().filter(|_| from == 0.0) {
            g.set_sway(1.0 - smooth(part));
        }
        self.queue_draw();
    }

    pub fn end(&self) {
        let i = self.imp();
        if let Some(t) = i.tick.take() {
            t.remove();
        }
        self.set_visible(false);
        if i.old.take().is_some() {
            // (its pictures are free now: the memory goes back when all is quiet)
            glib::timeout_add_local_once(std::time::Duration::from_millis(700), crate::mem::trim);
        }
        i.lights.take();
        if let Some(g) = i.ground.upgrade() {
            g.set_sway(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_look_is_whole_at_first_and_gone_at_last() {
        // the edge of `edge` and the way of `draw`, at the window's corners
        for (w, h) in [(860.0, 600.0), (3440.0, 1440.0), (1440.0, 2560.0)] {
            let soft = 0.42 * w;
            let strip = LEAN * h + soft;
            for (dark, y, s) in [true, false].into_iter().flat_map(|d| [0.0, h].into_iter().flat_map(move |y| [0.0, w].map(|s| (d, y, s)))) {
                let left = |at: f64| {
                    let v = smooth((s - mix(-strip, w, at) - LEAN * y) / soft);
                    if dark { v } else { 1.0 - v }
                };
                let (first, last) = if dark { (0.0, 1.0) } else { (1.0, 0.0) };
                assert!(left(first) > 0.999, "{w}x{h} {dark} {y} {s}");
                assert!(left(last) < 0.001, "{w}x{h} {dark} {y} {s}");
            }
        }
    }

    #[test]
    fn turning_back_goes_on_from_the_same_place() {
        for p in [0.1, 0.35, 0.5, 0.8] {
            assert!((smooth(p) - (1.0 - smooth(1.0 - p))).abs() < 1e-9);
        }
    }
}
