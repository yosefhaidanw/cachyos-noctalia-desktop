//! The light over the window, and the time that passes: the way from day to night and back as one
//! filmed sunset, and the sun that stands a little lower for a moment when another page is opened.
//! [`Sky`] holds the whole window. At rest it only shows it. While the light moves it draws what the
//! window shows at that moment of the light (`relight`), and the floor paints its beam where it is
//! then (`court`). The window itself has its new look from the first frame on, is laid out once, and
//! can be used all the time. Nothing runs when it is over, and where the desktop asks for no
//! animations, no graphics card draws, or it was not smooth, the look simply changes.
use crate::court::Ground;
use crate::relight::{Moment, Relight};
use crate::sunset::{self, Light};
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, gsk};
use std::cell::{Cell, RefCell};

/// The whole way from the day to the night (s).
const LONG: f64 = 1.6;
/// How soon the light is on its place when it glides (1/s; it is there after about 6 / this).
const GLIDE: f64 = 8.0;
/// A frame that took longer than this moves the light no farther (s): it does not jump over what held
/// the window up.
const FRAME: f64 = 0.034;
/// Frames that are looked at to see whether it is smooth here, and the longest they may take (s).
const LOOK: (u32, f64) = (9, 0.034);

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

/// Something that glides to 0, and can be pushed on the way.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Glide {
    pub at: f64,
    pub speed: f64,
}

impl Glide {
    /// (critically damped: never past its place by itself, the same at every frame rate)
    fn pass(&mut self, dt: f64) {
        let (e, c) = ((-GLIDE * dt).exp(), self.speed + GLIDE * self.at);
        self.at = (self.at + c * dt) * e;
        self.speed = (self.speed - GLIDE * c * dt) * e;
    }

    fn rests(&self, small: f64) -> bool {
        self.at.abs() < small && self.speed.abs() < small * GLIDE
    }
}

/// From one hour to another, going on as fast as it went.
#[derive(Debug, Clone, Copy)]
struct Course {
    from: f64,
    speed: f64,
    to: f64,
    long: f64,
    past: f64,
}

impl Course {
    fn new(from: f64, speed: f64, to: f64) -> Course {
        let far = (to - from).abs();
        // (it is on its way at once: who pressed sees it)
        let speed = if speed == 0.0 { 0.45 * (to - from).signum() / LONG } else { speed };
        // turned back: what it still goes on takes its time as well
        Course { from, speed, to, long: LONG * (far.sqrt() * 0.75 + 0.25 * far).max(0.2), past: 0.0 }
    }

    fn at(&self) -> f64 {
        let t = (self.past / self.long).clamp(0.0, 1.0);
        let (t2, t3) = (t * t, t * t * t);
        self.from * (2.0 * t3 - 3.0 * t2 + 1.0) + self.speed * self.long * (t3 - 2.0 * t2 + t) + self.to * (3.0 * t2 - 2.0 * t3)
    }

    fn speed_now(&self) -> f64 {
        let t = (self.past / self.long).clamp(0.0, 1.0);
        (self.from * (6.0 * t * t - 6.0 * t) + self.to * (6.0 * t - 6.0 * t * t)) / self.long + self.speed * (3.0 * t * t - 4.0 * t + 1.0)
    }

