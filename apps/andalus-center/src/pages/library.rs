//! Games → "Will my game run?": the person's Steam library, read on this PC, and any game by its
//! name, each with an answer, its reason, its source and its date. What is known about anti-cheat
//! comes from AreWeAntiCheatYet's table, downloaded only when the person presses the button that
//! says so and compared here. ProtonDB is only a link. Steam's files are never changed.
use super::home::{heading, room, short};
use crate::court::{Areas, Plan, Track, GAP};
use crate::engine::{self, Level};
use crate::glyph::Glyph;
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::shelf::Head;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::anticheat::{self, Entry, Fail, Status, Table, Verdict, Way};
use andalus_core::steamlib::{self, Library};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// So many games of the table that are not in the library, when a name is typed.
const OTHERS: usize = 30;
/// The table's.
const SIZE: &str = "0.5 MB";
const CREDIT: &str = "AreWeAntiCheatYet, © 2021 Starz0r, Curve";

/// c: the games, t: where the answers are from. (The columns of the launch line's page: the tabs
/// stay where they are.)
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Fr(1.0), Auto], map: &[&["c"], &["t"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(22.0)], rows: &[Fr(1.0)], map: &[&["c", "t"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(26.0)], rows: &[Fr(1.0)], map: &[&["c", "t"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide | Width::Widest => &W,
    }
}

/// One line of the list.
#[derive(Debug, Clone)]
struct Line {
    name: String,
    steam: Option<u32>,
    /// in the library (else only in the table)
    mine: bool,
    tried: bool,
    entry: Option<Entry>,
    verdict: Verdict,
}

fn now() -> i64 {
    glib::real_time() / 1_000_000
}

/// First what one has to know, then what runs, then what nobody has written about.
fn rank(v: Verdict) -> u8 {
    match v {
        Verdict::Setting(_) => 0,
        Verdict::NotOnline => 1,
        Verdict::Works => 2,
        Verdict::Unknown => 3,
    }
}

/// The library with its answers, in the order of the list.
fn mine(lib: &Library, t: Option<&Table>) -> Vec<Line> {
    let mut v: Vec<(String, Line)> = lib
        .games
        .iter()
        .map(|g| {
            let entry = t.and_then(|t| t.steam(g.id, &g.name)).cloned();
            let verdict = anticheat::judge(&g.name, entry.as_ref());
            (g.name.to_lowercase(), Line { name: g.name.clone(), steam: Some(g.id), mine: true, tried: g.tried, entry, verdict })
        })
        .collect();
    v.sort_by(|a, b| (rank(a.1.verdict), &a.0).cmp(&(rank(b.1.verdict), &b.0)));
    v.into_iter().map(|x| x.1).collect()
}

/// What the typed name finds: in the library, then in the table.
fn found(q: &str, mine: &[Line], t: Option<&Table>) -> Vec<Line> {
    let p = anticheat::plain(q);
    if p.is_empty() {
        return mine.to_vec();
    }
    let mut v: Vec<Line> = mine.iter().filter(|l| anticheat::plain(&l.name).contains(&p)).cloned().collect();
    v.sort_by_key(|l| !anticheat::plain(&l.name).starts_with(&p));
    let had: std::collections::HashSet<String> = mine.iter().filter_map(|l| l.entry.as_ref()).map(|e| e.name.clone()).collect();
    for e in t.map(|t| t.search(q, OTHERS + had.len())).unwrap_or_default().into_iter().filter(|e| !had.contains(&e.name)).take(OTHERS) {
        v.push(Line { name: e.name.clone(), steam: e.steam, mine: false, tried: false, entry: Some(e.clone()), verdict: anticheat::judge(&e.name, Some(e)) });
    }
    // (our own guide answers for this one without a table)
    if "fortnite".starts_with(&p) && p.len() > 2 && !v.iter().any(|l| anticheat::has_guide(&l.name)) {
        v.insert(0, Line { name: "Fortnite".into(), steam: None, mine: false, tried: false, entry: None, verdict: anticheat::judge("Fortnite", None) });
    }
    v
}

/// The answer. With the table here, a game that is not in it has no anti-cheat anyone knows of:
/// that is more than "not known".
fn word(l: &Line, table: bool) -> (&'static str, Level) {
    match l.verdict {
        Verdict::Unknown if table && l.entry.is_none() => (tr("gl.clear"), Level::Info),
        Verdict::Works => (tr("gl.works"), Level::Ok),
        Verdict::Setting(_) => (tr("gl.setting"), Level::Warn),
        Verdict::NotOnline => (tr("gl.offline"), Level::Fail),
        Verdict::Unknown => (tr("gl.unknown"), Level::Info),
    }
}

/// Why, in one line.
fn reason(l: &Line, table: bool) -> &'static str {
    let status = l.entry.as_ref().map(|e| e.status);
    tr(match (l.verdict, status) {
        (Verdict::Works, Some(Status::Supported)) => "gl.s_works",
        (Verdict::Works, _) => "gl.s_runs",
        (Verdict::Setting(Way::Guide), _) => "gl.s_guide",
        (Verdict::Setting(Way::Proton), _) => "gl.s_proton",
        (Verdict::Setting(Way::Line), _) => "gl.s_line",
        (Verdict::Setting(Way::Remark), _) => "gl.s_remark",
        (Verdict::NotOnline, Some(Status::Denied)) => "gl.s_denied",
        (Verdict::NotOnline, Some(Status::Planned)) => "gl.s_planned",
        (Verdict::NotOnline, _) => "gl.s_broken",
        (Verdict::Unknown, Some(_)) => "gl.s_other",
        (Verdict::Unknown, None) if table => "gl.s_unknown",
        (Verdict::Unknown, None) => "gl.s_notable",
    })
}

fn under(l: &Line, table: bool) -> String {
    let mut v = vec![reason(l, table)];
    if !l.mine {
        v.push(tr("gl.not_mine"));
    } else if l.tried {
        v.push(tr("gl.tried"));
    }
    v.join(" · ")
}

/// ProtonDB's page for a game, or its search. Opened in the browser when the button is pressed.
fn protondb(steam: Option<u32>, name: &str) -> String {
    match steam {
        Some(id) => format!("https://www.protondb.com/app/{id}"),
        None => format!("https://www.protondb.com/search?q={}", glib::Uri::escape_string(name, None, false)),
    }
}

fn fail_text(f: &Fail) -> &'static str {
    tr(match f {
        Fail::NoCurl => "gl.f_curl",
        Fail::Offline => "gl.f_offline",
        Fail::Server(_) => "gl.f_server",
        Fail::Strange => "gl.f_strange",
        Fail::Disk(_) => "gl.f_disk",
    })
}

