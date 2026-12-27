//! Apps (control center): what is worth having, a section at a time. A row is an app: its icon, its
//! name, what it is, and a raised "+" (or that it is installed already). What was chosen is
//! gathered in the room beside the list, with what goes with it: a new default app, similar apps
//! that could go. Nothing is installed before the review. While nothing is chosen the room offers
//! ready sets. A small window has no room: there the raised bar says how many changes wait.
//! A long section has parts (data/catalog/launchers.toml): headings with everything under them.
//! There stand also the launchers of Windows by their names (EA app, Ubisoft Connect, ...): such a
//! row says which app brings it, chooses that app and tells what to press in it.
use super::home::{heading, room, short};
use crate::engine::{self, Ctx};
use crate::glyph::Glyph;
use crate::i18n::{app_name, lang, tr, trf, trn, try_tr};
use crate::shelf::{self, Head, Shelf};
use crate::studio::{Mode, Studio};
use crate::theme::{self, Width};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::catalog::{App, Launcher, Source};
use andalus_core::roles::{self, Other};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The categories with a tab of their own; the others are doors under "All sections".
const TABS: [&str; 10] = ["browsers", "communication", "ai", "office", "media", "graphics", "gaming", "development", "security", "system"];

/// What a tick in the room changes.
type Change = Box<dyn Fn(&mut crate::studio::Waiting, bool)>;

/// The list's and the room's share of the width.
const LIST: i32 = 8;
const ROOM: i32 = 3;

/// A section with no more than so many apps shows its further choices at once.
const FEW: usize = 6;

/// The ready sets, the first of which is a tab itself.
const BASICS: &str = "essentials";

#[derive(Clone, PartialEq, Debug)]
enum Tab {
    Basics,
    Cat(String),
    /// what is installed here, which can be removed
    Here,
    All,
}

impl Tab {
    fn id(&self) -> &str {
        match self {
            Tab::Basics => "basics",
            Tab::Cat(c) => c,
            Tab::Here => "here",
            Tab::All => "all",
        }
    }
}

/// The end of a row: "+", chosen, or how it is.
struct Row {
    id: String,
    /// the launcher it is the row of
    launcher: Option<String>,
    root: gtk::Box,
    face: gtk::Button,
    act: gtk::Button,
}

struct Ui {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    tabs: Vec<Tab>,
    head: Rc<Head>,
    shelf: Shelf,
    open: Cell<usize>,
    /// the section opened from "All sections"
    inside: RefCell<Option<String>>,
    /// "More choices" is open
    more: Cell<bool>,
    rows: RefCell<Vec<Row>>,
    /// what was chosen
    basket: gtk::Box,
    /// the download, for which choice
    size: RefCell<(Vec<String>, Option<u64>)>,
}

fn cat_title(ctx: &Ctx, id: &str) -> String {
    widgets::cat_name(id, ctx.cat.categories.iter().find(|c| c.id == id).map_or("", |c| c.name_in(lang())))
}

fn via(source: &str) -> &'static str {
    match source {
        "aur" => "AUR",
        "flatpak" => "Flatpak",
        "webapp" => tr("apps.webapp"),
        _ => tr("apps.repo"),
    }
}

/// 412000000 → "410 MB", 2350000000 → "2.4 GB".
fn weight_text(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    if mb < 950.0 { trf("sh.mb", &[&(((mb / 10.0).round() * 10.0).max(mb.min(10.0).ceil()) as u64)]) } else { trf("sh.gb", &[&format!("{:.1}", mb / 1e3)]) }
}

/// What an app is, in the first part of its description (the rest is in its window).
fn brief(d: &str) -> &str {
    let end = d.char_indices().filter(|(i, _)| d[..*i].chars().count() > 14).find(|(i, c)| match c {
        '؛' | '(' | ';' => true,
        ':' | '-' | '–' | '—' => d[i + c.len_utf8()..].starts_with(' '),
        // (not after an abbreviation)
        '.' => d.len() == i + 1 || d[i + 1..].strip_prefix(' ').is_some_and(|r| !r.starts_with(|c: char| c.is_lowercase())),
        _ => false,
    });
    d[..end.map_or(d.len(), |e| e.0)].trim_end()
}

fn source_of(a: &App) -> &'static str {
    match a.source {
        Source::Aur => "aur",
        Source::Flatpak => "flatpak",
        Source::Webapp => "webapp",
        _ => "repo",
    }
}

fn pic(ctx: &Ctx, a: &App) -> gtk::Widget {
    widgets::app_pic(a, ctx.cat.stand_in(a))
}

/// Only packages can be removed here: a Flatpak or a web app has its own place.
fn removable(ctx: &Ctx, id: &str) -> bool {
    !matches!(ctx.installed.get(id), None | Some(&"flatpak") | Some(&"webapp"))
}

pub fn role_name(ctx: &Ctx, id: &str) -> String {
    ctx.cat.role(id).map(|r| r.name_in(crate::i18n::lang()).to_string()).unwrap_or_else(|| id.to_string())
}

