//! The stage: a drawing of this PC on a glass floor under a small lamp, with live values and parts
//! that open their page.
//!
//! The drawing is a finished picture (paint.rs), made in a worker thread once per size, look and
//! shape and then only shown again. Labels, lines and the light on a part are drawn over it, so a new
//! value costs a few texts. Nothing runs while nothing changes.
#![allow(dead_code)] // the home page and the part pages use it from redesign-e on
mod colors;
pub mod labels;
pub mod list;
mod paint;

use crate::i18n::tr;
use crate::theme::Palette;
use adw::prelude::AnimationExt;
use andalus_core::shape::{Part, Shape};
use colors::{Colors, Rgba};
use gtk::{gdk, glib, graphene, gsk, pango, prelude::*, subclass::prelude::*};
use labels::{Ink, Room, Scene};
use list::{segments, Machine, Seg};
use paint::{Place, Spec};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// How a label speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Live,
    /// no reading: a dashed line
    Quiet,
    /// a word instead of a number
    Word,
    /// near its limit
    Alarm,
}

/// The label of a part.
#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    pub part: Part,
    pub name: String,
    pub value: String,
    pub sub: Vec<String>,
    /// 0..1
    pub bar: Option<f64>,
    pub tone: Tone,
}

/// What the machine is made of, as far as it can be seen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Build {
    pub shape: Shape,
    /// a separate graphics card
    pub gpu: bool,
    /// 0 = it does not tell
    pub gpu_fans: u8,
    pub case_fans: u8,
}

