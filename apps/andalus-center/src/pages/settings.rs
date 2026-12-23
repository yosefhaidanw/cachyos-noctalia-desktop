//! Settings of the app itself: colours and light, language, the shape of the PC, how changes are
//! kept safe, about. Every choice works at once and is saved in studio.json.
use crate::column::split;
use crate::glyph::Glyph;
use crate::i18n::tr;
use crate::studio::{self, Mode, Studio};
use crate::theme::{self, Palette};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::shape::Shape;
use gtk::glib;
use std::rc::Rc;

const SECTIONS: [(&str, &str, &str); 5] = [
    ("colors", "look", "set.colors"),
    ("language", "globe", "menu.language"),
    ("shape", "shape", "set.shape"),
    ("safety", "shield", "set.safety"),
    ("about", "help", "set.about"),
];

pub fn palette_name(p: Palette) -> &'static str {
    match p {
        Palette::Glass => tr("pal.glass"),
        Palette::Sand => tr("pal.sand"),
        Palette::Mute => tr("pal.mute"),
        Palette::Rose => tr("pal.rose"),
        Palette::Olive => tr("pal.olive"),
        Palette::Copper => tr("pal.copper"),
    }
}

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

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let list = gtk::ListBox::new();
    list.add_css_class("sections");
    list.set_selection_mode(gtk::SelectionMode::Browse);
    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(150);
    for (id, icon, name) in SECTIONS {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        b.append(&Glyph::new(icon, 23));
        let l = gtk::Label::new(Some(tr(name)));
        l.add_css_class("section-name");
        l.set_xalign(0.0);
        l.set_hexpand(true);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        b.append(&l);
        let r = gtk::ListBoxRow::new();
        r.set_child(Some(&b));
        r.set_widget_name(id);
        r.update_property(&[gtk::accessible::Property::Label(tr(name))]);
        list.append(&r);
        let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
        body.set_margin_top(20);
        body.set_margin_start(24);
        body.set_margin_end(28);
        body.set_margin_bottom(36);
        match id {
            "colors" => colors(st, &body),
            "language" => language(st, &body),
            "shape" => shape(st, &body),
            "safety" => safety(st, &body),
            _ => about(st, &body),
        }
        stack.add_named(&widgets::scrolled(&body), Some(id));
    }
    let side = gtk::Box::new(gtk::Orientation::Vertical, 12);
    side.add_css_class("sections-side");
    let t = label(tr("page.settings"), &["page-title"]);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    side.append(&t);
    side.append(&list);
    let s = stack.clone();
    list.connect_row_selected(move |_, r| {
        if let Some(r) = r {
            s.set_visible_child_name(&r.widget_name());
        }
    });
    let want = st.take_at().unwrap_or_default();
    let i = SECTIONS.iter().position(|(id, _, _)| *id == want).unwrap_or(0);
    list.select_row(list.row_at_index(i as i32).as_ref());
    root.append(&side);
    root.append(&stack);
    root.upcast()
}

fn heading(b: &gtk::Box, text: &str, sub: &str) {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let l = label(text, &["section-title"]);
    l.set_accessible_role(gtk::AccessibleRole::Heading);
    v.append(&l);
    if !sub.is_empty() {
        v.append(&label(sub, &["page-sub"]));
    }
    b.append(&v);
}

/// A card to choose, with its picture and name; the chosen one has a check.
fn choice(group: Option<&gtk::ToggleButton>, picture: &gtk::Widget, name: &str) -> gtk::ToggleButton {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.append(picture);
    let cap = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    cap.add_css_class("pick-cap");
    let l = label(name, &["pick-name"]);
    l.set_hexpand(true);
    cap.append(&l);
    let ck = Glyph::new("check", 18);
    ck.add_css_class("pick-check");
    cap.append(&ck);
    b.append(&cap);
    let t = gtk::ToggleButton::builder().child(&b).overflow(gtk::Overflow::Hidden).build();
    t.add_css_class("pick");
    t.set_group(group);
    t.update_property(&[gtk::accessible::Property::Label(name)]);
    t
}