/// A category's tile icon (the app's own symbolic set, the same under any icon theme).
pub(super) fn cat_icon(id: &str) -> String {
    let n = match id {
        "browsers" => "web-browser",
        "communication" => "chat-message-new",
        "office" => "x-office-document",
        "notes" => "document-edit",
        "desktop" => "computer",
        "archive" => "archive",
        "media" => "folder-music",
        "production" => "camera-video",
        "graphics" => "applications-graphics",
        "cad" => "applications-engineering",
        "gaming" => "input-gaming",
        "gaming-tools" => "power-profile-performance",
        "emulators" => "media-optical",
        "hardware" => "cpu",
        "development" => "code",
        "terminal" => "utilities-terminal",
        "system" => "applications-system",
        "security" => "security-high",
        "sync" => "folder-download",
        "fonts" => "font-x-generic",
        "theming" => "preferences-desktop-appearance",
        "virtualization" => "vm",
        "education" => "education",
        "ai" => "applications-science",
        _ => "view-grid",
    };
    format!("studio-{n}-symbolic")
}

impl Ui {
    /// The apps of the open tab: the main ones, and the further choices.
    fn listed(&self) -> (Vec<&App>, Vec<&App>) {
        let of = |id: &str| -> (Vec<&App>, Vec<&App>) {
            let groups = self.ctx.cat.groups();
            let all = groups.into_iter().find(|(c, _)| c.map_or("other", |c| c.id.as_str()) == id).map(|(_, a)| a).unwrap_or_default();
            all.into_iter().partition(|a| !a.extra)
        };
        match &self.tabs[self.open.get()] {
            Tab::Basics => {
                let set = self.ctx.cat.preset_apps(BASICS).unwrap_or_default();
                (self.ctx.cat.apps.iter().filter(|a| set.contains(&a.id)).collect(), vec![])
            }
            Tab::Cat(c) => of(c),
            // (as the sections are, so that similar ones are together)
            Tab::Here => (self.ctx.cat.groups().into_iter().flat_map(|(_, a)| a).filter(|a| self.ctx.installed.contains_key(&a.id)).collect(), vec![]),
            Tab::All => self.inside.borrow().as_deref().map(of).unwrap_or_default(),
        }
    }

    /// The section that is shown.
    fn section(&self) -> Option<String> {
        match &self.tabs[self.open.get()] {
            Tab::Cat(c) => Some(c.clone()),
            Tab::All => self.inside.borrow().clone(),
            _ => None,
        }
    }

    /// Choose an app or take it back; an installed one is chosen to go.
    fn toggle(&self, id: &str) {
        let Some(st) = self.st.upgrade() else { return };
        {
            let mut w = st.waiting.borrow_mut();
            let here = self.ctx.installed.contains_key(id);
            let set = if here { &mut w.remove } else { &mut w.apps };
            if !set.remove(id) && (!here || removable(&self.ctx, id)) {
                set.insert(id.to_string());
            }
        }
        self.tidy(&st);
        if setup(&st) {
            crate::choices::defaults(&mut st.waiting.borrow_mut(), &self.ctx, Some(id));
        }
        self.sync();
    }

    /// A default or a similar app to remove belongs to an app that is still chosen.
    fn tidy(&self, st: &Studio) {
        let mut w = st.waiting.borrow_mut();
        let apps = w.apps.clone();
        w.defaults.retain(|_, a| apps.contains(a));
        let others: Vec<String> = roles::role_sets(&self.ctx.cat, &self.ctx.sys, &apps, &w.defaults).into_iter().flat_map(|s| s.others).map(|o| o.id).collect();
        w.replace.retain(|id| others.contains(id));
    }

    fn add_all(&self, ids: impl IntoIterator<Item = String>) {
        let Some(st) = self.st.upgrade() else { return };
        st.waiting.borrow_mut().apps.extend(ids);
        if setup(&st) {
            crate::choices::defaults(&mut st.waiting.borrow_mut(), &self.ctx, None);
        }
        self.sync();
    }

    /// Those of a ready set that are not installed.
    fn missing(&self, set: &str) -> Vec<String> {
        self.ctx.cat.preset_apps(set).unwrap_or_default().into_iter().filter(|a| !self.ctx.installed.contains_key(a)).collect()
    }

    /// Show the choices again.
    fn sync(&self) {
        let Some(st) = self.st.upgrade() else { return };
        for r in self.rows.borrow().iter() {
            let w = st.waiting.borrow();
            let on = w.apps.contains(&r.id) || w.remove.contains(&r.id);
            if on { r.act.add_css_class("on") } else { r.act.remove_css_class("on") }
            if let Some(g) = r.act.child().and_downcast::<gtk::Stack>() {
                g.set_visible_child_name(if on { "on" } else { "off" });
            }
            r.act.update_state(&[gtk::accessible::State::Pressed(if on { gtk::AccessibleTristate::True } else { gtk::AccessibleTristate::False })]);
        }
        self.say();
        self.fill_basket(&st);
        self.show_bar(&st);
    }

    /// The raised bar is only for a small window, which has no room for the list.
    fn show_bar(&self, st: &Studio) {
        if theme::width() == Width::Small { st.show_waiting() } else { st.wait_bar(None) }
    }

