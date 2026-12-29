//! A choice that is a look: a picture, its name, and a word when it is the one in use or waits.
use super::{tone, Level};
use crate::glyph::Glyph;
use crate::i18n::tr;
use crate::shelf::Shelf;
use crate::widgets::label;
use adw::prelude::*;

/// How a look stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    None,
    InUse,
    /// chosen, not reviewed yet
    Waiting,
    /// only looked at, in the preview
    LookingAt,
}

#[derive(Clone)]
pub struct LookCard {
    pub button: gtk::Button,
    word: gtk::Stack,
}

/// `pic` fills the card's width and has its own height.
pub fn look_card(pic: &impl IsA<gtk::Widget>, name: &str) -> LookCard {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pic.add_css_class("k-pic");
    pic.set_overflow(gtk::Overflow::Hidden);
    b.append(pic);
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    foot.add_css_class("k-look-foot");
    let n = label(name, &["k-name"]);
    n.set_hexpand(true);
    n.set_wrap(false);
    n.set_ellipsize(gtk::pango::EllipsizeMode::End);
    n.set_tooltip_text(Some(name));
    foot.append(&n);
    // (its room is there from the start, but only as high: a long name may use it)
    let word = gtk::Stack::builder().hhomogeneous(false).vhomogeneous(true).build();
    word.add_named(&gtk::Box::new(gtk::Orientation::Horizontal, 0), Some("none"));
    for (id, glyph, text, l) in [("use", "check", "kit.in_use", Level::Ok), ("wait", "clock", "kit.waiting", Level::Ok), ("look", "look", "kit.looking_at", Level::Info)] {
        let w = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        w.add_css_class("k-state");
        w.append(&Glyph::new(glyph, 15));
        let t = label(tr(text), &[]);
        t.set_wrap(false);
        w.append(&t);
        tone(&w, l);
        word.add_named(&w, Some(id));
    }
    foot.append(&word);
    b.append(&foot);
    let button = gtk::Button::builder().child(&b).build();
    button.add_css_class("k-look");
    button.set_accessible_role(gtk::AccessibleRole::ToggleButton);
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    let c = LookCard { button, word };
    c.set(Look::None);
    c
}

impl LookCard {
    pub fn set(&self, l: Look) {
        self.word.set_visible_child_name(match l {
            Look::None => "none",
            Look::InUse => "use",
            Look::Waiting => "wait",
            Look::LookingAt => "look",
        });
        for (c, on) in [("use", l == Look::InUse), ("wait", l == Look::Waiting), ("look", l == Look::LookingAt)] {
            if on { self.button.add_css_class(c) } else { self.button.remove_css_class(c) }
        }
        self.button.update_state(&[gtk::accessible::State::Pressed(if l == Look::None { gtk::AccessibleTristate::False } else { gtk::AccessibleTristate::True })]);
        let d = match l {
            Look::None => "",
            Look::InUse => tr("kit.in_use"),
            Look::Waiting => tr("kit.waiting"),
            Look::LookingAt => tr("kit.looking_at"),
        };
        self.button.update_property(&[gtk::accessible::Property::Description(d)]);
    }

    pub fn on_press(&self, f: impl Fn() + 'static) {
        self.button.connect_clicked(move |_| f());
    }
}

/// The cards beside each other, all as wide: `wide` is comfortable, `least` can still be read (rem).
pub fn looks(wide: f64, least: f64) -> Shelf {
    Shelf::new(wide, least)
}
