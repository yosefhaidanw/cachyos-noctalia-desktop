//! "Get apps": the search first, then what one could do and cannot yet, the sections, and what most
//! people have. A row is an app: what it does in one whole sentence, and one button. Nothing is
//! installed before the review. Typing finds apps by their name, by what they do, and by the name of
//! what one used on Windows.
use super::about::{self, launcher_pic, row_line};
use super::{heading, pic, picked, title, words, Ends};
use crate::engine::Ctx;
use crate::glyph::Glyph;
use crate::i18n::{lang, tr, trf, trn, try_tr};
use crate::kit::*;
use crate::shelf::Shelf;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::catalog::{App, Catalog, Launcher};
use andalus_core::guide::{Guide, Program};
use andalus_core::wishes::{self, Wish};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

/// The sections people see, and the catalogue's categories in each.
const SECTIONS: [(&str, &str, &[&str]); 10] = [
    ("internet", "web-browser", &["browsers", "sync"]),
    ("talk", "chat-message-new", &["communication"]),
    ("office", "x-office-document", &["office", "notes", "education"]),
    ("media", "folder-music", &["media", "production"]),
    ("pictures", "applications-graphics", &["graphics", "cad"]),
    ("games", "input-gaming", &["gaming", "gaming-tools", "emulators"]),
    ("ai", "applications-science", &["ai"]),
    ("security", "security-high", &["security"]),
    ("code", "code", &["development", "terminal", "virtualization"]),
    ("system", "applications-system", &["system", "hardware", "archive", "desktop", "theming", "fonts"]),
];

/// What most people have.
const BASICS: &str = "essentials";
/// So many of them are offered on the first view.
const OFTEN: usize = 6;
/// So many results are shown.
const MOST: usize = 40;
const CARDS: usize = 3;

#[derive(Clone, Copy, PartialEq)]
enum View {
    Front,
    Section(usize),
    Basics,
}

struct Ui {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    ends: Rc<Ends>,
    head: Rc<Status>,
    page: Page,
    field: gtk::SearchEntry,
    guide: Option<Guide>,
    /// what each program of the guide is called, however it is written
    known: Vec<Vec<String>>,
    /// names and words of every app, in the catalogue's order
    words: Vec<(String, String)>,
    view: Cell<View>,
    /// what is shown now was found
    found: Cell<bool>,
    wishes: Vec<Wish>,
    net: RefCell<Option<gtk::glib::SignalHandlerId>>,
}

fn section_name(i: usize) -> &'static str {
    try_tr(&format!("a7.s_{}", SECTIONS[i].0)).unwrap_or(SECTIONS[i].0)
}

fn section_of(cat: &str) -> usize {
    SECTIONS.iter().position(|s| s.2.contains(&cat)).unwrap_or(SECTIONS.len() - 1)
}

/// The three of this week: one later each week, never what `not` (here already, or put away), and
/// two that lie beside each other stand on different grounds where that is possible.
fn of_the_week(all: &[Wish], week: i64, not: impl Fn(&str) -> bool) -> Vec<Wish> {
    if all.is_empty() {
        return vec![];
    }
    let n = all.len();
    let from = week.rem_euclid(n as i64) as usize;
    let mut left: Vec<&Wish> = (0..n).map(|i| &all[(from + i) % n]).filter(|w| !not(&w.app)).collect();
    let mut out: Vec<Wish> = vec![];
    while out.len() < CARDS && !left.is_empty() {
        let i = left.iter().position(|w| out.iter().all(|o| o.ground != w.ground)).unwrap_or(0);
        out.push(left.remove(i).clone());
    }
    out
}

/// What a program of Windows is called: its names, and those of its search words that no other one
/// has ("فوتوشوب", but not "صور").
fn known(g: &Guide) -> Vec<Vec<String>> {
    let all: Vec<Vec<String>> = g.programs.iter().map(|p| p.find.split_whitespace().map(crate::find::plain).collect()).collect();
    let alone = |w: &String| w.chars().count() > 3 && all.iter().filter(|v| v.contains(w)).count() == 1;
    let name = |p: &Program| crate::find::plain(&format!("{} {}", p.name, p.ar)).split(|c: char| !c.is_alphanumeric()).map(String::from).collect::<Vec<_>>();
    g.programs.iter().zip(&all).map(|(p, v)| name(p).into_iter().chain(v.iter().filter(|w| alone(w)).cloned()).filter(|w| w.chars().count() > 2).collect()).collect()
}