fn grid(label: &str) -> gtk::FlowBox {
    let f = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).homogeneous(true).min_children_per_line(1).max_children_per_line(3).column_spacing(16).row_spacing(16).build();
    f.add_css_class("picks");
    f.update_property(&[gtk::accessible::Property::Label(label)]);
    f
}

/// The card itself takes the keyboard, not the flow box's cell around it.
fn put(f: &gtk::FlowBox, t: &gtk::ToggleButton) {
    f.append(t);
    if let Some(c) = t.parent() {
        c.set_focusable(false);
    }
}

fn colors(st: &Rc<Studio>, b: &gtk::Box) {
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    let t = label(tr("set.colors"), &["section-title"]);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    t.set_hexpand(true);
    top.append(&t);
    let seg = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    seg.add_css_class("modes");
    seg.add_css_class("slim");
    seg.set_valign(gtk::Align::Center);
    let now = studio::appearance_name(&st.settings.borrow().appearance);
    let mut first: Option<gtk::ToggleButton> = None;
    for (id, icon, name) in [("dark", "moon", tr("menu.dark")), ("light", "sun", tr("menu.light")), ("system", "", tr("menu.system"))] {
        let i = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        if !icon.is_empty() {
            i.append(&Glyph::new(icon, 18));
        }
        i.append(&gtk::Label::new(Some(name)));
        let x = gtk::ToggleButton::builder().child(&i).active(id == now).build();
        x.add_css_class("mode");
        x.update_property(&[gtk::accessible::Property::Label(name)]);
        x.set_group(first.as_ref());
        let w = Rc::downgrade(st);
        x.connect_toggled(move |x| {
            if let (true, Some(st)) = (x.is_active(), w.upgrade()) {
                let _ = gtk::prelude::WidgetExt::activate_action(&st.win, "win.appearance", Some(&id.to_variant()));
            }
        });
        seg.append(&x);
        first.get_or_insert(x);
    }
    top.append(&seg);
    b.append(&top);

    let f = grid(tr("set.colors"));
    let mut first: Option<gtk::ToggleButton> = None;
    for p in Palette::ALL {
        let t = choice(first.as_ref(), &super::machine::palette_picture(p), palette_name(p));
        t.set_active(p == theme::current());
        let w = Rc::downgrade(st);
        t.connect_toggled(move |t| {
            if let (true, Some(st)) = (t.is_active(), w.upgrade()) {
                theme::set(p);
                let mut s = st.settings.borrow_mut();
                s.palette = p.id().into();
                s.save();
            }
        });
        put(&f, &t);
        first.get_or_insert(t);
    }
    b.append(&f);
    b.append(&label(tr("set.colors_d"), &["page-note"]));
    let list = widgets::boxed_list();
    let on = !st.settings.borrow().lamp_off;
    let w = Rc::downgrade(st);
    let r = adw::SwitchRow::builder().title(tr("set.lamp")).subtitle(tr("set.lamp_d")).active(on).build();
    r.connect_active_notify(move |r| {
        if let Some(st) = w.upgrade() {
            let mut s = st.settings.borrow_mut();
            s.lamp_off = !r.is_active();
            s.save();
        }
    });
    list.append(&r);
    b.append(&split(&list));
}

fn language(st: &Rc<Studio>, b: &gtk::Box) {
    heading(b, tr("menu.language"), tr("set.language_d"));
    let list = widgets::boxed_list();
    let mut first: Option<gtk::CheckButton> = None;
    for (id, name) in [("ar", "العربية"), ("en", "English")] {
        let c = gtk::CheckButton::builder().active((id == "ar") == crate::i18n::is_arabic()).valign(gtk::Align::Center).build();
        c.set_group(first.as_ref());
        let r = widgets::action_row(name, "");
        r.add_prefix(&c);
        r.set_activatable_widget(Some(&c));
        let w = Rc::downgrade(st);
        c.connect_toggled(move |c| {
            let Some(st) = w.upgrade().filter(|_| c.is_active()) else { return };
            // the window is built anew: not from inside the button that is being pressed
            glib::idle_add_local_once(move || {
                st.set_language(id);
                st.go_at("settings", Some("language".into()));
            });
        });
        list.append(&r);
        first.get_or_insert(c);
    }
    b.append(&split(&list));
}

