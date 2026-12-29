//! The place Apps: finding and getting one ([`get`]), what is on this PC ([`here`]), what opens what
//! ([`defaults`]). Here is what they share: an app's picture and the end of its row (Get, chosen,
//! Open), its own window ([`about`]) and the few words on where it comes from.
pub mod about;
pub mod came;
pub mod defaults;
pub mod get;
pub mod here;

use crate::engine::{self, Ctx};
use crate::glyph::Glyph;
use crate::i18n::{app_name, lang, tr};
use crate::kit::Sign;
use crate::studio::Studio;
use crate::widgets;
use adw::prelude::*;
use andalus_core::catalog::{App, Source};
use andalus_core::installed::{self, Group, Program};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

pub fn load_css() {
    crate::theme::sheet(include_str!("../../apps7.css"), 16);
}

pub fn role_name(ctx: &Ctx, id: &str) -> String {
    ctx.cat.role(id).map(|r| r.name_in(lang()).to_string()).unwrap_or_else(|| id.to_string())
}

pub fn pic(ctx: &Ctx, a: &App) -> gtk::Widget {
    widgets::app_pic(a, ctx.cat.stand_in(a))
}

/// The picture of something of the menu, by the icon its entry names.
pub fn picture(icon: Option<&str>, name: &str) -> gtk::Widget {
    use gtk::gio;
    let icon: Option<gio::Icon> = icon.and_then(|i| if i.starts_with('/') { std::path::Path::new(i).exists().then(|| gio::FileIcon::new(&gio::File::for_path(i)).upcast()) } else { Some(gio::ThemedIcon::new(i).upcast()) });
    let w: gtk::Widget = match icon.filter(super::part::has_picture) {
        Some(i) => gtk::Image::from_gicon(&i).upcast(),
        None => {
            let l = widgets::monogram(name, 16);
            l.set_size_request(-1, -1);
            l.set_attributes(None);
            l.upcast()
        }
    };
    w.set_accessible_role(gtk::AccessibleRole::Presentation);
    w.set_valign(gtk::Align::Center);
    w.add_css_class("app-pic");
    w
}

/// A program of the list: the catalogue's picture, where it is of the catalogue.
pub fn program_sign(ctx: &Ctx, p: &Program) -> Sign {
    Sign::Pic(match p.catalog.as_ref().and_then(|c| ctx.cat.app(c)).filter(|_| p.group == Group::Tool || p.icon.is_none()) {
        Some(a) => pic(ctx, a),
        None => picture(p.icon.as_deref(), &p.name),
    })
}

/// What it is, whole. (A web page that is an app says that by its button's page.)
pub fn what(a: &App) -> &str {
    a.description_in(lang()).trim_end_matches('.')
}

/// Where an app comes from, in words.
pub fn source(via: &str) -> &'static str {
    match via {
        "aur" => tr("a7.from_aur"),
        "flatpak" => tr("a7.from_flathub"),
        "webapp" => tr("a7.from_web"),
        "own" => tr("a7.from_own"),
        _ => tr("a7.from_repo"),
    }
}

pub fn source_of(a: &App) -> &'static str {
    match a.source {
        Source::Aur => "aur",
        Source::Flatpak => "flatpak",
        Source::Webapp => "webapp",
        Source::Own => "own",
        _ => "repo",
    }
}

/// One we would pick among its like. (Where most of a kind are picked, the word would say nothing.)
pub fn picked(ctx: &Ctx, a: &App) -> bool {
    let like = || ctx.cat.apps.iter().filter(|x| x.category == a.category && !x.extra);
    a.recommended && like().filter(|x| x.recommended).count() * 2 <= like().count()
}

/// Open a program of the menu, as the menu does.
pub fn open_program(st: &Rc<Studio>, id: &str) {
    match andalus_core::roles::find_desktop(id) {
        Some(p) => widgets::launch_with(st, "gio", &["launch", &p.to_string_lossy()]),
        None => st.toast(tr("a7.no_window")),
    }
}

/// (Pictures: ANDALUS_CENTER_FAKE_FAIL=1, what these pages read cannot be read.)
pub fn fake_fail() -> bool {
    std::env::var_os("ANDALUS_CENTER_FAKE_FAIL").is_some()
}

