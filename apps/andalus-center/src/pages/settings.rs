//! Settings of the app itself on one page: day and night and the language in the light, the drawing
//! of the PC, how changes are kept safe and what this app is beside them. Every choice works at
//! once and is saved in studio.json.
use super::home::{heading, room};
use crate::court::{Areas, Plan, Track, GAP};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf};
use crate::shelf::{self, Shelf};
use crate::studio::{self, Studio};
use crate::theme::Width;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::shape::Shape;
use std::rc::Rc;

pub fn shape_name(s: Shape) -> &'static str {
    match s {
        Shape::Tower => tr("shape.tower"),
        Shape::Laptop => tr("shape.laptop"),
        Shape::Mini => tr("shape.mini"),
        Shape::Handheld => tr("shape.handheld"),
        Shape::AllInOne => tr("shape.aio"),
        Shape::Neutral => tr("shape.neutral"),
    }
}

/// c: day and night, language; s: the PC's shape; k: how it is kept safe; a: about.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr};
    const N: Plan = Plan { cols: &[Fr(1.15), Fr(1.0)], rows: &[Auto, Auto, Auto], map: &[&["c", "s"], &["k", "s"], &["k", "a"]] };
    const W: Plan = Plan { cols: &[Fr(1.25), Fr(1.0), Fr(0.9)], rows: &[Auto, Auto], map: &[&["c", "s", "k"], &["c", "s", "a"]] };
    match w {
        Width::Small | Width::Normal => &N,
        Width::Wide | Width::Widest => &W,
    }
}

/// How wide the court is in a window of this width.
pub fn court(window: i32) -> i32 {
    plan(crate::theme::width()).lit(window, GAP)
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let page = Areas::new(GAP, plan);
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.append(&super::title(tr("page.settings"), tr("set.sub")));
    let day = colors(st);
    c.append(&day);
    let lang = gtk::Box::new(gtk::Orientation::Vertical, 0);
    lang.append(&heading(tr("menu.language")));
    lang.append(&language(st));
    c.append(&lang);
    c.append(&suggestions(st));
    page.put("c", &c);
    let (s, k, a) = (shape(st), safety(), about(st));
    page.put("s", &s);
    page.put("k", &k);
    page.put("a", &a);
    // opened at one of its places (from the search)
    let place: Option<gtk::Widget> = match st.take_at().as_deref() {
        Some("colors") => Some(day.upcast()),
        Some("language") => Some(lang.upcast()),
        Some("shape") => Some(s.upcast()),
        Some("safety") => Some(k.upcast()),
        Some("about") => Some(a.upcast()),
        _ => None,
    };
    if let Some(p) = place {
        // (only a page that stands in the window can have the focus)
        let w = p.downgrade();
        gtk::glib::idle_add_local_once(move || {
            if let Some(p) = w.upgrade().filter(|p| p.root().is_some()) {
                p.child_focus(gtk::DirectionType::TabForward);
            }
        });
        shelf::show(&p);
    }
    super::scrolls(&page)
}

/// A card to choose, with its picture and name; the chosen one has a ring.
fn choice(group: Option<&gtk::ToggleButton>, picture: &impl IsA<gtk::Widget>, name: &str) -> gtk::ToggleButton {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.append(picture);
    let l = label(name, &["pick-name"]);
    l.set_xalign(0.5);
    l.set_justify(gtk::Justification::Center);
    b.append(&l);
    let t = gtk::ToggleButton::builder().child(&b).build();
    t.add_css_class("pick");
    t.set_group(group);
    t.update_property(&[gtk::accessible::Property::Label(name)]);
    t
}

/// The app as small as a card: its floor with the light, a room, the rail.
fn little(parts: &[&str]) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("little");
    b.set_overflow(gtk::Overflow::Hidden);
    b.set_homogeneous(true);
    for p in parts {
        let g = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        g.add_css_class(p);
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        r.add_css_class("little-room");
        r.set_hexpand(true);
        g.append(&r);
        b.append(&g);
    }
    b
}

