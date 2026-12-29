//! A phone or a tablet as a picture: a basin in its frame, filled as far as its battery is charged,
//! with the number in it. A battery that is not told is a dry basin without a number, never a guess.
//! While it charges, the water moves for a moment when it comes into sight, then lies still: a page
//! that stays open costs nothing.
use crate::court::Basin;
use crate::i18n::{percent, tr, trf};
use crate::kdeconnect::{Battery, Kind};
use crate::theme;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, graphene, gsk};
use std::cell::{Cell, RefCell};

/// Width and height in rem.
const PHONE: (f64, f64) = (7.0, 13.0);
const TABLET: (f64, f64) = (10.2, 13.0);
/// The frame: at the sides and below, and above, where the ear piece is.
const EDGE: f64 = 0.42;
const TOP: f64 = 0.95;
/// The corners of the basin; frame.css has the same.
const ROUND: f64 = 0.8;
/// The number stands this far under the surface, or over it where the water is too shallow for it.
const UNDER: f64 = 0.55;
const OVER: f64 = 0.2;
/// So long the water moves.
const STIRS: u32 = 6;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Handset {
        pub basin: RefCell<Option<Basin>>,
        /// the number, and the sign for "it charges"
        pub word: RefCell<Option<gtk::Box>>,
        pub number: RefCell<Option<gtk::Label>>,
        pub bolt: RefCell<Option<gtk::Widget>>,
        pub tablet: Cell<bool>,
        pub battery: Cell<Option<Battery>>,
        /// the last stirring; an older one's end does not end it
        pub turn: Cell<u32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Handset {
        const NAME: &'static str = "AndalusHandset";
        type Type = super::Handset;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("handset");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Handset {
        fn dispose(&self) {
            self.basin.take();
            self.number.take();
            self.bolt.take();
            self.word.take();
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl Handset {
        fn size(&self) -> (i32, i32) {
            let (w, h) = if self.tablet.get() { TABLET } else { PHONE };
            (theme::rem(w), theme::rem(h))
        }
    }

    impl WidgetImpl for Handset {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            // (GTK wants every child asked before it is given its place)
            for c in [self.basin.borrow().clone().and_upcast::<gtk::Widget>(), self.word.borrow().clone().and_upcast()].into_iter().flatten() {
                c.measure(o, -1);
            }
            let (w, h) = self.size();
            let v = if o == gtk::Orientation::Horizontal { w } else { h };
            (v, v, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let (edge, top) = (theme::rem(EDGE), theme::rem(TOP));
            let (bw, bh) = (w - 2 * edge, h - top - edge);
            let put = |c: &gtk::Widget, x: i32, y: i32, w: i32, h: i32| c.allocate(w, h, -1, Some(gsk::Transform::new().translate(&graphene::Point::new(x as f32, y as f32))));
            if let Some(b) = self.basin.borrow().as_ref() {
                put(b.upcast_ref(), edge, top, bw, bh);
            }
            if let Some(word) = self.word.borrow().as_ref().filter(|w| w.is_visible()) {
                let (_, nw, _, _) = word.measure(gtk::Orientation::Horizontal, -1);
                let (_, nh, _, _) = word.measure(gtk::Orientation::Vertical, -1);
                let charge = self.battery.get().map_or(0.0, |b| f64::from(b.charge) / 100.0);
                let (y, deep) = stand(charge, bh, nh);
                if deep != self.obj().has_css_class("deep") {
                    // (the letters have their size only now; a class is not changed amid a layout)
                    let o = self.obj().downgrade();
                    glib::idle_add_local_once(move || o.upgrade().iter().for_each(super::Handset::color));
                }
                put(word.upcast_ref(), edge + (bw - nw).max(0) / 2, top + y, nw.min(bw), nh);
            }
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            self.parent_snapshot(sn);
            // the ear piece
            let u = theme::u() as f32 * 16.0;
            let (w, h) = (1.5 * u, 0.2 * u);
            let r = graphene::Rect::new((self.obj().width() as f32 - w) / 2.0, (TOP as f32 * u - h) / 2.0, w, h);
            sn.push_rounded_clip(&gsk::RoundedRect::from_rect(r, h / 2.0));
            sn.append_color(&theme::rgba(theme::now().ink3).with_alpha(0.55), &r);
            sn.pop();
        }
    }
}

glib::wrapper! {
    pub struct Handset(ObjectSubclass<imp::Handset>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// Where the number of this height stands in a basin of this height (from its top), and whether that
/// is in the water.
fn stand(charge: f64, basin: i32, number: i32) -> (i32, bool) {
    let surface = (f64::from(basin) * (1.0 - charge.clamp(0.0, 1.0))).round() as i32;
    let (under, over) = (theme::rem(UNDER), theme::rem(OVER));
    let deep = basin - surface >= number + under + over;
    (if deep { surface + under } else { (surface - number - over).max(0) }, deep)
}

impl Handset {
    pub fn new() -> Handset {
        let o: Handset = glib::Object::new();
        // (not `Basin`'s own name: the picture as a whole has one)
        let basin = Basin::new("");
        basin.round(ROUND);
        basin.set_parent(&o);
        let number = gtk::Label::new(None);
        let bolt = crate::glyph::Glyph::new("bolt", 17).upcast::<gtk::Widget>();
        bolt.set_valign(gtk::Align::Center);
        let word = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        word.append(&number);
        word.append(&bolt);
        word.set_parent(&o);
        let i = o.imp();
        i.basin.replace(Some(basin));
        i.number.replace(Some(number));
        i.bolt.replace(Some(bolt));
        i.word.replace(Some(word));
        o.set_halign(gtk::Align::Center);
        o.set_valign(gtk::Align::Center);
        o.connect_map(|o| o.stir());
        o.show(Kind::Phone, None);
        o
    }

    /// Show a device's battery; none: not known, or the device is not near.
    pub fn show(&self, kind: Kind, battery: Option<Battery>) {
        let i = self.imp();
        i.tablet.set(kind == Kind::Tablet);
        let was = i.battery.replace(battery);
        if let Some(b) = i.basin.borrow().as_ref() {
            b.set(battery.map(|b| f64::from(b.charge) / 100.0));
        }
        let charge = battery.map(|b| percent(b.charge.into())).unwrap_or_default();
        if let Some(n) = i.number.borrow().as_ref() {
            n.set_text(&charge);
        }
        let charging = battery.is_some_and(|b| b.charging);
        if let Some(b) = i.bolt.borrow().as_ref() {
            b.set_visible(charging);
        }
        if let Some(w) = i.word.borrow().as_ref() {
            w.set_visible(battery.is_some());
        }
        let name = match battery {
            None => tr("hs.unknown").to_string(),
            Some(b) if b.charging => trf("hs.charging", &[&charge]),
            Some(b) if b.low() => trf("hs.low", &[&charge]),
            Some(_) => trf("hs.charge", &[&charge]),
        };
        self.update_property(&[gtk::accessible::Property::Label(&name)]);
        self.color();
        self.queue_resize();
        if charging && !was.is_some_and(|b| b.charging) || !charging {
            self.stir();
        }
    }

    /// The number is light in the water and dark over it.
    fn color(&self) {
        let i = self.imp();
        let high = i.word.borrow().as_ref().map_or(0, |w| w.measure(gtk::Orientation::Vertical, -1).1);
        let (_, h) = if i.tablet.get() { TABLET } else { PHONE };
        let basin = theme::rem(h) - theme::rem(TOP) - theme::rem(EDGE);
        let deep = i.battery.get().is_some_and(|b| stand(f64::from(b.charge) / 100.0, basin, high).1);
        if deep { self.add_css_class("deep") } else { self.remove_css_class("deep") }
    }

    /// Let the water move for a moment, if it charges; else it lies still.
    fn stir(&self) {
        let i = self.imp();
        let Some(basin) = i.basin.borrow().clone() else { return };
        let on = self.is_mapped() && i.battery.get().is_some_and(|b| b.charging);
        basin.filling(on);
        let turn = i.turn.get().wrapping_add(1);
        i.turn.set(turn);
        if on {
            let w = self.downgrade();
            glib::timeout_add_seconds_local_once(STIRS, move || {
                if let Some(o) = w.upgrade().filter(|o| o.imp().turn.get() == turn) {
                    if let Some(b) = o.imp().basin.borrow().as_ref() {
                        b.filling(false);
                    }
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_is_always_whole_and_on_one_side_of_the_surface() {
        let (basin, number) = (200, 36);
        for c in 0..=100 {
            let (y, deep) = stand(f64::from(c) / 100.0, basin, number);
            let surface = 200 - 2 * c;
            assert!(y >= 0 && y + number <= basin, "{c}");
            assert!(if deep { y >= surface } else { y + number <= surface }, "{c}");
        }
        assert!(!stand(0.09, basin, number).1 && stand(0.72, basin, number).1 && stand(1.0, basin, number).1);
    }
}