    fn say(&self) {
        let Some(st) = self.st.upgrade() else { return };
        let (main, more) = self.listed();
        let here = main.iter().chain(&more).filter(|a| self.ctx.installed.contains_key(&a.id)).count();
        let inside = self.inside.borrow().clone();
        let of = |n: usize| if n == 0 { trn("tiles.apps", main.len() + more.len(), &[]) } else { format!("{} · {}", trn("tiles.apps", main.len() + more.len(), &[]), trn("sh.here_n", n, &[])) };
        let (title, sub, link) = match (&self.tabs[self.open.get()], inside) {
            (Tab::Basics, _) => {
                let left = self.missing(BASICS).into_iter().filter(|a| !st.waiting.borrow().apps.contains(a)).count();
                (tr(if setup(&st) { "ask.apps" } else { "page.apps" }).to_string(), trf("sh.sub", &[&self.ctx.cat.apps.len()]), (left > 1).then(|| trf("sh.pick_all", &[&left])))
            }
            (Tab::All, Some(c)) => (cat_title(&self.ctx, &c), of(here), Some(tr("sh.all").to_string())),
            (Tab::Cat(c), _) => (cat_title(&self.ctx, c), of(here), None),
            (Tab::Here, _) => (tr("sh.here_t").to_string(), trn("sh.here_sub", main.len(), &[]), None),
            (Tab::All, _) => (tr("sh.all").to_string(), trf("sh.sub", &[&self.ctx.cat.apps.len()]), None),
        };
        self.head.say(&title, &sub);
        self.head.set_link(link.as_deref());
    }