glib::wrapper! {
    pub struct Stage(ObjectSubclass<imp::Stage>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// A finished picture and what it shows.
pub struct Picture {
    spec: Spec,
    texture: gdk::Texture,
}

/// The outline of a part on the stage.
pub struct Outline {
    part: Part,
    path: gsk::Path,
    /// seen only on the part's own page
    inside: Option<gsk::Path>,
    clipped: bool,
    bounds: graphene::Rect,
}

thread_local! {
    /// The last pictures, the newest first: a part page shows the same machine as the home page.
    static PICTURES: RefCell<Vec<Rc<Picture>>> = const { RefCell::new(vec![]) };
}

fn rgba(c: Rgba, a: f64) -> gdk::RGBA {
    gdk::RGBA::new(c[0] as f32, c[1] as f32, c[2] as f32, (c[3] * a) as f32)
}

fn mix(a: Rgba, b: Rgba, t: f64) -> Rgba {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn point(x: f64, y: f64) -> graphene::Point {
    graphene::Point::new(x as f32, y as f32)
}

/// A path of the drawing on the stage.
fn on_stage(path: &str, p: &Place) -> gsk::Path {
    let b = gsk::PathBuilder::new();
    let at = |x: f64, y: f64| ((p.x + x * p.k) as f32, (p.y + y * p.k) as f32);
    for s in segments(path) {
        match s {
            Seg::Move(x, y) => {
                let (x, y) = at(x, y);
                b.move_to(x, y);
            }
            Seg::Line(x, y) => {
                let (x, y) = at(x, y);
                b.line_to(x, y);
            }
            Seg::Curve(x1, y1, x2, y2, x, y) => {
                let ((x1, y1), (x2, y2), (x, y)) = (at(x1, y1), at(x2, y2), at(x, y));
                b.cubic_to(x1, y1, x2, y2, x, y);
            }
            Seg::Close => b.close(),
        }
    }
    b.to_path()
}

fn round_rect(x: f64, y: f64, w: f64, h: f64, r: f64) -> gsk::Path {
    let b = gsk::PathBuilder::new();
    b.add_rounded_rect(&gsk::RoundedRect::from_rect(graphene::Rect::new(x as f32, y as f32, w as f32, h as f32), r as f32));
    b.to_path()
}

fn circle(c: (f64, f64), r: f64) -> gsk::Path {
    let b = gsk::PathBuilder::new();
    b.add_circle(&point(c.0, c.1), r as f32);
    b.to_path()
}

fn stroke(w: f64) -> gsk::Stroke {
    let s = gsk::Stroke::new(w as f32);
    s.set_line_join(gsk::LineJoin::Round);
    s
}

/// The colour the window has beside and behind the stage (`--room`), and the colour of the column
/// next to it (`--g1`).
pub fn ground(p: Palette, dark: bool) -> (gdk::RGBA, gdk::RGBA) {
    let c = Colors::new(p, dark, true);
    (rgba(c.scene("room"), 1.0), rgba(c.scene("g1"), 1.0))
}

type Heard = Rc<dyn Fn(Part)>;

mod imp {
    use super::*;

    pub struct Stage {
        pub build: Cell<Build>,
        pub look: Cell<(Palette, bool)>,
        pub lit: Cell<bool>,
        pub inset: Cell<i32>,
        pub reserve: Cell<i32>,
        /// only the machine, for a small picture
        pub plain: Cell<bool>,
        pub tags: RefCell<Vec<Tag>>,
        pub marks: RefCell<Vec<(Part, u32)>>,
        /// the part whose page is open
        pub focus: Cell<Option<Part>>,
        /// under the pointer, and pointed at from outside
        pub hover: Cell<Option<Part>>,
        pub outer: Cell<Option<Part>>,
        pub pressed: Cell<Option<Part>>,
        pub heard: RefCell<Vec<Heard>>,

        pub machine: RefCell<Rc<Machine>>,
        pub colors: RefCell<Rc<Colors>>,
        pub scene: RefCell<Rc<Scene>>,
        pub outlines: RefCell<Rc<Vec<Outline>>>,
        pub window: RefCell<Option<gsk::Path>>,
        pub buttons: RefCell<Vec<(Part, gtk::Button)>>,

        pub picture: RefCell<Option<Rc<Picture>>>,
        /// a picture is being drawn
        pub busy: Cell<bool>,
        /// tells the worker that nobody waits for its picture any more
        pub stop: RefCell<Arc<AtomicBool>>,

        /// how strongly each part is lit, now and when the change began
        pub glow: RefCell<Vec<(Part, f64)>>,
        pub glow_from: RefCell<Vec<(Part, f64)>>,
        pub target: Cell<Option<Part>>,
        pub fade: RefCell<Option<adw::TimedAnimation>>,
        pub surface: RefCell<Option<(gdk::Surface, glib::SignalHandlerId)>>,
    }

    impl Default for Stage {
        fn default() -> Self {
            let build = Build { shape: Shape::Neutral, gpu: false, gpu_fans: 0, case_fans: 0 };
            Stage {
                build: Cell::new(build),
                look: Cell::new((Palette::default(), true)),
                lit: Cell::new(true),
                inset: Cell::new(0),
                reserve: Cell::new(0),
                plain: Cell::new(false),
                tags: RefCell::default(),
                marks: RefCell::default(),
                focus: Cell::default(),
                hover: Cell::default(),
                outer: Cell::default(),
                pressed: Cell::default(),
                heard: RefCell::default(),
                machine: RefCell::new(Rc::new(Machine::new(build, false))),
                colors: RefCell::new(Rc::new(Colors::new(Palette::default(), true, true))),
                scene: RefCell::default(),
                outlines: RefCell::default(),
                window: RefCell::default(),
                buttons: RefCell::default(),
                picture: RefCell::default(),
                busy: Cell::default(),
                stop: RefCell::default(),
                glow: RefCell::default(),
                glow_from: RefCell::default(),
                target: Cell::default(),
                fade: RefCell::default(),
                surface: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Stage {
        const NAME: &'static str = "AndalusStage";
        type Type = super::Stage;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("stage");
            klass.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Stage {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().setup();
        }

        fn dispose(&self) {
            for (_, b) in self.buttons.take() {
                b.unparent();
            }
        }
    }

    impl WidgetImpl for Stage {
        fn measure(&self, o: gtk::Orientation, _for: i32) -> (i32, i32, i32, i32) {
            if self.plain.get() {
                return (1, 180, -1, -1);
            }
            let inset = if o == gtk::Orientation::Vertical { self.inset.get() } else { 0 };
            let (min, nat) = if o == gtk::Orientation::Horizontal { (300, 880) } else { (400, 848) };
            (min + inset, nat + inset, -1, -1)
        }

        fn size_allocate(&self, _w: i32, _h: i32, _baseline: i32) {
            let o = self.obj();
            o.arrange();
            let (scene, outlines) = (self.scene.borrow().clone(), self.outlines.borrow().clone());
            for (part, b) in self.buttons.borrow().iter() {
                let _ = b.measure(gtk::Orientation::Horizontal, -1);
                b.size_allocate(&frame(&scene, &outlines, *part, self.focus.get().is_some()), -1);
            }
            o.refresh();
        }

        fn realize(&self) {
            self.parent_realize();
            // another monitor, another scale: another picture
            let o = self.obj();
            if let Some(s) = o.native().and_then(|n| n.surface()) {
                let weak = o.downgrade();
                let id = s.connect_scale_notify(move |_| {
                    if let Some(o) = weak.upgrade() {
                        o.refresh();
                    }
                });
                self.surface.replace(Some((s, id)));
            }
        }

        fn unrealize(&self) {
            self.stop.take().store(true, Ordering::Relaxed);
            paint::wait();
            if let Some((s, id)) = self.surface.take() {
                s.disconnect(id);
            }
            self.parent_unrealize();
        }

        fn direction_changed(&self, previous: gtk::TextDirection) {
            self.parent_direction_changed(previous);
            self.obj().queue_allocate();
        }

        /// Tab goes through the parts in reading order: the side where reading starts, from top to
        /// bottom, then what has no label, then the other side.
        fn focus(&self, dir: gtk::DirectionType) -> bool {
            let o = self.obj();
            let step = match dir {
                gtk::DirectionType::TabForward | gtk::DirectionType::Down => 1,
                gtk::DirectionType::TabBackward | gtk::DirectionType::Up => -1,
                _ => return self.parent_focus(dir),
            };
            let order = o.order();
            let now = order.iter().position(|(_, b)| b.has_focus()).map(|i| i as i32);
            let next = match now {
                Some(i) => i + step,
                None if step > 0 => 0,
                None => order.len() as i32 - 1,
            };
            usize::try_from(next).ok().and_then(|i| order.get(i)).is_some_and(|(_, b)| b.grab_focus())
        }

        fn snapshot(&self, s: &gtk::Snapshot) {
            self.obj().draw(s);
        }
    }
}

/// The box of a part's button: its label, or the part itself.
fn frame(scene: &Scene, outlines: &[Outline], part: Part, parts_only: bool) -> gtk::Allocation {
    let label = scene.labels.iter().find(|l| l.part == part && !parts_only).map(|l| l.frame);
    let [x, y, w, h] = label.or_else(|| outlines.iter().find(|o| o.part == part).map(|o| [o.bounds.x() as f64 - 4.0, o.bounds.y() as f64 - 4.0, o.bounds.width() as f64 + 8.0, o.bounds.height() as f64 + 8.0])).unwrap_or([0.0; 4]);
    gtk::Allocation::new(x as i32, y as i32, (w as i32).max(1), (h as i32).max(1))
}

impl Default for Stage {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage {
    pub fn new() -> Stage {
        glib::Object::new()
    }

    fn setup(&self) {
        self.set_hexpand(true);
        self.set_vexpand(true);
        self.set_overflow(gtk::Overflow::Hidden);
        if let Some(d) = gdk::Display::default() {
            // the buttons are only for keyboard and screen readers; what is seen is drawn here
            thread_local!(static CSS: Cell<bool> = const { Cell::new(false) });
            if !CSS.replace(true) {
                let p = gtk::CssProvider::new();
                p.load_from_string("stage > button { all: unset; min-width: 0; min-height: 0; opacity: 0; }");
                gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 20);
            }
        }
        let motion = gtk::EventControllerMotion::new();
        let o = self.downgrade();
        motion.connect_enter(glib::clone!(#[strong] o, move |_, x, y| if let Some(o) = o.upgrade() { o.point_at(Some((x, y))) }));
        motion.connect_motion(glib::clone!(#[strong] o, move |_, x, y| if let Some(o) = o.upgrade() { o.point_at(Some((x, y))) }));
        motion.connect_leave(glib::clone!(#[strong] o, move |_| if let Some(o) = o.upgrade() { o.point_at(None) }));
        self.add_controller(motion);
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        click.connect_pressed(glib::clone!(#[strong] o, move |_, _, x, y| if let Some(o) = o.upgrade() { o.imp().pressed.set(o.part_at(x, y)) }));
        click.connect_released(move |_, _, x, y| {
            let Some(o) = o.upgrade() else { return };
            let p = o.imp().pressed.take();
            if let Some(p) = p.filter(|_| p == o.part_at(x, y)) {
                o.open(p);
            }
        });
        self.add_controller(click);
        self.sync_buttons();
    }

    // ------------------------------------------------------------------ what the pages say

    pub fn set_build(&self, b: Build) {
        if self.imp().build.replace(b) != b {
            self.new_machine();
        }
    }

    pub fn set_look(&self, p: Palette, dark: bool) {
        let i = self.imp();
        if i.look.replace((p, dark)) != (p, dark) {
            i.colors.replace(Rc::new(Colors::new(p, dark, i.lit.get())));
            self.refresh();
            self.queue_draw();
        }
    }

    /// The lamp switch: «الضوء على الجهاز».
    pub fn set_light(&self, on: bool) {
        let i = self.imp();
        if i.lit.replace(on) != on {
            let (p, dark) = i.look.get();
            i.colors.replace(Rc::new(Colors::new(p, dark, on)));
            self.refresh();
        }
    }

    /// The labels. Cheap: the drawing stays, and a label keeps its place while its shape stays.
    pub fn set_tags(&self, tags: &[Tag]) {
        let i = self.imp();
        if *i.tags.borrow() == tags {
            return;
        }
        let awake = |t: &[Tag]| t.iter().any(|t| t.part == Part::Gpu && t.tone != Tone::Quiet);
        let turned = awake(&i.tags.borrow()) != awake(tags);
        i.tags.replace(tags.to_vec());
        if turned && i.build.get().shape == Shape::Laptop {
            self.new_machine();
            return;
        }
        let before: Vec<[f64; 4]> = i.scene.borrow().labels.iter().map(|l| l.frame).collect();
        self.sync_buttons();
        if self.width() > 0 {
            self.arrange();
            if i.scene.borrow().labels.iter().map(|l| l.frame).ne(before) {
                self.queue_allocate();
            }
            self.refresh();
            self.queue_draw();
        }
    }

    /// Numbered diamonds on parts that need something.
    pub fn set_marks(&self, marks: &[(Part, u32)]) {
        self.imp().marks.replace(marks.to_vec());
        self.queue_draw();
    }

    /// The page of a part: the rest dims, this part stays lit and outlined.
    pub fn set_focus(&self, part: Option<Part>) {
        if self.imp().focus.replace(part) != part {
            self.sync_buttons();
            self.queue_allocate();
            self.queue_draw();
        }
    }

    /// Light a part as if the pointer were on it (a list beside the stage).
    pub fn highlight(&self, part: Option<Part>) {
        self.imp().outer.set(part);
        self.aim();
    }

    pub fn connect_part(&self, f: impl Fn(Part) + 'static) {
        self.imp().heard.borrow_mut().push(Rc::new(f));
    }

    /// A band at the bottom that stays free; the mirror image has faded out above it.
    pub fn reserve_bottom(&self, px: i32) {
        if self.imp().reserve.replace(px.max(0)) != px.max(0) {
            self.queue_allocate();
        }
    }

    /// The window's bar lies over the top: the wires begin at the edge, all else below `px`.
    pub fn set_inset_top(&self, px: i32) {
        if self.imp().inset.replace(px.max(0)) != px.max(0) {
            self.queue_resize();
        }
    }

    /// Only the machine under its lamp, fitted into any size: no labels, no buttons, no pointer.
    pub fn set_picture(&self, on: bool) {
        if self.imp().plain.replace(on) != on {
            self.set_can_target(!on);
            self.sync_buttons();
            self.queue_resize();
        }
    }

    /// True while the picture is still being drawn (for screenshots).
    pub fn is_drawing(&self) -> bool {
        self.imp().busy.get()
    }

    // ------------------------------------------------------------------ the drawing

    fn asleep(&self) -> bool {
        let i = self.imp();
        let tags = i.tags.borrow();
        match tags.iter().find(|t| t.part == Part::Gpu) {
            Some(t) => t.tone == Tone::Quiet,
            None => i.build.get().shape == Shape::Laptop,
        }
    }

    fn new_machine(&self) {
        let i = self.imp();
        i.machine.replace(Rc::new(Machine::new(i.build.get(), !self.asleep())));
        self.sync_buttons();
        self.queue_allocate();
        self.queue_draw();
    }

    /// Places and texts for the size there is.
    fn arrange(&self) {
        let i = self.imp();
        let m = i.machine.borrow().clone();
        let room = Room { w: self.width() as f64, h: self.height() as f64, top: i.inset.get() as f64, bottom: i.reserve.get() as f64 };
        if room.w < 1.0 || room.h - room.top < 1.0 {
            return;
        }
        let scene = if i.plain.get() { labels::fitted(&m, room) } else { labels::arrange(&m, room, &i.tags.borrow(), self.direction() == gtk::TextDirection::Rtl, &|s| self.create_pango_layout(Some(s))) };
        let same = i.scene.borrow().place == scene.place && !i.outlines.borrow().is_empty();
        let place = scene.place;
        i.scene.replace(Rc::new(scene));
        if !same || self.imp().outlines.borrow().len() != m.areas.len() {
            let all = m.areas.iter().filter_map(|a| {
                let path = on_stage(a.path, &place);
                let inside = m.inside.iter().find(|b| b.part == a.part).map(|b| on_stage(b.path, &place));
                Some(Outline { part: a.part, bounds: path.bounds()?, path, inside, clipped: a.clipped })
            });
            i.outlines.replace(Rc::new(all.collect()));
            i.window.replace(m.window.map(|w| on_stage(w, &place)));
        }
    }

    fn spec(&self) -> Option<Spec> {
        let i = self.imp();
        let place = i.scene.borrow().place;
        if place.w < 1.0 {
            return None;
        }
        let (palette, dark) = i.look.get();
        let tags = i.tags.borrow();
        // a machine without this part has nothing of it in the picture either
        let has = |p: Part| i.machine.borrow().areas.iter().any(|a| a.part == p);
        Some(Spec {
            build: i.build.get(),
            palette,
            dark,
            lit: i.lit.get(),
            place,
            scale: self.native().and_then(|n| n.surface()).map_or(self.scale_factor() as f64, |s| s.scale()),
            hot: tags.iter().filter(|t| t.tone == Tone::Alarm && has(t.part)).map(|t| t.part).collect(),
            asleep: self.asleep(),
            charge: if has(Part::Battery) { tags.iter().find(|t| t.part == Part::Battery).and_then(|t| t.bar).map_or(20, |b| (b.clamp(0.0, 1.0) * 20.0).round() as u8) } else { 0 },
        })
    }

    /// Ask for a new picture when what it shows has changed. The old one stays until it is ready.
    fn refresh(&self) {
        let i = self.imp();
        if i.busy.get() || !self.is_realized() {
            return;
        }
        let Some(spec) = self.spec() else { return };
        if i.picture.borrow().as_ref().is_some_and(|p| p.spec == spec) {
            return;
        }
        if let Some(p) = PICTURES.with_borrow(|l| l.iter().find(|p| p.spec == spec).cloned()) {
            i.picture.replace(Some(p));
            self.queue_draw();
            return;
        }
        i.busy.set(true);
        let stop = i.stop.borrow().clone();
        let weak = self.downgrade();
        glib::spawn_future_local(async move {
            let sent = spec.clone();
            let done = gtk::gio::spawn_blocking(move || paint::picture(&sent, &stop)).await;
            let Some(o) = weak.upgrade() else { return };
            let i = o.imp();
            i.busy.set(false);
            if let Ok(Some(p)) = done {
                let texture = gdk::MemoryTexture::new(p.width, p.height, gdk::MemoryFormat::B8g8r8a8Premultiplied, &glib::Bytes::from_owned(p.data), p.stride);
                let p = Rc::new(Picture { spec, texture: texture.upcast() });
                PICTURES.with_borrow_mut(|l| {
                    l.insert(0, p.clone());
                    // no more than about 20 MB, and always the newest
                    let mut sum = 0;
                    l.retain(|p| {
                        let one = p.texture.width() as i64 * p.texture.height() as i64;
                        sum += one;
                        sum == one || sum < 5_000_000
                    });
                });
                i.picture.replace(Some(p));
                o.queue_draw();
                // the size or the look may have changed meanwhile
                o.refresh();
            }
        });
    }

    fn draw(&self, s: &gtk::Snapshot) {
        let i = self.imp();
        let (scene, c) = (i.scene.borrow().clone(), i.colors.borrow().clone());
        let outlines = i.outlines.borrow().clone();
        let (w, h) = (self.width() as f32, self.height() as f32);
        let picture = i.picture.borrow().clone();
        let show = |s: &gtk::Snapshot| {
            let Some(p) = &picture else { return };
            let (old, new) = (&p.spec.place, &scene.place);
            let area = graphene::Rect::new(0.0, 0.0, p.texture.width() as f32 / p.spec.scale as f32, p.texture.height() as f32 / p.spec.scale as f32);
            if old == new {
                s.append_texture(&p.texture, &area);
            } else if p.spec.build == i.build.get() {
                // while the window is being resized: the last picture, moved to where the machine is now
                let k = new.k / old.k;
                s.save();
                s.translate(&point(new.x - old.x * k, new.y - old.y * k));
                s.scale(k as f32, k as f32);
                s.append_texture(&p.texture, &area);
                s.restore();
            }
        };
        show(s);
        let acc = c.scene("acc");
        let clip = i.window.borrow().clone();
        // draw something inside the opening of the case, for the parts that are behind it
        let inside = |s: &gtk::Snapshot, on: bool, f: &dyn Fn(&gtk::Snapshot)| {
            let clip = clip.as_ref().filter(|_| on);
            if let Some(p) = clip {
                s.push_fill(p, gsk::FillRule::Winding);
            }
            f(s);
            if clip.is_some() {
                s.pop();
            }
        };
        let focus = i.focus.get();
        if focus.is_some() {
            // the room comes nearer: all of the stage dims, softly towards the column
            let (room, v) = (c.scene("room"), if c.dark { 0.7 } else { 0.66 });
            let (from, to) = if self.direction() == gtk::TextDirection::Rtl { (w, 0.0) } else { (0.0, w) };
            let stops = [gsk::ColorStop::new(0.0, rgba(room, 0.0)), gsk::ColorStop::new(0.17, rgba(room, v)), gsk::ColorStop::new(1.0, rgba(room, v))];
            s.append_linear_gradient(&graphene::Rect::new(0.0, 0.0, w, h), &graphene::Point::new(from, 0.0), &graphene::Point::new(to, 0.0), &stops);
        }
        for o in outlines.iter().filter(|o| Some(o.part) == focus) {
            let edge = stroke(2.6);
            if i.tags.borrow().iter().any(|t| t.part == o.part && t.tone == Tone::Quiet) {
                edge.set_dash(&[7.0, 6.0]); // it is there, but it tells nothing
            }
            for (path, clipped) in [(Some(&o.path), o.clipped), (o.inside.as_ref(), true)] {
                let Some(path) = path else { continue };
                inside(s, clipped, &|s| {
                    s.push_fill(path, gsk::FillRule::Winding);
                    show(s);
                    s.pop();
                    s.append_stroke(path, &edge, &rgba(acc, 1.0));
                });
            }
        }
        let glow = i.glow.borrow();
        let lit = |p: Part| if focus == Some(p) { 1.0 } else { glow.iter().find(|g| g.0 == p).map_or(0.0, |g| g.1) };
        for o in outlines.iter().filter(|o| Some(o.part) != focus) {
            let v = lit(o.part);
            if v > 0.0 {
                inside(s, o.clipped, &|s| {
                    s.append_fill(&o.path, gsk::FillRule::Winding, &rgba(acc, 0.13 * v));
                    s.append_stroke(&o.path, &stroke(2.6), &rgba(acc, v));
                });
            }
        }

        let labels: Vec<_> = scene.labels.iter().filter(|l| focus.is_none() || focus == Some(l.part)).collect();
        let small = scene.small;
        for l in &labels {
            let v = lit(l.part);
            let col = mix(c.scene(if l.alarm { "need" } else { "ink2" }), acc, v);
            let wide = if l.alarm { 2.0 } else { 1.2 };
            let line = stroke(wide + (2.2 - wide) * v);
            if l.quiet {
                line.set_dash(&[3.0, 5.0]);
            }
            s.append_stroke(&l.line, &line, &rgba(col, if l.quiet { 0.8 + 0.2 * v } else { 1.0 }));
            let dot = circle(l.dot, if small { 5.5 } else { 7.0 });
            s.append_fill(&dot, gsk::FillRule::Winding, &rgba(c.scene("g0"), 0.8));
            s.append_stroke(&dot, &stroke(wide + (2.2 - wide) * v), &rgba(col, 1.0));
            if !l.quiet {
                s.append_fill(&circle(l.dot, if small { 2.2 } else { 2.8 }), gsk::FillRule::Winding, &rgba(col, 1.0));
            }
        }
        if focus.is_none() && !i.plain.get() {
            self.draw_marks(s, &scene, &c);
        }
        for l in &labels {
            // on its own page the part itself is lit; its label stays calm
            let v = if focus == Some(l.part) { 0.0 } else { lit(l.part) };
            for t in &l.texts {
                let col = match t.ink {
                    Ink::Name => mix(c.scene("ink2"), c.scene("ink"), v),
                    Ink::Value => mix(c.scene("ink"), acc, v),
                    Ink::Sub => c.scene("ink2"),
                    Ink::Alarm => c.scene("need"),
                };
                s.save();
                s.translate(&point(t.x, t.y));
                s.append_layout(&t.layout, &rgba(col, 1.0));
                s.restore();
            }
            if let Some((x, y, w, part)) = l.bar {
                s.append_fill(&round_rect(x, y, w, 4.0, 2.0), gsk::FillRule::Winding, &rgba(c.scene("g3"), 1.0));
                let full = w * part;
                if full > 0.5 {
                    let left = if self.direction() == gtk::TextDirection::Rtl { x + w - full } else { x };
                    s.append_fill(&round_rect(left, y, full, 4.0, 2.0f64.min(full / 2.0)), gsk::FillRule::Winding, &rgba(acc, 1.0));
                }
            }
        }
        // the ring of the keyboard, around the label or the part
        if focus.is_none() && self.keys_show() {
            if let Some((p, _)) = i.buttons.borrow().iter().find(|(_, b)| b.has_focus()) {
                let f = frame(&scene, &outlines, *p, false);
                s.append_stroke(&round_rect(f.x() as f64 - 1.0, f.y() as f64 - 1.0, f.width() as f64 + 2.0, f.height() as f64 + 2.0, 14.0), &stroke(2.5), &rgba(acc, 1.0));
            }
        }
        for o in outlines.iter().filter(|o| Some(o.part) != focus) {
            self.draw_word(s, o, lit(o.part), &c);
        }
    }

    /// The word under a lit part: «افتح المعالج».
    fn draw_word(&self, s: &gtk::Snapshot, o: &Outline, v: f64, c: &Colors) {
        if v <= 0.0 {
            return;
        }
        let l = self.text(self.say(o.part), 14.0, pango::Weight::Semibold);
        let (tw, th) = l.pixel_size();
        let (w, h) = (tw as f64 + 28.0, 32.0);
        let b = &o.bounds;
        let x = (b.x() as f64 + b.width() as f64 / 2.0 - w / 2.0).min(self.width() as f64 - w - 8.0).max(8.0).round();
        let under = (b.y() + b.height()) as f64 + 10.0;
        let low = self.height() as f64 - self.imp().reserve.get() as f64 - 4.0;
        let y = if under + h > low { b.y() as f64 - h - 10.0 } else { under }.round();
        s.push_opacity(v);
        s.append_fill(&round_rect(x, y, w, h, 16.0), gsk::FillRule::Winding, &rgba(c.scene("acc"), 1.0));
        s.save();
        s.translate(&point(x + 14.0, y + ((h - th as f64) / 2.0).round()));
        s.append_layout(&l, &rgba(c.scene("accInk"), 1.0));
        s.restore();
        s.pop();
    }

    fn draw_marks(&self, s: &gtk::Snapshot, scene: &Scene, c: &Colors) {
        let i = self.imp();
        let (m, p) = (i.machine.borrow().clone(), scene.place);
        let z = if scene.small { 0.84 } else { 1.0 };
        let marks = i.marks.borrow();
        for (n, (part, number)) in marks.iter().enumerate() {
            let Some(o) = i.outlines.borrow().iter().find(|o| o.part == *part).map(|o| o.bounds) else { continue };
            // beside the dot of the leader line, on the part, towards its middle; several in a row
            let before = marks[..n].iter().filter(|x| x.0 == *part).count() as f64;
            let dot = m.spots.iter().find(|s| s.part == *part).map(|s| (p.x + s.at.0 * p.k, p.y + s.at.1 * p.k));
            let middle = ((o.x() + o.width() / 2.0) as f64, (o.y() + o.height() / 2.0) as f64);
            let way = if dot.is_none_or(|d| middle.0 >= d.0) { 1.0 } else { -1.0 };
            let (x, y) = match (m.marks.iter().find(|x| x.0 == *part), dot) {
                (Some((_, q)), Some(d)) => ((p.x + q.0 * p.k).min(d.0 - 26.0 * z), p.y + q.1 * p.k),
                (_, Some(d)) => (if (middle.0 - d.0).abs() < 30.0 * z { d.0 + way * 30.0 * z } else { middle.0 }, middle.1),
                _ => middle,
            };
            s.save();
            s.translate(&point(x + way * before * 40.0 * z, y));
            s.scale(z as f32, z as f32);
            s.save();
            s.rotate(45.0);
            let d = round_rect(-12.0, -12.0, 24.0, 24.0, 6.5);
            s.append_fill(&d, gsk::FillRule::Winding, &rgba(c.scene("need"), 1.0));
            s.append_stroke(&d, &stroke(3.0), &rgba(c.scene("g0"), 1.0));
            s.restore();
            let l = self.text(&number.to_string(), 15.0, pango::Weight::Bold);
            let (w, h) = l.pixel_size();
            s.translate(&point(-w as f64 / 2.0, -h as f64 / 2.0));
            s.append_layout(&l, &rgba(c.scene("needInk"), 1.0));
            s.restore();
        }
    }

    fn text(&self, t: &str, px: f64, weight: pango::Weight) -> pango::Layout {
        let l = self.create_pango_layout(Some(t));
        let mut f = l.context().font_description().unwrap_or_default();
        f.set_absolute_size(px * pango::SCALE as f64);
        f.set_weight(weight);
        l.set_font_description(Some(&f));
        l
    }

    // ------------------------------------------------------------------ the parts as buttons

    /// «افتح المعالج»
    fn say(&self, p: Part) -> &'static str {
        let b = self.imp().build.get();
        match p {
            Part::Cpu => tr("stage.open_cpu"),
            Part::Gpu => tr("stage.open_gpu"),
            Part::Ram => tr("stage.open_ram"),
            Part::Disk => tr("stage.open_disk"),
            Part::Fans if b.shape == Shape::Tower || (b.shape == Shape::Laptop && b.case_fans > 1) => tr("stage.open_fans"),
            Part::Fans => tr("stage.open_fan"),
            Part::Battery => tr("stage.open_battery"),
        }
    }

    /// One button for every part that is drawn or has a label.
    fn sync_buttons(&self) {
        let i = self.imp();
        let m = i.machine.borrow().clone();
        let tags = i.tags.borrow().clone();
        let focus = i.focus.get();
        let plain = i.plain.get();
        let there = |p: Part| !plain && Some(p) != focus && (m.areas.iter().any(|a| a.part == p) || (focus.is_none() && tags.iter().any(|t| t.part == p) && m.spots.iter().any(|s| s.part == p)));
        i.buttons.borrow_mut().retain(|(p, b)| {
            if !there(*p) {
                b.unparent();
            }
            there(*p)
        });
        for p in Part::ALL.into_iter().filter(|p| there(*p)) {
            let old = i.buttons.borrow().iter().find(|b| b.0 == p).map(|b| b.1.clone());
            let b = old.unwrap_or_else(|| {
                let b = gtk::Button::new();
                b.set_can_target(false); // the pointer is handled for the whole stage
                b.set_parent(self);
                let o = self.downgrade();
                b.connect_clicked(glib::clone!(#[strong] o, move |_| if let Some(o) = o.upgrade() { o.open(p) }));
                b.connect_has_focus_notify(move |_| {
                    if let Some(o) = o.upgrade() {
                        o.aim();
                        o.queue_draw();
                    }
                });
                i.buttons.borrow_mut().push((p, b.clone()));
                b
            });
            let value = tags.iter().find(|t| t.part == p).map(|t| std::iter::once(&t.name).chain([&t.value]).chain(&t.sub).cloned().collect::<Vec<_>>().join(", ")).unwrap_or_default();
            b.update_property(&[gtk::accessible::Property::Label(self.say(p)), gtk::accessible::Property::Description(&value)]);
        }
    }

    fn order(&self) -> Vec<(Part, gtk::Button)> {
        let i = self.imp();
        let scene = i.scene.borrow().clone();
        let rtl = self.direction() == gtk::TextDirection::Rtl;
        let mut l = i.buttons.borrow().clone();
        l.sort_by_key(|(p, _)| scene.labels.iter().find(|l| l.part == *p).map_or(100_000, |l| if l.right == rtl { 0 } else { 200_000 } + l.frame[1] as i32));
        l
    }

    fn open(&self, p: Part) {
        let heard = self.imp().heard.borrow().clone();
        for f in heard {
            f(p);
        }
    }

    fn part_at(&self, x: f64, y: f64) -> Option<Part> {
        let i = self.imp();
        let focus = i.focus.get();
        let outlines = i.outlines.borrow();
        let q = point(x, y);
        let seen = i.window.borrow().as_ref().is_none_or(|w| w.in_fill(&q, gsk::FillRule::Winding));
        let part = outlines.iter().rev().find(|o| (seen || !o.clipped) && o.path.in_fill(&q, gsk::FillRule::Winding)).map(|o| o.part);
        let label = || {
            let s = i.scene.borrow();
            let l = s.labels.iter().filter(|_| focus.is_none()).find(|l| x >= l.frame[0] && y >= l.frame[1] && x < l.frame[0] + l.frame[2] && y < l.frame[1] + l.frame[3]);
            l.map(|l| l.part)
        };
        part.or_else(label).filter(|p| Some(*p) != focus)
    }

    fn point_at(&self, at: Option<(f64, f64)>) {
        let p = at.and_then(|(x, y)| self.part_at(x, y));
        if self.imp().hover.replace(p) != p {
            self.set_cursor_from_name(p.map(|_| "pointer"));
            self.aim();
        }
    }

    fn keys_show(&self) -> bool {
        self.root().and_downcast::<gtk::Window>().is_some_and(|w| w.gets_focus_visible())
    }

    /// Fade the light to the part that is meant now: pointer, keyboard, or a list outside.
    fn aim(&self) {
        let i = self.imp();
        let key = || i.buttons.borrow().iter().find(|(_, b)| b.has_focus()).map(|b| b.0).filter(|_| self.keys_show());
        let target = i.hover.get().or(i.outer.get()).or_else(key);
        if i.target.replace(target) == target {
            return;
        }
        i.glow_from.replace(i.glow.borrow().clone());
        let old = i.fade.borrow().clone();
        let fade = old.unwrap_or_else(|| {
            let o = self.downgrade();
            let step = adw::CallbackAnimationTarget::new(move |v| {
                let Some(o) = o.upgrade() else { return };
                let i = o.imp();
                let from = i.glow_from.borrow();
                let target = i.target.get();
                let mut now: Vec<(Part, f64)> = Part::ALL
                    .into_iter()
                    .map(|p| (p, from.iter().find(|g| g.0 == p).map_or(0.0, |g| g.1)))
                    .map(|(p, f)| (p, f + (f64::from(target == Some(p)) - f) * v))
                    .collect();
                now.retain(|g| g.1 > 0.001);
                i.glow.replace(now);
                o.queue_draw();
            });
            let a = adw::TimedAnimation::new(self, 0.0, 1.0, 160, step);
            a.set_easing(adw::Easing::EaseOutQuad);
            i.fade.replace(Some(a.clone()));
            a
        });
        fade.reset();
        fade.play();
    }
}
