//! Two small layouts: [`Column`], a page's column that starts beside the rail and is at most so
//! wide, and [`Duo`], a column with the machine beside it.
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use std::cell::Cell;

/// The column beside the machine, and in a window narrower than [`NARROW`].
pub const COL: i32 = 424;
pub const COL_SMALL: i32 = 330;
/// Windows below this width get the small column (the window's width, rail included).
pub const NARROW: i32 = 1250;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Column {
        pub max: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Column {
        const NAME: &'static str = "AndalusColumn";
        type Type = super::Column;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Column {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Column {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, o: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(c) = self.obj().first_child() else { return (0, 0, -1, -1) };
            if o == gtk::Orientation::Horizontal {
                let (min, nat, _, _) = c.measure(o, -1);
                return (min, nat.min(self.max.get()).max(min), -1, -1);
            }
            let w = if for_size < 0 { -1 } else { for_size.min(self.max.get()) };
            let (min, nat, _, _) = c.measure(o, w);
            (min, nat, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let Some(c) = self.obj().first_child() else { return };
            let cw = w.min(self.max.get());
            let x = if self.obj().direction() == gtk::TextDirection::Rtl { w - cw } else { 0 };
            c.size_allocate(&gtk::Allocation::new(x, 0, cw, h), -1);
        }
    }

    /// The line under the machine: the mode switch in the middle (the wide one or the tight one,
    /// whichever fits) and a link at the end, left out where there is no room beside the switch.
    #[derive(Default)]
    pub struct Foot {}

    #[glib::object_subclass]
    impl ObjectSubclass for Foot {
        const NAME: &'static str = "AndalusFoot";
        type Type = super::Foot;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Foot {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Foot {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let kids: Vec<gtk::Widget> = std::iter::successors(self.obj().first_child(), |c| c.next_sibling()).collect();
            let m: Vec<(i32, i32, i32, i32)> = kids.iter().map(|c| c.measure(o, -1)).collect();
            if o == gtk::Orientation::Horizontal {
                // as narrow as the tight switch, as wide as the first
                (m.get(1).map_or(0, |x| x.0), m.first().map_or(0, |x| x.1), -1, -1)
            } else {
                let h = m.iter().map(|x| x.1).max().unwrap_or(0);
                (h, h, -1, -1)
            }
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let o = self.obj();
            let Some(wide) = o.first_child() else { return };
            let Some(tight) = wide.next_sibling() else { return };
            // (a hidden switch measures nothing: the link has the line to itself)
            let (ww, tw) = (wide.measure(gtk::Orientation::Horizontal, -1).1, tight.measure(gtk::Orientation::Horizontal, -1).1);
            let use_wide = ww <= w;
            let cw = if use_wide { ww } else { tw };
            for (c, cw, on) in [(&wide, ww, use_wide), (&tight, tw, !use_wide)] {
                c.set_child_visible(on);
                let ch = c.measure(gtk::Orientation::Vertical, cw).1.min(h);
                c.size_allocate(&gtk::Allocation::new((w - cw) / 2, (h - ch) / 2, cw, ch), -1);
            }
            if let Some(l) = tight.next_sibling() {
                let lw = l.measure(gtk::Orientation::Horizontal, -1).1;
                let lh = l.measure(gtk::Orientation::Vertical, lw).1.min(h);
                l.set_child_visible(lw + 8 <= if cw > 0 { (w - cw) / 2 } else { w });
                let x = if o.direction() == gtk::TextDirection::Rtl { 0 } else { (w - lw).max(0) };
                l.size_allocate(&gtk::Allocation::new(x, (h - lh) / 2, lw, lh), -1);
            }
        }
    }

    #[derive(Default)]
    pub struct Duo {}

    #[glib::object_subclass]
    impl ObjectSubclass for Duo {
        const NAME: &'static str = "AndalusDuo";
        type Type = super::Duo;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Duo {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Duo {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let kids: Vec<gtk::Widget> = std::iter::successors(self.obj().first_child(), |c| c.next_sibling()).collect();
            let m: Vec<(i32, i32, i32, i32)> = kids.iter().map(|c| c.measure(o, -1)).collect();
            let get = |i: usize| m.get(i).map_or((0, 0), |x| (x.0, x.1));
            if o == gtk::Orientation::Horizontal {
                (COL_SMALL + get(1).0, COL + get(1).1, -1, -1)
            } else {
                (get(0).0.max(get(1).0), get(0).1.max(get(1).1), -1, -1)
            }
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let o = self.obj();
            let Some(side) = o.first_child() else { return };
            let win = o.root().map_or(w, |r| r.width());
            let col = if win < NARROW { COL_SMALL } else { COL };
            let rtl = o.direction() == gtk::TextDirection::Rtl;
            side.measure(gtk::Orientation::Horizontal, -1);
            side.size_allocate(&gtk::Allocation::new(if rtl { w - col } else { 0 }, 0, col, h), -1);
            if let Some(stage) = side.next_sibling() {
                stage.measure(gtk::Orientation::Horizontal, -1);
                stage.size_allocate(&gtk::Allocation::new(if rtl { 0 } else { col }, 0, (w - col).max(0), h), -1);
            }
        }
    }
}

glib::wrapper! {
    pub struct Column(ObjectSubclass<imp::Column>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Column {
    pub fn new(child: &impl IsA<gtk::Widget>, max: i32) -> Column {
        let o: Column = glib::Object::new();
        o.imp().max.set(max);
        child.as_ref().set_parent(&o);
        o
    }
}

glib::wrapper! {
    pub struct Duo(ObjectSubclass<imp::Duo>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Duo {
    pub fn new(side: &impl IsA<gtk::Widget>, stage: &impl IsA<gtk::Widget>) -> Duo {
        let o: Duo = glib::Object::new();
        side.as_ref().set_parent(&o);
        stage.as_ref().set_parent(&o);
        o.set_overflow(gtk::Overflow::Hidden);
        o
    }
}

glib::wrapper! {
    pub struct Foot(ObjectSubclass<imp::Foot>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Foot {
    pub fn new(wide: &impl IsA<gtk::Widget>, tight: &impl IsA<gtk::Widget>, end: Option<&gtk::Widget>) -> Foot {
        let o: Foot = glib::Object::new();
        wide.as_ref().set_parent(&o);
        tight.as_ref().set_parent(&o);
        if let Some(e) = end {
            e.set_parent(&o);
        }
        o
    }
}
