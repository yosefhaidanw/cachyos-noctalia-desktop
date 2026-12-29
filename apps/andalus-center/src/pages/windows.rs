//! "I come from Windows": what does the job of the programs one used there (each installed through
//! the usual review), where the places of Windows are here, and the way to one's files on the
//! Windows disk and to the browser's own import. Reached from Home, Apps, the end of the setup and
//! the search. What it says is in data/guides; the rule for Windows disks in core's `windisk`.
use super::home::{heading, room, short};
use crate::engine::{self, Ctx, Level};
use crate::glyph::Glyph;
use crate::i18n::{app_name, lang, tr, trf};
use crate::shelf::{self, Head, Shelf};
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::udisks::{self, Fail};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::catalog::App;
use andalus_core::guide::{Fit, Guide, Place, Program, Target};
use andalus_core::l10n::Lang;
use andalus_core::roles;
use andalus_core::windisk::{self, Disk, Folder, Inside, Kind};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::{Rc, Weak};

const APPS: usize = 0;
const PLACES: usize = 1;
const FILES: usize = 2;

/// A disk whose folders are shown.
struct Opened {
    at: String,
    inside: Inside,
    /// None: the kernel does not say
    read_only: Option<bool>,
    /// by this page: it can be closed here
    ours: bool,
}

struct Ui {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    guide: Guide,
    /// where each place leads on this PC (none: only the answer)
    targets: Vec<Option<Target>>,
    head: Rc<Head>,
    entry: gtk::SearchEntry,
    shelf: Shelf,
    files: gtk::Box,
    disks: gtk::Box,
    tab: Cell<usize>,
    /// the "+" buttons there are now, by app
    adds: RefCell<Vec<(String, glib::WeakRef<gtk::Button>)>>,
    /// the rows there are now, by the guide's id: the row and what takes the keyboard
    rows: RefCell<Vec<(String, gtk::Widget)>>,
    opened: RefCell<HashMap<String, Opened>>,
    /// what was found last
    found: RefCell<Option<Vec<Disk>>>,
    /// what went wrong, under which disk
    trouble: RefCell<Option<(String, String)>>,
    asked: Cell<bool>,
    /// a disk is being opened or closed
    busy: Cell<bool>,
}

// ---------------------------------------------------------------------------------- finding it

/// What fits, the best first: the programs, the places by their numbers, and whether a place fits
/// best. By the same rules as the search over everything.
fn found<'a>(g: &'a Guide, q: &str) -> (Vec<&'a Program>, Vec<usize>, bool) {
    let words: Vec<(String, String)> = g.programs.iter().map(|p| (format!("{}\n{}", p.name, p.ar), p.find.clone())).chain(g.places.iter().map(|p| (format!("{}\n{}", p.name.get(Lang::En), p.name.get(Lang::Ar)), p.find.clone()))).collect();
    let n = g.programs.len();
    let all = crate::find::fitting(q, &words);
    let place_first = all.first().is_some_and(|i| *i >= n);
    let (apps, places): (Vec<usize>, Vec<usize>) = all.into_iter().partition(|i| *i < n);
    (apps.into_iter().map(|i| &g.programs[i]).collect(), places.into_iter().map(|i| i - n).collect(), place_first)
}

/// What the search over everything knows of this page: its id, its name in the window's language,
/// both names and further words. Programs that are in Apps under the same name are not said twice.
pub fn entries(g: &Guide, ctx: &Ctx) -> Vec<(String, String, String, String)> {
    let known = |p: &Program| p.fit == Fit::Same && p.apps.first().and_then(|a| ctx.cat.app(a)).is_some_and(|a| a.name_in(Lang::En).eq_ignore_ascii_case(&p.name));
    let apps = g.programs.iter().filter(|p| !known(p)).map(|p| (p.id.clone(), p.name_in(lang()).to_string(), format!("{}\n{}", p.name, p.ar), p.find.clone()));
    let places = g.places.iter().map(|p| (p.id.clone(), p.name.get(lang()).to_string(), format!("{}\n{}", p.name.get(Lang::En), p.name.get(Lang::Ar)), p.find.clone()));
    apps.chain(places).collect()
}

// ------------------------------------------------------------------------------------- places

/// Is this there on this PC? Reads files: not on the UI thread.
fn is_here(t: &Target, kde: bool) -> bool {
    match t {
        Target::Settings(None) => kde,
        Target::Settings(Some(m)) => kde && ["systemsettings", "systemsettings_qwidgets"].iter().any(|d| Path::new("/usr/lib/qt6/plugins/plasma/kcms").join(d).join(format!("{m}.so")).is_file()),
        Target::App(id) => roles::find_desktop(&format!("{id}.desktop")).is_some(),
        Target::Page(..) | Target::Home | Target::Trash => true,
    }
}

fn first_here(p: &Place, kde: bool) -> Option<Target> {
    p.open.iter().filter_map(|t| Target::parse(t).ok()).find(|t| is_here(t, kde))
}