/// The program of Windows that was typed. By its letters alone: "video" means a job, and must not
/// find a player because that is near.
fn called(known: &[Vec<String>], q: &str) -> Option<usize> {
    let q = crate::find::plain(q);
    let q: Vec<&str> = q.split_whitespace().filter(|w| w.chars().count() > 2).collect();
    known.iter().position(|v| !q.is_empty() && q.iter().all(|w| v.iter().any(|x| x.starts_with(w) && x.chars().count() < w.chars().count() * 2)))
}

/// An app is also found by what the programs of Windows it stands in for are looked for by.
fn by_guide(cat: &Catalog, g: Option<&Guide>, words: &mut [(String, String)]) {
    let at: HashMap<&str, usize> = cat.apps.iter().enumerate().map(|(i, a)| (a.id.as_str(), i)).collect();
    for p in g.iter().flat_map(|g| &g.programs) {
        for i in p.apps.iter().filter_map(|a| at.get(a.as_str())) {
            words[*i].1 += &format!(" {} {}", p.name, p.find);
        }
    }
}

/// No way to the internet at all: choosing works all the same.
/// (Pictures: ANDALUS_CENTER_FAKE_OFFLINE=1.)
fn offline() -> bool {
    std::env::var_os("ANDALUS_CENTER_FAKE_OFFLINE").is_some() || !gtk::gio::NetworkMonitor::default().is_network_available()
}

fn grid(wide: f64, least: f64) -> Shelf {
    let s = Shelf::new(wide, least);
    s.set_gaps(1.4, 0.0);
    s
}

impl Ui {
    /// The row of an app, or of a launcher (`by`) that it brings.
    fn row(self: &Rc<Self>, a: &App, by: Option<&Launcher>) -> gtk::Widget {
        let face = by.map(Launcher::face);
        let name = title(face.as_ref().unwrap_or(a));
        // (among its like; what most people have says it by its heading)
        let says = by.is_none() && (self.found.get() || matches!(self.view.get(), View::Section(_))) && picked(&self.ctx, a);
        let row = Row::new(Sign::Pic(face.as_ref().map_or_else(|| pic(&self.ctx, a), launcher_pic)), &name, &if says { format!("{} · {}", tr("a7.picked"), row_line(a, by)) } else { row_line(a, by) }).at(by.map_or(&a.id, |l| &l.id));
        match by {
            // (what a launcher needs is read before it is chosen)
            Some(_) => {
                let b = small_button(tr("a7.how"));
                b.add_css_class("ap-wide");
                b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {name}", tr("a7.how")))]);
                let (u, id, l) = (Rc::downgrade(self), a.id.clone(), by.map(|l| l.id.clone()));
                b.connect_clicked(move |_| tell(&u, &id, l.as_deref()));
                row.end_named(&b, None);
            }
            None => row.end_named(&self.ends.end(a, &name), None),
        }
        let (u, id, l) = (Rc::downgrade(self), a.id.clone(), by.map(|l| l.id.clone()));
        row.tells(move || tell(&u, &id, l.as_deref()));
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        cell.add_css_class("ap-cell");
        row.set_vexpand(true);
        cell.append(&row);
        cell.upcast()
    }