/// What a button of a game's window does.
type Do = Box<dyn Fn(&Rc<Studio>)>;

struct Ui {
    st: std::rc::Weak<Studio>,
    lib: RefCell<Library>,
    table: RefCell<Option<Table>>,
    mine: RefCell<Vec<Line>>,
    model: gio::ListStore,
    entry: gtk::SearchEntry,
    list: gtk::ScrolledWindow,
    /// in place of the list, when there is nothing in it
    empty: gtk::Box,
    sum: gtk::Label,
    source: gtk::Box,
    /// the tab with the launch line
    to_line: Rc<dyn Fn()>,
    loading: Cell<bool>,
    /// the library and the kept table have been read
    read: Cell<bool>,
    fail: RefCell<Option<Fail>>,
}

impl Ui {
    fn answer(&self) {
        self.mine.replace(mine(&self.lib.borrow(), self.table.borrow().as_ref()));
        self.fill();
        self.say_source();
    }

    fn fill(&self) {
        let q = self.entry.text();
        let v = found(&q, &self.mine.borrow(), self.table.borrow().as_ref());
        let objs: Vec<glib::BoxedAnyObject> = v.into_iter().map(glib::BoxedAnyObject::new).collect();
        self.model.splice(0, self.model.n_items(), &objs);
        self.list.vadjustment().set_value(0.0);
        self.list.set_visible(!objs.is_empty());
        self.empty.set_visible(objs.is_empty());
        let lib = self.lib.borrow();
        let mut sum = vec![];
        if !lib.games.is_empty() {
            sum.push(trn("gl.n", lib.games.len(), &[]));
        }
        if lib.broken > 0 {
            sum.push(trn("gl.broken", lib.broken, &[]));
        }
        if lib.away > 0 {
            sum.push(trn("gl.away", lib.away, &[]));
        }
        self.sum.set_label(&sum.join(" · "));
        self.sum.set_visible(!sum.is_empty());
        if objs.is_empty() {
            widgets::clear(&self.empty);
            let typed = !q.trim().is_empty();
            let (t, d) = match (typed, lib.steam, self.table.borrow().is_some()) {
                (true, _, true) => ("gl.no_match", "gl.no_match_d"),
                (true, _, false) => ("gl.no_match", "gl.no_match_nt"),
                (_, false, _) => ("gl.no_steam", "gl.no_steam_d"),
                _ => ("gl.no_games", "gl.no_games_d"),
            };
            self.empty.append(&label(tr(t), &["need-title"]));
            self.empty.append(&label(tr(d), &["need-sub"]));
            if typed {
                let b = self.link(tr("gl.ask_db"), protondb(None, q.trim()));
                b.set_halign(gtk::Align::Start);
                b.add_css_class("room-end");
                self.empty.append(&b);
            }
        }
    }