/// The programs on this PC, read off the window's thread.
pub async fn programs(ctx: &Ctx) -> Vec<Program> {
    if fake_fail() {
        return vec![];
    }
    let (sys, cat, l) = (ctx.sys.clone(), ctx.cat.clone(), lang());
    engine::bg(move || installed::list(&installed::Places::now(), &sys, &cat, l)).await
}

// --------------------------------------------------------------------------- the end of a row

/// A heading over a grid of rows, with a button of its own.
pub fn heading(text: &str, end: Option<&gtk::Widget>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("ap-h");
    let l = widgets::label(text, &["k-h"]);
    l.set_accessible_role(gtk::AccessibleRole::Heading);
    l.set_hexpand(true);
    l.set_valign(gtk::Align::Center);
    b.append(&l);
    if let Some(e) = end {
        e.set_valign(gtk::Align::Center);
        b.append(e);
    }
    b
}

/// Get, chosen or Open: every row and every window that offers an app has this one end, and all
/// of them show the same.
pub struct Ends {
    st: Weak<Studio>,
    pub ctx: Rc<Ctx>,
    all: RefCell<Vec<(String, glib::WeakRef<gtk::Stack>)>>,
    /// the app of the catalogue and its entry in the menu, once they were read
    menu: RefCell<Vec<(String, String)>>,
    also: RefCell<Vec<Rc<dyn Fn()>>>,
    read: Cell<bool>,
    then: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl Ends {
    pub fn new(st: &Rc<Studio>, ctx: &Rc<Ctx>) -> Rc<Ends> {
        st.waiting_from_env(ctx);
        st.waiting.borrow_mut().carried_out(ctx);
        let e = Rc::new(Ends { st: Rc::downgrade(st), ctx: ctx.clone(), all: RefCell::default(), menu: RefCell::default(), also: RefCell::default(), read: Cell::new(false), then: RefCell::default() });
        let (w, c) = (Rc::downgrade(&e), ctx.clone());
        st.spawn(async move {
            let all = programs(&c).await;
            if let Some(e) = w.upgrade() {
                e.know(&all);
            }
        });
        st.keep(e.clone());
        e
    }

    pub fn know(&self, all: &[Program]) {
        self.menu.replace(all.iter().filter(|p| p.group == Group::App).filter_map(|p| Some((p.catalog.clone()?, p.id.clone()))).collect());
        self.read.set(true);
        self.sync();
        let then = self.then.take();
        then.into_iter().for_each(|f| f());
    }

    /// Do it once it is known what can be opened here (at once, except in the page's first moment).
    pub fn when_known(&self, f: impl FnOnce() + 'static) {
        if self.read.get() { f() } else { self.then.borrow_mut().push(Box::new(f)) }
    }

    /// Hear when something was chosen or taken back.
    pub fn follow(&self, f: impl Fn() + 'static) {
        self.also.borrow_mut().push(Rc::new(f));
    }

    pub fn chosen(&self, id: &str) -> bool {
        self.st.upgrade().is_some_and(|st| st.waiting.borrow().apps.contains(id))
    }

    pub fn window_of(&self, id: &str) -> Option<String> {
        self.menu.borrow().iter().find(|m| m.0 == id).map(|m| m.1.clone())
    }

    /// Only its maker's installer brings it: it cannot be chosen.
    fn own(&self, id: &str) -> bool {
        self.ctx.cat.app(id).is_some_and(|a| a.own.is_some())
    }

    /// Choose an app, or take it back.
    pub fn toggle(&self, id: &str) {
        let Some(st) = self.st.upgrade() else { return };
        {
            let mut w = st.waiting.borrow_mut();
            if !w.apps.remove(id) && !self.ctx.installed.contains_key(id) && !self.own(id) {
                w.apps.insert(id.to_string());
            }
        }
        self.tidy(&st);
        self.sync();
    }

    pub fn choose(&self, ids: &[String], on: bool) {
        let Some(st) = self.st.upgrade() else { return };
        for id in ids.iter().filter(|a| !self.ctx.installed.contains_key(*a) && !self.own(a)) {
            let mut w = st.waiting.borrow_mut();
            if on { w.apps.insert(id.clone()) } else { w.apps.remove(id) };
        }
        self.tidy(&st);
        self.sync();
    }

    /// A default or a similar app to remove belongs to an app that is still chosen.
    fn tidy(&self, st: &Studio) {
        let mut w = st.waiting.borrow_mut();
        let apps = w.apps.clone();
        w.defaults.retain(|_, a| apps.contains(a));
        let others: Vec<String> = andalus_core::roles::role_sets(&self.ctx.cat, &self.ctx.sys, &apps, &w.defaults).into_iter().flat_map(|s| s.others).map(|o| o.id).collect();
        w.replace.retain(|id| others.contains(id));
    }

    pub fn sync(&self) {
        let Some(st) = self.st.upgrade() else { return };
        self.all.borrow_mut().retain(|(id, s)| {
            let Some(s) = s.upgrade() else { return false };
            self.show(id, &s);
            true
        });
        st.show_waiting();
        let also = self.also.borrow().clone();
        also.iter().for_each(|f| f());
    }

    fn show(&self, id: &str, s: &gtk::Stack) {
        let name = if self.ctx.installed.contains_key(id) {
            if self.window_of(id).is_some() { "open" } else { "here" }
        } else if self.chosen(id) {
            "chosen"
        } else {
            "get"
        };
        if s.visible_child_name().as_deref() != Some(name) {
            // (the focus stays on the button that was pressed)
            let had = s.root().and_then(|r| r.focus()).is_some_and(|f| f.is_ancestor(s));
            s.set_visible_child_name(name);
            if let (true, Some(b)) = (had, s.visible_child()) {
                b.grab_focus();
            }
        }
    }

    /// The end of the row of `a`; `name`: whose row it is.
    pub fn end(self: &Rc<Self>, a: &App, name: &str) -> gtk::Stack {
        let s = gtk::Stack::builder().hhomogeneous(true).vhomogeneous(true).valign(gtk::Align::Center).build();
        s.add_css_class("ap-end");
        let button = |sign: Option<&'static str>, text: &str, class: &str| {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            b.add_css_class("k-with-sign");
            b.set_halign(gtk::Align::Center);
            if let Some(g) = sign {
                b.append(&Glyph::new(g, 16));
            }
            b.append(&gtk::Label::new(Some(text)));
            let b = gtk::Button::builder().child(&b).valign(gtk::Align::Center).build();
            for c in class.split(' ') {
                b.add_css_class(c);
            }
            b.update_property(&[gtk::accessible::Property::Label(&format!("{text}: {name}"))]);
            b
        };
        let own = a.own.is_some();
        let get = button(None, tr(if own { "a7.how" } else { "a7.get" }), "k-btn small");
        let chosen = button(Some("check"), tr("a7.chosen"), "k-btn small ap-chosen");
        chosen.set_tooltip_text(Some(tr("a7.chosen_d")));
        for b in [&get, &chosen] {
            let (e, id) = (Rc::downgrade(self), a.id.clone());
            b.connect_clicked(move |_| {
                let Some(e) = e.upgrade() else { return };
                match (own, e.st.upgrade(), e.ctx.cat.app(&id)) {
                    (true, Some(st), Some(a)) => about::open(&st, &e, a, None),
                    _ => e.toggle(&id),
                }
            });
        }
        let open = button(None, tr("a7.open"), "k-quiet");
        let (e, id) = (Rc::downgrade(self), a.id.clone());
        open.connect_clicked(move |_| {
            let Some(e) = e.upgrade() else { return };
            if let (Some(st), Some(d)) = (e.st.upgrade(), e.window_of(&id)) {
                open_program(&st, &d);
            }
        });
        let here = gtk::Label::new(Some(tr("apps.installed")));
        here.add_css_class("ap-here");
        s.add_named(&get, Some("get"));
        s.add_named(&chosen, Some("chosen"));
        s.add_named(&open, Some("open"));
        s.add_named(&here, Some("here"));
        self.show(&a.id, &s);
        self.all.borrow_mut().push((a.id.clone(), s.downgrade()));
        s
    }
}

/// What the matcher looks through: the names, and further words, both languages.
pub fn words(ctx: &Ctx, a: &App) -> (String, String) {
    use andalus_core::l10n::Lang;
    let cat = ctx.cat.categories.iter().find(|c| c.id == a.category);
    let of = |l| format!("{} {}", a.description_in(l), cat.map_or("", |c| c.name_in(l)));
    (format!("{}\n{}\n{}", a.name_in(Lang::En), a.name_in(Lang::Ar), a.id), format!("{} {} {}", of(Lang::En), of(Lang::Ar), a.tags.join(" ")))
}

/// An app's name for a row.
pub fn title(a: &App) -> String {
    app_name(a)
}