    fn fill_basket(&self, st: &Rc<Studio>) {
        let b = &self.basket;
        let scrolled = b.first_child().and_then(|c| c.next_sibling()).and_then(|c| c.next_sibling()).and_downcast::<gtk::ScrolledWindow>().map(|s| s.vadjustment().value());
        widgets::clear(b);
        let (apps, remove, others) = {
            let w = st.waiting.borrow();
            (w.apps.clone(), w.remove.clone(), w.len() - w.apps_len())
        };
        if apps.is_empty() && remove.is_empty() {
            self.offer_sets(b);
            if others > 0 && !setup(st) {
                self.foot(st, b, others, tr("wait.review"));
            }
            return;
        }
        let title = match (apps.len(), remove.len()) {
            (n, 0) => trn("sh.chose", n, &[]),
            (0, n) => trn("sh.chose_out", n, &[]),
            (n, m) => trf("sh.chose_both", &[&n, &m]),
        };
        let h = heading(&title);
        h.add_css_class("basket-h");
        b.append(&h);
        b.append(&label(&self.weight(st, &apps.iter().cloned().collect::<Vec<_>>()), &["basket-sub"]));
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for (id, out) in apps.iter().map(|a| (a, false)).chain(remove.iter().map(|a| (a, true))) {
            let Some(a) = self.ctx.cat.app(id) else { continue };
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            line.add_css_class("basket-row");
            line.append(&pic(&self.ctx, a));
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            v.set_valign(gtk::Align::Center);
            v.set_hexpand(true);
            v.append(&short(&app_name(a), "basket-name"));
            if out {
                v.append(&short(tr("sh.goes"), "basket-note"));
            }
            line.append(&v);
            let x = gtk::Button::with_label(tr("sh.take_out"));
            x.add_css_class("flat");
            x.add_css_class("more-link");
            x.set_valign(gtk::Align::Center);
            x.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("sh.take_out"), app_name(a)))]);
            let (w, id) = (self.st.clone(), id.clone());
            x.connect_clicked(move |_| {
                if let Some(u) = w.upgrade().and_then(|st| kept(&st)) {
                    // (the button goes with its line)
                    let id = id.clone();
                    gtk::glib::idle_add_local_once(move || u.toggle(&id));
                }
            });
            line.append(&x);
            list.append(&line);
        }
        self.with_them(st, &list);
        let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&list).build();
        b.append(&sc);
        if let Some(y) = scrolled {
            gtk::glib::idle_add_local_once(move || sc.vadjustment().set_value(y));
        }
        self.foot(st, b, others, tr(if apps.is_empty() { "wait.review" } else { "sh.review" }));
    }

    /// The end of the room: what else waits, and the way on.
    fn foot(&self, st: &Rc<Studio>, b: &gtk::Box, others: usize, go: &str) {
        let end = gtk::Box::new(gtk::Orientation::Vertical, 0);
        end.set_valign(gtk::Align::End);
        if others > 0 && !setup(st) {
            end.append(&label(&trn("sh.others", others, &[]), &["basket-note"]));
        }
        end.append(&label(tr("sh.undo"), &["basket-note"]));
        let ok = gtk::Button::with_label(go);
        ok.add_css_class("basket-go");
        let w = Rc::downgrade(st);
        ok.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.do_next();
            }
        });
        let no = gtk::Button::with_label(tr("sh.none"));
        no.add_css_class("flat");
        no.add_css_class("more-link");
        no.set_halign(gtk::Align::Center);
        let w = Rc::downgrade(st);
        no.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                gtk::glib::idle_add_local_once(move || st.drop_waiting());
            }
        });
        // (the setup goes on with the button under its steps)
        if !setup(st) {
            end.append(&ok);
        }
        end.append(&no);
        b.append(&end);
    }

    /// What the chosen apps weigh: read off the UI thread, said when it is known.
    fn weight(&self, st: &Rc<Studio>, apps: &[String]) -> String {
        let mut pkgs: Vec<String> = apps.iter().filter_map(|id| self.ctx.cat.app(id)).flat_map(|a| a.packages.pacman.iter()).filter(|p| self.ctx.sys.satisfied_by(p).is_empty()).cloned().collect();
        pkgs.sort();
        let aur = apps.iter().filter_map(|id| self.ctx.cat.app(id)).filter(|a| !a.packages.aur.is_empty()).count();
        let known = {
            let s = self.size.borrow();
            (s.0 == pkgs).then_some(s.1).flatten()
        };
        if self.size.borrow().0 != pkgs {
            self.size.replace((pkgs.clone(), None));
            if !pkgs.is_empty() {
                let w = self.st.clone();
                let p2 = pkgs.clone();
                st.spawn(async move {
                    let n = engine::bg(move || engine::download_size(&p2)).await;
                    let Some(st) = w.upgrade() else { return };
                    let Some(u) = kept(&st) else { return };
                    // (chosen further meanwhile: that asked again)
                    if u.size.borrow().0 == pkgs && n.is_some() {
                        u.size.borrow_mut().1 = n;
                        u.fill_basket(&st);
                    }
                });
            }
        }
        let mut v = vec![];
        if let Some(n) = known.filter(|n| *n > 0) {
            v.push(trf("sh.size", &[&weight_text(n)]));
        }
        if aur > 0 {
            v.push(trn("sh.aur", aur, &[]));
        }
        if v.is_empty() { tr("wait.nothing_yet").to_string() } else { v.join(" · ") }
    }

    /// What may go with the chosen apps: being the default, and the similar apps that are here.
    fn with_them(&self, st: &Rc<Studio>, list: &gtk::Box) {
        let (apps, defaults, replace) = {
            let w = st.waiting.borrow();
            (w.apps.clone(), w.defaults.clone(), w.replace.clone())
        };
        let check = |text: String, on: bool, f: Change| {
            let c = gtk::CheckButton::new();
            let l = label(&text, &["basket-check"]);
            c.set_child(Some(&l));
            c.set_active(on);
            let w = self.st.clone();
            c.connect_toggled(move |c| {
                let Some(st) = w.upgrade() else { return };
                f(&mut st.waiting.borrow_mut(), c.is_active());
                // (the list is made anew, with this button)
                gtk::glib::idle_add_local_once(move || {
                    if let Some(u) = kept(&st) {
                        u.sync();
                    }
                });
            });
            c
        };
        let mut lines: Vec<gtk::CheckButton> = vec![];
        for s in roles::role_sets(&self.ctx.cat, &self.ctx.sys, &apps, &defaults) {
            let role = self.ctx.cat.role(&s.role);
            if role.is_some_and(|r| r.default_app) {
                for a in s.chosen.iter().filter_map(|id| self.ctx.cat.app(id)) {
                    let (r, id) = (s.role.clone(), a.id.clone());
                    lines.push(check(
                        trf("sh.default", &[&app_name(a), &role_name(&self.ctx, &s.role)]),
                        defaults.get(&s.role) == Some(&a.id),
                        Box::new(move |w, on| {
                            if on { w.defaults.insert(r.clone(), id.clone()) } else { w.defaults.remove(&r) };
                        }),
                    ));
                }
            }
            for o in s.others.iter().filter(|o| o.removable()) {
                let id = o.id.clone();
                lines.push(check(
                    trf("sh.replace", &[&other_name(o)]),
                    replace.contains(&o.id),
                    Box::new(move |w, on| {
                        if on { w.replace.insert(id.clone()) } else { w.replace.remove(&id) };
                    }),
                ));
            }
        }
        if lines.is_empty() {
            return;
        }
        let h = heading(tr("sh.with"));
        h.add_css_class("basket-part");
        list.append(&h);
        for l in lines {
            list.append(&l);
        }
    }

    /// The ready sets, while nothing is chosen.
    fn offer_sets(&self, b: &gtk::Box) {
        let h = heading(tr("sh.sets"));
        h.add_css_class("basket-h");
        b.append(&h);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.append(&label(tr("sh.sets_d"), &["basket-sub"]));
        self.sets(|w| v.append(w));
        v.append(&self.links());
        // (the room is never higher than the window)
        b.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&v).build());
    }

    /// The ways to "I come from Windows" and "Phone and sharing" (not in the setup).
    fn links(&self) -> gtk::Box {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.append(&self.link(tr("wn.card"), tr("wn.card_d"), "windows"));
        v.append(&self.link(tr("ph.link"), tr("ph.link_d"), "phone"));
        v
    }

    fn link(&self, text: &str, tip: &str, page: &'static str) -> gtk::Button {
        let b = gtk::Button::with_label(text);
        b.add_css_class("flat");
        b.add_css_class("more-link");
        b.set_halign(gtk::Align::Start);
        b.set_tooltip_text(Some(tip));
        let w = self.st.clone();
        b.set_visible(w.upgrade().is_some_and(|st| !setup(&st)));
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.go(page);
            }
        });
        b
    }

    fn sets(&self, mut put: impl FnMut(&gtk::Button)) {
        for p in self.ctx.cat.presets.iter().filter(|p| p.id != BASICS) {
            // what the set has beyond the basics, which have a tab
            let left = self.missing(&p.id);
            let name = try_tr(&format!("preset.{}", p.id)).unwrap_or(p.name_in(lang()));
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            v.append(&short(name, "need-title"));
            v.append(&label(p.description_in(lang()), &["need-sub"]));
            v.append(&short(&if left.is_empty() { tr("sh.set_here").to_string() } else { trn("sh.set_n", left.len(), &[]) }, "set-n"));
            let x = gtk::Button::builder().child(&v).build();
            x.add_css_class("ledge");
            x.add_css_class("set");
            x.set_sensitive(!left.is_empty());
            let w = self.st.clone();
            x.connect_clicked(move |_| {
                let left = left.clone();
                if let Some(u) = w.upgrade().and_then(|st| kept(&st)) {
                    gtk::glib::idle_add_local_once(move || u.add_all(left));
                }
            });
            put(&x);
        }
    }
}