fn open_uri(st: &Rc<Studio>, uri: &str) {
    let w = Rc::downgrade(st);
    gio::AppInfo::launch_default_for_uri_async(uri, gio::AppLaunchContext::NONE, gio::Cancellable::NONE, move |r| {
        if let (Err(e), Some(st)) = (r, w.upgrade()) {
            st.toast(e.message());
        }
    });
}

pub(super) fn open_folder(st: &Rc<Studio>, p: &Path) {
    open_uri(st, &gio::File::for_path(p).uri());
}

fn follow(st: &Rc<Studio>, t: &Target) {
    match t {
        Target::Page(p, at) => st.go_at(p, at.clone()),
        Target::Settings(None) => widgets::launch(st, "systemsettings"),
        Target::Settings(Some(m)) => widgets::launch_with(st, "systemsettings", &[m]),
        Target::App(id) => match roles::find_desktop(&format!("{id}.desktop")) {
            Some(p) => widgets::launch_with(st, "gio", &["launch", &p.to_string_lossy()]),
            None => st.toast(tr("wn.none")),
        },
        Target::Home => open_folder(st, &andalus_core::data::home()),
        Target::Trash => open_uri(st, "trash:///"),
    }
}

// --------------------------------------------------------------------------------------- rows

fn pic(ctx: &Ctx, a: &App) -> gtk::Widget {
    widgets::app_pic(a, ctx.cat.stand_in(a))
}

fn sign(name: &str) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("wn-sign");
    b.set_valign(gtk::Align::Center);
    let g = Glyph::new(name, 26);
    g.set_hexpand(true);
    g.set_halign(gtk::Align::Center);
    b.append(&g);
    b.set_hexpand(false);
    b.upcast()
}

fn fit_word(f: Fit) -> &'static str {
    tr(match f {
        Fit::Same => "wn.same",
        Fit::Close => "wn.close",
        Fit::Web => "wn.web",
        Fit::None => "wn.nothing",
    })
}

impl Ui {
    /// The program's apps that this catalog has.
    fn apps<'a>(&'a self, p: &'a Program) -> impl Iterator<Item = &'a App> {
        p.apps.iter().filter_map(|a| self.ctx.cat.app(a))
    }

    /// The one that is shown: what is installed already, else the best.
    fn shown<'a>(&'a self, p: &'a Program) -> Option<&'a App> {
        // (the very same program is never shown as another one that happens to be here)
        let here = self.apps(p).find(|a| p.fit != Fit::Same && self.ctx.installed.contains_key(&a.id));
        here.or_else(|| self.apps(p).next())
    }

    fn toggle(&self, id: &str) {
        let Some(st) = self.st.upgrade() else { return };
        {
            let mut w = st.waiting.borrow_mut();
            if !w.apps.remove(id) {
                w.apps.insert(id.to_string());
            }
        }
        self.sync();
    }

    /// Show the choices, and how many wait.
    fn sync(&self) {
        let Some(st) = self.st.upgrade() else { return };
        self.adds.borrow_mut().retain(|(id, b)| {
            let Some(b) = b.upgrade() else { return false };
            let on = st.waiting.borrow().apps.contains(id);
            if on { b.add_css_class("on") } else { b.remove_css_class("on") }
            if let Some(s) = b.child().and_downcast::<gtk::Stack>() {
                s.set_visible_child_name(if on { "on" } else { "off" });
            }
            b.update_state(&[gtk::accessible::State::Pressed(if on { gtk::AccessibleTristate::True } else { gtk::AccessibleTristate::False })]);
            true
        });
        st.show_waiting();
    }