/// Light, dark, or as the system has it: at once.
pub(super) fn colors(st: &Rc<Studio>) -> Shelf {
    let f = Shelf::new(24.0, 7.0);
    f.set_columns(24.0, 7.0, Some(3));
    f.add_css_class("picks");
    let now = studio::appearance_name(&st.settings.borrow().appearance);
    let mut first: Option<gtk::ToggleButton> = None;
    for (id, parts, name) in [("light", &["day"][..], tr("menu.light")), ("dark", &["night"][..], tr("menu.dark")), ("system", &["day", "night"][..], tr("menu.system"))] {
        let x = choice(first.as_ref(), &little(parts), name);
        x.set_active(id == now);
        let w = Rc::downgrade(st);
        x.connect_toggled(move |x| {
            if let (true, Some(st)) = (x.is_active(), w.upgrade()) {
                let _ = gtk::prelude::WidgetExt::activate_action(&st.win, "win.appearance", Some(&id.to_variant()));
            }
        });
        f.put(&x);
        first.get_or_insert(x);
    }
    f
}

fn suggestions(st: &Rc<Studio>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    words.append(&heading(tr("set.sug")));
    words.append(&label(tr("set.sug_d"), &["know-d"]));
    b.append(&words);
    let on = gtk::Switch::builder().valign(gtk::Align::Center).css_classes(["sw"]).active(!st.settings.borrow().suggest.off).build();
    on.update_property(&[gtk::accessible::Property::Label(tr("set.sug"))]);
    let w = Rc::downgrade(st);
    on.connect_active_notify(move |s| {
        if let Some(st) = w.upgrade() {
            st.settings.borrow_mut().suggest.switch(s.is_active());
            st.settings.borrow().save();
        }
    });
    b.append(&on);
    b
}

fn language(st: &Rc<Studio>) -> Shelf {
    let w = Rc::downgrade(st);
    super::ask::languages(false, move |id| {
        if let Some(st) = w.upgrade() {
            st.set_language(id);
            st.go_at("settings", Some("language".into()));
        }
    })
}

fn shape(st: &Rc<Studio>) -> gtk::Box {
    let b = room();
    b.append(&heading(tr("set.shape")));
    b.append(&label(tr("set.shape_d"), &["know-d"]));
    let found = super::machine::found();
    let chosen = Shape::from_id(&st.settings.borrow().shape);
    let f = Shelf::new(24.0, 5.5);
    f.set_columns(24.0, 5.5, Some(3));
    f.add_css_class("picks");
    f.add_css_class("shapes");
    let mut first: Option<gtk::ToggleButton> = None;
    let mut all = vec![];
    for s in Shape::ALL {
        let t = choice(first.as_ref(), &super::machine::shape_picture(s), shape_name(s));
        t.set_active(s == chosen.unwrap_or(found.shape));
        f.put(&t);
        first.get_or_insert(t.clone());
        all.push((s, t));
    }
    b.append(&f);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("opt");
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.set_hexpand(true);
    v.set_valign(gtk::Align::Center);
    v.append(&label(tr("shape.auto"), &["opt-name"]));
    v.append(&label(&trf("shape.auto_d", &[&shape_name(found.shape)]), &["opt-what"]));
    row.append(&v);
    let auto = gtk::Switch::builder().valign(gtk::Align::Center).active(chosen.is_none()).build();
    auto.add_css_class("sw");
    auto.update_property(&[gtk::accessible::Property::Label(tr("shape.auto"))]);
    row.append(&auto);
    b.append(&row);
    let save = {
        let w = Rc::downgrade(st);
        move |s: Option<Shape>| {
            if let Some(st) = w.upgrade() {
                let mut c = st.settings.borrow_mut();
                c.shape = s.map_or(String::new(), |s| s.id().to_string());
                c.save();
            }
        }
    };
    for (s, t) in &all {
        // (weak: the switch holds these cards)
        let (s, auto, save) = (*s, auto.downgrade(), save.clone());
        // a click is a choice of one's own, also on the shape that was found
        t.connect_clicked(move |t| {
            if t.is_active() {
                if let Some(a) = auto.upgrade() {
                    a.set_active(false);
                }
                save(Some(s));
            }
        });
    }
    auto.connect_active_notify(move |a| {
        if a.is_active() {
            save(None);
            for (s, t) in &all {
                t.set_active(*s == found.shape);
            }
        } else if let Some((s, _)) = all.iter().find(|(_, t)| t.is_active()) {
            save(Some(*s));
        }
    });
    b
}