thread_local! {
    /// the page that is open (its own rows and lines ask for it)
    static OPEN: RefCell<Weak<Ui>> = RefCell::default();
}

/// Is this the setup's step?
fn setup(st: &Studio) -> bool {
    st.mode.get() == Mode::Wizard
}

fn kept(_: &Rc<Studio>) -> Option<Rc<Ui>> {
    OPEN.with_borrow(|u| u.upgrade())
}

fn other_name(o: &Other) -> String {
    let n = o.name_in(lang());
    if crate::i18n::is_arabic() && !n.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) { widgets::ltr(n) } else { n.to_string() }
}

/// Everything there is to know about an app, or about a launcher (`by`) that `a` brings.
fn details(ui: &Rc<Ui>, st: &Rc<Studio>, a: &App, by: Option<&Launcher>) {
    let d = adw::Dialog::new();
    d.set_content_width(theme::rem(32.0));
    let face = by.map(Launcher::face);
    let name = app_name(face.as_ref().unwrap_or(a));
    d.set_title(&name);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("about-it");
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    top.append(&face.as_ref().map_or_else(|| pic(&ui.ctx, a), launcher_pic));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.add_css_class("about-names");
    v.set_valign(gtk::Align::Center);
    let t = label(&name, &["about-title"]);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    v.append(&t);
    let under = by.map_or_else(|| cat_title(&ui.ctx, &a.category), |_| trf("sh.through", &[&app_name(a)]));
    v.append(&label(&under, &["basket-sub"]));
    top.append(&v);
    b.append(&top);
    b.append(&label(by.map_or_else(|| a.description_in(lang()), |l| l.description_in(lang())), &["about-text"]));
    if let Some(l) = by {
        b.append(&label(&trf("sh.not_linux", &[&name, &app_name(a)]), &["basket-note"]));
        let h = heading(tr("sh.how_t"));
        h.add_css_class("basket-part");
        b.append(&h);
        b.append(&label(l.how_in(lang()), &["about-text"]));
    } else if !a.notes.is_empty() {
        b.append(&label(a.notes_in(lang()), &["basket-note"]));
    }
    if !a.caution.is_empty() {
        b.append(&label(&format!("{} {}", tr("capps.caution"), a.caution_in(lang())), &["about-care"]));
    }
    let here = ui.ctx.installed.get(&a.id).copied();
    let what = |s: String| if by.is_some() { format!("{} · {s}", app_name(a)) } else { s };
    let mut facts = vec![match here {
        Some(v) => trf("sh.is_here", &[&via(v)]),
        None => trf("sh.from", &[&via(source_of(a))]),
    }];
    if a.proprietary {
        facts.push(tr("sh.closed").into());
    }
    if a.recommended && here.is_none() {
        facts.push(tr("sh.rec").into());
    }
    b.append(&label(&what(facts.join(" · ")), &["about-facts"]));
    if by.is_none() && here.is_some() && !removable(&ui.ctx, &a.id) {
        b.append(&label(tr("capps.no_remove"), &["basket-note"]));
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.add_css_class("about-end");
    line.set_halign(gtk::Align::End);
    let close = gtk::Button::with_label(tr("common.close"));
    close.add_css_class("flat");
    close.add_css_class("more-link");
    let d2 = d.downgrade();
    close.connect_clicked(move |_| {
        if let Some(d) = d2.upgrade() {
            d.close();
        }
    });
    line.append(&close);
    // (a launcher is no reason to remove the app that also brings others)
    if here.is_none() || by.is_none() && removable(&ui.ctx, &a.id) {
        let on = {
            let w = st.waiting.borrow();
            w.apps.contains(&a.id) || w.remove.contains(&a.id)
        };
        let go = gtk::Button::with_label(&match (on, here.is_some(), by) {
            (true, ..) => tr("tk.unchoose").to_string(),
            (_, true, _) => tr("sh.remove_rev").to_string(),
            (.., Some(_)) => trf("sh.add_it", &[&app_name(a)]),
            _ => tr("sh.add").to_string(),
        });
        go.add_css_class("ledge");
        let (u, d2, id) = (Rc::downgrade(ui), d.downgrade(), a.id.clone());
        go.connect_clicked(move |_| {
            if let Some(d) = d2.upgrade() {
                d.close();
            }
            if let Some(u) = u.upgrade() {
                u.toggle(&id);
            }
        });
        line.append(&go);
        d.set_default_widget(Some(&go));
        d.set_focus(Some(&go));
    }
    b.append(&line);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&b).build();
    d.set_child(Some(&sc));
    d.present(Some(&st.host));
}

/// A launcher's icon, else its first letter: the section's sign would make them all alike.
fn launcher_pic(face: &App) -> gtk::Widget {
    widgets::app_pic(face, "")
}

/// Open what there is to know about a row's app, or about the launcher it stands for.
fn tell(w: &Weak<Studio>, id: &str, by: Option<&str>) {
    let Some((st, u)) = w.upgrade().and_then(|st| kept(&st).map(|u| (st, u))) else { return };
    if let Some(a) = u.ctx.cat.app(id) {
        details(&u, &st, a, by.and_then(|l| u.ctx.cat.launcher(l)));
    }
}

