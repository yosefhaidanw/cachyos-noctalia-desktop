//! Games → "Will my game run?": the person's Steam library, read on this PC, and any game by its
//! name, each with an answer, its reason, its source and its date. What is known about anti-cheat
//! comes from AreWeAntiCheatYet's table, downloaded only when the person presses the button that
//! says so and compared here. Steam's files are never changed.
//!
//! Every other game of Steam, the pictures and ProtonDB's medals come from the internet
//! (`andalus_core::gamedb`), only while this page is open and only once the person has turned that on
//! here. The library's own pictures are Steam's, on this PC already.
use super::home::{heading, room, short};
use crate::court::{Areas, Plan, Track, GAP};
use crate::engine::{self, Level};
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::shelf::Head;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::anticheat::{self, Entry, Fail, Status, Table, Verdict, Way};
use andalus_core::gamedb::{self, Hit, Rating, Tier};
use andalus_core::steamlib::{self, Library};
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

/// So many games of the table that are not in the library, when a name is typed.
const OTHERS: usize = 30;
/// So many games that are not on Steam stand before Steam's own: the others after its first page.
const AHEAD: usize = 4;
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
    /// the address of its picture, where the search gave one
    pic: String,
    /// it has a version for Linux (false: none, or not known)
    linux: bool,
}

/// What Steam's store has by the typed name.
#[derive(Debug, Clone, Default)]
struct Hits {
    games: Vec<Hit>,
    total: usize,
    /// so many of its places were asked for
    asked: usize,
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
            (g.name.to_lowercase(), Line { name: g.name.clone(), steam: Some(g.id), mine: true, tried: g.tried, entry, verdict, pic: String::new(), linux: false })
        })
        .collect();
    v.sort_by(|a, b| (rank(a.1.verdict), &a.0).cmp(&(rank(b.1.verdict), &b.0)));
    v.into_iter().map(|x| x.1).collect()
}

/// What the typed name finds: in the library, then in Steam (`hits`, when it was asked), then in the
/// table.
fn found(q: &str, mine: &[Line], t: Option<&Table>, hits: Option<&Hits>) -> Vec<Line> {
    let p = anticheat::plain(q);
    if p.is_empty() {
        return mine.to_vec();
    }
    let mut v: Vec<Line> = mine.iter().filter(|l| anticheat::plain(&l.name).contains(&p)).cloned().collect();
    v.sort_by_key(|l| !anticheat::plain(&l.name).starts_with(&p));
    let had: HashSet<String> = mine.iter().filter_map(|l| l.entry.as_ref()).map(|e| e.name.clone()).collect();
    let of_table = |e: &Entry| Line { name: e.name.clone(), steam: e.steam, mine: false, tried: false, verdict: anticheat::judge(&e.name, Some(e)), entry: Some(e.clone()), pic: String::new(), linux: false };
    let table = t.map(|t| t.search(q, OTHERS + had.len())).unwrap_or_default().into_iter().filter(|e| !had.contains(&e.name));
    match hits {
        None => v.extend(table.take(OTHERS).map(of_table)),
        Some(h) => {
            let ids: HashSet<u32> = h.games.iter().map(|g| g.id).collect();
            let names: HashSet<String> = h.games.iter().map(|g| anticheat::plain(&g.name)).collect();
            // (a game with a number that Steam did not name may be on its next page)
            let whole = h.asked >= h.total;
            let (first, last): (Vec<&Entry>, Vec<&Entry>) = table
                .filter(|e| !names.contains(&anticheat::plain(&e.name)) && e.steam.is_none_or(|i| whole && !ids.contains(&i)))
                .take(OTHERS)
                .partition(|e| e.steam.is_none() && anticheat::plain(&e.name).starts_with(&p));
            // (the shortest name is the nearest to what was typed)
            let mut first = first;
            first.sort_by_key(|e| anticheat::plain(&e.name).chars().count());
            let mut later: Vec<Line> = first.iter().skip(AHEAD).map(|e| of_table(e)).collect();
            v.extend(first.into_iter().take(AHEAD).map(of_table));
            let mut seen: HashSet<u32> = v.iter().filter_map(|l| l.steam).collect();
            for (i, g) in h.games.iter().enumerate() {
                if i == gamedb::PAGE {
                    v.append(&mut later);
                }
                if !seen.insert(g.id) {
                    continue;
                }
                v.push(match mine.iter().find(|l| l.steam == Some(g.id)) {
                    Some(l) => Line { linux: g.linux, ..l.clone() },
                    None => {
                        let entry = t.and_then(|t| t.steam(g.id, &g.name)).cloned();
                        Line { verdict: anticheat::judge(&g.name, entry.as_ref()), entry, name: g.name.clone(), steam: Some(g.id), mine: false, tried: false, pic: g.pic.clone(), linux: g.linux }
                    }
                });
            }
            v.append(&mut later);
            if whole {
                v.extend(last.into_iter().map(of_table));
            }
        }
    }
    // (our own guide answers for this one without a table)
    if "fortnite".starts_with(&p) && p.len() > 2 && !v.iter().any(|l| anticheat::has_guide(&l.name)) {
        v.insert(0, Line { name: "Fortnite".into(), steam: None, mine: false, tried: false, entry: None, verdict: anticheat::judge("Fortnite", None), pic: String::new(), linux: false });
    }
    v
}

