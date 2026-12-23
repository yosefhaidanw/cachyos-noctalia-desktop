//! 1. Welcome: language, what will happen; nothing changes yet.
use crate::i18n::tr;
use crate::studio::{Mode, Studio};
use crate::widgets::{self, label};
use adw::prelude::*;
use gtk::{gdk, glib};
use std::rc::Rc;

/// A logo at `size`: its 128 px PNG (drawn from the SVG at build time, see build.rs), else the SVG
/// itself, else the icon theme's copy.
pub fn svg_logo(png: &'static [u8], svg: &'static [u8], fallback: &str, size: i32) -> gtk::Widget {
    let bytes = if png.is_empty() { svg } else { png };
    match gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)) {
        // an Image at a fixed pixel size: exactly `size`, centred, no stretching
        Ok(t) => {
            let i = gtk::Image::from_paintable(Some(&t));
            i.set_pixel_size(size);
            i.set_halign(gtk::Align::Center);
            i.set_valign(gtk::Align::Center);
            i.set_accessible_role(gtk::AccessibleRole::Presentation);
            i.upcast()
        }
        Err(_) => {
            let i = gtk::Image::from_icon_name(fallback);
            i.set_pixel_size(size);
            i.upcast()
        }
    }
}

pub fn logo(size: i32) -> gtk::Widget {
    svg_logo(include_bytes!(concat!(env!("OUT_DIR"), "/andalus-center-128.png")), include_bytes!("../../data/andalus-center.svg"), "andalus-center", size)
}

/// Welcome: a calm centred column — logo, title, one line, language, three points.
pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_margin_top(56);
    body.set_margin_bottom(40);
    body.set_margin_start(24);
    body.set_margin_end(24);
    body.set_valign(gtk::Align::Center);
    body.set_vexpand(true);

    let lg = logo(80);
    lg.set_margin_bottom(24);
    body.append(&lg);
    let t = label(tr("welcome.title"), &["hero-title"]);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    t.set_xalign(0.5);
    t.set_justify(gtk::Justification::Center);
    body.append(&t);
    let sub = label(tr("welcome.sub"), &["hero-sub"]);
    sub.set_xalign(0.5);
    sub.set_justify(gtk::Justification::Center);
    sub.set_margin_top(8);
    body.append(&sub);

    // language
    let tg = adw::ToggleGroup::new();
    tg.add(adw::Toggle::builder().name("en").label("English").build());
    tg.add(adw::Toggle::builder().name("ar").label("العربية").build());
    tg.set_active_name(Some(if crate::i18n::is_arabic() { "ar" } else { "en" }));
    tg.update_property(&[gtk::accessible::Property::Label(tr("menu.language"))]);
    tg.set_halign(gtk::Align::Center);
    tg.set_margin_top(24);
    let w = Rc::downgrade(st);
    tg.connect_active_name_notify(move |g| {
        let Some(name) = g.active_name() else { return };
        let want_ar = name == "ar";
        if want_ar != crate::i18n::is_arabic() {
            let w = w.clone();
            // rebuild outside of the signal handler (it replaces this widget)
            glib::idle_add_local_once(move || {
                if let Some(st) = w.upgrade() {
                    st.set_language(&name);
                }
            });
        }
    });
    body.append(&tg);

    // what to expect, in one line (the three-column row read like a landing page)
    let promise = label(tr("p6.welcome_promise"), &["hero-note"]);
    promise.set_xalign(0.5);
    promise.set_justify(gtk::Justification::Center);
    promise.set_margin_top(36);
    body.append(&promise);

    if st.settings.borrow().setup_done {
        let b = gtk::Button::with_label(tr("welcome.to_center"));
        b.add_css_class("flat");
        b.set_halign(gtk::Align::Center);
        b.set_margin_top(28);
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.set_mode(Mode::Center, "dashboard");
            }
        });
        body.append(&b);
    }
    st.set_next(tr("welcome.start"), "suggested");
    widgets::scrolled(&adw::Clamp::builder().maximum_size(640).tightening_threshold(640).child(&body).build()).upcast()
}
