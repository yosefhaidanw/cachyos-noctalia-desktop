//! The light over the window, and the time that passes: the way from day to night and back as one
//! filmed sunset, and the sun that stands a little lower for a moment when another page is opened.
//! [`Sky`] holds the whole window. At rest it only shows it. While the light moves it draws what the
//! window shows at that moment of the light (`relight`), and the floor paints its beam where it is
//! then (`court`). The window itself has its new look from the first frame on, is laid out once, and
//! can be used all the time. Nothing runs when it is over. Where the desktop asks for no animations
//! the light stays where it is and only the colours fade; where no graphics card draws, or it was not
//! smooth, the look simply changes.
use crate::court::Ground;
use crate::relight::{Moment, Relight};
use crate::sunset::{self, Bed, Light, Tone};
use crate::theme::{self, Look};
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, gsk};
use std::cell::{Cell, RefCell};

/// The whole way from the day to the night (s), and between two dark looks.
const LONG: f64 = 1.6;
const NEAR: f64 = 1.1;
/// Where nothing travels there is nothing to follow: it takes this part of the time.
const STILL: f64 = 0.65;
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
    gtk::Settings::default().is_some_and(|s| s.is_gtk_enable_animations()) && fades(w)
}

/// For the checks: the look simply changes from now on, or not any more.
pub fn set_slow(on: bool) {
    SLOW.set(on);
}

