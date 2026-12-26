//! The setup's first step: the language, light or dark, and what will happen. Nothing changes yet.
use crate::i18n::tr;
use crate::studio::{Mode, Studio};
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

/// "Let's set up this PC": in which language, and what will happen.
pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.append(&super::title(tr("welcome.ask"), tr("p6.welcome_promise")));
    let w = Rc::downgrade(st);
    c.append(&super::ask::languages(true, move |id| {
        if let Some(st) = w.upgrade() {
            st.set_language(id);
        }
    }));
    let h = super::home::heading(tr("set.colors"));
    h.add_css_class("ask-next");
    c.append(&h);
    let colors = super::settings::colors(st);
    colors.add_css_class("low");
    c.append(&colors);
    if st.settings.borrow().setup_done {
        let b = gtk::Button::with_label(tr("welcome.to_center"));
        b.add_css_class("flat");
        b.add_css_class("more-link");
        b.set_halign(gtk::Align::Start);
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.set_mode(Mode::Center, "dashboard");
            }
        });
        c.append(&b);
    }
    st.set_next(tr("welcome.start"), "suggested");
    super::scrolls(&c)
}
