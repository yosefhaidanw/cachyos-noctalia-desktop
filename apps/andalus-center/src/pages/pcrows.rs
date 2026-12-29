//! Rows of the computer's pages (storage, heat, speed): a line that opens what is under it, and a line
//! with one button. Quiet lines in a room; only the button is raised.
use super::home::heading;
use crate::glyph::Glyph;
use crate::widgets::label;
use adw::prelude::*;

pub fn room(title: &str) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Vertical, 0);
    r.add_css_class("room");
    if !title.is_empty() {
        r.append(&heading(title));
    }
    r
}

/// Name, and a quieter line under it.
pub fn words(name: &str, what: &str) -> (gtk::Box, gtk::Label, gtk::Label) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.set_hexpand(true);
    b.set_valign(gtk::Align::Center);
    let (n, w) = (label(name, &["know-t"]), label(what, &["know-d"]));
    w.set_visible(!what.is_empty());
    b.append(&n);
    b.append(&w);
    (b, n, w)
}

/// A line that opens and closes what is under it.
pub struct Fold {
    pub root: gtk::Box,
    pub button: gtk::Button,
    pub what: gtk::Label,
    pub end: gtk::Label,
    /// what it opens
    pub inner: gtk::Box,
}

pub fn fold(lead: Option<&gtk::Widget>, name: &str, what: &str) -> Fold {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("pc-line-in");
    if let Some(l) = lead {
        line.append(l);
    }
    let (w, _, sub) = words(name, what);
    line.append(&w);
    let end = gtk::Label::new(None);
    end.add_css_class("pc-end");
    line.append(&end);
    let chev = Glyph::new("chev", 16);
    line.append(&chev);
    let button = gtk::Button::builder().child(&line).build();
    for c in ["flat", "pc-row", "pc-fold"] {
        button.add_css_class(c);
    }
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button.update_state(&[gtk::accessible::State::Expanded(Some(false))]);
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 0);
    inner.add_css_class("pc-inner");
    inner.set_visible(false);
    root.append(&button);
    root.append(&inner);
    let i = inner.downgrade();
    button.connect_clicked(move |b| {
        let Some(i) = i.upgrade() else { return };
        let open = !i.get_visible();
        i.set_visible(open);
        if open { b.add_css_class("open") } else { b.remove_css_class("open") }
        b.update_state(&[gtk::accessible::State::Expanded(Some(open))]);
    });
    Fold { root, button, what: sub, end, inner }
}

impl Fold {
    pub fn open(&self) {
        if !self.inner.get_visible() {
            self.button.emit_clicked();
        }
    }

    pub fn say(&self, what: &str) {
        self.what.set_text(what);
        self.what.set_visible(!what.is_empty());
    }
}

/// A line with one button at its end.
pub struct Act {
    pub root: gtk::Box,
    pub what: gtk::Label,
    pub button: gtk::Button,
}

pub fn act(name: &str, what: &str, verb: &str) -> Act {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class("pc-row");
    let (w, _, sub) = words(name, what);
    root.append(&w);
    let button = gtk::Button::with_label(verb);
    button.add_css_class("ledge");
    button.add_css_class("pc-do");
    button.set_valign(gtk::Align::Center);
    button.update_property(&[gtk::accessible::Property::Label(&format!("{verb} {name}")), gtk::accessible::Property::Description(what)]);
    root.append(&button);
    Act { root, what: sub, button }
}
