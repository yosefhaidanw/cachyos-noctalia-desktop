//! An answer as a card, and the app's languages as such answers (the setup's first page, Settings).
use crate::glyph::Glyph;
use crate::shelf::Shelf;
use crate::widgets::label;
use adw::prelude::*;

/// An answer: a sign, the answer, and what it means. The chosen one has a ring.
pub fn answer(group: Option<&gtk::ToggleButton>, sign: &str, text: &str, sub: &str) -> gtk::ToggleButton {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.append(&Glyph::new(sign, 26));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.set_valign(gtk::Align::Center);
    v.set_hexpand(true);
    v.append(&label(text, &["need-title"]));
    if !sub.is_empty() {
        v.append(&label(sub, &["need-sub"]));
    }
    b.append(&v);
    let t = gtk::ToggleButton::builder().child(&b).build();
    t.add_css_class("answer");
    t.set_group(group);
    t.update_property(&[gtk::accessible::Property::Label(text), gtk::accessible::Property::Description(sub)]);
    t
}

/// The two answers side by side; on a very wide window they do not grow without end.
fn columns(two: &Shelf, least: f64) {
    let w = two.downgrade();
    crate::theme::follow(two, move |x| {
        if let Some(two) = w.upgrade() {
            two.set_columns(24.0, least, Some(if x == crate::theme::Width::Widest { 3 } else { 2 }));
        }
    });
}

/// The app's languages, each in its own, for whoever cannot read the other (`sub`: with a line
/// about it). A choice builds the window anew.
pub fn languages(sub: bool, set: impl Fn(&'static str) + Clone + 'static) -> Shelf {
    let two = Shelf::new(24.0, 9.0);
    if sub { columns(&two, 16.0) } else { two.set_columns(24.0, 9.0, Some(2)) }
    two.add_css_class("answers");
    if !sub {
        two.add_css_class("low");
    }
    let mut first: Option<gtk::ToggleButton> = None;
    for (id, name, d) in [("ar", "العربية", "لهذا التطبيق وحده، ولا تتغيّر لغة الحاسوب"), ("en", "English", "Only this app; the PC keeps its language")] {
        let t = answer(first.as_ref(), "globe", name, if sub { d } else { "" });
        t.set_active((id == "ar") == crate::i18n::is_arabic());
        let set = set.clone();
        t.connect_toggled(move |t| {
            if t.is_active() && (id == "ar") != crate::i18n::is_arabic() {
                // not from inside the button that is being pressed: it goes with the window
                let set = set.clone();
                gtk::glib::idle_add_local_once(move || set(id));
            }
        });
        two.put(&t);
        first.get_or_insert(t);
    }
    two
}