/// ProtonDB's medal in a word, its class, and what it means. No medal: the version for Linux, when
/// there is one, else that nobody (or too few) said anything; None: not asked.
fn medal(r: Option<&Rating>, linux: bool) -> Option<(&'static str, &'static str, &'static str)> {
    let t = r.and_then(|r| r.tier);
    Some(match t {
        Some(Tier::Platinum) => (tr("gl.m_platinum"), "platinum", tr("gl.m_platinum_d")),
        Some(Tier::Gold) => (tr("gl.m_gold"), "gold", tr("gl.m_gold_d")),
        Some(Tier::Silver) => (tr("gl.m_silver"), "silver", tr("gl.m_silver_d")),
        Some(Tier::Bronze) => (tr("gl.m_bronze"), "bronze", tr("gl.m_bronze_d")),
        Some(Tier::Borked) => (tr("gl.m_borked"), "borked", tr("gl.m_borked_d")),
        _ if linux => (tr("gl.m_linux"), "linux", tr("gl.m_linux_d")),
        Some(Tier::Pending) => (tr("gl.m_few"), "none", tr("gl.m_few_d")),
        None => {
            r?;
            (tr("gl.m_none"), "none", tr("gl.m_none_d"))
        }
    })
}

const MEDALS: [&str; 7] = ["platinum", "gold", "silver", "bronze", "borked", "linux", "none"];

