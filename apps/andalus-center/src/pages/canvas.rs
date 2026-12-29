//! A place for a drawing of ours that lies in a room, without a desk of its own under it: as wide as
//! it is given, as high as it says. And the way from one state of a drawing to the next.
use crate::pic::Free;
use crate::theme::rem;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Canvas {
        pub paint: RefCell<Option<Free>>,
        /// the least width and the height (rem)
        pub size: Cell<(f64, f64)>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "AndalusCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("canvas");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Canvas {}

    impl WidgetImpl for Canvas {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let (w, h) = self.size.get();
            let v = rem(if o == gtk::Orientation::Horizontal { w } else { h });
            (v, v, -1, -1)
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let o = self.obj();
            let (w, h) = (f64::from(o.width()), f64::from(o.height()));
            if let Some(p) = self.paint.borrow().as_ref().filter(|_| w >= 1.0 && h >= 1.0) {
                p(sn, o.upcast_ref(), w, h);
            }
        }
    }
}

glib::wrapper! {
    pub struct Canvas(ObjectSubclass<imp::Canvas>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Canvas {
    pub fn new(width: f64, height: f64, paint: impl Fn(&gtk::Snapshot, &gtk::Widget, f64, f64) + 'static) -> Canvas {
        let c: Canvas = glib::Object::new();
        c.imp().size.set((width, height));
        c.imp().paint.replace(Some(Box::new(paint)));
        c
    }

    pub fn set_height(&self, h: f64) {
        self.imp().size.set((self.imp().size.get().0, h));
        self.queue_resize();
    }

    /// What it shows, for a screen reader.
    pub fn say(&self, words: &str) {
        self.update_property(&[gtk::accessible::Property::Label(words)]);
    }
}

/// A state that glides to the next one: `T` is what is painted now.
pub struct Glide<T> {
    shown: RefCell<T>,
    run: RefCell<Option<adw::TimedAnimation>>,
}

impl<T: Clone + PartialEq + 'static> Glide<T> {
    pub fn new(first: T) -> Rc<Glide<T>> {
        Rc::new(Glide { shown: RefCell::new(first), run: RefCell::default() })
    }

    pub fn now(&self) -> T {
        self.shown.borrow().clone()
    }

    /// Go to `to` within `ms`; at once for 0 and where nothing should move ([`crate::sky::moves`]). `between`:
    /// the state at a part of the way (0 to 1).
    pub fn go(self: &Rc<Self>, on: &Canvas, to: T, ms: u32, between: impl Fn(&T, &T, f64) -> T + 'static) {
        if let Some(a) = self.run.take() {
            a.pause();
        }
        let from = self.now();
        if from == to {
            return;
        }
        if ms == 0 || !on.is_mapped() || !crate::sky::moves(on) {
            self.shown.replace(to);
            on.queue_draw();
            return;
        }
        let (me, w) = (Rc::downgrade(self), on.downgrade());
        let target = adw::CallbackAnimationTarget::new(move |t| {
            if let (Some(me), Some(w)) = (me.upgrade(), w.upgrade()) {
                me.shown.replace(if t >= 1.0 { to.clone() } else { between(&from, &to, t) });
                w.queue_draw();
            }
        });
        let a = adw::TimedAnimation::new(on, 0.0, 1.0, ms, target);
        a.set_easing(adw::Easing::EaseInOutCubic);
        a.play();
        self.run.replace(Some(a));
    }
}

pub fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
