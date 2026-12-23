//! The rail of the control center: one list of places in groups. A new place is one more line in
//! [`GROUPS`]; what does not fit in a low window moves into "More" by itself, from the end of the
//! middle group.
use crate::glyph::Glyph;
use crate::i18n::{tr, trf};
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// (page, icon)
type Place = (&'static str, &'static str);

/// The places, in groups: always there, may move into "More", at the foot.
pub const GROUPS: [&[Place]; 3] = [
    &[("dashboard", "home"), ("center-apps", "apps"), ("perf", "perf"), ("troubleshoot", "tool")],
    &[("tweaks", "tune"), ("center-look", "look"), ("games", "game"), ("profiles", "prof"), ("history", "log")],
    &[("settings", "gear")],
];

/// Every place in the order of the rail (Ctrl+1 … Ctrl+0).
pub fn places() -> impl Iterator<Item = &'static str> {
    GROUPS.iter().flat_map(|g| g.iter().map(|(p, _)| *p))
}

/// The place a page belongs to: itself, or where it is opened from.
pub fn place_of(page: &str) -> &str {
    match page {
        "status" => "dashboard",
        "sensors" => "perf",
        "eac" | "launch" => "games",
        p if p.starts_with("part-") => "perf",
        p => p,
    }
}

const ROW: i32 = 44;
const GAP: i32 = 2;
/// between two groups
const SPLIT: i32 = 18;
const WIDTH: i32 = 188;