/// An app's row; `remove`: in the list of what is installed; `by`: the row of a launcher that the
/// app brings.
fn row(ui: &Rc<Ui>, a: &App, remove: bool, by: Option<&Launcher>) -> Row {
    let shown = by.map(Launcher::face);
    let name = app_name(shown.as_ref().unwrap_or(a));
    let about = by.map_or_else(|| a.description_in(lang()).to_string(), |l| format!("{} · {}", trf("sh.through", &[&app_name(a)]), l.description_in(lang())));
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class("app-row");
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    inner.append(&shown.as_ref().map_or_else(|| pic(&ui.ctx, a), launcher_pic));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.add_css_class("app-words");
    v.set_valign(gtk::Align::Center);
    v.append(&short(&name, "app-name"));
    let desc = short(&by.map_or_else(|| brief(&about).to_string(), |_| trf("sh.through", &[&app_name(a)])), "app-line");
    desc.set_tooltip_text(Some(&about));
    v.append(&desc);
    inner.append(&v);
    let face = gtk::Button::builder().child(&inner).hexpand(true).build();
    face.add_css_class("flat");
    face.add_css_class("app-face");
    face.update_property(&[gtk::accessible::Property::Label(&name), gtk::accessible::Property::Description(&about)]);
    let (w, id, l) = (ui.st.clone(), a.id.clone(), by.map(|l| l.id.clone()));
    face.connect_clicked(move |_| tell(&w, &id, l.as_deref()));
    root.append(&face);
    let act = gtk::Button::new();
    act.set_valign(gtk::Align::Center);
    let here = ui.ctx.installed.contains_key(&a.id);
    if remove {
        act.add_css_class("flat");
        act.add_css_class("more-link");
        act.set_visible(removable(&ui.ctx, &a.id));
        // (as wide as the longer of its two words)
        let s = gtk::Stack::new();
        s.add_named(&gtk::Label::new(Some(tr("sh.remove"))), Some("off"));
        s.add_named(&gtk::Label::new(Some(tr("sh.goes"))), Some("on"));
        act.set_child(Some(&s));
        if !removable(&ui.ctx, &a.id) {
            root.append(&short(via(ui.ctx.installed.get(&a.id).copied().unwrap_or("")), "app-here"));
        }
    } else if here && by.is_some() {
        // the app is here, not the launcher: what is left is to press the right things in it
        act.add_css_class("flat");
        act.add_css_class("more-link");
        act.set_label(tr("sh.how"));
    } else if here {
        act.set_visible(false);
        let s = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        s.add_css_class("app-here");
        s.set_valign(gtk::Align::Center);
        s.append(&Glyph::new("check", 18));
        s.append(&gtk::Label::new(Some(tr("apps.installed"))));
        root.append(&s);
    } else {
        act.add_css_class("ledge");
        act.add_css_class("app-add");
        let s = gtk::Stack::new();
        s.add_named(&Glyph::new("plus", 20), Some("off"));
        s.add_named(&Glyph::new("check", 20), Some("on"));
        act.set_child(Some(&s));
    }
    let does = if remove { "sh.remove" } else if here { "sh.how" } else { "sh.add" };
    act.update_property(&[gtk::accessible::Property::Label(&format!("{}: {name}", tr(does)))]);
    let (w, id, l) = (ui.st.clone(), a.id.clone(), by.map(|l| l.id.clone()));
    act.connect_clicked(move |_| {
        let Some((st, u)) = w.upgrade().and_then(|st| kept(&st).map(|u| (st, u))) else { return };
        // (what a launcher needs is read before it is chosen)
        if l.is_some() && !st.waiting.borrow().apps.contains(&id) {
            return tell(&w, &id, l.as_deref());
        }
        u.toggle(&id);
    });
    root.append(&act);
    Row { id: a.id.clone(), launcher: by.map(|l| l.id.clone()), root, face, act }
}

/// A section as a door: its sign, its name and what is in it.
fn door(ui: &Rc<Ui>, id: &str, apps: usize) -> gtk::Button {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.append(&gtk::Image::from_icon_name(&cat_icon(id)));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.add_css_class("app-words");
    v.set_valign(gtk::Align::Center);
    v.append(&short(&cat_title(&ui.ctx, id), "need-title"));
    v.append(&short(&trn("tiles.apps", apps, &[]), "need-sub"));
    b.append(&v);
    let d = gtk::Button::builder().child(&b).build();
    d.add_css_class("ledge");
    d.add_css_class("door");
    let (w, id) = (ui.st.clone(), id.to_string());
    d.connect_clicked(move |_| {
        let Some((st, u)) = w.upgrade().and_then(|st| kept(&st).map(|u| (st, u))) else { return };
        let id = id.clone();
        gtk::glib::idle_add_local_once(move || {
            // (a section with a tab of its own opens there)
            if let Some(i) = u.tabs.iter().position(|t| *t == Tab::Cat(id.clone())) {
                u.head.light(i);
                return open(&u, &st, i);
            }
            u.inside.replace(Some(id));
            fill(&u, &st);
        });
    });
    d
}

fn open(ui: &Rc<Ui>, st: &Rc<Studio>, i: usize) {
    ui.open.set(i);
    ui.inside.replace(None);
    ui.more.set(false);
    fill(ui, st);
}