    /// The end of an app's line: "+", or that it is here.
    fn end(self: &Rc<Self>, a: &App) -> gtk::Widget {
        if self.ctx.installed.contains_key(&a.id) {
            let s = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            s.add_css_class("app-here");
            s.set_valign(gtk::Align::Center);
            s.append(&Glyph::new("check", 18));
            s.append(&gtk::Label::new(Some(tr("apps.installed"))));
            return s.upcast();
        }
        let b = gtk::Button::new();
        b.add_css_class("ledge");
        b.add_css_class("app-add");
        b.set_valign(gtk::Align::Center);
        let s = gtk::Stack::new();
        s.add_named(&Glyph::new("plus", 20), Some("off"));
        s.add_named(&Glyph::new("check", 20), Some("on"));
        b.set_child(Some(&s));
        b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("sh.add"), app_name(a)))]);
        let (u, id) = (Rc::downgrade(self), a.id.clone());
        b.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                u.toggle(&id);
            }
        });
        self.adds.borrow_mut().push((a.id.clone(), b.downgrade()));
        b.upcast()
    }

    /// The button into a page of this app that stands in for an app (the anti-cheat guide).
    fn page_button(&self, page: &str, name: &str) -> gtk::Button {
        let b = gtk::Button::with_label(tr("wn.guide"));
        b.add_css_class("ledge");
        b.set_valign(gtk::Align::Center);
        b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {name}", tr("wn.guide")))]);
        let (w, page) = (self.st.clone(), page.to_string());
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                // (the games' page has the guide inside)
                st.go_at(&page, (page == "eac").then(|| "guide".to_string()));
            }
        });
        b
    }

    fn program(self: &Rc<Self>, p: &Program) -> gtk::Widget {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("app-row");
        root.add_css_class("wn-row");
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let app = self.shown(p);
        let face_pic = app.map_or_else(|| sign(if p.open.is_some() { "shield" } else { "game" }), |a| pic(&self.ctx, a));
        face_pic.set_valign(gtk::Align::Start);
        inner.append(&face_pic);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.add_css_class("app-words");
        v.set_hexpand(true);
        let name = p.name_in(lang());
        v.append(&short(name, "app-name"));
        // what it is here, in one line
        let what = match app {
            Some(a) if p.fit == Fit::Same && a.name_in(Lang::En).eq_ignore_ascii_case(&p.name) => fit_word(p.fit).to_string(),
            Some(a) => format!("{} · {}", app_name(a), fit_word(p.fit)),
            None if p.open.is_some() => tr("or.eac").to_string(),
            None => fit_word(p.fit).to_string(),
        };
        v.append(&short(&what, "wn-here"));
        let say = label(p.say.get(lang()), &["app-line"]);
        say.set_lines(2);
        say.set_ellipsize(gtk::pango::EllipsizeMode::End);
        say.set_tooltip_text(Some(p.say.get(lang())));
        v.append(&say);
        inner.append(&v);
        let face = gtk::Button::builder().child(&inner).hexpand(true).build();
        face.add_css_class("flat");
        face.add_css_class("app-face");
        face.update_property(&[gtk::accessible::Property::Label(&format!("{name}: {what}")), gtk::accessible::Property::Description(p.say.get(lang()))]);
        let (u, id) = (Rc::downgrade(self), p.id.clone());
        face.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                if let Some(p) = u.guide.programs.iter().find(|p| p.id == id) {
                    u.details(p);
                }
            }
        });
        root.append(&face);
        match (app, &p.open) {
            (Some(a), _) => root.append(&self.end(a)),
            (None, Some(page)) => root.append(&self.page_button(page, name)),
            _ => {}
        }
        self.rows.borrow_mut().push((p.id.clone(), root.clone().upcast()));
        root.upcast()
    }

    /// Everything about one program: the honest sentence, and each app that can take its place.
    fn details(self: &Rc<Self>, p: &Program) {
        let Some(st) = self.st.upgrade() else { return };
        let d = adw::Dialog::new();
        d.set_content_width(theme::rem(34.0));
        let name = p.name_in(lang());
        d.set_title(name);
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("about-it");
        let t = label(name, &["about-title"]);
        t.set_accessible_role(gtk::AccessibleRole::Heading);
        b.append(&t);
        b.append(&label(p.say.get(lang()), &["about-text"]));
        if p.apps.is_empty() {
            b.append(&label(fit_word(p.fit), &["about-facts"]));
        } else {
            let h = heading(tr("wn.choices"));
            h.add_css_class("basket-part");
            b.append(&h);
        }
        for a in self.apps(p) {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            row.add_css_class("app-row");
            let x = pic(&self.ctx, a);
            row.append(&x);
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            v.add_css_class("app-words");
            v.set_hexpand(true);
            v.set_valign(gtk::Align::Center);
            v.append(&short(&app_name(a), "app-name"));
            v.append(&label(a.description_in(lang()), &["app-line"]));
            row.append(&v);
            row.append(&self.end(a));
            b.append(&row);
        }
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.add_css_class("about-end");
        line.set_halign(gtk::Align::End);
        // (the page that sets it up, for a program that has one)
        if let (Some(page), false) = (&p.open, p.apps.is_empty()) {
            let go = self.page_button(page, name);
            let d2 = d.downgrade();
            go.connect_clicked(move |_| {
                if let Some(d) = d2.upgrade() {
                    d.force_close();
                }
            });
            line.append(&go);
        }
        let close = gtk::Button::with_label(tr("common.close"));
        close.add_css_class("ledge");
        let d2 = d.downgrade();
        close.connect_clicked(move |_| {
            if let Some(d) = d2.upgrade() {
                d.close();
            }
        });
        line.append(&close);
        b.append(&line);
        d.set_child(Some(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&b).build()));
        d.set_focus(Some(&close));
        self.sync();
        d.present(Some(&st.host));
    }

    fn place(self: &Rc<Self>, i: usize) -> gtk::Widget {
        let p = &self.guide.places[i];
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("app-row");
        root.add_css_class("wn-place");
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        v.set_valign(gtk::Align::Center);
        let name = p.name.get(lang());
        v.append(&label(name, &["app-name"]));
        v.append(&label(p.say.get(lang()), &["app-line"]));
        root.append(&v);
        if let Some(t) = &self.targets[i] {
            let b = gtk::Button::with_label(tr("wn.open"));
            b.add_css_class("ledge");
            b.set_valign(gtk::Align::Center);
            b.update_property(&[gtk::accessible::Property::Label(&trf("wn.open_a11y", &[&name]))]);
            let (w, t) = (self.st.clone(), t.clone());
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    follow(&st, &t);
                }
            });
            root.append(&b);
        }
        self.rows.borrow_mut().push((p.id.clone(), root.clone().upcast()));
        root.upcast()
    }

    /// The open tab, or what the typed words find in the whole guide.
    fn fill(self: &Rc<Self>) {
        let q = self.entry.text().trim().to_string();
        self.shelf.clear();
        self.rows.borrow_mut().clear();
        self.adds.borrow_mut().clear();
        let list = !q.is_empty() || self.tab.get() != FILES;
        self.shelf.set_visible(list);
        self.files.set_visible(!list);
        if !list {
            if !self.asked.replace(true) {
                self.look();
            }
            return self.sync();
        }
        self.shelf.set_columns(27.0, if theme::width() == Width::Small { 19.0 } else { 24.5 }, None);
        self.shelf.set_gaps(1.6, 0.0);
        let head = |t: &str| {
            let h = heading(t);
            h.add_css_class("opt-h");
            self.shelf.put_line(&h);
        };
        if q.is_empty() {
            if self.tab.get() == APPS {
                for g in &self.guide.groups {
                    head(g.name.get(lang()));
                    for p in self.guide.programs.iter().filter(|p| p.group == g.id) {
                        self.shelf.put(&self.program(p));
                    }
                }
            } else {
                for i in 0..self.guide.places.len() {
                    self.shelf.put(&self.place(i));
                }
            }
            return self.sync();
        }
        let (apps, places, place_first) = found(&self.guide, &q);
        // (what fits best stands on top, whichever of the two it is)
        for show_places in [place_first, !place_first] {
            if show_places && !places.is_empty() {
                head(tr("wn.found_places"));
                for i in &places {
                    self.shelf.put(&self.place(*i));
                }
            } else if !show_places && !apps.is_empty() {
                head(tr("wn.found_apps"));
                for p in &apps {
                    self.shelf.put(&self.program(p));
                }
            }
        }
        if apps.is_empty() && places.is_empty() {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
            b.append(&label(tr("wn.none"), &["need-title"]));
            b.append(&label(tr("wn.none_d"), &["need-sub"]));
            let go = gtk::Button::with_label(tr("wn.none_go"));
            go.add_css_class("ledge");
            go.add_css_class("room-end");
            go.set_halign(gtk::Align::Start);
            let w = self.st.clone();
            go.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    crate::find::open_with(&st, &q);
                }
            });
            b.append(&go);
            self.shelf.put_line(&b);
        }
        self.sync();
    }

    fn open(self: &Rc<Self>, i: usize) {
        self.tab.set(i);
        // (a tab is where one goes, not a part of what was typed)
        if !self.entry.text().is_empty() {
            self.entry.set_text("");
        }
        self.fill();
        if let Some(sc) = self.shelf.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>() {
            sc.vadjustment().set_value(0.0);
        }
    }

    // --------------------------------------------------------------------------------- the disks

    /// Look for Windows disks, off the UI thread.
    fn look(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        widgets::clear(&self.disks);
        let spin = widgets::spinner_box(tr("wn.looking"));
        self.disks.append(&spin);
        let u = Rc::downgrade(self);
        st.spawn(async move {
            let v = engine::bg(windisk::list).await;
            let Some(u) = u.upgrade() else { return };
            // what is not open any more is not shown as open
            u.opened.borrow_mut().retain(|path, o| o.ours && v.iter().flatten().any(|d| d.path == *path) && (windisk::fake().is_some() || windisk::read_only(&o.at).is_some()));
            u.found.replace(v);
            u.show_disks();
        });
    }

    fn show_disks(self: &Rc<Self>) {
        // (the pressed button goes with the rest: the keyboard stays among the disks)
        let there = self.disks.focus_child().is_some();
        widgets::clear(&self.disks);
        let found = self.found.borrow();
        let empty = match found.as_deref() {
            None => Some(("wn.no_list", "")),
            Some([]) => Some(("wn.no_disk", "wn.no_disk_d")),
            _ => None,
        };
        if let Some((t, d)) = empty {
            self.disks.append(&label(tr(t), &["need-title"]));
            if !d.is_empty() {
                self.disks.append(&label(tr(d), &["need-sub"]));
            }
        }
        for d in found.iter().flatten() {
            self.disks.append(&self.disk(d));
        }
        let again = gtk::Button::with_label(tr("wn.again"));
        again.add_css_class("flat");
        again.add_css_class("more-link");
        again.set_halign(gtk::Align::Start);
        let u = Rc::downgrade(self);
        again.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                u.trouble.replace(None);
                glib::idle_add_local_once(move || u.look());
            }
        });
        self.disks.append(&again);
        if there {
            self.disks.child_focus(gtk::DirectionType::TabForward);
        }
    }

    fn disk(self: &Rc<Self>, d: &Disk) -> gtk::Widget {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("wn-disk");
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        top.append(&sign("ssd"));
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.add_css_class("app-words");
        v.set_hexpand(true);
        v.set_valign(gtk::Align::Center);
        let name = if d.label.is_empty() { tr("wn.disk") } else { d.label.as_str() };
        v.append(&short(name, "app-name"));
        let gb = (d.size as f64 / 1e9).round() as u64;
        let size = widgets::ltr(&if gb >= 1000 { format!("{:.1} TB", d.size as f64 / 1e12) } else { format!("{gb} GB") });
        let facts: Vec<String> = [size, widgets::ltr(&d.model)].into_iter().filter(|s| !widgets::plain(s).is_empty()).collect();
        v.append(&short(&facts.join(" · "), "app-line"));
        top.append(&v);
        b.append(&top);
        let action = |text: &str, class: &str| {
            let x = gtk::Button::with_label(text);
            x.add_css_class(class);
            x.set_valign(gtk::Align::Center);
            x.update_property(&[gtk::accessible::Property::Label(&format!("{text}: {name}"))]);
            x
        };
        let opened = self.opened.borrow();
        match (d.kind, opened.get(&d.path)) {
            (Kind::BitLocker, _) => {
                b.append(&label(tr("wn.locked"), &["wn-state"]));
                b.append(&label(tr("wn.locked_d"), &["basket-note"]));
            }
            (_, Some(o)) => self.folders(&b, d, o),
            _ => {
                let x = action(tr(if d.mounted.is_some() { "wn.show" } else { "wn.open_ro" }), "ledge");
                let (u, d2) = (Rc::downgrade(self), d.clone());
                x.connect_clicked(move |x| {
                    if let Some(u) = u.upgrade() {
                        // (it stays pressable, or it would lose the keyboard: one at a time is enough)
                        if !u.busy.get() {
                            x.set_label(tr("wn.opening"));
                            u.open_disk(d2.clone());
                        }
                    }
                });
                top.append(&x);
                if d.mounted.is_none() {
                    b.append(&label(tr("wn.pass"), &["basket-note"]));
                }
            }
        }
        if let Some((_, why)) = self.trouble.borrow().as_ref().filter(|(p, _)| *p == d.path) {
            let l = label(why, &["about-care"]);
            l.set_accessible_role(gtk::AccessibleRole::Alert);
            b.append(&l);
        }
        b.upcast()
    }

    /// What of a person's there is on an open disk.
    fn folders(self: &Rc<Self>, b: &gtk::Box, d: &Disk, o: &Opened) {
        b.append(&label(tr(if o.read_only == Some(true) { "wn.is_ro" } else { "wn.is_rw" }), &["wn-state"]));
        if o.inside.asleep {
            b.append(&widgets::notice(Level::Warn, tr("wn.asleep"), tr("wn.asleep_d")));
        }
        let door = |text: &str, sub: &str, p: &Path| {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            v.set_valign(gtk::Align::Center);
            v.append(&label(text, &["need-title"]));
            if !sub.is_empty() {
                v.append(&short(sub, "need-sub"));
            }
            let x = gtk::Button::builder().child(&v).build();
            x.add_css_class("ledge");
            x.add_css_class("door");
            let (w, p) = (self.st.clone(), p.to_path_buf());
            x.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    open_folder(&st, &p);
                }
            });
            x
        };
        if o.inside.people.is_empty() {
            b.append(&label(tr("wn.no_people"), &["basket-note"]));
        }
        let mut cloud = false;
        for p in &o.inside.people {
            let h = heading(&trf("wn.of", &[&p.name]));
            h.add_css_class("basket-part");
            b.append(&h);
            if p.folders.is_empty() {
                b.append(&label(tr("wn.empty"), &["basket-note"]));
                b.append(&door(&p.name, "", &p.home));
                continue;
            }
            let s = Shelf::new(13.0, 8.5);
            s.set_gaps(0.6, 0.6);
            for (f, path, c) in &p.folders {
                cloud |= c;
                let name = tr(match f {
                    Folder::Desktop => "wn.f_desktop",
                    Folder::Documents => "wn.f_documents",
                    Folder::Downloads => "wn.f_downloads",
                    Folder::Pictures => "wn.f_pictures",
                    Folder::Music => "wn.f_music",
                    Folder::Videos => "wn.f_videos",
                });
                s.put(&door(name, if *c { "OneDrive" } else { "" }, path));
            }
            b.append(&s);
        }
        b.append(&label(tr("wn.copy"), &["basket-note"]));
        if cloud {
            b.append(&label(tr("wn.cloud"), &["basket-note"]));
        }
        let line = adw::WrapBox::new();
        line.set_child_spacing(theme::rem(0.8));
        let whole = gtk::Button::with_label(tr("wn.whole"));
        whole.add_css_class("flat");
        whole.add_css_class("more-link");
        let (w, at) = (self.st.clone(), o.at.clone());
        whole.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                open_folder(&st, Path::new(&at));
            }
        });
        line.append(&whole);
        if o.ours {
            let shut = gtk::Button::with_label(tr("wn.shut"));
            shut.add_css_class("flat");
            shut.add_css_class("more-link");
            let (u, d) = (Rc::downgrade(self), d.clone());
            shut.connect_clicked(move |x| {
                if let Some(u) = u.upgrade() {
                    if !u.busy.get() {
                        x.set_label(tr("wn.shutting"));
                        u.close_disk(d.clone());
                    }
                }
            });
            line.append(&shut);
        }
        b.append(&line);
    }

    /// The person pressed the button: open it read-only (unless it is open), then look what is there.
    fn open_disk(self: &Rc<Self>, d: Disk) {
        let Some(st) = self.st.upgrade() else { return };
        self.trouble.replace(None);
        self.busy.set(true);
        let u = Rc::downgrade(self);
        st.spawn(async move {
            let ours = d.mounted.is_none();
            let sample = windisk::fake().and_then(|_| std::env::var("ANDALUS_CENTER_WIN_OPEN").ok());
            let at = match (&d.mounted, &sample) {
                (_, Some(folder)) => Ok(folder.clone()),
                (Some(at), _) => Ok(at.clone()),
                _ => udisks::open(&d).await,
            };
            match at {
                Ok(at) => {
                    let p = at.clone();
                    let (inside, ro) = engine::bg(move || (windisk::inside(Path::new(&p)), windisk::read_only(&p))).await;
                    let Some(u) = u.upgrade() else { return };
                    u.busy.set(false);
                    let read_only = if sample.is_some() { Some(ours) } else { ro };
                    u.opened.borrow_mut().insert(d.path.clone(), Opened { at, inside, read_only, ours });
                    u.show_disks();
                }
                Err(e) => {
                    let Some(u) = u.upgrade() else { return };
                    u.busy.set(false);
                    let why = match &e {
                        Fail::Missing => tr("wn.e_missing").to_string(),
                        Fail::NotAllowed => tr("wn.e_allowed").to_string(),
                        Fail::Changed => tr("wn.e_changed").to_string(),
                        Fail::Listed => tr("wn.e_listed").to_string(),
                        Fail::Writable => tr("wn.e_writable").to_string(),
                        Fail::Other(m) => format!("{} {}", tr("wn.e_other"), widgets::ltr(m)),
                    };
                    u.trouble.replace(Some((d.path.clone(), why)));
                    if e == Fail::Changed { u.look() } else { u.show_disks() }
                }
            }
        });
    }

    fn close_disk(self: &Rc<Self>, d: Disk) {
        let Some(st) = self.st.upgrade() else { return };
        self.busy.set(true);
        let u = Rc::downgrade(self);
        st.clone().spawn(async move {
            let r = udisks::close(&d).await;
            let Some(u) = u.upgrade() else { return };
            u.busy.set(false);
            match r {
                Ok(()) => {
                    u.opened.borrow_mut().remove(&d.path);
                    u.trouble.replace(None);
                    st.toast(tr("wn.shut_done"));
                    u.look();
                }
                Err(_) => {
                    u.trouble.replace(Some((d.path.clone(), tr("wn.shut_fail").into())));
                    u.show_disks();
                }
            }
        });
    }
}

