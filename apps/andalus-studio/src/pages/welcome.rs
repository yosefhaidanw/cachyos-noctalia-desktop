//! 1. Welcome: language, what will happen; nothing changes yet.
use crate::i18n::tr;
use crate::studio::{Mode, Studio};
use crate::widgets::{self, label};
use adw::prelude::*;
use gtk::{gdk, glib};
use std::rc::Rc;

pub fn logo(size: i32) -> gtk::Widget {
    let bytes = glib::Bytes::from_static(include_bytes!("../../data/andalus-studio.svg"));
    match gdk::Texture::from_bytes(&bytes) {
        Ok(t) => {
            let p = gtk::Picture::for_paintable(&t);
            p.set_size_request(size, size);
            p.set_can_shrink(true);
            p.set_content_fit(gtk::ContentFit::Contain);
            p.set_valign(gtk::Align::Center);
            p.upcast()
        }
        Err(_) => {
            let i = gtk::Image::from_icon_name("andalus-studio");
            i.set_pixel_size(size);
            i.upcast()
        }
    }
}

fn tile(icon: &str, title: &str, text: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.add_css_class("tile");
    b.set_hexpand(true);
    let i = gtk::Image::from_icon_name(icon);
    i.set_pixel_size(24);
    i.add_css_class("tile-icon");
    i.set_halign(gtk::Align::Start);
    b.append(&i);
    b.append(&label(title, &["tile-title"]));
    b.append(&label(text, &["tile-text"]));
    b
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 24);
    body.set_margin_top(40);
    body.set_margin_bottom(36);
    body.set_margin_start(28);
    body.set_margin_end(28);

    let hero = gtk::Box::new(gtk::Orientation::Horizontal, 28);
    hero.add_css_class("hero");
    hero.append(&logo(120));
    let txt = gtk::Box::new(gtk::Orientation::Vertical, 10);
    txt.set_valign(gtk::Align::Center);
    txt.set_hexpand(true);
    let t = label(tr("welcome.title"), &["hero-title"]);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    txt.append(&t);
    txt.append(&label(tr("welcome.sub"), &["hero-sub"]));
    // language
    let lang_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    lang_row.set_margin_top(8);
    let ll = label(tr("menu.language"), &["dim"]);
    ll.set_wrap(false);
    ll.set_valign(gtk::Align::Center);
    lang_row.append(&ll);
    let tg = adw::ToggleGroup::new();
    tg.add(adw::Toggle::builder().name("en").label("English").build());
    tg.add(adw::Toggle::builder().name("ar").label("العربية").build());
    tg.set_active_name(Some(if crate::i18n::is_arabic() { "ar" } else { "en" }));
    tg.update_property(&[gtk::accessible::Property::Label(tr("menu.language"))]);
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
    lang_row.append(&tg);
    txt.append(&lang_row);
    hero.append(&txt);
    body.append(&hero);

    let tiles = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    tiles.set_homogeneous(true);
    tiles.append(&tile("applications-system-symbolic", tr("welcome.t1"), tr("welcome.t1d")));
    tiles.append(&tile("view-list-bullet-symbolic", tr("welcome.t2"), tr("welcome.t2d")));
    tiles.append(&tile("edit-undo-symbolic", tr("welcome.t3"), tr("welcome.t3d")));
    body.append(&tiles);

    let g = widgets::group(tr("welcome.steps"), "");
    for (icon, k) in [
        ("emblem-system-symbolic", tr("welcome.s1")),
        ("video-display-symbolic", tr("welcome.s2")),
        ("view-grid-symbolic", tr("welcome.s3")),
        ("preferences-desktop-appearance-symbolic", tr("welcome.s4")),
        ("object-select-symbolic", tr("welcome.s5")),
    ] {
        let r = widgets::action_row(k, "");
        r.add_prefix(&gtk::Image::from_icon_name(icon));
        g.add(&r);
    }
    body.append(&g);

    let note = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let ni = gtk::Image::from_icon_name("security-high-symbolic");
    ni.add_css_class("level-ok");
    note.append(&ni);
    note.append(&label(tr("welcome.safe"), &["tile-text"]));
    body.append(&note);

    if st.settings.borrow().setup_done {
        let b = gtk::Button::with_label(tr("welcome.to_center"));
        b.add_css_class("flat");
        b.set_halign(gtk::Align::Start);
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.set_mode(Mode::Center, "dashboard");
            }
        });
        body.append(&b);
    }
    st.set_next(tr("welcome.start"), "suggested");
    let clamp = adw::Clamp::builder().maximum_size(900).child(&body).build();
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).build().upcast()
}