/// Colours can change little by little: a graphics card draws, and it was smooth until now. (This is
/// no movement: nothing leaves its place. So it does not ask whether the desktop has animations.)
pub fn fades(w: &impl IsA<gtk::Widget>) -> bool {
    static CARD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let card = *CARD.get_or_init(|| {
        let node = std::fs::read_dir("/dev/dri").is_ok_and(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with("renderD")));
        node && std::env::var_os("LIBGL_ALWAYS_SOFTWARE").is_none_or(|v| v == "0" || v == "false")
    });
    card && !SLOW.get() && w.native().and_then(|n| n.renderer()).is_some_and(|r| r.type_().name() != "GskCairoRenderer")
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
    /// `long`: what the whole way would take.
    fn new(from: f64, speed: f64, to: f64, long: f64) -> Course {
        let far = (to - from).abs();
        // (it is on its way at once: who pressed sees it)
        let speed = if speed == 0.0 { 0.45 * (to - from).signum() / long } else { speed };
        // turned back: what it still goes on takes its time as well
        Course { from, speed, to, long: long * (far.sqrt() * 0.75 + 0.25 * far).max(0.2), past: 0.0 }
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
        /// from which look to which, unless it began in the middle of another way
        pub(super) way: Cell<Option<[Look; 2]>>,
        pub(super) still: Cell<bool>,
        pub(super) tone: Cell<Tone>,
        pub(super) fell: Cell<Option<(f64, f64)>>,
        pub(super) beds: Cell<[Bed; 2]>,
        pub(super) dip: Cell<Glide>,
        pub(super) reach: Cell<Glide>,
        pub(super) court: Cell<Glide>,
        /// the content as it was drawn last (in its own colours)
        pub(super) drawn: RefCell<Option<gsk::RenderNode>>,
        /// and as it was seen, while that is something else
        pub(super) shown: RefCell<Option<gsk::RenderNode>>,
        /// what has to be drawn otherwise than it is
        pub(super) on: Cell<bool>,
        pub(super) tick: RefCell<Option<gtk::TickCallbackId>>,
        pub(super) last: Cell<i64>,
        /// since the colours changed: how many frames, and how long those took that count
        pub(super) frames: Cell<(u32, f64)>,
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
        /// (a hidden window has no renderer to go on with)
        fn unmap(&self) {
            self.obj().end();
            self.drawn.take();
            self.parent_unmap();
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let o = self.obj();
            let Some(c) = o.first_child() else { return };
            let now = gtk::Snapshot::new();
            o.snapshot_child(&c, &now);
            let Some(live) = now.to_node() else { return };
            self.drawn.replace(Some(live.clone()));
            let mut relight = self.relight.borrow_mut();
            let Some(r) = relight.as_mut().filter(|_| self.on.get()) else { return sn.append_node(live) };
            let l = sunset::now();
            let p = l.night.unwrap_or_else(|| f64::from(u8::from(theme::look().dark())));
            let cast = sunset::cast(l, o.direction() == gtk::TextDirection::Rtl);
            let seen = r.draw(&live, Moment { p, tone: l.tone, cast });
            self.shown.replace(l.night.is_some().then(|| seen.clone()));
            sn.append_node(seen);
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

    fn relight(&self, old: Option<gsk::RenderNode>, looks: [Look; 2], begin: Option<Vec<gtk::gdk::RGBA>>) {
        let native = self.native();
        let scale = native.as_ref().and_then(|n| n.surface()).map_or(1.0, |s| s.scale());
        self.imp().relight.replace(Some(Relight::new(old, looks, begin, native.and_then(|n| n.renderer()), scale as f32)));
    }

    /// The look changes now: to be called while the window still has the colours before.
    pub fn turn(&self, new: Look) {
        let i = self.imp();
        if !fades(self) || !self.is_mapped() {
            self.end();
            return;
        }
        let was = theme::look();
        // the darker of the two is at 1
        let to = f64::from(u8::from(new > was));
        let back = i.course.get().filter(|_| i.way.get() == Some([new, was]));
        // (what was drawn last, not drawn anew: that cannot be done while something is being laid out)
        let shown = i.shown.borrow().clone().filter(|_| i.course.get().is_some() && back.is_none());
        let third = shown.is_some();
        let l = sunset::now();
        let mix = i.relight.borrow().as_ref().filter(|_| third).map(|r| r.palette(l.night.unwrap_or(1.0 - to), l.tone));
        let Some(old) = shown.or_else(|| i.drawn.borrow().clone()) else { return self.end() };
        // on its way back already: from where it is, as fast as it goes. To a third look: from what is
        // seen at this moment, whatever it is a mixture of
        let (from, speed) = back.map_or((1.0 - to, 0.0), |c| (c.at(), c.speed_now()));
        if back.is_none() {
            let begin = if third { sunset::seen() } else { Bed::of(was) };
            i.beds.set(if to > 0.5 { [begin, Bed::of(new)] } else { [Bed::of(new), begin] });
            i.tone.set(if third { Tone::None } else { Tone::between(was, new) });
            i.fell.set(third.then(|| (l.low() - l.dip, from)));
        }
        i.way.set((!third).then_some([was, new]));
        i.still.set(!moves(self));
        self.relight(Some(old), [was, new], mix);
        let long = (if was.dark() && new.dark() { NEAR } else { LONG }) * (if i.still.get() { STILL } else { 1.0 });
        i.course.set(Some(Course::new(from, speed, to, long)));
        i.frames.set((0, 0.0));
        self.show_light();
        self.begin();
    }

    /// The page's light falls elsewhere now: it glides there from where it is. `reach` and `court`:
    /// how far the place it falls on is from the new one.
    pub fn glide(&self, reach: f64, court: f64) {
        if (reach, court) == (0.0, 0.0) || !moves(self) || !self.is_mapped() {
            return;
        }
        let i = self.imp();
        for (g, by) in [(&i.reach, reach), (&i.court, court)] {
            let v = g.get();
            g.set(Glide { at: v.at + by, ..v });
        }
        self.show_light();
        self.begin();
    }

    /// Another page: the sun stands a little lower for a moment (a little higher, where the light
    /// goes to a narrower place), and every shadow bends with it and comes back.
    pub fn nod(&self) {
        if !moves(self) || !self.is_mapped() {
            return;
        }
        let i = self.imp();
        let narrower = i.court.get().at > 0.02 * f64::from(self.width());
        // (pushed with a speed of GLIDE · e it gets as far as 1; pushed again and again, not farther)
        let full = GLIDE * std::f64::consts::E;
        let d = i.dip.get();
        let speed = (d.speed + full * if narrower { -0.20 } else { 0.32 }).clamp(-0.35 * full, 0.5 * full);
        i.dip.set(Glide { speed, ..d });
        // (what was on the page before the colours changed is not on this one)
        let there = i.relight.borrow_mut().as_mut().map(Relight::forget).is_some();
        if !there {
            self.relight(None, [theme::look(); 2], None);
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
        let dt = if SLOW.get() { dt } else { dt.clamp(0.0, FRAME) };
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
    /// have the new colours to work out: they do not count.)
    fn watch(&self, dt: f64) {
        let i = self.imp();
        let (Some(c), (n, time)) = (i.course.get(), i.frames.get()) else { return };
        if n >= 3 + LOOK.0 || SLOW.get() {
            return;
        }
        let time = if n >= 3 { time + dt } else { 0.0 };
        i.frames.set((n + 1, time));
        let seen = (n + 1).saturating_sub(3);
        // (one long frame may be anything's fault; three very long ones are not)
        let each = time / f64::from(seen.max(1));
        if seen == LOOK.0 && each > LOOK.1 || seen >= 3 && each > 2.0 * LOOK.1 {
            SLOW.set(true);
            // the same way in a few frames more
            i.course.set(Some(Course { from: c.at(), speed: 0.0, to: c.to, long: (c.long - c.past).clamp(0.05, 0.15), past: 0.0 }));
            for g in [&i.dip, &i.reach, &i.court] {
                g.set(Glide::default());
            }
        }
    }

    fn show_light(&self) {
        let i = self.imp();
        sunset::set(Light { night: i.course.get().map(|c| c.at().clamp(0.0, 1.0)), still: i.still.get(), tone: i.tone.get(), fell: i.fell.get(), beds: i.beds.get(), dip: i.dip.get().at, reach: i.reach.get().at, court: i.court.get().at });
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
        i.way.set(None);
        i.shown.take();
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
        let mut c = Course::new(0.0, 0.0, 1.0, LONG);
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
                c = Course::new(at, speed, 0.0, LONG);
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