// ------------------------------------------------------------------------------------ the browser

fn browser(st: &Rc<Studio>, ctx: &Rc<Ctx>) -> gtk::Box {
    let r = room();
    r.append(&heading(tr("wn.browser")));
    r.append(&label(tr("wn.browser_d"), &["basket-sub"]));
    for (t, d) in [("wn.b1", "wn.b1_d"), ("wn.b2", "wn.b2_d")] {
        r.append(&label(tr(t), &["wn-state"]));
        r.append(&label(tr(d), &["basket-note"]));
    }
    let here: Vec<&App> = ctx.cat.apps.iter().filter(|a| a.category == "browsers" && a.webapp.is_none() && ctx.installed.contains_key(&a.id)).collect();
    if here.is_empty() {
        r.append(&label(tr("wn.b_none"), &["wn-state"]));
        let b = gtk::Button::with_label(tr("wn.b_pick"));
        b.add_css_class("ledge");
        b.set_halign(gtk::Align::Start);
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.go_at("center-apps", Some("browsers".into()));
            }
        });
        r.append(&b);
        return r;
    }
    for a in here {
        let fox = ["firefox", "librewolf", "zen", "floorp", "waterfox"].iter().any(|f| a.id.starts_with(f));
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.add_css_class("app-row");
        row.append(&pic(ctx, a));
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.add_css_class("app-words");
        v.set_hexpand(true);
        v.set_valign(gtk::Align::Center);
        let name = app_name(a);
        v.append(&short(&name, "app-name"));
        v.append(&label(tr(if fox { "wn.b_firefox" } else { "wn.b_chrome" }), &["app-line"]));
        row.append(&v);
        let b = gtk::Button::with_label(tr("wn.open"));
        b.add_css_class("ledge");
        b.set_valign(gtk::Align::Center);
        b.update_property(&[gtk::accessible::Property::Label(&trf("wn.open_a11y", &[&name]))]);
        let (w, ctx, id) = (Rc::downgrade(st), ctx.clone(), a.id.clone());
        b.connect_clicked(move |_| {
            let Some((st, a)) = w.upgrade().zip(ctx.cat.app(&id)) else { return };
            // (Firefox can be told which page to show; the others are only opened)
            if id == "firefox" && ctx.installed.get(&id) != Some(&"flatpak") && glib::find_program_in_path("firefox").is_some() {
                return widgets::launch_with(&st, "firefox", &["about:preferences#general"]);
            }
            let Some(role) = ctx.cat.role("browser").cloned() else { return };
            let (desktop, name) = (a.desktop.clone(), app_name(a));
            let packages: Vec<String> = a.packages.pacman.iter().chain(&a.packages.aur).cloned().collect();
            let flatpak = a.packages.flatpak.clone();
            st.clone().spawn(async move {
                let f = engine::bg(move || roles::app_desktops(&role, &desktop, &packages, &flatpak).into_iter().find_map(|d| roles::find_desktop(&d.id))).await;
                match f {
                    Some(p) => widgets::launch_with(&st, "gio", &["launch", &p.to_string_lossy()]),
                    None => st.toast(&format!("{name}: {}", tr("wn.none"))),
                }
            });
        });
        row.append(&b);
        r.append(&row);
    }
    r
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let at = st.take_at();
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let spin = widgets::spinner_box(tr("common.looking"));
        holder.append(&spin);
        let (st2, ctx, holder) = (st.clone(), ctx.clone(), holder.clone());
        st.spawn(async move {
            let kde = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().contains("KDE") && glib::find_program_in_path("systemsettings").is_some();
            let read = engine::bg(move || {
                Guide::load().map(|g| {
                    let t: Vec<Option<Target>> = g.places.iter().map(|p| first_here(p, kde)).collect();
                    (g, t)
                })
            });
            let read = read.await;
            holder.remove(&spin);
            // (another page meanwhile)
            if st2.page.borrow().as_str() != "windows" || holder.root().is_none() {
                return;
            }
            match read {
                Ok((guide, targets)) => show(&st2, &ctx, &holder, guide, targets, at),
                Err(e) => {
                    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
                    b.add_css_class("pg");
                    b.append(&super::title(tr("page.windows"), ""));
                    b.append(&widgets::notice(Level::Fail, tr("wn.fail"), &e));
                    holder.append(&b);
                }
            }
        });
    });
    holder.upcast()
}