/// A section's apps under its headings; false: it has none.
fn fill_parts(ui: &Rc<Ui>, st: &Rc<Studio>, rows: &mut Vec<Row>) -> bool {
    let Some(section) = ui.section() else { return false };
    let cat = &ui.ctx.cat;
    let (main, more) = ui.listed();
    let mut any = false;
    for p in cat.parts_of(&section) {
        any = true;
        let h = heading(p.name_in(lang()));
        h.add_css_class("more-h");
        ui.shelf.put_line(&h);
        let of = |l: &[&App]| l.iter().filter(|a| a.part == p.id).map(|a| row(ui, a, false, None)).collect::<Vec<_>>();
        let named = cat.launchers.iter().filter(|l| l.part == p.id).filter_map(|l| Some(row(ui, cat.app(&l.through)?, false, Some(l))));
        for r in of(&main).into_iter().chain(named).chain(of(&more)) {
            ui.shelf.put(&r.root);
            rows.push(r);
        }
        if !p.note.is_empty() {
            let line = gtk::Box::new(gtk::Orientation::Vertical, 0);
            line.append(&label(p.note_in(lang()), &["basket-note"]));
            if !p.see.is_empty() && !setup(st) {
                let b = gtk::Button::with_label(tr("sh.why"));
                b.add_css_class("flat");
                b.add_css_class("more-link");
                b.set_halign(gtk::Align::Start);
                let (w, at) = (ui.st.clone(), p.see.clone());
                b.connect_clicked(move |_| {
                    if let Some(st) = w.upgrade() {
                        st.go_at("windows", Some(at.clone()));
                    }
                });
                line.append(&b);
            }
            ui.shelf.put_line(&line);
        }
    }
    any
}