fn set_medal(l: &gtk::Label, m: Option<(&'static str, &'static str, &'static str)>) {
    for c in MEDALS {
        l.remove_css_class(c);
    }
    if let Some((word, class, means)) = m {
        l.set_label(word);
        l.add_css_class(class);
        l.set_tooltip_text(Some(means));
    }
    l.set_visible(m.is_some());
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
    /// what Steam found, by the typed name (typing back and forth asks once)
    hits: RefCell<HashMap<String, Hits>>,
    /// the name Steam is being asked for
    asking: RefCell<Option<String>>,
    ratings: RefCell<BTreeMap<u32, Rating>>,
    textures: RefCell<HashMap<u32, gdk::Texture>>,
    /// the cards that show a game now, by the list's own item
    cards: RefCell<HashMap<usize, Rc<Card>>>,
    want: RefCell<Want>,
    /// what the internet answered last, when it was no
    net: RefCell<Option<Fail>>,
    entry: gtk::SearchEntry,
    list: gtk::ScrolledWindow,
    /// in place of the list, when there is nothing in it
    empty: gtk::Box,
    sum: gtk::Label,
    source: gtk::Box,
    /// in it: what the internet said, when it was no
    net_note: gtk::Label,
    /// the tab with the launch line
    to_line: Rc<dyn Fn()>,
    loading: Cell<bool>,
    /// the library and the kept table have been read
    read: Cell<bool>,
    fail: RefCell<Option<Fail>>,
}

/// A game's card: its picture, its name, ProtonDB's medal and what is known of its anti-cheat.
struct Card {
    root: gtk::Box,
    letter: gtk::Label,
    pic: gtk::Picture,
    name: gtk::Label,
    medal: gtk::Label,
    state: gtk::Label,
    /// Steam's number of the game it shows
    id: Cell<Option<u32>>,
    linux: Cell<bool>,
}

/// What the cards still need from the internet.
#[derive(Default)]
struct Want {
    ratings: HashSet<u32>,
    pictures: HashMap<u32, String>,
    /// asked in this visit: an answer that did not come is not asked for at every scroll
    asked: HashSet<u32>,
    asked_pictures: HashSet<(u32, String)>,
    timer: bool,
}

/// Decoded pictures that are held (a third of a megabyte each at most).
const HELD: usize = 120;
/// So wide is a picture decoded.
const WIDE: i32 = 340;

fn decoded(p: &std::path::Path) -> Option<gdk::Texture> {
    let pb = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(p, WIDE, -1, true).ok()?;
    Some(gdk::Texture::for_pixbuf(&pb))
}

impl Ui {
    fn answer(self: &Rc<Self>) {
        self.mine.replace(mine(&self.lib.borrow(), self.table.borrow().as_ref()));
        self.fill();
        self.say_source();
    }

    fn online(&self) -> bool {
        self.st.upgrade().is_some_and(|st| st.settings.borrow().games_online)
    }

    /// The person turned the internet on or off here.
    fn set_online(self: &Rc<Self>, on: bool) {
        let Some(st) = self.st.upgrade() else { return };
        if st.settings.borrow().games_online == on {
            return;
        }
        st.settings.borrow_mut().games_online = on;
        st.settings.borrow().save();
        self.net.replace(None);
        self.want.replace(Want::default());
        // (the switch says that the table comes with it)
        if on && self.table.borrow().is_none() {
            self.download();
        }
        self.answer();
    }

    /// The typed name as the search uses it.
    fn typed(&self) -> String {
        self.entry.text().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
    }

    /// The name was typed: what is known at once, then Steam's answer.
    fn look(self: &Rc<Self>) {
        self.fill();
        let q = self.typed();
        if self.online() && !anticheat::plain(&q).is_empty() && !self.hits.borrow().contains_key(&q) {
            self.ask(q);
        }
    }

    /// Ask Steam for the games by this name, or for more of them.
    fn ask(self: &Rc<Self>, q: String) {
        let Some(st) = self.st.upgrade() else { return };
        if self.asking.borrow().as_ref() == Some(&q) {
            return;
        }
        let start = self.hits.borrow().get(&q).map_or(0, |h| h.asked);
        self.asking.replace(Some(q.clone()));
        self.say_sum();
        let u = Rc::downgrade(self);
        st.spawn(async move {
            let name = q.clone();
            let r = engine::bg(move || gamedb::search(&name, start)).await;
            let Some(u) = u.upgrade() else { return };
            if u.asking.borrow().as_ref() == Some(&q) {
                u.asking.replace(None);
            }
            match r {
                Ok(f) => {
                    u.net.replace(None);
                    let mut all = u.hits.borrow_mut();
                    let h = all.entry(q.clone()).or_default();
                    h.asked = start + gamedb::PAGE;
                    h.total = f.total;
                    h.games.extend(f.games);
                }
                Err(e) => drop(u.net.replace(Some(e))),
            }
            if u.typed() == q {
                u.fill_from(start > 0);
            }
        });
    }

    /// The end of the list was reached.
    fn more(self: &Rc<Self>) {
        let q = self.typed();
        let more = self.hits.borrow().get(&q).is_some_and(|h| h.asked < h.total);
        if more && self.online() && self.asking.borrow().is_none() {
            self.ask(q);
        }
    }

    /// What the search found, or how it goes.
    fn say_sum(&self) {
        let q = self.typed();
        let searching = self.online() && !anticheat::plain(&q).is_empty();
        let mut sum = vec![];
        if searching {
            let n = self.hits.borrow().get(&q).map(|h| h.total);
            if self.asking.borrow().is_some() {
                sum.push(tr("gl.asking").to_string());
            } else if let Some(f) = self.net.borrow().as_ref() {
                sum.push(net_text(f).to_string());
            } else if let Some(n) = n {
                sum.push(trn("gl.hits", n, &[]));
            }
        } else if q.is_empty() {
            let lib = self.lib.borrow();
            if !lib.games.is_empty() {
                sum.push(trn("gl.n", lib.games.len(), &[]));
            }
            if lib.broken > 0 {
                sum.push(trn("gl.broken", lib.broken, &[]));
            }
            if lib.away > 0 {
                sum.push(trn("gl.away", lib.away, &[]));
            }
        }
        self.sum.set_label(&sum.join(" · "));
        self.sum.set_visible(!sum.is_empty());
    }

    fn fill(self: &Rc<Self>) {
        self.fill_from(false);
    }

    /// Fill the list; `more`: what is there stays, and the new ones come after it.
    fn fill_from(self: &Rc<Self>, more: bool) {
        let q = self.entry.text();
        let key = self.typed();
        let v = {
            let hits = self.hits.borrow();
            found(&q, &self.mine.borrow(), self.table.borrow().as_ref(), hits.get(&key).filter(|_| self.online()))
        };
        let same = |i: usize, l: &Line| self.model.item(i as u32).and_downcast::<glib::BoxedAnyObject>().is_some_and(|o| {
            let o = o.borrow::<Line>();
            o.steam == l.steam && o.name == l.name
        });
        let stay = if more { v.iter().enumerate().take_while(|(i, l)| same(*i, l)).count() } else { 0 };
        let none = v.is_empty();
        let objs: Vec<glib::BoxedAnyObject> = v.into_iter().skip(stay).map(glib::BoxedAnyObject::new).collect();
        self.model.splice(stay as u32, self.model.n_items() - stay as u32, &objs);
        if !more {
            self.list.vadjustment().set_value(0.0);
        }
        self.list.set_visible(!none);
        let busy = none && self.asking.borrow().is_some();
        self.empty.set_visible(none && !busy);
        self.say_sum();
        let lib = self.lib.borrow();
        if none {
            widgets::clear(&self.empty);
            let typed = !q.trim().is_empty();
            let on = self.online();
            let (t, d) = match (typed, lib.steam, self.table.borrow().is_some()) {
                (true, _, _) if on && self.net.borrow().is_some() => ("gl.no_answer", "gl.no_answer_d"),
                (true, _, _) if on => ("gl.no_match", "gl.no_match_on"),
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
            if !on {
                let b = gtk::Button::with_label(tr("gl.net_on"));
                b.add_css_class("basket-go");
                b.add_css_class("room-end");
                b.set_halign(gtk::Align::Start);
                b.connect_clicked(|_| {
                    if let Some(u) = open_now() {
                        // (the button goes with what it does)
                        glib::idle_add_local_once(move || {
                            u.set_online(true);
                            u.look();
                        });
                    }
                });
                self.empty.append(&label(tr("gl.net_d"), &["need-sub", "gl-says"]));
                self.empty.append(&b);
            }
        }
    }

    /// A card shows this game now.
    fn show(self: &Rc<Self>, c: &Rc<Card>, l: &Line) {
        let table = self.table.borrow().is_some();
        c.id.set(l.steam);
        c.linux.set(l.linux);
        c.name.set_label(&l.name);
        c.name.set_tooltip_text(Some(&l.name));
        c.letter.set_label(&l.name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_default());
        c.pic.set_paintable(gdk::Paintable::NONE);
        let (w, level) = word(l, table);
        c.state.set_label(w);
        c.state.set_tooltip_text(Some(&under(l, table)));
        for (k, on) in [("level-ok", Level::Ok), ("level-warn", Level::Warn), ("level-fail", Level::Fail), ("level-info", Level::Info)] {
            if on == level { c.state.add_css_class(k) } else { c.state.remove_css_class(k) }
        }
        let Some(id) = l.steam else {
            set_medal(&c.medal, None);
            return;
        };
        self.show_medal(c, id);
        if let Some(t) = self.textures.borrow().get(&id) {
            c.pic.set_paintable(Some(t));
            return;
        }
        let (u, mine, url) = (Rc::downgrade(self), l.mine, l.pic.clone());
        let Some(st) = self.st.upgrade() else { return };
        st.spawn(async move {
            let t = engine::bg(move || {
                let own = if mine { gamedb::steams_own(&andalus_core::data::home(), id) } else { None };
                own.or_else(|| gamedb::picture_here(id)).and_then(|p| decoded(&p))
            })
            .await;
            let Some(u) = u.upgrade() else { return };
            match t {
                Some(t) => u.has_picture(id, t),
                None => u.need(id, false, Some(url)),
            }
        });
    }

    fn show_medal(self: &Rc<Self>, c: &Card, id: u32) {
        let r = self.ratings.borrow().get(&id).copied();
        set_medal(&c.medal, if self.online() || r.is_some() { medal(r.as_ref(), c.linux.get()) } else { None });
        if r.is_none_or(|r| r.is_old(now())) {
            self.need(id, true, None);
        }
    }

    fn has_picture(&self, id: u32, t: gdk::Texture) {
        for c in self.cards.borrow().values().filter(|c| c.id.get() == Some(id)) {
            c.pic.set_paintable(Some(&t));
        }
        let mut all = self.textures.borrow_mut();
        if all.len() >= HELD {
            all.clear();
        }
        all.insert(id, t);
    }

    /// Something of this game has to come from the internet: with that of the others, in a moment.
    fn need(self: &Rc<Self>, id: u32, rating: bool, picture: Option<String>) {
        if !self.online() {
            return;
        }
        let mut w = self.want.borrow_mut();
        if rating && w.asked.insert(id) {
            w.ratings.insert(id);
        }
        if let Some(p) = picture {
            if w.asked_pictures.insert((id, p.clone())) {
                w.pictures.insert(id, p);
            }
        }
        if w.timer || w.ratings.is_empty() && w.pictures.is_empty() {
            return;
        }
        w.timer = true;
        let u = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || {
            if let Some(u) = u.upgrade() {
                u.fetch();
            }
        });
    }

    /// Ask for what the cards need, a page's worth at a time.
    fn fetch(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let (ids, pics) = {
            let mut w = self.want.borrow_mut();
            let ids: Vec<u32> = w.ratings.iter().copied().take(gamedb::PAGE).collect();
            let pics: Vec<(u32, String)> = w.pictures.iter().take(gamedb::PAGE).map(|(k, v)| (*k, v.clone())).collect();
            for i in &ids {
                w.ratings.remove(i);
            }
            for (i, _) in &pics {
                w.pictures.remove(i);
            }
            (ids, pics)
        };
        let u = Rc::downgrade(self);
        st.spawn(async move {
            let asked: Vec<u32> = ids.clone();
            let ratings = async { engine::bg(move || gamedb::ratings(&ids)).await };
            let pictures = async {
                engine::bg(move || gamedb::pictures(&pics).map(|v| v.into_iter().filter_map(|(i, p)| Some((i, decoded(&p)?))).collect::<Vec<_>>())).await
            };
            let (r, p) = futures_join(ratings, pictures).await;
            let Some(u) = u.upgrade() else { return };
            if !u.online() {
                return;
            }
            match r {
                Ok(new) => {
                    u.ratings.borrow_mut().extend(new);
                    u.net.replace(None);
                }
                Err(f) => drop(u.net.replace(Some(f))),
            }
            for c in u.cards.borrow().values() {
                if let Some(id) = c.id.get().filter(|i| asked.contains(i)) {
                    let r = u.ratings.borrow().get(&id).copied();
                    set_medal(&c.medal, medal(r.as_ref(), c.linux.get()));
                }
            }
            for (id, t) in p.unwrap_or_default() {
                u.has_picture(id, t);
            }
            u.say_net();
            let left = {
                let mut w = u.want.borrow_mut();
                w.timer = !(w.ratings.is_empty() && w.pictures.is_empty());
                w.timer
            };
            if left {
                u.fetch();
            }
        });
    }

    /// No answer from ProtonDB, in the room with the switch.
    fn say_net(&self) {
        let f = self.net.borrow();
        self.net_note.set_label(f.as_ref().map_or("", net_text));
        self.net_note.set_visible(f.is_some());
    }

    /// The switch for the internet, with what it sends.
    fn net_part(&self) -> gtk::Box {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("gl-net");
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let h = heading(tr("gl.net"));
        h.set_hexpand(true);
        top.append(&h);
        let on = gtk::Switch::builder().valign(gtk::Align::Center).css_classes(["sw"]).active(self.online()).build();
        on.update_property(&[gtk::accessible::Property::Label(tr("gl.net")), gtk::accessible::Property::Description(tr("gl.net_d"))]);
        on.connect_active_notify(|s| {
            let on = s.is_active();
            glib::idle_add_local_once(move || {
                if let Some(u) = open_now() {
                    u.set_online(on);
                    u.look();
                }
            });
        });
        top.append(&on);
        b.append(&top);
        b.append(&label(tr(if self.online() { "gl.net_is" } else { "gl.net_d" }), &["basket-sub"]));
        b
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
        let switch = there && r.first_child().and_then(|n| n.first_child()).and_downcast::<gtk::Box>().is_some_and(|t| t.focus_child().is_some());
        widgets::clear(r);
        let net = self.net_part();
        r.append(&net);
        r.append(&self.net_note);
        self.say_net();
        r.append(&heading(tr("gl.table")));
        let table = self.table.borrow();
        let text = match table.as_ref() {
            None => tr("gl.table_d").to_string(),
            Some(t) => format!("{} · {}", trf("gl.date", &[&widgets::date_in(&t.fetched.to_string())]), trn("gl.in_table", t.len(), &[])),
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
        if switch {
            if let Some(s) = net.first_child().and_then(|t| t.last_child()) {
                s.grab_focus();
            }
        } else if there {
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
        if let Some(t) = l.steam.and_then(|i| self.textures.borrow().get(&i).cloned()) {
            let p = gtk::Picture::for_paintable(&t);
            p.set_content_fit(gtk::ContentFit::Cover);
            p.set_size_request(-1, theme::rem(9.5));
            p.set_overflow(gtk::Overflow::Hidden);
            p.add_css_class("gl-big");
            p.set_accessible_role(gtk::AccessibleRole::Presentation);
            b.append(&p);
        }
        let t = label(&l.name, &["about-title"]);
        t.set_accessible_role(gtk::AccessibleRole::Heading);
        b.append(&t);
        let rating = l.steam.and_then(|i| self.ratings.borrow().get(&i).copied());
        if let Some((w, class, means)) = medal(rating.as_ref(), l.linux) {
            let m = gtk::Label::new(Some(w));
            m.add_css_class("gl-medal");
            m.add_css_class(class);
            m.set_halign(gtk::Align::Start);
            b.append(&m);
            b.append(&label(means, &["about-text"]));
            if let Some(r) = rating.filter(|r| r.reports > 0) {
                let mut facts = vec![trn("gl.reports", r.reports as usize, &[])];
                if let Some((n, ..)) = r.newer.filter(|n| Some(*n) != r.tier && *n != Tier::Pending).and_then(|n| medal(Some(&Rating { tier: Some(n), ..r }), false)) {
                    facts.push(trf("gl.newer", &[&n]));
                }
                facts.push(trf("gl.db_date", &[&widgets::date_in(&r.at.to_string())]));
                b.append(&label(&facts.join(" · "), &["basket-note"]));
            }
            let h = heading(tr("gl.table"));
            h.add_css_class("basket-part");
            b.append(&h);
        }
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
        if let Some(id) = l.steam {
            line.append(&self.link(tr("gl.go_store"), format!("https://store.steampowered.com/app/{id}")));
        }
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

/// Both, side by side.
async fn futures_join<A, B>(a: impl std::future::Future<Output = A>, b: impl std::future::Future<Output = B>) -> (A, B) {
    let (mut a, mut b) = (std::pin::pin!(a), std::pin::pin!(b));
    let (mut x, mut y) = (None, None);
    std::future::poll_fn(move |cx| {
        use std::task::Poll::{Pending, Ready};
        if x.is_none() {
            if let Ready(v) = a.as_mut().poll(cx) {
                x = Some(v);
            }
        }
        if y.is_none() {
            if let Ready(v) = b.as_mut().poll(cx) {
                y = Some(v);
            }
        }
        match (x.take(), y.take()) {
            (Some(p), Some(q)) => Ready((p, q)),
            (p, q) => {
                (x, y) = (p, q);
                Pending
            }
        }
    })
    .await
}

fn net_text(f: &Fail) -> &'static str {
    tr(match f {
        Fail::NoCurl => "gl.f_curl",
        Fail::Offline => "gl.f_offline",
        Fail::Server(_) => "gl.f_server",
        Fail::Strange | Fail::Disk(_) => "gl.n_strange",
    })
}

/// A card's widgets, which the list uses again for the games that scroll in.
fn card() -> Card {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.add_css_class("gl-card");
    let letter = gtk::Label::new(None);
    letter.add_css_class("gl-letter");
    letter.set_size_request(theme::rem(11.0), theme::rem(5.6));
    let pic = gtk::Picture::new();
    pic.set_content_fit(gtk::ContentFit::Cover);
    pic.set_can_shrink(true);
    pic.set_accessible_role(gtk::AccessibleRole::Presentation);
    let face = gtk::Overlay::new();
    face.add_css_class("gl-face");
    face.set_overflow(gtk::Overflow::Hidden);
    face.set_child(Some(&letter));
    face.add_overlay(&pic);
    root.append(&face);
    let name = short("", "app-name");
    root.append(&name);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("gl-facts");
    let medal = gtk::Label::new(None);
    medal.add_css_class("gl-medal");
    medal.set_visible(false);
    let state = short("", "gl-state");
    state.set_hexpand(true);
    line.append(&medal);
    line.append(&state);
    root.append(&line);
    Card { root, letter, pic, name, medal, state, id: Cell::new(None), linux: Cell::new(false) }
}

fn grid(model: &gio::ListStore) -> gtk::GridView {
    let f = gtk::SignalListItemFactory::new();
    let key = |i: &gtk::ListItem| i.as_ptr() as usize;
    f.connect_setup(move |_, i| {
        if let (Some(i), Some(u)) = (i.downcast_ref::<gtk::ListItem>(), open_now()) {
            let c = card();
            i.set_child(Some(&c.root));
            u.cards.borrow_mut().insert(key(i), Rc::new(c));
        }
    });
    f.connect_teardown(move |_, i| {
        if let (Some(i), Some(u)) = (i.downcast_ref::<gtk::ListItem>(), open_now()) {
            u.cards.borrow_mut().remove(&key(i));
        }
    });
    f.connect_unbind(move |_, i| {
        if let (Some(i), Some(u)) = (i.downcast_ref::<gtk::ListItem>(), open_now()) {
            if let Some(c) = u.cards.borrow().get(&key(i)) {
                c.id.set(None);
            }
        }
    });
    f.connect_bind(move |_, i| {
        let (Some(i), Some(u)) = (i.downcast_ref::<gtk::ListItem>(), open_now()) else { return };
        let Some(o) = i.item().and_downcast::<glib::BoxedAnyObject>() else { return };
        let Some(c) = u.cards.borrow().get(&key(i)).cloned() else { return };
        let l = o.borrow::<Line>();
        u.show(&c, &l);
        let table = u.table.borrow().is_some();
        let m = l.steam.and_then(|id| medal(u.ratings.borrow().get(&id), l.linux)).map(|m| format!(", ProtonDB: {}", m.0)).unwrap_or_default();
        i.set_accessible_label(&format!("{}{m}, {}", l.name, word(&l, table).0));
        i.set_accessible_description(&under(&l, table));
    });
    let v = gtk::GridView::new(Some(gtk::NoSelection::new(Some(model.clone()))), Some(f));
    v.set_single_click_activate(true);
    v.set_min_columns(2);
    v.set_max_columns(8);
    // (Tab goes on past the list, the arrows go through it)
    v.set_tab_behavior(gtk::ListTabBehavior::Item);
    v.add_css_class("gl-grid");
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
    let view = grid(&model);
    view.connect_activate(|v, i| {
        let l = v.model().and_then(|m| m.item(i)).and_downcast::<glib::BoxedAnyObject>().map(|o| o.borrow::<Line>().clone());
        if let (Some(u), Some(l)) = (open_now(), l) {
            u.details(&l);
        }
    });
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).min_content_height(theme::rem(9.0)).child(&view).build();
    sc.set_visible(false);
    sc.connect_edge_reached(|_, side| {
        if let Some(u) = open_now().filter(|_| side == gtk::PositionType::Bottom) {
            u.more();
        }
    });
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
        hits: RefCell::default(),
        asking: RefCell::default(),
        ratings: RefCell::default(),
        textures: RefCell::default(),
        cards: RefCell::default(),
        want: RefCell::default(),
        net: RefCell::default(),
        net_note: {
            let l = label("", &["about-care"]);
            l.set_accessible_role(gtk::AccessibleRole::Alert);
            l
        },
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
    entry.set_search_delay(350);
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
        let (lib, table, ratings) = engine::bg(|| (steamlib::read_home(&andalus_core::data::home()), Table::kept(), gamedb::kept())).await;
        let Some(u) = u.upgrade() else { return };
        c.remove(&spin);
        u.lib.replace(lib);
        u.table.replace(table);
        u.ratings.replace(ratings);
        u.read.set(true);
        if let Ok(q) = std::env::var("ANDALUS_CENTER_TYPED") {
            u.entry.set_text(&q);
        }
        u.answer();
        u.look();
        let w = Rc::downgrade(&u);
        u.entry.connect_search_changed(move |_| {
            if let Some(u) = w.upgrade() {
                u.look();
            }
        });
        // (pictures: as if the button, or the first game, was pressed)
        if std::env::var_os("ANDALUS_CENTER_AC_PRESS").is_some() && std::env::var_os("ANDALUS_CENTER_AC_TABLE").is_some() {
            u.download();
        }
        if let Ok(n) = std::env::var("ANDALUS_CENTER_DETAILS") {
            let l = found(&n, &u.mine.borrow(), u.table.borrow().as_ref(), None).into_iter().next();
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
        let v = found("war", &m, Some(&t), None);
        assert_eq!(names(&v), ["War Thunder", "War of Rights"], "no game twice");
        assert!(v[0].mine && !v[1].mine);
        assert_eq!(found("  ", &m, Some(&t), None).len(), 4);
        assert!(found("nothing", &m, Some(&t), None).is_empty());
        let f = found("fortn", &m, None, None);
        assert_eq!((names(&f), f[0].verdict), (vec!["Fortnite"], Verdict::Setting(Way::Guide)));
    }

    #[test]
    fn steams_answer_comes_after_the_library_and_nothing_twice() {
        let t = table();
        let m = mine(&lib(), Some(&t));
        let hit = |id, name: &str| Hit { id, name: name.into(), ..Default::default() };
        let mut h = Hits { games: vec![hit(236390, "War Thunder"), hit(7, "Warframe"), hit(413150, "Stardew Valley")], total: 90, asked: 50 };
        let v = found("war", &m, Some(&t), Some(&h));
        // (War of Rights has a number: it may be on Steam's next page)
        assert_eq!(names(&v), ["War Thunder", "Warframe", "Stardew Valley"]);
        assert!(v[2].mine && !v[1].mine, "found by Steam, and in the library");
        h.asked = 100;
        assert_eq!(names(&found("war", &m, Some(&t), Some(&h))).last(), Some(&"War of Rights"));
        assert_eq!(names(&found("fortnite", &m, Some(&t), Some(&h)))[0], "Fortnite");
    }

    #[test]
    fn a_medal_says_no_more_than_is_known() {
        let r = |tier| Rating { tier, newer: None, reports: 1, at: 0 };
        let class = |r: Option<Rating>, linux| medal(r.as_ref(), linux).map(|m| m.1);
        assert_eq!(class(None, false), None, "not asked");
        assert_eq!(class(Some(r(None)), false), Some("none"));
        assert_eq!(class(Some(r(Some(Tier::Pending))), true), Some("linux"));
        assert_eq!(class(Some(r(Some(Tier::Gold))), true), Some("gold"));
    }

    #[test]
    fn a_games_page_is_only_an_address() {
        assert_eq!(protondb(Some(620), "Portal 2"), "https://www.protondb.com/app/620");
        assert_eq!(protondb(None, "Tom & Jerry?x=1#"), "https://www.protondb.com/search?q=Tom%20%26%20Jerry%3Fx%3D1%23");
    }
}