    fn list<'a>(self: &Rc<Self>, apps: impl IntoIterator<Item = &'a App>) -> Shelf {
        let s = grid(27.0, 21.0);
        apps.into_iter().for_each(|a| s.put(&self.row(a, None)));
        s
    }

    fn missing(&self, set: &str) -> Vec<String> {
        let all = self.ctx.cat.preset_apps(set).unwrap_or_default();
        self.ctx.cat.apps.iter().filter(|a| all.contains(&a.id) && !self.ctx.installed.contains_key(&a.id)).map(|a| a.id.clone()).collect()
    }

    /// Few of what most people have are here: a PC that was just set up.
    fn new_pc(&self) -> bool {
        let all = self.ctx.cat.preset_apps(BASICS).map_or(0, |v| v.len());
        self.missing(BASICS).len() * 2 > all
    }

    fn show(self: &Rc<Self>, v: View) {
        self.view.set(v);
        self.found.set(false);
        if let Some(st) = self.st.upgrade() {
            st.waiting.borrow_mut().apps_tab = match v {
                View::Section(i) => Some(SECTIONS[i].0.into()),
                _ => None,
            };
        }
        self.page.clear();
        match v {
            View::Front => self.front(),
            View::Section(i) => self.section(i),
            View::Basics => self.basics(),
        }
        self.page.root.vadjustment().set_value(0.0);
    }

    fn back(self: &Rc<Self>) -> gtk::Button {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.add_css_class("k-with-sign");
        b.append(&Glyph::new("chev-back", 18));
        b.append(&gtk::Label::new(Some(tr("a7.back"))));
        let b = gtk::Button::builder().child(&b).halign(gtk::Align::Start).build();
        b.add_css_class("k-quiet");
        b.add_css_class("ap-back");
        let u = Rc::downgrade(self);
        b.connect_clicked(move |_| later(&u, |u| u.leave()));
        b
    }

    /// From a section to the first view, the focus on that section.
    fn leave(self: &Rc<Self>) {
        let was = self.view.get();
        self.field.set_text("");
        self.show(View::Front);
        if let View::Section(i) = was {
            arrive_at(&self.page.root, SECTIONS[i].0);
        }
    }

    // ------------------------------------------------------------------------ the first view

    fn say(&self) {
        let d = if offline() {
            tr("a7.offline").to_string()
        } else if self.missing(BASICS).is_empty() && self.wishes.is_empty() {
            tr("a7.all_here").to_string()
        } else {
            trf("a7.get_d", &[&self.ctx.cat.apps.len()])
        };
        self.head.say(tr("a7.get_t"), &d);
    }

    fn front(self: &Rc<Self>) {
        let new = self.new_pc();
        let left = self.missing(BASICS);
        self.say();
        if new {
            self.page.wide(&self.sets());
        } else if !self.wishes.is_empty() {
            self.page.wide(&self.band());
        }
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.append(&heading(tr("a7.sections"), None));
        let s = Shelf::new(13.0, 8.0);
        s.set_columns(13.0, 8.0, Some(5));
        s.set_gaps(0.7, 0.7);
        for i in 0..SECTIONS.len() {
            s.put(&self.door(i));
        }
        b.append(&s);
        self.page.wide(&b);

        if !left.is_empty() {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let all = (left.len() > OFTEN).then(|| {
                let all = quiet_button(&trn("a7.all_n", left.len(), &[]));
                let u = Rc::downgrade(self);
                all.connect_clicked(move |_| later(&u, |u| u.show(View::Basics)));
                all.upcast::<gtk::Widget>()
            });
            b.append(&heading(tr("a7.often"), all.as_ref()));
            b.append(&self.list(left.iter().take(OFTEN).filter_map(|id| self.ctx.cat.app(id))));
            self.page.wide(&b);
        }
        if new && !self.wishes.is_empty() {
            self.page.wide(&self.band());
        }
        self.ways();
    }

    fn ways(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        self.page.last(&links(tr("a7.also"), &[link_row(&st, Sign::None, tr("a7.to_windows"), "", To::Page("windows", None)), link_row(&st, Sign::None, tr("a7.to_updates"), "", To::Page("updates", None))]));
    }

    fn door(self: &Rc<Self>, i: usize) -> gtk::Button {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let t = gtk::Image::from_icon_name(&format!("studio-{}-symbolic", SECTIONS[i].1));
        t.add_css_class("ap-door-sign");
        b.append(&t);
        let l = label(section_name(i), &["ap-door-name"]);
        l.set_valign(gtk::Align::Center);
        l.set_hexpand(true);
        b.append(&l);
        let b = gtk::Button::builder().child(&b).build();
        b.add_css_class("ap-door");
        b.set_widget_name(&at_name(SECTIONS[i].0));
        let u = Rc::downgrade(self);
        b.connect_clicked(move |_| later(&u, move |u| u.show(View::Section(i))));
        b
    }

    /// What one could do and cannot yet: a drawing, the wish, the app that grants it.
    fn band(self: &Rc<Self>) -> gtk::Box {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.append(&heading(tr("a7.wishes"), None));
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line.add_css_class("ap-wishes");
        line.set_homogeneous(true);
        let cards: Vec<gtk::Widget> = (0..CARDS).map(|i| self.wishes.get(i).and_then(|w| self.wish(w)).unwrap_or_else(|| gtk::Box::new(gtk::Orientation::Vertical, 0).upcast())).collect();
        for c in &cards {
            line.append(c);
        }
        // (a small window has room for two)
        let third = cards.last().map(|c| c.downgrade());
        theme::follow(&line, move |w| {
            if let Some(c) = third.as_ref().and_then(|c| c.upgrade()) {
                c.set_visible(w != Width::Small);
            }
        });
        b.append(&line);
        b
    }

    fn wish(self: &Rc<Self>, w: &Wish) -> Option<gtk::Widget> {
        let (a, art) = (self.ctx.cat.app(&w.app)?, crate::wishes::pic(&w.app)?);
        let name = title(a);
        let over = gtk::Overlay::new();
        over.add_css_class("ap-wish");
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        art.add_css_class("ap-art");
        art.set_accessible_role(gtk::AccessibleRole::Presentation);
        v.append(&art);
        let say = label(w.say.get(lang()), &["ap-say"]);
        say.set_vexpand(true);
        say.set_valign(gtk::Align::Start);
        v.append(&say);
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        foot.add_css_class("ap-wish-foot");
        let who = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        who.append(&pic(&self.ctx, a));
        let l = label(&name, &["ap-who"]);
        l.set_valign(gtk::Align::Center);
        who.append(&l);
        let face = gtk::Button::builder().child(&who).hexpand(true).halign(gtk::Align::Start).valign(gtk::Align::Center).build();
        face.add_css_class("k-face");
        face.update_property(&[gtk::accessible::Property::Label(&format!("{name}: {}", w.say.get(lang())))]);
        let (u, id) = (Rc::downgrade(self), a.id.clone());
        face.connect_clicked(move |_| tell(&u, &id, None));
        foot.append(&face);
        foot.append(&self.ends.end(a, &name));
        v.append(&foot);
        over.set_child(Some(&v));
        let x = gtk::Button::builder().child(&Glyph::new("win-close", 16)).halign(gtk::Align::End).valign(gtk::Align::Start).tooltip_text(tr("a7.not_me")).build();
        x.add_css_class("ap-away");
        x.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("a7.not_me"), w.say.get(lang())))]);
        let (u, id, o) = (Rc::downgrade(self), w.app.clone(), over.downgrade());
        x.connect_clicked(move |_| {
            let Some(st) = u.upgrade().and_then(|u| u.st.upgrade()) else { return };
            {
                let mut s = st.settings.borrow_mut();
                if !s.wishes_away.contains(&id) {
                    s.wishes_away.push(id.clone());
                }
                s.save();
            }
            // (its place stays empty: another card there would be pressed by mistake)
            if let Some(o) = o.upgrade() {
                o.set_opacity(0.0);
                o.set_sensitive(false);
                o.update_state(&[gtk::accessible::State::Hidden(true)]);
            }
        });
        over.add_overlay(&x);
        Some(over.upcast())
    }

    /// Ready sets, for a PC that has little yet: some of the apps in each, and how many it lacks.
    fn sets(self: &Rc<Self>) -> gtk::Box {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.append(&heading(tr("a7.new_pc"), None));
        b.append(&label(tr("a7.new_pc_d"), &["ap-note"]));
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line.add_css_class("ap-wishes");
        line.set_homogeneous(true);
        let base = self.missing(BASICS);
        for id in [BASICS, "gamer", "creator"] {
            let Some(p) = self.ctx.cat.preset(id) else { continue };
            let left = self.missing(id);
            if left.is_empty() {
                continue;
            }
            let name = try_tr(&format!("preset.{id}")).unwrap_or(p.name_in(lang()));
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let strip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            strip.add_css_class("ap-strip");
            // (its own ones, not those every set has; apps with a picture people know)
            let own: Vec<&App> = left.iter().filter(|a| id == BASICS || !base.contains(a)).filter_map(|a| self.ctx.cat.app(a)).filter(|a| a.role.is_some() || id != BASICS).filter(|a| widgets::resolve_app_icon(a).is_some()).take(5).collect();
            own.iter().for_each(|a| strip.append(&pic(&self.ctx, a)));
            v.append(&strip);
            v.append(&label(name, &["ap-say"]));
            let d = label(try_tr(&format!("a7.set_{id}")).unwrap_or(p.description_in(lang())), &["ap-note"]);
            d.set_vexpand(true);
            d.set_valign(gtk::Align::Start);
            v.append(&d);
            v.append(&label(&trn("a7.lack", left.len(), &[]), &["ap-who"]));
            let c = gtk::Button::builder().child(&v).build();
            c.add_css_class("ap-set");
            c.update_property(&[gtk::accessible::Property::Label(&format!("{name}. {}", trn("a7.lack", left.len(), &[])))]);
            let (u, name) = (Rc::downgrade(self), name.to_string());
            c.connect_clicked(move |_| {
                if let Some(u) = u.upgrade() {
                    u.set_window(&name, &left);
                }
            });
            line.append(&c);
        }
        b.append(&line);
        b
    }

    /// What is in a set: every app with its tick, all ticked.
    fn set_window(self: &Rc<Self>, name: &str, left: &[String]) {
        let Some(st) = self.st.upgrade() else { return };
        let d = adw::Dialog::builder().title(name).content_width(theme::rem(36.0)).content_height(theme::rem(38.0)).build();
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("ap-about");
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let t = label(name, &["about-title"]);
        t.set_accessible_role(gtk::AccessibleRole::Heading);
        t.set_hexpand(true);
        top.append(&t);
        top.append(&widgets::close_button(&d));
        b.append(&top);
        b.append(&label(tr("a7.set_pick"), &["ap-note"]));
        let on: Rc<RefCell<std::collections::BTreeSet<String>>> = Rc::new(RefCell::new(left.iter().cloned().collect()));
        let go = main_button(&trn("a7.choose_n", left.len(), &[]));
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for a in left.iter().filter_map(|id| self.ctx.cat.app(id)) {
            let r = tick_row(Sign::Pic(pic(&self.ctx, a)), &title(a), super::what(a), Stand::Chosen);
            r.words("", "", "");
            let (on, go, id) = (on.clone(), go.downgrade(), a.id.clone());
            r.on_choose(move |yes| {
                let mut on = on.borrow_mut();
                if yes { on.insert(id.clone()) } else { on.remove(&id) };
                if let Some(go) = go.upgrade() {
                    go.set_label(&trn("a7.choose_n", on.len(), &[]));
                    go.set_sensitive(!on.is_empty());
                }
            });
            body.append(&r.row);
        }
        b.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&body).build());
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        foot.add_css_class("ap-foot");
        let gap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        gap.set_hexpand(true);
        foot.append(&gap);
        foot.append(&go);
        b.append(&foot);
        let (u, w) = (Rc::downgrade(self), d.downgrade());
        go.connect_clicked(move |_| {
            if let Some(d) = w.upgrade() {
                d.close();
            }
            if let Some(u) = u.upgrade() {
                u.ends.choose(&on.borrow().iter().cloned().collect::<Vec<_>>(), true);
            }
        });
        d.set_child(Some(&b));
        d.set_focus(Some(&go));
        d.present(Some(&st.host));
    }

    // ------------------------------------------------------------------------ inside a section

    fn basics(self: &Rc<Self>) {
        let left = self.missing(BASICS);
        self.head.say(tr("a7.often"), &trn("a7.lack", left.len(), &[]));
        self.page.wide(&self.back());
        self.page.wide(&self.list(left.iter().filter_map(|id| self.ctx.cat.app(id))));
    }

    fn section(self: &Rc<Self>, i: usize) {
        let cats = SECTIONS[i].2;
        let cat = &self.ctx.cat;
        let of = |c: &str| -> (Vec<&App>, Vec<&App>) { cat.apps.iter().filter(|a| a.category == c).partition(|a| !a.extra) };
        let all = cat.apps.iter().filter(|a| cats.contains(&a.category.as_str()));
        let here = all.clone().filter(|a| self.ctx.installed.contains_key(&a.id)).count();
        let n = trn("tiles.apps", all.count(), &[]);
        self.head.say(section_name(i), &if here > 0 { format!("{n} · {}", trn("sh.here_n", here, &[])) } else { n });
        self.page.wide(&self.back());
        for c in cats {
            let (mut main, more) = of(c);
            main.sort_by_key(|a| !picked(&self.ctx, a));
            if main.is_empty() && more.is_empty() {
                continue;
            }
            let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
            b.set_widget_name(&at_name(c));
            let parts: Vec<_> = cat.parts_of(c).collect();
            if parts.is_empty() {
                let name = widgets::cat_name(c, cat.categories.iter().find(|x| x.id == *c).map_or("", |x| x.name_in(lang())));
                if cats.len() > 1 && !name.eq_ignore_ascii_case(section_name(i)) {
                    b.append(&heading(&name, None));
                }
                let s = self.list(main.iter().copied());
                b.append(&s);
                if !more.is_empty() {
                    b.append(&self.more(&s, more.iter().map(|a| a.id.clone()).collect()));
                }
            }
            for p in parts {
                b.append(&heading(p.name_in(lang()), None));
                let s = self.list(main.iter().copied().filter(|a| a.part == p.id));
                for (l, a) in cat.launchers.iter().filter(|l| l.part == p.id).filter_map(|l| Some((l, cat.app(&l.through)?))) {
                    s.put(&self.row(a, Some(l)));
                }
                more.iter().filter(|a| a.part == p.id).for_each(|a| s.put(&self.row(a, None)));
                b.append(&s);
                if !p.note.is_empty() {
                    let line = gtk::Box::new(gtk::Orientation::Vertical, 0);
                    line.append(&label(p.note_in(lang()), &["ap-note"]));
                    if !p.see.is_empty() {
                        let why = quiet_button(tr("sh.why"));
                        why.set_halign(gtk::Align::Start);
                        let (w, at) = (self.st.clone(), p.see.clone());
                        why.connect_clicked(move |_| {
                            if let Some(st) = w.upgrade() {
                                st.go_at("windows", Some(at.clone()));
                            }
                        });
                        line.append(&why);
                    }
                    b.append(&line);
                }
            }
            self.page.wide(&b);
        }
    }

    /// The further choices of a category, below the first ones.
    fn more(self: &Rc<Self>, s: &Shelf, ids: Vec<String>) -> gtk::Button {
        let b = quiet_button(&trn("sh.more", ids.len(), &[]));
        b.set_halign(gtk::Align::Start);
        b.add_css_class("ap-more");
        let (u, s) = (Rc::downgrade(self), s.downgrade());
        b.connect_clicked(move |b| {
            let (Some(u), Some(s)) = (u.upgrade(), s.upgrade()) else { return };
            let rows: Vec<gtk::Widget> = ids.iter().filter_map(|id| u.ctx.cat.app(id)).map(|a| u.row(a, None)).collect();
            rows.iter().for_each(|r| s.put(r));
            b.set_visible(false);
            // on from where one was
            if let Some(r) = rows.first() {
                crate::tab::step(r.upcast_ref(), gtk::DirectionType::TabForward);
            }
        });
        b
    }

    // ------------------------------------------------------------------------ what was typed

    fn typed(self: &Rc<Self>) {
        let q = self.field.text().trim().to_string();
        if q.is_empty() {
            if self.found.get() {
                self.show(self.view.get());
            }
            return;
        }
        self.found.set(true);
        self.page.clear();
        self.page.root.vadjustment().set_value(0.0);
        let cat = &self.ctx.cat;
        let hits = crate::find::fitting(&q, &self.words);
        // what one used on Windows, by its name
        let win = called(&self.known, &q).and_then(|i| self.guide.as_ref()?.programs.get(i)).map(|p| (p, p.apps.iter().filter_map(|a| cat.app(a)).collect::<Vec<_>>())).filter(|(p, apps)| !apps.is_empty() && !apps.iter().any(|a| a.name.eq_ignore_ascii_case(&p.name)));
        if let Some((p, apps)) = &win {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
            b.append(&heading(&trf("a7.instead", &[&p.name_in(lang())]), None));
            b.append(&self.list(apps.iter().copied()));
            self.page.wide(&b);
        }
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let s = grid(27.0, 21.0);
        let mut n = 0;
        for i in hits {
            let (a, by) = match cat.apps.get(i) {
                Some(a) => (a, None),
                None => {
                    let l = &cat.launchers[i - cat.apps.len()];
                    let Some(a) = cat.app(&l.through) else { continue };
                    (a, Some(l))
                }
            };
            if by.is_none() && win.as_ref().is_some_and(|w| w.1.iter().any(|x| x.id == a.id)) || n == MOST {
                continue;
            }
            n += 1;
            s.put(&self.row(a, by));
        }
        if n > 0 {
            if win.is_some() {
                b.append(&heading(tr("a7.others"), None));
            }
            b.append(&s);
            self.page.wide(&b);
        }
        if n == 0 && win.is_none() {
            let (w, q2) = (self.st.clone(), q.clone());
            self.page.wide(&void(Void::NotHere, &trf("a7.nothing", &[&q]), tr("a7.nothing_d"), Some((tr("wn.none_go"), Box::new(move || {
                if let Some(st) = w.upgrade() {
                    crate::find::open_with(&st, &q2);
                }
            })))));
        }
        self.head.say(tr("a7.get_t"), &if n == 0 && win.is_none() { String::new() } else { trf("a7.found", &[&q]) });
    }
}