    /// A button that opens a page in the browser.
    fn link(&self, text: &str, uri: String) -> gtk::Button {
        let b = gtk::Button::with_label(text);
        b.add_css_class("ledge");
        b.set_tooltip_text(Some(&uri));
        let w = self.st.clone();
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                super::eac::open_uri(&st, &uri);
            }
        });
        b
    }

    /// The room that says where the answers are from.
    fn say_source(self: &Ui) {
        let r = &self.source;
        r.set_visible(self.read.get());
        if !self.read.get() {
            return;
        }
        // (its button is made anew: the keyboard stays on it)
        let there = r.focus_child().is_some();
        widgets::clear(r);
        r.append(&heading(tr("gl.table")));
        let table = self.table.borrow();
        let text = match table.as_ref() {
            None => tr("gl.table_d").to_string(),
            Some(t) => format!("{} · {}", trf("gl.date", &[&widgets::date(&t.fetched.to_string())]), trn("gl.in_table", t.len(), &[])),
        };
        r.append(&label(&text, &["basket-sub"]));
        if let Some(f) = self.fail.borrow().as_ref() {
            let kept = if table.is_some() { tr("gl.f_kept") } else { "" };
            let l = label(format!("{} {kept}", fail_text(f)).trim(), &["about-care"]);
            if let Fail::Server(m) | Fail::Disk(m) = f {
                l.set_tooltip_text(Some(m));
            }
            l.set_accessible_role(gtk::AccessibleRole::Alert);
            r.append(&l);
        } else if table.as_ref().is_some_and(|t| t.is_old(now())) {
            r.append(&label(tr("gl.old"), &["about-care"]));
        }
        let get = gtk::Button::with_label(&match (self.loading.get(), table.is_some()) {
            (true, _) => tr("gl.getting").to_string(),
            (_, true) => trf("gl.get_again", &[&ltr(SIZE)]),
            _ => trf("gl.get", &[&ltr(SIZE)]),
        });
        get.add_css_class(if table.is_some() { "ledge" } else { "basket-go" });
        get.set_sensitive(!self.loading.get());
        let w = self.st.clone();
        get.connect_clicked(move |_| {
            if let Some(u) = w.upgrade().and_then(|_| open_now()) {
                glib::idle_add_local_once(move || u.download());
            }
        });
        r.append(&get);
        if there {
            get.grab_focus();
        }
        let notes = [trf("gl.from", &[&ltr(anticheat::HOST)]), trf("gl.credit", &[&ltr(CREDIT)])];
        // (a small window keeps its room for the games, once the table is here)
        if table.is_some() && theme::width() == Width::Small {
            get.set_tooltip_text(Some(&widgets::plain(&notes.join("\n"))));
            get.update_property(&[gtk::accessible::Property::Description(&widgets::plain(&notes.join(" ")))]);
        } else {
            for n in &notes {
                r.append(&label(n, &["basket-note"]));
            }
        }
    }

    /// The person pressed the button that says what is downloaded.
    fn download(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        if self.loading.replace(true) {
            return;
        }
        self.fail.replace(None);
        self.say_source();
        let u = Rc::downgrade(self);
        st.spawn(async move {
            let r = engine::bg(anticheat::download).await;
            let Some(u) = u.upgrade() else { return };
            u.loading.set(false);
            match r {
                Ok(t) => drop(u.table.replace(Some(t))),
                Err(f) => drop(u.fail.replace(Some(f))),
            }
            u.answer();
        });
    }

    /// Everything about one game, and what to do.
    fn details(&self, l: &Line) {
        let Some(st) = self.st.upgrade() else { return };
        let table = self.table.borrow().is_some();
        let d = adw::Dialog::new();
        d.set_content_width(theme::rem(34.0));
        d.set_title(&l.name);
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("about-it");
        let t = label(&l.name, &["about-title"]);
        t.set_accessible_role(gtk::AccessibleRole::Heading);
        b.append(&t);
        let (w, level) = word(l, table);
        let s = widgets::status(w, level);
        s.set_halign(gtk::Align::Start);
        s.add_css_class("gl-status");
        b.append(&s);
        b.append(&label(&format!("{}.", reason(l, table)), &["about-text"]));
        let more = match l.verdict {
            Verdict::Works => None,
            Verdict::Setting(Way::Guide) => Some("gl.d_guide"),
            Verdict::Setting(Way::Proton) => Some("gl.d_proton"),
            Verdict::Setting(Way::Line) => Some("gl.d_line"),
            Verdict::Setting(Way::Remark) => Some("gl.d_remark"),
            Verdict::NotOnline => Some("gl.d_offline"),
            Verdict::Unknown if table => Some("gl.d_unknown"),
            Verdict::Unknown => Some("gl.d_notable"),
        };
        if let Some(k) = more {
            b.append(&label(tr(k), &["basket-sub"]));
        }
        if let Some(e) = &l.entry {
            if !e.notes.is_empty() {
                let h = heading(tr("gl.remark"));
                h.add_css_class("basket-part");
                b.append(&h);
                for n in &e.notes {
                    // (in English, whatever the window's language)
                    let x = widgets::tech(n, &["gl-remark"]);
                    x.set_selectable(true);
                    x.set_xalign(if is_arabic() { 1.0 } else { 0.0 });
                    b.append(&x);
                }
            }
            if !e.anticheats.is_empty() {
                b.append(&label(&trf("gl.anticheat", &[&ltr(&e.anticheats.join(", "))]), &["about-facts"]));
            }
        }
        let source = match &l.entry {
            Some(e) if !e.changed.is_empty() => trf("gl.source", &[&ltr(&e.changed)]),
            Some(_) => tr("gl.source_nodate").into(),
            None if l.verdict == Verdict::Setting(Way::Guide) => tr("gl.source_own").into(),
            None => String::new(),
        };
        if !source.is_empty() {
            b.append(&label(&source, &["basket-note"]));
        }
        let line = adw::WrapBox::new();
        line.add_css_class("about-end");
        line.set_child_spacing(theme::rem(0.7));
        line.set_line_spacing(theme::rem(0.6));
        let act = |text: &str, f: Do| {
            let x = gtk::Button::with_label(text);
            x.add_css_class("basket-go");
            x.add_css_class("gl-do");
            let (w, d) = (self.st.clone(), d.downgrade());
            x.connect_clicked(move |_| {
                if let Some(d) = d.upgrade() {
                    d.close();
                }
                if let Some(st) = w.upgrade() {
                    f(&st);
                }
            });
            x
        };
        match l.verdict {
            Verdict::Setting(Way::Guide) => line.append(&act(tr("gl.go_guide"), Box::new(|st| {
                super::eac::play("eac");
                st.go("eac");
            }))),
            Verdict::Setting(Way::Proton) => line.append(&act(tr("gl.go_proton"), Box::new(|st| st.go_at("center-apps", Some("protonplus".into()))))),
            Verdict::Setting(Way::Line) => {
                let f = self.to_line.clone();
                line.append(&act(tr("gl.go_line"), Box::new(move |_| f())));
            }
            _ => {}
        }
        line.append(&self.link(tr("gl.go_db"), protondb(l.steam, &l.name)));
        if let Some(e) = l.entry.as_ref().filter(|e| !e.slug.is_empty()) {
            line.append(&self.link(tr("gl.go_table"), format!("{}game/{}", anticheat::SITE, e.slug)));
        }
        b.append(&line);
        b.append(&label(tr("gl.links"), &["basket-note"]));
        let close = gtk::Button::with_label(tr("common.close"));
        close.add_css_class("flat");
        close.add_css_class("more-link");
        close.set_halign(gtk::Align::End);
        let d2 = d.downgrade();
        close.connect_clicked(move |_| {
            if let Some(d) = d2.upgrade() {
                d.close();
            }
        });
        b.append(&close);
        d.set_child(Some(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&b).build()));
        d.set_focus(Some(&close));
        d.present(Some(&st.host));
    }
}

