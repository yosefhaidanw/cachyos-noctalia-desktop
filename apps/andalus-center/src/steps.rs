//! The setup's steps: close dots at the top. The one that is open is a pill with its name; moving
//! on, its name closes while the next opens (at once where the desktop wants no motion). A press on
//! a dot that is done goes back to it.
use crate::i18n::{tr, trf};
use crate::studio::{page_title, REVIEW, STEPS};
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};

/// ms: a name closes, and the next one opens.
const MS: u32 = 250;

/// Can this step be opened from the one that is current?
pub fn opens(i: usize, cur: usize) -> bool {
    i < cur && cur <= REVIEW
}

mod imp {
    use super::*;

    /// A dot (0), a pill with its name (1), or something between.
    #[derive(Default)]
    pub struct Dot {
        pub open: Cell<f64>,
        pub name: RefCell<Option<gtk::Label>>,
        pub run: RefCell<Option<adw::TimedAnimation>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Dot {
        const NAME: &'static str = "AndalusDot";
        type Type = super::Dot;
        type ParentType = gtk::Widget;
        fn class_init(k: &mut Self::Class) {
            k.set_css_name("stepdot");
            k.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Dot {
        fn dispose(&self) {
            if let Some(l) = self.name.take() {
                l.unparent();
            }
        }
    }

    impl WidgetImpl for Dot {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let n = self.name.borrow();
            let Some(l) = n.as_ref() else { return (0, 0, -1, -1) };
            // (rem as in frame.css)
            let (least, most) = match o {
                gtk::Orientation::Horizontal => (crate::theme::rem(0.62), l.measure(o, -1).1),
                _ => (crate::theme::rem(0.62), crate::theme::rem(1.75)),
            };
            let v = f64::from(least) + f64::from(most - least) * self.open.get();
            (v.round() as i32, v.round() as i32, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            if let Some(l) = self.name.borrow().as_ref() {
                let (lw, lh) = (l.measure(gtk::Orientation::Horizontal, -1).1, l.measure(gtk::Orientation::Vertical, -1).1);
                l.size_allocate(&gtk::Allocation::new((w - lw) / 2, (h - lh) / 2, lw, lh), -1);
            }
        }
    }
}

glib::wrapper! {
    pub struct Dot(ObjectSubclass<imp::Dot>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Dot {
    fn new(name: &str) -> Dot {
        let d: Dot = glib::Object::new();
        d.set_overflow(gtk::Overflow::Hidden);
        d.set_valign(gtk::Align::Center);
        let l = gtk::Label::new(Some(name));
        l.add_css_class("dot-name");
        l.set_opacity(0.0);
        l.set_parent(&d);
        d.imp().name.replace(Some(l));
        d
    }

    fn set(&self, v: f64) {
        self.imp().open.set(v);
        if let Some(l) = self.imp().name.borrow().as_ref() {
            // (the name is gone before there is no room for it)
            l.set_opacity(((v - 0.45) / 0.55).clamp(0.0, 1.0));
            l.set_visible(v > 0.0);
        }
        self.queue_resize();
    }

    fn turn(&self, open: bool, moves: bool) {
        let to = if open { 1.0 } else { 0.0 };
        if let Some(a) = self.imp().run.take() {
            a.pause();
        }
        if !moves {
            return self.set(to);
        }
        let w = self.downgrade();
        let target = adw::CallbackAnimationTarget::new(move |v| {
            if let Some(d) = w.upgrade() {
                d.set(v);
            }
        });
        // (libadwaita ends it at once where the desktop wants no motion)
        let a = adw::TimedAnimation::builder().widget(self).value_from(self.imp().open.get()).value_to(to).duration(MS).easing(adw::Easing::EaseInOutCubic).target(&target).build();
        a.play();
        self.imp().run.replace(Some(a));
    }
}

pub struct Steps {
    pub row: gtk::Box,
    dots: Vec<(gtk::Button, Dot)>,
    /// shown before: from then on it moves
    shown: Cell<bool>,
}

impl Steps {
    pub fn new(open: impl Fn(&'static str) + Clone + 'static) -> Steps {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.add_css_class("dots");
        row.set_halign(gtk::Align::Center);
        row.set_valign(gtk::Align::Start);
        row.set_accessible_role(gtk::AccessibleRole::Navigation);
        row.update_property(&[gtk::accessible::Property::Label(tr("tour.steps"))]);
        let dots = STEPS
            .iter()
            .map(|s| {
                let d = Dot::new(page_title(s));
                let b = gtk::Button::builder().child(&d).focus_on_click(false).build();
                b.add_css_class("dot");
                let open = open.clone();
                b.connect_clicked(move |b| {
                    if !b.has_css_class("current") {
                        open(s);
                    }
                });
                row.append(&b);
                (b, d)
            })
            .collect();
        Steps { row, dots, shown: Cell::new(false) }
    }

    pub fn show(&self, page: &str, busy: bool) {
        let Some(cur) = STEPS.iter().position(|s| *s == page) else { return };
        let moves = self.shown.replace(true);
        for (i, (b, d)) in self.dots.iter().enumerate() {
            for (class, on) in [("current", i == cur), ("done", i < cur)] {
                if on { b.add_css_class(class) } else { b.remove_css_class(class) }
            }
            if (i == cur) != (d.imp().open.get() == 1.0) || d.imp().run.borrow().is_some() {
                d.turn(i == cur, moves);
            }
            let can = opens(i, cur) && !busy;
            b.set_sensitive(can || i == cur);
            b.set_focusable(can);
            let name = trf("tour.step_n", &[&(i + 1), &STEPS.len(), &page_title(STEPS[i])]);
            b.set_tooltip_text(Some(&name));
            let say = if i == cur { format!("{name} ({})", tr("tour.here")) } else { name };
            b.update_property(&[gtk::accessible::Property::Label(&say)]);
        }
    }
}