    fn over(&self) -> bool {
        self.past >= self.long
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Sky {
        pub(super) relight: RefCell<Option<Relight>>,
        pub(super) course: Cell<Option<Course>>,
        pub(super) dip: Cell<Glide>,
        pub(super) reach: Cell<Glide>,
        pub(super) court: Cell<Glide>,
        /// what has to be drawn otherwise than it is
        pub(super) on: Cell<bool>,
        pub(super) tick: RefCell<Option<gtk::TickCallbackId>>,
        pub(super) last: Cell<i64>,
        /// since the colours changed: frames, and the time of the one from which on they are measured
        pub(super) frames: Cell<(u32, i64)>,
        pub ground: glib::WeakRef<Ground>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Sky {
        const NAME: &'static str = "AndalusSky";
        type Type = super::Sky;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("sky");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Sky {
        fn dispose(&self) {
            if let Some(t) = self.tick.take() {
                t.remove();
            }
            // (a window that is built anew has its light at rest)
            if self.on.replace(false) {
                sunset::set(Light::default());
            }
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Sky {
        fn snapshot(&self, sn: &gtk::Snapshot) {
            let o = self.obj();
            let mut relight = self.relight.borrow_mut();
            let (Some(r), Some(c)) = (relight.as_mut().filter(|_| self.on.get()), o.first_child()) else { return self.parent_snapshot(sn) };
            let now = gtk::Snapshot::new();
            o.snapshot_child(&c, &now);
            let Some(live) = now.to_node() else { return };
            let l = sunset::now();
            let p = l.night.unwrap_or_else(|| f64::from(u8::from(adw::StyleManager::default().is_dark())));
            let cast = sunset::cast(l, o.direction() == gtk::TextDirection::Rtl);
            sn.append_node(r.draw(&live, Moment { p, cast }));
        }
    }
}

glib::wrapper! {
    pub struct Sky(ObjectSubclass<imp::Sky>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Sky {
    /// The window's content under its light; `ground`: the floor in it.
    pub fn new(ground: &Ground, content: &impl IsA<gtk::Widget>) -> Sky {
        let o: Sky = glib::Object::new();
        content.as_ref().set_parent(&o);
        o.imp().ground.set(Some(ground));
        ground.set_sky(&o);
        o
    }

    /// The window as it was drawn last.
    fn picture(&self) -> Option<gsk::RenderNode> {
        let c = self.first_child().filter(|_| self.is_mapped() && self.width() > 0)?;
        let sn = gtk::Snapshot::new();
        self.snapshot_child(&c, &sn);
        sn.to_node()
    }

    fn relight(&self, old: Option<gsk::RenderNode>, dark: bool) {
        let native = self.native();
        let scale = native.as_ref().and_then(|n| n.surface()).map_or(1.0, |s| s.scale());
        self.imp().relight.replace(Some(Relight::new(old, dark, native.and_then(|n| n.renderer()), scale as f32)));
    }

    /// Day and night change now (true: to the night): to be called while the window still has the
    /// colours before.
    pub fn turn(&self, dark: bool) {
        let i = self.imp();
        if !moves(self) {
            self.end();
            return;
        }
        let to = f64::from(u8::from(dark));
        // on its way already: from where it is, as fast as it goes
        let (from, speed) = i.course.get().map_or((1.0 - to, 0.0), |c| (c.at(), c.speed_now()));
        let Some(old) = self.picture() else { return self.end() };
        self.relight(Some(old), dark);
        i.course.set(Some(Course::new(from, speed, to)));
        i.frames.set((0, 0));
        self.show_light();
        self.begin();
    }

    /// Another page has another light: it glides there from where it is. `reach` and `court`: how far
    /// the place it falls on now is from the new one; both 0: the sun only nods.
    pub fn glide(&self, reach: f64, court: f64) {
        let i = self.imp();
        if !moves(self) || !self.is_mapped() {
            return;
        }
        let push = |g: &Cell<Glide>, by: f64| g.set(Glide { at: g.get().at + by, ..g.get() });
        push(&i.reach, reach);
        push(&i.court, court);
        // a wider place: the light comes from lower, a narrower one: from higher
        let way = -court / f64::from(self.width().max(1));
        let kick = if way < -0.02 { -0.20 } else { 0.32 };
        let d = i.dip.get();
        // (a push of 1 makes it 1 / e after 1 / GLIDE; pushed again and again it stays bounded)
        let speed = (d.speed + kick * GLIDE * std::f64::consts::E).clamp(-0.35 * GLIDE * std::f64::consts::E, 0.5 * GLIDE * std::f64::consts::E);
        i.dip.set(Glide { speed, ..d });
        if let Some(r) = i.relight.borrow_mut().as_mut() {
            r.forget();
        }
        if i.relight.borrow().is_none() {
            self.relight(None, adw::StyleManager::default().is_dark());
        }
        self.show_light();
        self.begin();
    }

    fn begin(&self) {
        let i = self.imp();
        i.on.set(true);
        self.draw_again();
        if i.tick.borrow().is_some() {
            return;
        }
        i.last.set(0);
        i.tick.replace(Some(self.add_tick_callback(|o, clock| {
            let i = o.imp();
            let now = clock.frame_time();
            let last = i.last.replace(now);
            if last > 0 && o.pass((now - last) as f64 / 1e6) {
                // (not `remove`: this one ends itself)
                i.tick.take();
                o.end();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        })));
    }

    /// Let the time pass; true: everything is on its place.
    pub fn pass(&self, dt: f64) -> bool {
        let i = self.imp();
        self.watch(dt);
        let dt = dt.clamp(0.0, FRAME);
        if let Some(mut c) = i.course.get() {
            c.past += dt;
            i.course.set(Some(c));
        }
        for g in [&i.dip, &i.reach, &i.court] {
            let mut v = g.get();
            v.pass(dt);
            g.set(v);
        }
        self.show_light();
        self.draw_again();
        i.course.get().is_none_or(|c| c.over()) && i.dip.get().rests(0.002) && i.reach.get().rests(0.0004) && i.court.get().rests(0.3)
    }

    /// Not smooth on this PC: what is left goes quickly, and it does not come again. (The first frames
    /// have the new colours to work out; after them the way of day and night has nothing else to do.)
    fn watch(&self, dt: f64) {
        let i = self.imp();
        let (Some(c), (n, long)) = (i.course.get(), i.frames.get()) else { return };
        if n > LOOK.0 + 2 {
            return;
        }
        let long = long + if n >= 3 { (dt * 1e6) as i64 } else { 0 };
        i.frames.set((n + 1, long));
        if n == LOOK.0 + 2 && long as f64 / 1e6 > LOOK.1 * f64::from(LOOK.0) {
            SLOW.set(true);
            let rest = (c.long - c.past).max(0.0);
            // the same way in a few frames more
            i.course.set(Some(Course { from: c.at(), speed: 0.0, to: c.to, long: rest.min(0.15), past: 0.0 }));
            for g in [&i.dip, &i.reach, &i.court] {
                g.set(Glide::default());
            }
        }
    }

    fn show_light(&self) {
        let i = self.imp();
        sunset::set(Light { night: i.course.get().map(|c| c.at().clamp(0.0, 1.0)), dip: i.dip.get().at, reach: i.reach.get().at, court: i.court.get().at });
    }

    fn draw_again(&self) {
        self.queue_draw();
        if let Some(g) = self.imp().ground.upgrade() {
            g.queue_draw();
        }
    }

    pub fn end(&self) {
        let i = self.imp();
        if let Some(t) = i.tick.take() {
            t.remove();
        }
        i.course.set(None);
        for g in [&i.dip, &i.reach, &i.court] {
            g.set(Glide::default());
        }
        sunset::set(Light::default());
        if !i.on.replace(false) {
            return;
        }
        if i.relight.take().is_some_and(|r| r.changes()) {
            // (the old look is free now: the memory goes back when all is quiet)
            glib::timeout_add_local_once(std::time::Duration::from_millis(700), crate::mem::trim);
        }
        self.draw_again();
    }

    /// Whether the light moves.
    pub fn is_on(&self) -> bool {
        self.imp().on.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_is_smooth_and_can_be_turned_back() {
        let mut c = Course::new(0.0, 0.0, 1.0);
        let dt = 1.0 / 60.0;
        let mut was = c.at();
        let mut turned = false;
        let mut frames = 0;
        while !c.over() {
            c.past += dt;
            let v = c.at();
            assert!((v - was).abs() < 0.03, "{was} → {v}");
            was = v;
            frames += 1;
            if !turned && v > 0.4 {
                turned = true;
                let (at, speed) = (c.at(), c.speed_now());
                c = Course::new(at, speed, 0.0);
                assert!((c.at() - at).abs() < 1e-9 && (c.speed_now() - speed).abs() < 1e-9);
            }
            assert!((-0.02..=1.02).contains(&v));
        }
        assert!(turned && frames < 200 && c.at().abs() < 1e-9);
    }

    #[test]
    fn a_glide_ends_on_its_place_at_any_frame_rate() {
        let run = |hz: f64| {
            let mut g = Glide { at: 300.0, speed: 0.0 };
            for _ in 0..(0.25 * hz) as usize {
                g.pass(1.0 / hz);
            }
            g.at
        };
        assert!((run(60.0) - run(144.0)).abs() < 0.5);
        let mut g = Glide { at: 300.0, speed: 0.0 };
        for _ in 0..90 {
            g.pass(1.0 / 60.0);
            assert!(g.at >= 0.0);
        }
        assert!(g.rests(0.3));
    }
}
