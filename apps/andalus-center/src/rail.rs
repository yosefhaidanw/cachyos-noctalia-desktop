//! The rail of the control center: every place, always in sight, each with its icon and its name.
//! A new place is one more line in [`GROUPS`]; the rows get lower in a low window.
use crate::glyph::Glyph;
use crate::i18n::{tr, trf};
use crate::theme::rem;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;

/// (page, icon)
type Place = (&'static str, &'static str);

/// The places, in groups; the last one stands at the foot.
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

/// The rail's width and a row's height, in rem.
pub const WIDTH: f64 = 6.25;
const ROW: f64 = 4.1;
const LEAST: f64 = 2.7;
/// above the first row: the window's buttons or the logo
const TOP: f64 = 3.4;
const FOOT: f64 = 0.7;
const SPLIT: f64 = 1.2;

/// (a row's height, the space between the first two groups) in `room` pixels for `n` rows.
fn rows(room: i32, n: i32, row: i32, split: i32) -> (i32, i32) {
    let h = ((room - split / 3) / n).min(row);
    (h, (room - n * h).clamp(0, split))
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Rail {
        /// per group its buttons, in order
        pub groups: RefCell<Vec<Vec<(&'static str, gtk::Button)>>>,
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
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Rail {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                return (rem(WIDTH), rem(WIDTH), -1, -1);
            }
            let n = places().count() as f64;
            (rem(TOP + FOOT + n * LEAST), rem(TOP + FOOT + n * ROW + SPLIT), -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let g = self.groups.borrow();
            let n = g.iter().map(Vec::len).sum::<usize>() as i32;
            let (row, split) = rows(h - rem(TOP) - rem(FOOT), n.max(1), rem(ROW), rem(SPLIT));
            let bw = rem(5.4);
            let put = |b: &gtk::Button, y: i32| {
                let _ = (b.measure(gtk::Orientation::Horizontal, -1), b.measure(gtk::Orientation::Vertical, bw));
                b.size_allocate(&gtk::Allocation::new((w - bw) / 2, y, bw, row), -1);
            };
            let mut y = rem(TOP);
            for (i, group) in g.iter().enumerate() {
                if i == g.len() - 1 {
                    // the last group stands at the foot
                    y = h - rem(FOOT) - row * group.len() as i32;
                } else if i > 0 {
                    y += split;
                }
                for (_, b) in group {
                    put(b, y);
                    y += row;
                }
            }
        }
    }
}

glib::wrapper! {
    pub struct Rail(ObjectSubclass<imp::Rail>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// The name in the rail: one word.
fn short(page: &str) -> &'static str {
    match page {
        "troubleshoot" => tr("rail.fix"),
        "profiles" => tr("rail.prof"),
        p => crate::studio::page_title(p),
    }
}

impl Rail {
    /// `go` opens a page.
    pub fn new(go: impl Fn(&str) + 'static) -> Rail {
        let o: Rail = glib::Object::new();
        let go: Rc<dyn Fn(&str)> = Rc::new(go);
        let mut groups = vec![];
        for g in GROUPS {
            let mut v = vec![];
            for (page, icon) in g {
                let inner = gtk::Box::new(gtk::Orientation::Vertical, 0);
                inner.set_valign(gtk::Align::Center);
                inner.append(&Glyph::new(icon, 20));
                let l = gtk::Label::new(Some(short(page)));
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                inner.append(&l);
                let over = gtk::Overlay::new();
                over.set_child(Some(&inner));
                let b = gtk::Button::builder().child(&over).build();
                b.add_css_class("rail-row");
                let name = crate::studio::page_title(page);
                if short(page) != name {
                    b.set_tooltip_text(Some(name));
                }
                b.update_property(&[gtk::accessible::Property::Label(name)]);
                let go = go.clone();
                b.connect_clicked(move |_| go(page));
                b.set_parent(&o);
                v.push((*page, b));
            }
            groups.push(v);
        }
        o.imp().groups.replace(groups);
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

    /// Mark the place `page` belongs to.
    pub fn select(&self, page: &str) {
        let cur = place_of(page);
        for (p, b) in self.imp().groups.borrow().iter().flatten() {
            let on = *p == cur;
            if on { b.add_css_class("current") } else { b.remove_css_class("current") }
            b.update_state(&[gtk::accessible::State::Selected(Some(on))]);
        }
    }

    /// How many things wait for the user on `page`: a number on its icon, nothing for 0.
    pub fn set_badge(&self, page: &str, n: usize) {
        for (p, b) in self.imp().groups.borrow().iter().flatten().filter(|x| x.0 == page) {
            let Some(over) = b.child().and_downcast::<gtk::Overlay>() else { continue };
            if let Some(l) = over.last_child().filter(|c| c.has_css_class("rail-badge")) {
                over.remove_overlay(&l);
            }
            let name = crate::studio::page_title(p);
            if n > 0 {
                let l = gtk::Label::new(Some(&n.to_string()));
                l.add_css_class("rail-badge");
                l.set_halign(gtk::Align::Center);
                l.set_valign(gtk::Align::Start);
                l.set_can_target(false);
                over.add_overlay(&l);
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
    fn every_place_stays_in_sight() {
        // room enough: rows of their full height, the groups apart
        assert_eq!(rows(900, 10, 66, 19), (66, 19));
        // a low window: lower rows, all of them there
        for room in [400, 450, 520, 660, 670] {
            let (h, s) = rows(room, 10, 66, 19);
            assert!(10 * h + s <= room && h >= 38, "{room}: {h} {s}");
        }
    }

    #[test]
    fn every_page_belongs_to_a_place() {
        let all: Vec<&str> = places().collect();
        for p in ["dashboard", "status", "sensors", "eac", "launch", "part-cpu", "part-battery", "settings", "history"] {
            assert!(all.contains(&place_of(p)), "{p}");
        }
    }
}