/// After the press that asked for it: the button goes with what is replaced.
fn later(u: &Weak<Ui>, f: impl FnOnce(&Rc<Ui>) + 'static) {
    let u = u.clone();
    gtk::glib::idle_add_local_once(move || {
        if let Some(u) = u.upgrade() {
            f(&u);
        }
    });
}

/// Open what there is to know about a row's app, or about the launcher it stands for.
fn tell(u: &Weak<Ui>, id: &str, by: Option<&str>) {
    let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) else { return };
    if let Some(a) = u.ctx.cat.app(id) {
        about::open(&st, &u.ends, a, by.and_then(|l| u.ctx.cat.launcher(l)));
    }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let at = st.take_at();
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let ends = Ends::new(st, ctx);
        let head = status(st);
        let page = page(st, &head);
        let field = gtk::SearchEntry::builder().placeholder_text(tr("a7.field")).build();
        field.add_css_class("ap-field");
        field.update_property(&[gtk::accessible::Property::Label(tr("a7.field"))]);
        head.root.append(&field);
        let away = st.settings.borrow().wishes_away.clone();
        let week = crate::suggest::today() / 7;
        let wishes = of_the_week(&wishes::load().unwrap_or_default(), week, |id| away.iter().any(|a| a == id) || ctx.installed.contains_key(id));
        let guide = Guide::load().ok();
        let mut words: Vec<(String, String)> = ctx.cat.apps.iter().map(|a| words(ctx, a)).collect();
        let names = guide.as_ref().map(known).unwrap_or_default();
        by_guide(&ctx.cat, guide.as_ref(), &mut words);
        words.extend(ctx.cat.launchers.iter().map(|l| (l.name.clone(), l.tags.join(" "))));
        let ui = Rc::new(Ui { st: Rc::downgrade(st), ctx: ctx.clone(), ends, head, page, field, known: names, guide, words, view: Cell::new(View::Front), found: Cell::new(false), wishes, net: RefCell::default() });
        holder.append(&ui.page.widget());
        st.search.replace(Some(ui.field.clone()));
        let u = Rc::downgrade(&ui);
        ui.field.connect_search_changed(move |_| {
            if let Some(u) = u.upgrade() {
                u.typed();
            }
        });
        ui.field.connect_stop_search(|e| e.set_text(""));
        let u = Rc::downgrade(&ui);
        st.on_up(move || match u.upgrade() {
            Some(u) if !u.field.text().is_empty() || u.view.get() != View::Front => {
                u.leave();
                true
            }
            _ => false,
        });
        // (the line follows when the network comes or goes)
        let u = Rc::downgrade(&ui);
        let hear = gtk::gio::NetworkMonitor::default().connect_network_changed(move |_, _| {
            if let Some(u) = u.upgrade().filter(|u| u.view.get() == View::Front && !u.found.get()) {
                u.say();
            }
        });
        ui.net.replace(Some(hear));
        let e = Rc::downgrade(&ui.ends);
        st.waits(move || {
            if let Some(e) = e.upgrade() {
                e.sync();
            }
        });
        // where it was opened: a section, a category, an app by its id or name, a launcher, one of
        // the browser's settings; else where one was
        let last = st.waiting.borrow().apps_tab.clone();
        let want = at.clone().or(last).unwrap_or_default();
        let brave = about::BRAVE_SETTINGS.contains(&want.as_str());
        let by = ctx.cat.launcher(&want);
        let app = by.and_then(|l| ctx.cat.app(&l.through)).or_else(|| ctx.cat.apps.iter().find(|a| a.id == want || a.name == want || brave && a.id == about::BRAVE));
        let section = app.map(|a| section_of(&a.category)).or_else(|| SECTIONS.iter().position(|s| s.0 == want || s.2.contains(&want.as_str())));
        ui.show(section.map_or(View::Front, View::Section));
        if let Some(a) = app {
            let row = by.map_or(&a.id, |l| &l.id).clone();
            if a.extra && !arrive_at(&ui.page.root, &row) {
                open_all(ui.page.root.upcast_ref());
            }
            arrive_at(&ui.page.root, &row);
            if brave {
                about::open(st, &ui.ends, a, None);
            }
        } else if section.is_some_and(|i| SECTIONS[i].2[1..].contains(&want.as_str())) {
            // (the first category of a section stands on top anyway)
            arrive_at(&ui.page.root, &want);
        }
        // (pictures: ANDALUS_CENTER_TYPED is typed, ANDALUS_CENTER_DETAILS=<app> is opened)
        if let Ok(q) = std::env::var("ANDALUS_CENTER_TYPED") {
            ui.field.set_text(&q);
            ui.typed();
        }
        if let Ok(id) = std::env::var("ANDALUS_CENTER_DETAILS") {
            let l = ctx.cat.launcher(&id);
            if let Some(a) = l.and_then(|l| ctx.cat.app(&l.through)).or_else(|| ctx.cat.app(&id)) {
                about::open(st, &ui.ends, a, l);
            }
        }
        st.show_waiting();
        st.keep(ui);
    });
    holder.upcast()
}