fn safety() -> gtk::Box {
    let b = room();
    b.append(&heading(tr("set.safety")));
    for (icon, t, d) in [("check", "safe.review", "safe.review_d"), ("undo", "safe.undo", "safe.undo_d"), ("lock", "safe.root", "safe.root_d"), ("shield", "safe.never", "safe.never_d")] {
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        r.add_css_class("know");
        let g = Glyph::new(icon, 22);
        g.set_valign(gtk::Align::Start);
        r.append(&g);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        v.append(&label(tr(t), &["know-t"]));
        v.append(&label(tr(d), &["know-d"]));
        r.append(&v);
        b.append(&r);
    }
    b
}

/// A ledge that opens something.
pub(super) fn way(st: &Rc<Studio>, icon: &str, title: &str, f: impl Fn(&Rc<Studio>) + 'static) -> gtk::Button {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    h.append(&Glyph::new(icon, 22));
    let l = label(title, &["need-title"]);
    l.set_hexpand(true);
    h.append(&l);
    h.append(&Glyph::new("chev", 16));
    let b = gtk::Button::builder().child(&h).build();
    b.add_css_class("way-row");
    b.add_css_class("way-in");
    b.update_property(&[gtk::accessible::Property::Label(title)]);
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            f(&st);
        }
    });
    b
}

fn set_lab(st: &Rc<Studio>, on: bool) {
    st.settings.borrow_mut().lab.on = on;
    st.settings.borrow().save();
}

/// Seven presses on the version show the lab in Games. Nothing says so, and nothing else leads there.
fn lab_door(st: &Rc<Studio>, version: &gtk::Label) {
    const PRESSES: i32 = 7;
    let g = gtk::GestureClick::new();
    let w = Rc::downgrade(st);
    g.connect_released(move |_, n, _, _| {
        if let Some(st) = w.upgrade().filter(|st| n == PRESSES && !st.settings.borrow().lab.on) {
            set_lab(&st, true);
            st.go_at("settings", Some("about".into()));
            st.toast_with(tr("lab.shown"), tr("lab.see"), |st| st.go_at("games", Some("lab".into())));
        }
    });
    version.add_controller(g);
}

fn lab_switch(st: &Rc<Studio>) -> gtk::Box {
    let s = gtk::Switch::builder().active(true).valign(gtk::Align::Center).build();
    s.add_css_class("sw");
    s.update_property(&[gtk::accessible::Property::Label(tr("lab.switch"))]);
    let w = Rc::downgrade(st);
    s.connect_active_notify(move |s| {
        if let Some(st) = w.upgrade() {
            set_lab(&st, s.is_active());
        }
    });
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("opt");
    let l = label(tr("lab.switch"), &["opt-name"]);
    l.set_hexpand(true);
    b.append(&l);
    b.append(&s);
    b
}

fn about(st: &Rc<Studio>) -> gtk::Box {
    let b = room();
    b.append(&heading(tr("set.about")));
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    h.add_css_class("know");
    let logo = super::welcome::logo(44);
    logo.add_css_class("about-logo");
    h.append(&logo);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_valign(gtk::Align::Center);
    t.append(&label(crate::i18n::own_name(), &["need-title"]));
    let version = label(&trf("set.version", &[&widgets::ltr(env!("CARGO_PKG_VERSION"))]), &["know-d"]);
    t.append(&version);
    h.append(&t);
    b.append(&h);
    if st.settings.borrow().lab.on {
        b.append(&lab_switch(st));
    } else {
        lab_door(st, &version);
    }
    b.append(&way(st, "page", tr("rep.make_one"), |st| st.go("report")));
    b.append(&way(st, "tune", tr(if st.tour().begun() { "tour.go_on" } else { "menu.setup" }), |st| st.open_tour()));
    b.append(&way(st, "more", tr("menu.shortcuts"), super::shortcuts_dialog));
    b.append(&way(st, "help", tr("set.licence"), super::about_dialog));
    b
}