thread_local! {
    static OPEN: RefCell<std::rc::Weak<Ui>> = RefCell::default();
}

fn open_now() -> Option<Rc<Ui>> {
    OPEN.with_borrow(|u| u.upgrade())
}

/// A line's widgets, which the list uses again for the games that scroll in.
fn line_widget() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("gl-row");
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.set_hexpand(true);
    v.set_valign(gtk::Align::Center);
    v.append(&short("", "app-name"));
    v.append(&short("", "app-line"));
    b.append(&v);
    let s = widgets::status("", Level::Info);
    b.append(&s);
    b.append(&Glyph::new("chev", 16));
    b
}

fn list(model: &gio::ListStore, table: Rc<dyn Fn() -> bool>) -> gtk::ListView {
    let f = gtk::SignalListItemFactory::new();
    f.connect_setup(|_, i| {
        if let Some(i) = i.downcast_ref::<gtk::ListItem>() {
            i.set_child(Some(&line_widget()));
        }
    });
    f.connect_bind(move |_, i| {
        let Some(i) = i.downcast_ref::<gtk::ListItem>() else { return };
        let (Some(o), Some(b)) = (i.item().and_downcast::<glib::BoxedAnyObject>(), i.child()) else { return };
        let l = o.borrow::<Line>();
        let words = b.first_child();
        let (sub, (w, level)) = (under(&l, table()), word(&l, table()));
        for (x, t) in [(words.as_ref().and_then(|w| w.first_child()), &l.name), (words.as_ref().and_then(|w| w.last_child()), &sub)] {
            if let Some(x) = x.and_downcast::<gtk::Label>() {
                x.set_label(t);
                x.set_tooltip_text(Some(t));
            }
        }
        if let Some(s) = words.and_then(|w| w.next_sibling()).and_downcast::<gtk::Label>() {
            s.set_label(w);
            for (c, on) in [("level-ok", Level::Ok), ("level-warn", Level::Warn), ("level-fail", Level::Fail), ("level-info", Level::Info)] {
                if on == level { s.add_css_class(c) } else { s.remove_css_class(c) }
            }
        }
        i.set_accessible_label(&format!("{}, {w}", l.name));
        i.set_accessible_description(&sub);
    });
    let v = gtk::ListView::new(Some(gtk::NoSelection::new(Some(model.clone()))), Some(f));
    v.set_single_click_activate(true);
    // (Tab goes on past the list, the arrows go through it)
    v.set_tab_behavior(gtk::ListTabBehavior::Item);
    v.add_css_class("gl-list");
    v.update_property(&[gtk::accessible::Property::Label(tr("gl.title"))]);
    v
}