/// Every "Show more" below `w` is pressed: what is looked for may be among it.
fn open_all(w: &gtk::Widget) {
    let mut c = w.first_child();
    while let Some(x) = c {
        c = x.next_sibling();
        match x.downcast_ref::<gtk::Button>().filter(|b| b.has_css_class("ap-more")) {
            Some(b) => b.emit_clicked(),
            None => open_all(&x),
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        if let Some(n) = self.net.take() {
            gtk::gio::NetworkMonitor::default().disconnect(n);
        }
        // the page is gone: the icon lookups it needed are made again when asked
        widgets::release_icon_lookups();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_is_in_one_section() {
        let cat = Catalog::load().unwrap();
        for c in &cat.categories {
            assert_eq!(SECTIONS.iter().filter(|s| s.2.contains(&c.id.as_str())).count(), 1, "{}", c.id);
        }
        for (i, s) in SECTIONS.iter().enumerate() {
            assert_ne!(section_name(i), s.0, "{} has no name", s.0);
        }
    }

    #[test]
    fn three_wishes_that_are_not_here_and_were_not_put_away() {
        let all = wishes::load().unwrap();
        let none = |_: &str| false;
        for week in 0..30 {
            let v = of_the_week(&all, week, none);
            assert_eq!(v.len(), CARDS);
            assert!(v[0].ground != v[1].ground && v[1].ground != v[2].ground && v[0].ground != v[2].ground);
            let gone = v[1].app.clone();
            assert!(of_the_week(&all, week, |a| a == gone).iter().all(|w| w.app != gone));
        }
        assert_ne!(of_the_week(&all, 1, none)[0].app, of_the_week(&all, 2, none)[0].app);
        assert!(of_the_week(&all, 3, |_| true).is_empty());
        assert_eq!(of_the_week(&all, 3, |a| a != all[4].app).len(), 1);
    }

    #[test]
    fn an_app_is_found_by_what_it_does_and_by_its_name_on_windows() {
        let ctx = crate::engine::bare(&[]);
        let mut w: Vec<_> = ctx.cat.apps.iter().map(|a| words(&ctx, a)).collect();
        let g = Guide::load().unwrap();
        let known = known(&g);
        by_guide(&ctx.cat, Some(&g), &mut w);
        let first = |q: &str| crate::find::fitting(q, &w).into_iter().take(8).map(|i| ctx.cat.apps[i].id.as_str()).collect::<Vec<_>>();
        assert_eq!(first("vlc").first(), Some(&"vlc"));
        assert!(first("تعديل الصور").iter().any(|a| ["gimp", "krita", "photopea", "gwenview"].contains(a)), "{:?}", first("تعديل الصور"));
        assert!(first("remote desktop").contains(&"rustdesk"));
        // a name in Arabic letters finds the program, a job finds none
        for (q, id) in [("فوتوشوب", "photoshop"), ("photoshop", "photoshop"), ("adobe photosh", "photoshop"), ("outlook", "outlook")] {
            assert_eq!(called(&known, q).map(|i| g.programs[i].id.as_str()), Some(id), "{q}");
        }
        for q in ["video", "صور", "x", ""] {
            assert_eq!(called(&known, q).map(|i| g.programs[i].id.as_str()), None, "{q}");
        }
    }
}
