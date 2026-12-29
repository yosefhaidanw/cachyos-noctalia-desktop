//! The volume of the chosen output, as an instrument: a stone that mutes, a deep groove, and the number.
//! Used once in the app, on the page Sound; every other amount is a row of the kit.
//!
//! The page tells it what is heard ([`Dial::show`]) and hears what the hand does ([`Said`]). While the
//! hand is on it, what comes from outside is left aside. It never says more than 100 %: louder than
//! that is only shown, with a way back.
use crate::i18n::tr;
use crate::pages::machine;
use crate::theme;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Said {
    /// every step of the hand; 1.0 is 100 %
    Loud(f64),
    Mute(bool),
}

type Hear = Rc<dyn Fn(Said)>;

fn percent(n: u32) -> String {
    machine::percent(f64::from(n))
}

/// What comes from outside this soon after the hand's own step is an answer to an earlier one.
const AFTER: Duration = Duration::from_millis(500);

/// How long the filling takes to a place another program chose.
const GLIDE: f64 = 0.14;

fn rect(x: f32, y: f32, w: f32, h: f32) -> graphene::Rect {
    graphene::Rect::new(x, y, w, h)
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Groove {
        /// what it stands for (above 1 when louder than normal), and what is drawn of it
        pub value: Cell<f64>,
        pub shown: Cell<f64>,
        pub muted: Cell<bool>,
        pub held: Cell<bool>,
        /// when the hand last moved it
        pub moved: Cell<Option<Instant>>,
        pub heard: RefCell<Option<Hear>>,
        pub glide: RefCell<Option<gtk::TickCallbackId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Groove {
        const NAME: &'static str = "AndalusGroove";
        type Type = super::Groove;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::Accessible, gtk::AccessibleRange);
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("groove");
            klass.set_accessible_role(gtk::AccessibleRole::Slider);
        }
    }

    impl ObjectImpl for Groove {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().prepare();
        }
    }

    impl AccessibleImpl for Groove {}

    impl AccessibleRangeImpl for Groove {
        /// A screen reader sets it.
        fn set_current_value(&self, v: f64) -> bool {
            self.obj().hand(v / 100.0);
            true
        }
    }

    impl WidgetImpl for Groove {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                return (theme::rem(9.0), theme::rem(24.0), -1, -1);
            }
            let h = theme::rem(super::HEIGHT);
            (h, h, -1, -1)
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let o = self.obj();
            let (w, h) = (o.width() as f32, o.height() as f32);
            // drawn left to right; in Arabic the whole of it is mirrored
            sn.save();
            if o.direction() == gtk::TextDirection::Rtl {
                sn.translate(&graphene::Point::new(w, 0.0));
                sn.scale(-1.0, 1.0);
            }
            self.channel(sn, w, h);
            sn.restore();
        }
    }

    impl Groove {
        fn channel(&self, sn: &gtk::Snapshot, w: f32, h: f32) {
            let k = theme::now();
            let r = 16.0 * theme::u() as f32;
            let (deep, stone) = (1.5 * r, h - 0.3 * r);
            let y = (h - deep) / 2.0;
            let all = gsk::RoundedRect::from_rect(rect(0.0, y, w, deep), deep / 2.0);
            let x = self.obj().at(self.shown.get()) as f32;
            sn.push_rounded_clip(&all);
            sn.append_color(&theme::rgba(k.well), &rect(0.0, y, w, deep));
            sn.pop();
            sn.append_inset_shadow(&all, &theme::rgba(k.dim), 0.0, 0.16 * r, 0.0, 0.35 * r);
            // the lit lower edge, as under every room
            sn.append_outset_shadow(&all, &theme::rgba(k.rim), 0.0, (0.06 * r).max(1.0), 0.0, 0.0);
            if !self.muted.get() && self.shown.get() > 0.0 {
                let gap = 0.22 * r;
                let full = self.shown.get() >= 1.0;
                let end = if full { w - gap } else { x };
                let f = gsk::RoundedRect::from_rect(rect(gap, y + gap, (end - gap).max(deep - 2.0 * gap), deep - 2.0 * gap), deep / 2.0 - gap);
                sn.push_rounded_clip(&f);
                sn.append_color(&theme::rgba(k.act), &rect(0.0, y, w, deep));
                sn.pop();
            }
            // the stone: raised like everything that can be pressed, a little lower while it is held
            let low = if self.held.get() { 1.0 } else { 0.0 };
            let s = gsk::RoundedRect::from_rect(rect(x - stone / 2.0, (h - stone) / 2.0 + low, stone, stone), stone / 2.0);
            sn.append_outset_shadow(&s, &theme::rgba(k.ledge_sh), 0.0, 0.12 * r - low, 0.02 * r, 0.3 * r);
            sn.push_rounded_clip(&s);
            let stops = [gsk::ColorStop::new(0.0, theme::rgba(k.ledge0)), gsk::ColorStop::new(1.0, theme::rgba(k.ledge1))];
            sn.append_linear_gradient(&rect(x - stone / 2.0, 0.0, stone, h + 1.0), &graphene::Point::new(0.0, 0.0), &graphene::Point::new(0.0, h), &stops);
            sn.pop();
            // inlaid in it, the star of eight points: two squares, one turned
            let ink = if self.muted.get() { theme::rgba(theme::LEDGE_INK2).with_alpha(0.45) } else { theme::rgba(theme::colors(false).act) };
            let star = gsk::PathBuilder::new();
            for i in 0..16 {
                let a = std::f32::consts::PI * i as f32 / 8.0;
                let far = 0.52 * r * if i % 2 == 0 { 1.0 } else { 0.765 };
                let (px, py) = (x + far * a.cos(), h / 2.0 + low + far * a.sin());
                if i == 0 { star.move_to(px, py) } else { star.line_to(px, py) }
            }
            star.close();
            sn.append_fill(&star.to_path(), gsk::FillRule::Winding, &ink);
        }
    }
}

