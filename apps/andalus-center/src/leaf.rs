//! From one page to the next: the page that goes fades out first, as the picture it was, and then
//! the new one comes. Both at once is two texts on top of each other; and the page that goes must
//! not lay itself out anew because the window is already the new page's (the bar below it).
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, gsk};
use std::cell::{Cell, RefCell};

/// ms: the old page is gone, the new one begins, and is there.
const GONE: f64 = 75.0;
const COMES: f64 = 70.0;
const THERE: f64 = 200.0;

/// How much of the old and of the new page is there after `ms`.
fn parts(ms: f64) -> (f64, f64) {
    let n = ((ms - COMES) / (THERE - COMES)).clamp(0.0, 1.0);
    ((1.0 - ms / GONE).clamp(0.0, 1.0), 1.0 - (1.0 - n) * (1.0 - n))
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Leaf {
        pub old: RefCell<Option<gsk::RenderNode>>,
        pub ms: Cell<f64>,
        pub tick: RefCell<Option<gtk::TickCallbackId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Leaf {
        const NAME: &'static str = "AndalusLeaf";
        type Type = super::Leaf;
        type ParentType = gtk::Widget;

        fn class_init(k: &mut Self::Class) {
            k.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Leaf {
        fn dispose(&self) {
            if let Some(t) = self.tick.take() {
                t.remove();
            }
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Leaf {
        fn snapshot(&self, s: &gtk::Snapshot) {
            let o = self.obj();
            let Some(child) = o.first_child() else { return };
            if self.tick.borrow().is_none() {
                o.snapshot_child(&child, s);
                return;
            }
            let (old, new) = parts(self.ms.get());
            if let Some(n) = self.old.borrow().as_ref().filter(|_| old > 0.0) {
                s.push_opacity(old);
                s.append_node(n);
                s.pop();
            }
            if new > 0.0 {
                s.push_opacity(new);
                o.snapshot_child(&child, s);
                s.pop();
            }
        }
    }
}

glib::wrapper! {
    pub struct Leaf(ObjectSubclass<imp::Leaf>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Leaf {
    pub fn new(child: &impl IsA<gtk::Widget>) -> Leaf {
        let l: Leaf = glib::Object::new();
        child.set_parent(&l);
        l
    }

    /// Call it before anything changes for the new page: what is seen now fades out from here on.
    pub fn turn(&self) {
        let i = self.imp();
        if !self.is_mapped() || !gtk::Settings::default().is_some_and(|s| s.is_gtk_enable_animations()) {
            return;
        }
        // (turned again while the page before was still coming: that is what is seen)
        let s = gtk::Snapshot::new();
        gtk::WidgetPaintable::new(Some(self)).current_image().snapshot(&s, f64::from(self.width()), f64::from(self.height()));
        i.old.replace(s.to_node());
        i.ms.set(0.0);
        if i.tick.borrow().is_none() {
            let last = Cell::new(0i64);
            i.tick.replace(Some(self.add_tick_callback(move |o, clock| {
                let (i, now) = (o.imp(), clock.frame_time());
                let before = last.replace(now);
                // (the new page's first layout may take a while: it is no part of the way)
                if before > 0 {
                    i.ms.set(i.ms.get() + ((now - before) as f64 / 1e3).min(34.0));
                }
                o.queue_draw();
                if i.ms.get() < THERE {
                    return glib::ControlFlow::Continue;
                }
                i.tick.take();
                i.old.take();
                glib::ControlFlow::Break
            })));
        }
        self.queue_draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_pages_are_never_read_at_once() {
        assert_eq!(parts(0.0), (1.0, 0.0));
        assert_eq!(parts(THERE), (0.0, 1.0));
        for ms in 0..=THERE as i32 {
            let (old, new) = parts(f64::from(ms));
            assert!(old.min(new) < 0.07, "{ms}: {old} {new}");
        }
    }
}