fn shape(st: &Rc<Studio>, b: &gtk::Box) {
    heading(b, tr("set.shape"), tr("set.shape_d"));
    let found = super::machine::found();
    let chosen = Shape::from_id(&st.settings.borrow().shape);
    let list = widgets::boxed_list();
    let auto = adw::SwitchRow::builder().title(tr("shape.auto")).subtitle(crate::i18n::trf("shape.auto_d", &[&shape_name(found.shape)])).active(chosen.is_none()).build();
    list.append(&auto);
    b.append(&split(&list));
    let f = grid(tr("set.shape"));
    let mut first: Option<gtk::ToggleButton> = None;
    let mut all = vec![];
    for s in Shape::ALL {
        let t = choice(first.as_ref(), &super::machine::shape_picture(s), shape_name(s));
        t.set_active(s == chosen.unwrap_or(found.shape));
        put(&f, &t);
        first.get_or_insert(t.clone());
        all.push((s, t));
    }
    b.append(&f);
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
}

/// A row that opens another place.
fn way(st: &Rc<Studio>, icon: &str, title: &str, sub: &str, f: impl Fn(&Rc<Studio>) + 'static) -> adw::ActionRow {
    let r = widgets::action_row(title, sub);
    r.add_prefix(&Glyph::new(icon, 24));
    r.add_suffix(&Glyph::new("chev", 18));
    r.set_activatable(true);
    r.add_css_class("way");
    let w = Rc::downgrade(st);
    r.connect_activated(move |_| {
        if let Some(st) = w.upgrade() {
            f(&st);
        }
    });
    r
}

fn safety(st: &Rc<Studio>, b: &gtk::Box) {
    heading(b, tr("set.safety"), tr("safe.sub"));
    let list = widgets::boxed_list();
    for (icon, t, d) in [("check", "safe.review", "safe.review_d"), ("undo", "safe.undo", "safe.undo_d"), ("lock", "safe.root", "safe.root_d"), ("shield", "safe.never", "safe.never_d")] {
        let r = widgets::action_row(tr(t), tr(d));
        r.add_prefix(&Glyph::new(icon, 24));
        r.add_css_class("way");
        list.append(&r);
    }
    b.append(&split(&list));
    let list = widgets::boxed_list();
    list.append(&way(st, "log", tr("page.history"), tr("safe.history_d"), |st| st.go("history")));
    b.append(&split(&list));
}

fn about(st: &Rc<Studio>, b: &gtk::Box) {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    h.append(&super::welcome::logo(64));
    let t = gtk::Box::new(gtk::Orientation::Vertical, 2);
    t.set_valign(gtk::Align::Center);
    t.append(&label(tr("app.name"), &["section-title"]));
    t.append(&label(&crate::i18n::trf("set.version", &[&widgets::ltr(env!("CARGO_PKG_VERSION"))]), &["page-sub"]));
    h.append(&t);
    b.append(&h);
    b.append(&label(tr("about.comments"), &["page-sub"]));
    let list = widgets::boxed_list();
    list.append(&way(st, "tune", tr("menu.setup"), tr("set.setup_d"), |st| st.set_mode(Mode::Wizard, "welcome")));
    list.append(&way(st, "more", tr("menu.shortcuts"), "", super::shortcuts_dialog));
    list.append(&way(st, "help", tr("set.licence"), "", super::about_dialog));
    b.append(&split(&list));
}