/// How many places of the middle group fit when `room` pixels are left for it (its rows only);
/// when not all do, one row is kept for "More".
fn fits(room: i32, n: usize) -> usize {
    let rows = usize::try_from((room + GAP) / (ROW + GAP)).unwrap_or(0);
    if rows >= n {
        n
    } else {
        rows.saturating_sub(1)
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Rail {
        /// per group its buttons, in order
        pub groups: RefCell<Vec<Vec<(&'static str, gtk::Button)>>>,
        pub more: RefCell<Option<gtk::Button>>,
        pub count: RefCell<Option<gtk::Label>>,
        pub menu: RefCell<Option<gtk::Popover>>,
        /// how many of the middle group are in the rail
        pub shown: Cell<usize>,
        pub current: RefCell<String>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Rail {
        const NAME: &'static str = "AndalusRail";
        type Type = super::Rail;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("rail");
            klass.set_accessible_role(gtk::AccessibleRole::Navigation);
        }
    }

    impl ObjectImpl for Rail {
        fn dispose(&self) {
            if let Some(p) = self.menu.take() {
                p.unparent();
            }
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Rail {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let g = self.groups.borrow();
            if o == gtk::Orientation::Horizontal {
                let w = g.iter().flatten().map(|(_, b)| b.measure(o, -1).0).max().unwrap_or(0).max(WIDTH);
                return (w, w, -1, -1);
            }
            let rows = |n: usize| n as i32 * (ROW + GAP);
            let n: Vec<usize> = g.iter().map(Vec::len).collect();
            let at = |i: usize| n.get(i).copied().unwrap_or(0);
            // the middle group may shrink to "More" alone
            (rows(at(0) + 1 + at(2)) + 2 * SPLIT, rows(at(0) + at(1) + at(2)) + 2 * SPLIT, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let g = self.groups.borrow();
            let [top, mid, foot] = g.as_slice() else { return };
            let put = |b: &gtk::Widget, y: i32| {
                b.set_child_visible(true);
                b.measure(gtk::Orientation::Horizontal, -1);
                b.measure(gtk::Orientation::Vertical, w);
                b.size_allocate(&gtk::Allocation::new(0, y, w, ROW), -1);
            };
            let mut y = 0;
            for (_, b) in top {
                put(b.upcast_ref(), y);
                y += ROW + GAP;
            }
            y += SPLIT - GAP;
            let foot_h = foot.len() as i32 * (ROW + GAP) - GAP;
            let n = fits(h - y - foot_h - SPLIT, mid.len());
            for (i, (_, b)) in mid.iter().enumerate() {
                if i < n {
                    put(b.upcast_ref(), y);
                    y += ROW + GAP;
                } else {
                    b.set_child_visible(false);
                }
            }
            if let Some(m) = self.more.borrow().as_ref() {
                if n < mid.len() {
                    put(m.upcast_ref(), y);
                } else {
                    m.set_child_visible(false);
                }
            }
            let mut y = h - foot_h;
            for (_, b) in foot {
                put(b.upcast_ref(), y);
                y += ROW + GAP;
            }
            if self.shown.replace(n) != n {
                if let Some(c) = self.count.borrow().as_ref() {
                    c.set_text(&(mid.len() - n).to_string());
                }
                // a class change asks for a new layout: not from inside this one
                let o = self.obj().downgrade();
                glib::idle_add_local_once(move || {
                    if let Some(o) = o.upgrade() {
                        o.mark();
                    }
                });
            }
            if let Some(p) = self.menu.borrow().as_ref() {
                p.present();
            }
        }
    }
}

glib::wrapper! {
    pub struct Rail(ObjectSubclass<imp::Rail>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// One row: icon and name, and what may stand at its end.
fn row(icon: &str, name: &str) -> (gtk::Button, gtk::Box) {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    b.append(&Glyph::new(icon, 22));
    let l = gtk::Label::new(Some(name));
    l.set_xalign(0.0);
    l.set_hexpand(true);
    b.append(&l);
    let r = gtk::Button::builder().child(&b).build();
    r.add_css_class("rail-row");
    r.update_property(&[gtk::accessible::Property::Label(name)]);
    (r, b)
}

impl Rail {
    /// `go` opens a page.
    pub fn new(go: impl Fn(&str) + 'static) -> Rail {
        let o: Rail = glib::Object::new();
        let go: Rc<dyn Fn(&str)> = Rc::new(go);
        let imp = o.imp();
        let mut groups = vec![];
        for (i, g) in GROUPS.iter().enumerate() {
            let mut v = vec![];
            for (page, icon) in *g {
                let (b, _) = row(icon, crate::studio::page_title(page));
                let go = go.clone();
                b.connect_clicked(move |_| go(page));
                b.set_parent(&o);
                v.push((*page, b));
            }
            groups.push(v);
            if i == 1 {
                let (b, inner) = row("more", tr("rail.more"));
                let n = gtk::Label::new(None);
                n.add_css_class("rail-count");
                inner.append(&n);
                b.set_parent(&o);
                let (w, go) = (o.downgrade(), go.clone());
                b.connect_clicked(move |b| {
                    if let Some(o) = w.upgrade() {
                        o.open_more(b, go.clone());
                    }
                });
                imp.more.replace(Some(b));
                imp.count.replace(Some(n));
            }
        }
        imp.groups.replace(groups);
        imp.shown.set(GROUPS[1].len());
        // up and down walk through the rail like a list
        let keys = gtk::EventControllerKey::new();
        let w = o.downgrade();
        keys.connect_key_pressed(move |_, k, _, _| {
            let Some(o) = w.upgrade() else { return glib::Propagation::Proceed };
            let d = match k {
                gtk::gdk::Key::Down => gtk::DirectionType::TabForward,
                gtk::gdk::Key::Up => gtk::DirectionType::TabBackward,
                _ => return glib::Propagation::Proceed,
            };
            o.child_focus(d);
            glib::Propagation::Stop
        });
        o.add_controller(keys);
        o
    }

    /// The places that are in "More" now.
    fn hidden(&self) -> &'static [Place] {
        &GROUPS[1][self.imp().shown.get().min(GROUPS[1].len())..]
    }

    fn open_more(&self, at: &gtk::Button, go: Rc<dyn Fn(&str)>) {
        if let Some(p) = self.imp().menu.take() {
            p.unparent();
        }
        let b = gtk::Box::new(gtk::Orientation::Vertical, GAP);
        let p = gtk::Popover::builder().child(&b).has_arrow(false).build();
        p.add_css_class("rail-menu");
        for (page, icon) in self.hidden() {
            let (r, _) = row(icon, crate::studio::page_title(page));
            if *self.imp().current.borrow() == *page {
                r.add_css_class("current");
            }
            let (go, p) = (go.clone(), p.downgrade());
            r.connect_clicked(move |_| {
                if let Some(p) = p.upgrade() {
                    p.popdown();
                }
                go(page);
            });
            b.append(&r);
        }
        p.set_position(if self.direction() == gtk::TextDirection::Rtl { gtk::PositionType::Left } else { gtk::PositionType::Right });
        p.set_parent(self);
        if let Some(r) = at.compute_bounds(self) {
            p.set_pointing_to(Some(&gtk::gdk::Rectangle::new(r.x() as i32, r.y() as i32, r.width() as i32, r.height() as i32)));
        }
        p.popup();
        self.imp().menu.replace(Some(p));
    }

    /// Mark the place `page` belongs to.
    pub fn select(&self, page: &str) {
        self.imp().current.replace(place_of(page).to_string());
        self.mark();
    }

    fn mark(&self) {
        let imp = self.imp();
        let cur = imp.current.borrow();
        let set = |b: &gtk::Button, on: bool| {
            if on {
                b.add_css_class("current");
            } else {
                b.remove_css_class("current");
            }
            b.update_state(&[gtk::accessible::State::Selected(Some(on))]);
        };
        for (p, b) in imp.groups.borrow().iter().flatten() {
            set(b, *p == cur.as_str());
        }
        if let Some(m) = imp.more.borrow().as_ref() {
            set(m, self.hidden().iter().any(|(p, _)| *p == cur.as_str()));
        }
    }

    /// How many things wait for the user on `page`: a number at its end, nothing for 0.
    pub fn set_badge(&self, page: &str, n: usize) {
        for (p, b) in self.imp().groups.borrow().iter().flatten() {
            if *p != page {
                continue;
            }
            let Some(inner) = b.child().and_downcast::<gtk::Box>() else { continue };
            if let Some(l) = inner.last_child().filter(|c| c.has_css_class("rail-badge")) {
                inner.remove(&l);
            }
            let name = crate::studio::page_title(p);
            if n > 0 {
                let l = gtk::Label::new(Some(&n.to_string()));
                l.add_css_class("rail-badge");
                l.set_valign(gtk::Align::Center);
                inner.append(&l);
                b.update_property(&[gtk::accessible::Property::Label(&trf("rail.badge", &[&name, &n]))]);
            } else {
                b.update_property(&[gtk::accessible::Property::Label(name)]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_does_not_fit_goes_into_more() {
        let h = |rows: i32| rows * (ROW + GAP) - GAP;
        assert_eq!(fits(h(5), 5), 5);
        assert_eq!(fits(h(5) - 1, 5), 3, "one row for More itself");
        assert_eq!(fits(h(2), 5), 1);
        assert_eq!(fits(h(1), 5), 0);
        assert_eq!(fits(-10, 5), 0);
    }

    #[test]
    fn every_page_belongs_to_a_place() {
        let all: Vec<&str> = places().collect();
        for p in ["dashboard", "status", "sensors", "eac", "launch", "part-cpu", "part-battery", "settings", "history"] {
            assert!(all.contains(&place_of(p)), "{p}");
        }
    }
}