/// The tab's page; `head` has the tabs, `to_line` opens the other one.
pub fn build(st: &Rc<Studio>, head: &Rc<Head>, to_line: Rc<dyn Fn()>) -> gtk::Widget {
    head.say(tr("gl.title"), tr("gl.sub"));
    let page = Areas::new(GAP, plan);
    page.add_css_class("pg");
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.add_css_class("games");
    c.append(&head.root);
    let entry = gtk::SearchEntry::builder().placeholder_text(tr("gl.search")).build();
    entry.add_css_class("page-find");
    entry.update_property(&[gtk::accessible::Property::Label(tr("gl.search"))]);
    head.beside_title(&entry);
    let sum = label("", &["basket-note"]);
    sum.set_visible(false);
    let model = gio::ListStore::new::<glib::BoxedAnyObject>();
    let has_table = Rc::new(|| open_now().is_some_and(|u| u.table.borrow().is_some()));
    let view = list(&model, has_table);
    view.connect_activate(|v, i| {
        let l = v.model().and_then(|m| m.item(i)).and_downcast::<glib::BoxedAnyObject>().map(|o| o.borrow::<Line>().clone());
        if let (Some(u), Some(l)) = (open_now(), l) {
            u.details(&l);
        }
    });
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).min_content_height(theme::rem(9.0)).child(&view).build();
    sc.set_visible(false);
    let empty = gtk::Box::new(gtk::Orientation::Vertical, 0);
    empty.add_css_class("gl-empty");
    empty.set_visible(false);
    let spin = widgets::spinner_box(tr("common.looking"));
    c.append(&spin);
    c.append(&sum);
    c.append(&sc);
    c.append(&empty);
    page.put("c", &c);
    let source = room();
    source.add_css_class("gl-source");
    source.set_valign(gtk::Align::Start);
    page.put("t", &source);
    let ui = Rc::new(Ui {
        st: Rc::downgrade(st),
        lib: RefCell::default(),
        table: RefCell::default(),
        mine: RefCell::default(),
        model,
        entry: entry.clone(),
        list: sc,
        empty,
        sum,
        source,
        to_line,
        loading: Cell::new(false),
        read: Cell::new(false),
        fail: RefCell::default(),
    });
    OPEN.with_borrow_mut(|o| *o = Rc::downgrade(&ui));
    st.keep(ui.clone());
    let u = Rc::downgrade(&ui);
    theme::follow(&ui.source, move |_| {
        if let Some(u) = u.upgrade() {
            u.say_source();
        }
    });
    entry.connect_stop_search(|e| e.set_text(""));
    // Ctrl+F goes here while the tab is open
    let w = Rc::downgrade(st);
    entry.connect_map(move |e| {
        if let Some(st) = w.upgrade() {
            st.search.replace(Some(e.clone()));
        }
    });
    let w = Rc::downgrade(st);
    entry.connect_unmap(move |e| {
        if let Some(st) = w.upgrade().filter(|st| st.search.borrow().as_ref() == Some(e)) {
            st.search.replace(None);
        }
    });
    let u = Rc::downgrade(&ui);
    st.spawn(async move {
        let (lib, table) = engine::bg(|| (steamlib::read_home(&andalus_core::data::home()), Table::kept())).await;
        let Some(u) = u.upgrade() else { return };
        c.remove(&spin);
        u.lib.replace(lib);
        u.table.replace(table);
        u.read.set(true);
        if let Ok(q) = std::env::var("ANDALUS_CENTER_TYPED") {
            u.entry.set_text(&q);
        }
        u.answer();
        let w = Rc::downgrade(&u);
        u.entry.connect_search_changed(move |_| {
            if let Some(u) = w.upgrade() {
                u.fill();
            }
        });
        // (pictures: as if the button, or the first game, was pressed)
        if std::env::var_os("ANDALUS_CENTER_AC_PRESS").is_some() && std::env::var_os("ANDALUS_CENTER_AC_TABLE").is_some() {
            u.download();
        }
        if let Ok(n) = std::env::var("ANDALUS_CENTER_DETAILS") {
            let l = found(&n, &u.mine.borrow(), u.table.borrow().as_ref()).into_iter().next();
            if let Some(l) = l {
                u.details(&l);
            }
        }
    });
    page.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::steamlib::Game;

    fn table() -> Table {
        Table::parse(
            r#"[{"name":"Apex Legends","status":"Denied","storeIds":{"steam":"1172470"}},
                {"name":"War Thunder","status":"Supported","storeIds":{"steam":"236390"}},
                {"name":"War of Rights","status":"Running","storeIds":{"steam":"424030"}},
                {"name":"Fall Guys","status":"Supported","notes":[["Requires Proton GE",""]],"storeIds":{"steam":"1097150"}}]"#
                .as_bytes(),
            0,
            1,
        )
        .unwrap()
    }

    fn lib() -> Library {
        let g = |id, name: &str| Game { id, name: name.into(), ..Default::default() };
        Library { steam: true, games: vec![g(413150, "Stardew Valley"), g(236390, "War Thunder"), g(1172470, "Apex Legends"), g(1097150, "Fall Guys")], ..Default::default() }
    }

    fn names(v: &[Line]) -> Vec<&str> {
        v.iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn what_one_has_to_know_comes_first() {
        let v = mine(&lib(), Some(&table()));
        assert_eq!(names(&v), ["Fall Guys", "Apex Legends", "War Thunder", "Stardew Valley"]);
        assert_eq!(v[0].verdict, Verdict::Setting(Way::Proton));
        // without the table nothing is claimed
        assert!(mine(&lib(), None).iter().all(|l| l.verdict == Verdict::Unknown));
    }

    #[test]
    fn a_name_is_looked_for_in_the_library_then_in_the_table() {
        let t = table();
        let m = mine(&lib(), Some(&t));
        let v = found("war", &m, Some(&t));
        assert_eq!(names(&v), ["War Thunder", "War of Rights"], "no game twice");
        assert!(v[0].mine && !v[1].mine);
        assert_eq!(found("  ", &m, Some(&t)).len(), 4);
        assert!(found("nothing", &m, Some(&t)).is_empty());
        let f = found("fortn", &m, None);
        assert_eq!((names(&f), f[0].verdict), (vec!["Fortnite"], Verdict::Setting(Way::Guide)));
    }

    #[test]
    fn protondb_is_only_an_address() {
        assert_eq!(protondb(Some(620), "Portal 2"), "https://www.protondb.com/app/620");
        assert_eq!(protondb(None, "Tom & Jerry?x=1#"), "https://www.protondb.com/search?q=Tom%20%26%20Jerry%3Fx%3D1%23");
    }
}
