//! Settings of the app itself: how its window looks and speaks, what the home page offers, how it
//! draws the PC, and what this app is. Every choice works at once and is saved in studio.json.
use crate::glyph::Glyph;
use crate::i18n::{is_arabic, tr, trf};
use crate::kit::{self, Look, Row, Sign};
use crate::shelf::Shelf;
use crate::studio::{self, Studio};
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

/// How the window is, in a sentence.
fn say(st: &Studio, s: &kit::Status) {
    let dark = adw::StyleManager::default().is_dark();
    let how = match studio::appearance_name(&st.settings.borrow().appearance) {
        "light" => "fs.light",
        "dark" => "fs.dark",
        _ if dark => "fs.dark_sys",
        _ => "fs.light_sys",
    };
    s.say(tr(how), tr("fs.sub"));
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let status = kit::status(st);
    say(st, &status);
    let p = kit::page(st, &status);
    p.put(&looks(st, &status).root);
    p.put(&home(st).root);
    p.put(&about(st).root);
    let keep = safety();
    p.put(&keep.root);
    kit::arrive(st, &p);
    p.widget()
}

/// Light, dark or like the system; and the language.
fn looks(st: &Rc<Studio>, status: &Rc<kit::Status>) -> kit::Group {
    let g = kit::group(tr("fs.looks"), "");
    let f = kit::looks(24.0, 6.5);
    f.set_columns(24.0, 6.5, Some(3));
    f.set_widget_name(&kit::at_name("colors"));
    let now = studio::appearance_name(&st.settings.borrow().appearance);
    let cards: Rc<Vec<(&'static str, kit::LookCard)>> = Rc::new([("light", &["day"][..], "menu.light"), ("dark", &["night"][..], "menu.dark"), ("system", &["day", "night"][..], "fs.system")].into_iter().map(|(id, parts, name)| (id, kit::look_card(&little(parts), tr(name)))).collect());
    for (id, c) in cards.iter() {
        c.set(if *id == now { Look::InUse } else { Look::None });
        f.put(&c.button);
        let (w, all, s, id) = (Rc::downgrade(st), Rc::downgrade(&cards), Rc::downgrade(status), *id);
        c.on_press(move || {
            let (Some(st), Some(all), Some(s)) = (w.upgrade(), all.upgrade(), s.upgrade()) else { return };
            let _ = gtk::prelude::WidgetExt::activate_action(&st.win, "win.appearance", Some(&id.to_variant()));
            all.iter().for_each(|(x, c)| c.set(if *x == id { Look::InUse } else { Look::None }));
            say(&st, &s);
        });
    }
    st.keep(cards);
    g.add_free(&f);
    // (each language by its own name, and the row's in both: whoever cannot read this one finds it)
    let l = Rc::new(kit::seg_row("Language · اللغة", "", &[("en", "English"), ("ar", "العربية")], if is_arabic() { "ar" } else { "en" }));
    l.widget().set_widget_name(&kit::at_name("language"));
    let (w, me) = (Rc::downgrade(st), Rc::downgrade(&l));
    l.on_change(move |id| {
        // not from inside the button that is being pressed: it goes with the window
        let (w, me, id) = (w.clone(), me.clone(), id.to_string());
        gtk::glib::idle_add_local_once(move || {
            let Some(st) = w.upgrade() else { return };
            // (said in the language that was there: the other one may have been a slip)
            let (said, back, was) = (tr("fs.other_now"), tr("fs.lang_back"), if is_arabic() { "ar" } else { "en" });
            st.set_language(&id);
            if (id == "ar") != is_arabic() {
                // (something is running: it was refused)
                me.upgrade().iter().for_each(|l| l.set(was));
                return;
            }
            st.toast_with(said, back, move |st| st.set_language(was));
        });
    });
    g.add(l.widget());
    st.keep(l);
    g
}

/// What the home page offers, and how the PC is drawn.
fn home(st: &Rc<Studio>) -> kit::Group {
    let g = kit::group(tr("fs.home"), "");
    let s = kit::switch_row(Sign::Glyph("home"), tr("fs.sug"), tr("set.sug_d"), !st.settings.borrow().suggest.off);
    s.row.set_widget_name(&kit::at_name("suggestions"));
    let w = Rc::downgrade(st);
    s.on_change(move |on| {
        if let Some(st) = w.upgrade() {
            st.settings.borrow_mut().suggest.off = !on;
            st.settings.borrow().save();
        }
    });
    g.add(&s.row);
    // (only when there is something to bring back)
    let away = st.settings.borrow().suggest.away.len() + usize::from(st.settings.borrow().windows_hidden) + st.settings.borrow().wishes_away.len();
    if away > 0 {
        let b = Rc::new(kit::do_row(Sign::Glyph("undo"), tr("fs.away"), &crate::i18n::trn("fs.away_n", away, &[]), tr("fs.away_do")));
        let (w, me) = (Rc::downgrade(st), Rc::downgrade(&b));
        b.on_press(move || {
            if let (Some(st), Some(b)) = (w.upgrade(), me.upgrade()) {
                let mut c = st.settings.borrow_mut();
                c.suggest.away.clear();
                c.windows_hidden = false;
                c.wishes_away.clear();
                c.save();
                b.said(tr("fs.away_done"), kit::Level::Ok);
                b.button.set_sensitive(false);
            }
        });
        g.add(&b.row);
        st.keep(b);
    }
    drawing(st, &g);
    g
}

/// The drawing of the PC: found by itself, or another one.
fn drawing(st: &Rc<Studio>, g: &kit::Group) {
    let found = super::machine::found().shape;
    let chosen = Shape::from_id(&st.settings.borrow().shape);
    let words = move |s: Option<Shape>| match s {
        None => trf("fs.shape_self", &[&shape_name(found)]),
        Some(s) => trf("fs.shape_own", &[&shape_name(s)]),
    };
    let fold = g.fold(tr("set.shape"), &words(chosen));
    fold.row.set_widget_name(&kit::at_name("shape"));
    let auto = Rc::new(kit::switch_row(Sign::None, tr("shape.auto"), tr("set.shape_d"), chosen.is_none()));
    fold.add(&auto.row);
    let f = kit::looks(24.0, 5.5);
    f.set_columns(24.0, 5.5, Some(3));
    f.add_css_class("shapes");
    let cards: Rc<Vec<(Shape, kit::LookCard)>> = Rc::new(Shape::ALL.into_iter().map(|s| (s, kit::look_card(&super::machine::shape_picture(s), shape_name(s)))).collect());
    let mark = {
        let cards = Rc::downgrade(&cards);
        move |s: Shape| cards.upgrade().iter().flat_map(|c| c.iter()).for_each(|(x, c)| c.set(if *x == s { Look::InUse } else { Look::None }))
    };
    mark(chosen.unwrap_or(found));
    let save: Rc<dyn Fn(Option<Shape>)> = {
        let (w, fold) = (Rc::downgrade(st), fold.row.downgrade());
        Rc::new(move |s| {
            let Some(st) = w.upgrade() else { return };
            {
                let mut c = st.settings.borrow_mut();
                c.shape = s.map_or(String::new(), |s| s.id().to_string());
                c.save();
            }
            if let Some(f) = fold.upgrade() {
                f.set_what(&words(s));
            }
            mark(s.unwrap_or(found));
        })
    };
    for (s, c) in cards.iter() {
        f.put(&c.button);
        // (a press is a choice of one's own, also on the one that was found)
        let (s, auto, save) = (*s, Rc::downgrade(&auto), save.clone());
        c.on_press(move || {
            auto.upgrade().iter().for_each(|a| a.set(false));
            save(Some(s));
        });
    }
    let (w, save) = (Rc::downgrade(st), save.clone());
    auto.on_change(move |on| {
        let now = w.upgrade().and_then(|st| Shape::from_id(&st.settings.borrow().shape)).unwrap_or(found);
        save((!on).then_some(now));
    });
    st.keep(cards);
    st.keep(auto);
    fold.add(&f);
}

/// How changes are kept safe, for who wants to know: closed.
fn safety() -> kit::Group {
    let g = kit::group("", "");
    let f = g.fold(tr("fs.safe"), tr("fs.safe_d"));
    f.row.set_widget_name(&kit::at_name("safety"));
    for (icon, t, d) in [("check", "safe.review", "safe.review_d"), ("undo", "safe.undo", "safe.undo_d"), ("lock", "safe.root", "safe.root_d"), ("shield", "safe.never", "safe.never_d")] {
        f.add(&Row::new(Sign::Glyph(icon), tr(t), tr(d)));
    }
    g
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
fn lab_door(st: &Rc<Studio>, version: &impl IsA<gtk::Widget>) {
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

fn about(st: &Rc<Studio>) -> kit::Group {
    let g = kit::group(tr("set.about"), "");
    g.root.set_widget_name(&kit::at_name("about"));
    let version = Row::new(Sign::Pic(super::welcome::logo(30).upcast()), crate::i18n::own_name(), &trf("set.version", &[&widgets::ltr(env!("CARGO_PKG_VERSION"))]));
    g.add(&version);
    if st.settings.borrow().lab.on {
        let s = kit::switch_row(Sign::Glyph("game"), tr("lab.switch"), "", true);
        let w = Rc::downgrade(st);
        s.on_change(move |on| {
            if let Some(st) = w.upgrade() {
                set_lab(&st, on);
            }
        });
        g.add(&s.row);
    } else {
        lab_door(st, &version);
    }
    let leads = |icon, name: &str, what: &str, f: fn(&Rc<Studio>)| {
        let r = Row::new(Sign::Glyph(icon), name, what);
        let w = Rc::downgrade(st);
        r.leads(move || {
            if let Some(st) = w.upgrade() {
                f(&st);
            }
        });
        r
    };
    g.add(&leads("page", tr("rep.make_one"), tr("fs.report_d"), |st| st.go("report")));
    g.add(&leads("tune", tr(if st.tour().begun() { "tour.go_on" } else { "menu.setup" }), tr("fs.setup_d"), |st| st.open_tour()));
    g.add(&leads("keys", tr("menu.shortcuts"), "", super::shortcuts_dialog));
    g.add(&leads("help", tr("set.licence"), "", super::about_dialog));
    g
}