/// Put the open tab's apps on the shelf.
fn fill(ui: &Rc<Ui>, st: &Rc<Studio>) {
    ui.shelf.clear();
    ui.rows.borrow_mut().clear();
    let tab = ui.tabs[ui.open.get()].clone();
    let inside = ui.inside.borrow().clone();
    st.waiting.borrow_mut().apps_tab = Some(inside.clone().unwrap_or_else(|| tab.id().to_string()));
    if tab == Tab::All && inside.is_none() {
        ui.shelf.set_columns(17.0, 11.5, None);
        ui.shelf.set_gaps(0.8, 0.7);
        if theme::width() == Width::Small {
            // (elsewhere they are in the room)
            ui.shelf.put_line(&heading(tr("sh.sets")));
            ui.sets(|w| ui.shelf.put(w));
            if !setup(st) {
                ui.shelf.put_line(&ui.links());
            }
            ui.shelf.put_line(&heading(tr("sh.all")));
        }
        for (c, apps) in ui.ctx.cat.groups() {
            ui.shelf.put(&door(ui, c.map_or("other", |c| c.id.as_str()), apps.len()));
        }
    } else {
        ui.shelf.set_columns(24.0, 18.5, None);
        ui.shelf.set_gaps(1.6, 0.0);
        let mut rows = vec![];
        let (main, more) = if fill_parts(ui, st, &mut rows) { Default::default() } else { ui.listed() };
        for a in &main {
            let r = row(ui, a, tab == Tab::Here, None);
            ui.shelf.put(&r.root);
            rows.push(r);
        }
        if !more.is_empty() {
            if ui.more.get() || main.len() <= FEW {
                let h = heading(tr("apps.alternatives"));
                h.add_css_class("more-h");
                ui.shelf.put_line(&h);
                for a in &more {
                    let r = row(ui, a, false, None);
                    ui.shelf.put(&r.root);
                    rows.push(r);
                }
            } else {
                let l = gtk::Button::with_label(&trn("sh.more", more.len(), &[]));
                l.add_css_class("flat");
                l.add_css_class("more-link");
                l.add_css_class("more-apps");
                l.set_halign(gtk::Align::Start);
                let w = ui.st.clone();
                l.connect_clicked(move |_| {
                    let Some((st, u)) = w.upgrade().and_then(|st| kept(&st).map(|u| (st, u))) else { return };
                    gtk::glib::idle_add_local_once(move || {
                        u.more.set(true);
                        let n = u.listed().0.len();
                        fill(&u, &st);
                        // on from where one was
                        if let Some(r) = u.rows.borrow().get(n) {
                            r.face.grab_focus();
                        }
                    });
                });
                ui.shelf.put_line(&l);
            }
        }
        ui.rows.replace(rows);
    }
    ui.sync();
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let at = st.take_at();
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        st.waiting_from_env(ctx);
        // what was carried out meanwhile waits no longer
        {
            let mut w = st.waiting.borrow_mut();
            w.apps.retain(|a| !ctx.installed.contains_key(a));
            w.remove.retain(|a| ctx.installed.contains_key(a));
        }
        let has = |c: &str| ctx.cat.apps.iter().any(|a| a.category == c);
        let mut tabs = vec![Tab::Basics];
        tabs.extend(TABS.iter().filter(|c| has(c)).map(|c| Tab::Cat(c.to_string())));
        tabs.extend([Tab::Here, Tab::All]);
        let name = |t: &Tab| match t {
            Tab::Basics => tr("sh.basics").to_string(),
            Tab::Cat(c) => try_tr(&format!("sh.t_{c}")).map(str::to_string).unwrap_or_else(|| cat_title(ctx, c)),
            Tab::Here => tr("sh.here").to_string(),
            Tab::All => tr("sh.all").to_string(),
        };
        let names: Vec<(String, Option<usize>)> = tabs.iter().map(|t| (name(t), None)).collect();
        let slot: Rc<RefCell<Weak<Ui>>> = Rc::default();
        let s2 = slot.clone();
        let head = Head::new(&names, move |i| {
            let u = s2.borrow().upgrade();
            if let Some((u, st)) = u.and_then(|u| u.st.upgrade().map(|st| (u, st))) {
                open(&u, &st, i);
            }
        });
        let basket = room();
        basket.add_css_class("basket");
        let ui = Rc::new(Ui {
            st: Rc::downgrade(st),
            ctx: ctx.clone(),
            tabs,
            head,
            shelf: Shelf::new(24.0, 18.5),
            open: Cell::new(0),
            inside: RefCell::default(),
            more: Cell::new(false),
            rows: RefCell::default(),
            basket,
            size: RefCell::default(),
        });
        slot.replace(Rc::downgrade(&ui));
        OPEN.with_borrow_mut(|o| *o = Rc::downgrade(&ui));
        let page = shelf::page(&ui.head.root, &ui.shelf);
        page.set_hexpand(true);
        let both = gtk::Grid::new();
        both.set_column_homogeneous(true);
        both.set_vexpand(true);
        both.attach(&page, 0, 0, LIST, 1);
        both.attach(&ui.basket, LIST, 0, ROOM, 1);
        holder.append(&both);
        let u = Rc::downgrade(&ui);
        ui.head.link.connect_clicked(move |_| {
            let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) else { return };
            if u.inside.borrow().is_some() {
                u.inside.replace(None);
                fill(&u, &st);
            } else {
                let all = u.missing(BASICS);
                u.add_all(all);
            }
        });
        let u = Rc::downgrade(&ui);
        st.waits(move || {
            if let Some(u) = u.upgrade() {
                u.sync();
            }
        });
        // where it was opened at (a section, an app by its id or name), else where one was
        let last = st.waiting.borrow().apps_tab.clone();
        let named = at.as_ref().and_then(|w| ctx.cat.launcher(w));
        let app = named.and_then(|l| ctx.cat.app(&l.through)).or_else(|| at.as_ref().and_then(|w| ctx.cat.apps.iter().find(|a| a.id == *w || a.name == *w)));
        let want = app.map(|a| a.category.clone()).or(at.clone()).or(last).unwrap_or_default();
        let tab = ui.tabs.iter().position(|t| t.id() == want);
        let i = tab.unwrap_or_else(|| if ctx.cat.groups().iter().any(|(c, _)| c.map_or("other", |c| c.id.as_str()) == want) { ui.tabs.len() - 1 } else { 0 });
        ui.head.light(i);
        ui.open.set(i);
        if tab.is_none() && ui.tabs[i] == Tab::All {
            ui.inside.replace(Some(if app.is_some_and(|a| !has(&a.category)) { "other".into() } else { want }));
        }
        ui.more.set(app.is_some_and(|a| a.extra));
        fill(&ui, st);
        if let Some(r) = app.and_then(|a| ui.rows.borrow().iter().position(|r| r.id == a.id && r.launcher.as_deref() == named.map(|l| l.id.as_str()))) {
            let rows = ui.rows.borrow();
            rows[r].root.add_css_class("found");
            rows[r].face.grab_focus();
            shelf::show(&rows[r].root);
        }
        // screenshots: ANDALUS_CENTER_DETAILS=<app or launcher id> opens what there is to know
        if let Ok(id) = std::env::var("ANDALUS_CENTER_DETAILS") {
            let l = ctx.cat.launcher(&id);
            if let Some(a) = l.and_then(|l| ctx.cat.app(&l.through)).or_else(|| ctx.cat.app(&id)) {
                details(&ui, st, a, l);
            }
        }
        // the room is there as soon as the window has the width for it
        let u = Rc::downgrade(&ui);
        let grid = both.downgrade();
        theme::follow(&ui.basket, move |w| {
            let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) else { return };
            if let Some(l) = grid.upgrade().and_then(|g| g.layout_manager()).map(|m| m.layout_child(&page)).and_downcast::<gtk::GridLayoutChild>() {
                l.set_column_span(if w == Width::Small { LIST + ROOM } else { LIST });
            }
            u.basket.set_visible(w != Width::Small);
            u.show_bar(&st);
        });
        st.keep(ui);
    });
    holder.upcast()
}

impl Drop for Ui {
    fn drop(&mut self) {
        // the page is gone: the icon lookups it needed are made again when asked
        widgets::release_icon_lookups();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_app_is_in_a_few_words() {
        assert_eq!(brief("Plays everything: video, audio, DVDs and streams."), "Plays everything");
        assert_eq!(brief("Merge, split, rotate and reorder PDF pages."), "Merge, split, rotate and reorder PDF pages");
        assert_eq!(brief("يشغّل كل شيء: الفيديو والصوت"), "يشغّل كل شيء: الفيديو والصوت");
        assert_eq!(brief("eza, bat, ripgrep, fd"), "eza, bat, ripgrep, fd");
        assert_eq!(brief("Every script incl. emoji. And more."), "Every script incl. emoji");
        assert_eq!(brief("KDE archive manager (zip, 7z)"), "KDE archive manager");
    }

    #[test]
    fn sizes_are_rounded() {
        assert_eq!(weight_text(412_000_000), "410 MB");
        assert_eq!(weight_text(2_350_000_000), "2.4 GB");
        assert_eq!(weight_text(300_000), "1 MB");
    }
}
