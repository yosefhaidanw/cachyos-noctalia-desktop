//! "Which way does the page go?": two cards beside each other, each with a small picture of what
//! happens. Only pictures and words; the page says what a press does.
use super::canvas::Canvas;
use crate::pic::Scene;
use crate::theme::rem;
use crate::widgets::label;
use adw::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// What a card shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Way {
    /// the wheel is turned down: one gets further down the page, or back up
    Wheel { down: bool },
    /// two fingers go up: the page goes with them, or the other way
    Fingers { with: bool },
}

pub struct Ways {
    pub root: gtk::Box,
    cards: [gtk::ToggleButton; 2],
    quiet: Rc<Cell<bool>>,
}

/// Paper and ink: the same by day and by night.
const PAPER: &str = "#fffaf1";
const INK: &str = "#cdb89c";
const GO: &str = "#125763";

fn paint(s: &Scene, w: Way, ink: &str, u: f64) {
    let arrow = |x: f64, y: f64, long: f64, down: bool, colour: &str| {
        let (d, h) = (if down { 1.0 } else { -1.0 }, 0.28 * u);
        let end = y + d * long / 2.0;
        s.line(&format!("M{x} {}V{end}M{} {}L{x} {end}L{} {}", y - d * long / 2.0, x - h, end - d * h, x + h, end - d * h), 0.17 * u, colour);
    };
    let (px, py, pw, ph) = (2.1 * u, 0.1 * u, 2.3 * u, 2.8 * u);
    s.rect(px, py, pw, ph, 0.18 * u, PAPER);
    for (i, l) in [1.75, 1.4, 1.8, 1.5, 1.7, 1.2].iter().enumerate() {
        s.rect(px + 0.22 * u, py + (0.26 + 0.43 * i as f64) * u, l * u, 0.13 * u, 0.06 * u, INK);
    }
    let (mx, my) = (px + pw / 2.0, py + ph / 2.0);
    let long = 1.5 * u;
    match w {
        Way::Wheel { down } => {
            // the wheel, and the finger pulling it down
            s.rect(0.15 * u, 0.7 * u, 0.65 * u, 1.6 * u, 0.32 * u, ink);
            arrow(1.35 * u, 1.5 * u, 1.3 * u, true, ink);
            s.dot(mx, my, 0.62 * u, PAPER);
            arrow(mx, my, long, down, GO);
        }
        Way::Fingers { with } => {
            s.dot(0.45 * u, 2.4 * u, 0.32 * u, ink);
            s.dot(1.25 * u, 2.2 * u, 0.32 * u, ink);
            arrow(0.85 * u, 0.95 * u, 1.3 * u, false, ink);
            s.dot(mx, my, 0.62 * u, PAPER);
            arrow(mx, my, long, !with, GO);
        }
    }
}

/// `now`: which of the two it is. `chosen(true)`: the first.
pub fn build(name: &str, cards: [(Way, &str, &str); 2], now: bool, chosen: impl Fn(bool) + 'static) -> Ways {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class("ways");
    root.set_homogeneous(true);
    root.set_accessible_role(gtk::AccessibleRole::RadioGroup);
    root.update_property(&[gtk::accessible::Property::Label(name)]);
    let quiet = Rc::new(Cell::new(true));
    let cards = cards.map(|(w, text, what)| {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let pic = Canvas::new(4.5, 3.0, move |sn, of, _, _| {
            let c = of.color();
            paint(&Scene::on(sn, of), w, &c.to_str(), f64::from(rem(1.0)));
        });
        pic.set_valign(gtk::Align::Center);
        b.append(&pic);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_valign(gtk::Align::Center);
        v.append(&label(text, &["k-name"]));
        // (half of a small window has room for the first line only)
        let l = label(what, &["k-what"]);
        let l2 = l.downgrade();
        crate::theme::follow(&l, move |w| {
            if let Some(l) = l2.upgrade() {
                l.set_visible(w != crate::theme::Width::Small);
            }
        });
        v.append(&l);
        b.append(&v);
        let t = gtk::ToggleButton::builder().child(&b).build();
        t.add_css_class("way");
        t.set_accessible_role(gtk::AccessibleRole::Radio);
        t.update_property(&[gtk::accessible::Property::Label(text), gtk::accessible::Property::Description(what)]);
        root.append(&t);
        t
    });
    cards[1].set_group(Some(&cards[0]));
    let q = quiet.clone();
    cards[0].connect_toggled(move |t| {
        if !q.get() {
            chosen(t.is_active());
        }
    });
    let w = Ways { root, cards, quiet };
    w.set(now);
    w
}

impl Ways {
    pub fn set(&self, first: bool) {
        self.quiet.set(true);
        self.cards[usize::from(!first)].set_active(true);
        self.quiet.set(false);
    }
}