fn show(st: &Rc<Studio>, ctx: &Rc<Ctx>, holder: &gtk::Box, guide: Guide, targets: Vec<Option<Target>>, at: Option<String>) {
    let slot: Rc<RefCell<Weak<Ui>>> = Rc::default();
    let s2 = slot.clone();
    let head = Head::new(&["wn.t_apps", "wn.t_places", "wn.t_files"].map(|k| (tr(k).to_string(), None)), move |i| {
        if let Some(u) = s2.borrow().upgrade() {
            u.open(i);
        }
    });
    head.say(tr("page.windows"), tr("wn.sub"));
    let entry = gtk::SearchEntry::builder().placeholder_text(tr("wn.search")).build();
    entry.add_css_class("page-find");
    entry.update_property(&[gtk::accessible::Property::Label(tr("wn.search"))]);
    head.beside_title(&entry);
    let files = gtk::Box::new(gtk::Orientation::Horizontal, theme::rem(1.4));
    files.add_css_class("wn-files");
    files.set_homogeneous(true);
    let r = room();
    r.append(&heading(tr("wn.files")));
    r.append(&label(tr("wn.files_d"), &["basket-sub"]));
    let disks = gtk::Box::new(gtk::Orientation::Vertical, 0);
    r.append(&disks);
    let web = browser(st, ctx);
    for x in [&r, &web] {
        x.set_valign(gtk::Align::Start);
        files.append(x);
    }
    theme::follow(&files, {
        let f = files.downgrade();
        move |w| {
            if let Some(f) = f.upgrade() {
                f.set_orientation(if w == Width::Small { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal });
                f.set_homogeneous(w != Width::Small);
            }
        }
    });
    let shelf = Shelf::new(27.0, 19.0);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.append(&shelf);
    body.append(&files);
    // where it was opened: something of the guide, or "files"
    let at = at.unwrap_or_default();
    let tab = if at == "files" {
        FILES
    } else if at == "places" || guide.places.iter().any(|p| p.id == at) {
        PLACES
    } else {
        APPS
    };
    let ui = Rc::new(Ui {
        st: Rc::downgrade(st),
        ctx: ctx.clone(),
        guide,
        targets,
        head,
        entry,
        shelf,
        files,
        disks,
        tab: Cell::new(tab),
        adds: RefCell::default(),
        rows: RefCell::default(),
        opened: RefCell::default(),
        found: RefCell::default(),
        trouble: RefCell::default(),
        asked: Cell::new(false),
        busy: Cell::new(false),
    });
    slot.replace(Rc::downgrade(&ui));
    let page = shelf::page(&ui.head.root, &body);
    page.set_vexpand(true);
    holder.append(&page);
    st.search.replace(Some(ui.entry.clone()));
    let u = Rc::downgrade(&ui);
    ui.entry.connect_search_changed(move |_| {
        if let Some(u) = u.upgrade() {
            u.fill();
        }
    });
    ui.entry.connect_stop_search(|e| e.set_text(""));
    let u = Rc::downgrade(&ui);
    st.waits(move || {
        if let Some(u) = u.upgrade() {
            u.sync();
        }
    });
    st.waiting_from_env(ctx);
    // (what was installed meanwhile waits no longer)
    st.waiting.borrow_mut().apps.retain(|a| !ctx.installed.contains_key(a));
    ui.head.light(tab);
    if let Ok(q) = std::env::var("ANDALUS_CENTER_TYPED") {
        ui.entry.set_text(&q);
    }
    ui.fill();
    if let Some((_, w)) = ui.rows.borrow().iter().find(|(id, _)| *id == at) {
        w.add_css_class("found");
        w.child_focus(gtk::DirectionType::TabForward);
        shelf::show(w);
    }
    // (another arrangement has other columns)
    let u = Rc::downgrade(&ui);
    let first = Cell::new(true);
    theme::follow(&ui.shelf, move |w| {
        if first.replace(false) {
            return;
        }
        if let Some(u) = u.upgrade() {
            u.shelf.set_columns(27.0, if w == Width::Small { 19.0 } else { 24.5 }, None);
        }
    });
    // (pictures and tests, with disks that are not real: as if the first one's button was pressed)
    if tab == FILES && windisk::fake().is_some() && std::env::var_os("ANDALUS_CENTER_WIN_PRESS").is_some() {
        let u = Rc::downgrade(&ui);
        glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            if let Some(u) = u.upgrade() {
                let d = u.found.borrow().iter().flatten().find(|d| d.kind == Kind::Ntfs).cloned();
                if let Some(d) = d {
                    u.open_disk(d);
                }
            }
        });
    }
    if let Ok(id) = std::env::var("ANDALUS_CENTER_DETAILS") {
        if let Some(p) = ui.guide.programs.iter().find(|p| p.id == id) {
            ui.details(p);
        }
    }
    st.keep(ui);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_in_both_languages_however_it_is_typed() {
        let g = Guide::load().unwrap();
        let apps = |q: &str| found(&g, q).0.iter().map(|p| p.id.as_str()).collect::<Vec<_>>();
        let places = |q: &str| found(&g, q).1.iter().map(|i| g.places[*i].id.as_str()).collect::<Vec<_>>();
        for q in ["photosh", "فوتوشوب", "PHOTOSHOP", "adobe photo"] {
            assert!(apps(q).contains(&"photoshop"), "{q}");
        }
        assert!(apps("أوفيس").contains(&"office") && apps("اوفيس").contains(&"office"));
        assert_eq!(apps("notepad++"), ["notepad-pp"]);
        assert!(places("مدير المهام").contains(&"task-manager") && places("مهام").contains(&"task-manager"));
        assert!(places(".exe").contains(&"exe") && places("c:").contains(&"drives"));
        assert!(places("سلة").contains(&"recycle-bin"));
        assert!(apps("xyzzy").is_empty() && places("xyzzy").is_empty());
    }

    /// Questions as people ask them; the right answer stands among the first three.
    #[test]
    fn questions_find_their_answer() {
        let g = Guide::load().unwrap();
        let all: Vec<(String, String)> = g.programs.iter().map(|p| (format!("{}\n{}", p.name, p.ar), p.find.clone())).chain(g.places.iter().map(|p| (format!("{}\n{}", p.name.get(Lang::En), p.name.get(Lang::Ar)), p.find.clone()))).collect();
        let ids: Vec<&str> = g.programs.iter().map(|p| p.id.as_str()).chain(g.places.iter().map(|p| p.id.as_str())).collect();
        let count = |text: &str| {
            let lines: Vec<(&str, &str)> = text.lines().filter_map(|l| l.split_once('\t')).collect();
            let wrong: Vec<String> = lines
                .iter()
                .filter_map(|(right, q)| {
                    assert!(right.split('|').all(|r| ids.contains(&r)), "{right}");
                    let v: Vec<&str> = crate::find::fitting(q, &all).into_iter().take(3).map(|i| ids[i]).collect();
                    (!right.split('|').any(|r| v.contains(&r))).then(|| format!("{q}: {v:?}, not {right}"))
                })
                .collect();
            (lines.len(), wrong)
        };
        let (n, wrong) = count(include_str!("windows-questions.tsv"));
        assert!(n >= 20 && wrong.len() * 100 <= n * 10, "{wrong:#?}");
        // ANDALUS_QUESTIONS=<file.tsv>: others
        if let Ok(f) = std::env::var("ANDALUS_QUESTIONS") {
            let (n, wrong) = count(&std::fs::read_to_string(f).unwrap());
            println!("{} of {n} right", n - wrong.len());
            if std::env::var_os("ANDALUS_SHOW").is_some() {
                println!("{wrong:#?}");
            }
        }
    }

    #[test]
    fn a_page_a_place_leads_to_exists() {
        let g = Guide::load().unwrap();
        for t in g.places.iter().flat_map(|p| &p.open) {
            if let Ok(Target::Page(p, _)) = Target::parse(t) {
                assert!(p.starts_with("part-") || crate::studio::is_center(&p), "{t}");
            }
        }
        for p in g.programs.iter().filter_map(|p| p.open.as_deref()) {
            assert!(!crate::studio::page_key(p).is_empty(), "{p}");
        }
    }
}