/// The height of the groove with its stone, in rem.
const HEIGHT: f64 = 2.7;

glib::wrapper! {
    pub struct Groove(ObjectSubclass<imp::Groove>) @extends gtk::Widget, @implements gtk::Accessible, gtk::AccessibleRange, gtk::Buildable, gtk::ConstraintTarget;
}

impl Groove {
    /// Where the middle of the stone stands for a value, from the quiet end.
    fn at(&self, v: f64) -> f64 {
        let half = f64::from(self.height()) / 2.0;
        half + v.clamp(0.0, 1.0) * (f64::from(self.width()) - 2.0 * half).max(1.0)
    }

    /// The value at a place of the widget.
    fn value_at(&self, x: f64) -> f64 {
        let x = if self.direction() == gtk::TextDirection::Rtl { f64::from(self.width()) - x } else { x };
        let half = f64::from(self.height()) / 2.0;
        // (whole per cents, as the number says)
        ((x - half) / (f64::from(self.width()) - 2.0 * half).max(1.0) * 100.0).round().clamp(0.0, 100.0) / 100.0
    }

    fn prepare(&self) {
        self.set_focusable(true);
        self.set_hexpand(true);
        self.set_cursor_from_name(Some("pointer"));
        self.update_property(&[gtk::accessible::Property::ValueMin(0.0), gtk::accessible::Property::ValueMax(100.0)]);
        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        drag.connect_drag_begin(|g, x, _| {
            let Some(o) = g.widget().and_downcast::<Groove>() else { return };
            // (a scrolled page must not take the drag for itself)
            g.set_state(gtk::EventSequenceState::Claimed);
            o.grab_focus();
            o.hold(true);
            o.hand(o.value_at(x));
        });
        drag.connect_drag_update(|g, dx, _| {
            let Some(o) = g.widget().and_downcast::<Groove>() else { return };
            if let Some((x, _)) = g.start_point() {
                o.hand(o.value_at(x + dx));
            }
        });
        let off = |g: &gtk::GestureDrag| {
            if let Some(o) = g.widget().and_downcast::<Groove>() {
                o.hold(false);
            }
        };
        drag.connect_drag_end(move |g, _, _| off(g));
        drag.connect_cancel(move |g, _| off(g));
        self.add_controller(drag);
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(|c, key, _, held| {
            let Some(o) = c.widget().and_downcast::<Groove>() else { return glib::Propagation::Proceed };
            if held.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK) {
                return glib::Propagation::Proceed;
            }
            match step(key, o.imp().value.get(), o.direction() == gtk::TextDirection::Rtl) {
                Some(v) => o.hand(v),
                None if matches!(key, gdk::Key::m | gdk::Key::M | gdk::Key::Arabic_tehmarbuta) => o.say(Said::Mute(!o.imp().muted.get())),
                None => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        self.add_controller(keys);
    }

    fn hold(&self, on: bool) {
        self.imp().held.set(on);
        self.queue_draw();
    }

    fn say(&self, s: Said) {
        let f = self.imp().heard.borrow().clone();
        if let Some(f) = f {
            f(s);
        }
    }

    /// The hand (or a key, or a screen reader) puts it there.
    fn hand(&self, v: f64) {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { return };
        self.imp().moved.set(Some(Instant::now()));
        if self.imp().value.replace(v) != v {
            self.imp().glide.take();
            self.imp().shown.set(v);
            self.queue_draw();
            self.say(Said::Loud(v));
        }
    }

    /// Another program put it there: it glides, where things may move.
    fn put(&self, v: f64) {
        let i = self.imp();
        if i.value.replace(v) == v {
            return;
        }
        i.glide.take();
        if !self.is_mapped() || !crate::sky::moves(self) {
            i.shown.set(v);
            self.queue_draw();
            return;
        }
        let (from, start) = (i.shown.get(), Cell::new(None));
        i.glide.replace(Some(self.add_tick_callback(move |o, clock| {
            let now = clock.frame_time();
            let t = (now - start.get().unwrap_or_else(|| start.replace(Some(now)).unwrap_or(now))) as f64 / 1e6 / GLIDE;
            let e = 1.0 - (1.0 - t.min(1.0)).powi(3);
            o.imp().shown.set(from + (v - from) * e);
            o.queue_draw();
            if t >= 1.0 {
                o.imp().glide.take();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        })));
    }
}

/// Where a key puts it. Up and down are the same everywhere; right is louder, in Arabic left is.
fn step(key: gdk::Key, now: f64, rtl: bool) -> Option<f64> {
    use gdk::Key;
    let at = (now.min(1.0) * 100.0).round();
    let (more, less) = if rtl { (Key::Left, Key::Right) } else { (Key::Right, Key::Left) };
    let keypad = |k: Key| match k {
        Key::KP_Left => Key::Left,
        Key::KP_Right => Key::Right,
        Key::KP_Up => Key::Up,
        Key::KP_Down => Key::Down,
        k => k,
    };
    let v = match keypad(key) {
        k if k == more || k == Key::Up => at + 2.0,
        k if k == less || k == Key::Down => at - 2.0,
        Key::Page_Up | Key::KP_Page_Up => at + 10.0,
        Key::Page_Down | Key::KP_Page_Down => at - 10.0,
        Key::Home | Key::KP_Home => 0.0,
        Key::End | Key::KP_End => 100.0,
        _ => return None,
    };
    Some(v.clamp(0.0, 100.0) / 100.0)
}

/// The instrument: mute, groove, number, and the line for what is louder than normal.
pub struct Dial {
    pub widget: gtk::Box,
    groove: Groove,
    mute: gtk::ToggleButton,
    signs: gtk::Stack,
    /// the number, or the word for mute: both keep their room, so nothing beside them moves
    number: gtk::Label,
    end: gtk::Stack,
    loud: gtk::Box,
    /// the page puts the button's state: nothing is said then
    quiet: Cell<bool>,
    /// what was told while the hand was at it, shown once it rests
    late: RefCell<Option<(f64, bool)>>,
}

impl Dial {
    pub fn new(heard: impl Fn(Said) + 'static) -> Rc<Dial> {
        style();
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("dial");
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line.add_css_class("dial-line");
        let mute = gtk::ToggleButton::new();
        mute.add_css_class("ledge");
        mute.add_css_class("dial-mute");
        mute.set_valign(gtk::Align::Center);
        let signs = gtk::Stack::new();
        for n in ["sound", "sound-off"] {
            signs.add_named(&crate::glyph::Glyph::new(n, 26), Some(n));
        }
        mute.set_child(Some(&signs));
        let groove: Groove = glib::Object::new();
        groove.set_valign(gtk::Align::Center);
        let number = gtk::Label::new(None);
        number.add_css_class("dial-n");
        number.set_xalign(1.0);
        // (the groove says it to a screen reader)
        number.set_accessible_role(gtk::AccessibleRole::Presentation);
        let off = gtk::Label::new(Some(tr("so.muted")));
        off.add_css_class("dial-off");
        off.set_xalign(1.0);
        off.set_accessible_role(gtk::AccessibleRole::Presentation);
        let end = gtk::Stack::new();
        end.add_named(&number, Some("on"));
        end.add_named(&off, Some("off"));
        // never shown: the widest number, whose room they all have (another program can make it 130 %)
        let widest = gtk::Label::new(Some(&percent(188)));
        widest.add_css_class("dial-n");
        end.add_named(&widest, Some("widest"));
        for w in [mute.upcast_ref::<gtk::Widget>(), groove.upcast_ref(), end.upcast_ref()] {
            line.append(w);
        }
        let loud = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        loud.add_css_class("dial-loud");
        let words = gtk::Label::new(Some(tr("so.loud")));
        words.set_wrap(true);
        words.set_xalign(0.0);
        words.set_hexpand(true);
        let back = gtk::Button::with_label(tr("so.loud_back"));
        back.add_css_class("ledge");
        back.set_valign(gtk::Align::Center);
        loud.append(&crate::glyph::Glyph::new("warn", 18));
        loud.append(&words);
        loud.append(&back);
        loud.set_visible(false);
        widget.append(&line);
        widget.append(&loud);
        let d = Rc::new(Dial { widget, groove, mute, signs, number, end, loud, quiet: Cell::new(false), late: RefCell::default() });
        let (w, heard) = (Rc::downgrade(&d), Rc::new(heard));
        d.groove.imp().heard.replace(Some(Rc::new(move |s| {
            let Some(d) = w.upgrade() else { return };
            match s {
                Said::Loud(v) => {
                    // a hand on a muted slider wants to hear something
                    if d.groove.imp().muted.get() && v > 0.0 {
                        d.put_mute(false);
                        heard(Said::Mute(false));
                    }
                }
                Said::Mute(on) => d.put_mute(on),
            }
            d.words();
            heard(s);
        })));
        let g = d.groove.downgrade();
        back.connect_clicked(move |_| {
            if let Some(g) = g.upgrade() {
                g.grab_focus();
                g.hand(1.0);
            }
        });
        let w = Rc::downgrade(&d);
        d.mute.connect_toggled(move |b| {
            let Some(d) = w.upgrade().filter(|d| !d.quiet.get()) else { return };
            d.groove.say(Said::Mute(b.is_active()));
        });
        d.words();
        d
    }

    fn put_mute(&self, on: bool) {
        self.groove.imp().muted.set(on);
        self.groove.queue_draw();
        self.quiet.set(true);
        self.mute.set_active(on);
        self.quiet.set(false);
    }

    /// The words and signs for what it stands at.
    fn words(&self) {
        let (v, muted) = (self.groove.imp().value.get(), self.groove.imp().muted.get());
        let n = (v * 100.0).round() as u32;
        self.number.set_text(&percent(n));
        self.end.set_visible_child_name(if muted { "off" } else { "on" });
        self.signs.set_visible_child_name(if muted { "sound-off" } else { "sound" });
        self.mute.set_tooltip_text(Some(tr(if muted { "so.unmute" } else { "so.mute" })));
        // (a screen reader hears "Mute, pressed")
        self.mute.update_property(&[gtk::accessible::Property::Label(tr("so.mute"))]);
        self.loud.set_visible(n > 100 && !muted);
        let text = if muted { format!("{}، {}", percent(n), tr("so.muted")) } else { percent(n) };
        let text = if crate::i18n::is_arabic() { text } else { text.replace('،', ",") };
        self.groove.update_property(&[gtk::accessible::Property::ValueNow(f64::from(n.min(100))), gtk::accessible::Property::ValueText(&text)]);
    }

    /// What is heard now. `name`: the output, for a screen reader.
    pub fn show(self: &Rc<Self>, name: &str, level: f64, muted: bool) {
        self.groove.update_property(&[gtk::accessible::Property::Label(&crate::i18n::trf("so.volume_of", &[&name]))]);
        let i = self.groove.imp();
        let still = !i.held.get() && i.moved.get().is_none_or(|t| t.elapsed() >= AFTER);
        let first = self.late.replace((!still).then_some((level, muted))).is_none();
        if still {
            return self.put(level, muted);
        }
        if first {
            let w = Rc::downgrade(self);
            glib::timeout_add_local(AFTER, move || {
                let Some(d) = w.upgrade() else { return glib::ControlFlow::Break };
                let i = d.groove.imp();
                if i.held.get() || i.moved.get().is_some_and(|t| t.elapsed() < AFTER) {
                    return glib::ControlFlow::Continue;
                }
                if let Some((l, m)) = d.late.take() {
                    d.put(l, m);
                }
                glib::ControlFlow::Break
            });
        }
    }

    fn put(&self, level: f64, muted: bool) {
        self.groove.put(if level.is_finite() { level.max(0.0) } else { 0.0 });
        self.put_mute(muted);
        self.words();
    }
}

fn style() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| theme::sheet(include_str!("dial.css"), 15));
}

#[cfg(test)]
#[path = "dial_tests.rs"]
mod tests;
