//! 1. Welcome: language, what will happen; nothing changes yet.
use crate::i18n::tr;
use crate::studio::{Mode, Studio};
use crate::widgets::{self, label};
use adw::prelude::*;
use gtk::{gdk, glib};
use std::rc::Rc;

/// An SVG logo drawn by GTK at `size` (the icon theme's copy when the bytes cannot be read).
pub fn svg_logo(bytes: &'static [u8], fallback: &str, size: i32) -> gtk::Widget {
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
    svg_logo(include_bytes!("../../data/andalus-studio.svg"), "andalus-studio", size)
}

fn point(icon: &str, title: &str, text: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    b.add_css_class("point");
    b.set_hexpand(true);
    let i = gtk::Image::from_icon_name(icon);
    i.set_pixel_size(20);
    i.add_css_class("point-icon");
    i.set_margin_bottom(4);
    b.append(&i);
    for (t, c) in [(title, "point-title"), (text, "point-text")] {
        let l = label(t, &[c]);
        l.set_xalign(0.5);
        l.set_justify(gtk::Justification::Center);
        b.append(&l);
    }
    b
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

    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    sep.set_margin_top(40);
    sep.set_margin_bottom(32);
    body.append(&sep);
    let points = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    points.set_homogeneous(true);
    points.append(&point("studio-package-x-generic-symbolic", tr("welcome.t1"), tr("welcome.t1d")));
    points.append(&point("studio-view-list-bullet-symbolic", tr("welcome.t2"), tr("welcome.t2d")));
    points.append(&point("studio-edit-undo-symbolic", tr("welcome.t3"), tr("welcome.t3d")));
    body.append(&points);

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
    widgets::clamp(&body, 640).upcast()
}
