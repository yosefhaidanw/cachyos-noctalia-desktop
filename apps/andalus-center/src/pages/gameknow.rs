//! What is known about games, for the pages that show some: the table of games with an anti-cheat,
//! the players' reports on ProtonDB, pictures. The internet is only asked while such a page is open
//! and only once the person has turned that on ("Where the answers come from"). Steam's and Heroic's
//! files are read and never changed.
use super::cover::{decode, Art};
use crate::engine::{self, Level};
use crate::i18n::{tr, trf, trn};
use crate::kit::*;
use crate::studio::Studio;
use crate::theme;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::anticheat::{self, Entry, Fail, Status, Table, Verdict, Way};
use andalus_core::gamedb::{self, Rating};
use andalus_core::gameword::{self, Medal, Word};
use andalus_core::heroic::{self, Shop};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::{Rc, Weak};

/// The table's size and whose it is.
const SIZE: &str = "0.5 MB";
const CREDIT: &str = "AreWeAntiCheatYet, © 2021 Starz0r, Curve";
/// Decoded pictures that are held (a fifth of a megabyte each).
const HELD: usize = 260;

/// A game: one of the person's, or one that was looked for.
#[derive(Debug, Clone)]
pub struct Game {
    pub name: String,
    pub steam: Option<u32>,
    /// in Heroic: which shop it is from, its name there, the addresses of its pictures
    pub shop: Option<Shop>,
    pub id: String,
    pub art: Vec<String>,
    /// installed here
    pub mine: bool,
    /// when it was played last (Unix seconds, 0: not known)
    pub played: i64,
    pub entry: Option<Entry>,
    pub verdict: Verdict,
    /// the address of its picture, where the search gave one
    pub pic: String,
    /// it has a version for Linux (false: none, or not known)
    pub linux: bool,
}

impl Game {
    pub fn new(name: &str, steam: Option<u32>, entry: Option<&Entry>) -> Game {
        Game { name: name.into(), steam, shop: None, id: String::new(), art: vec![], mine: false, played: 0, entry: entry.cloned(), verdict: anticheat::judge(name, entry), pic: String::new(), linux: anticheat::app_for(name).is_some_and(|a| a.1) }
    }

    /// One word for it, by which its picture is kept too.
    pub fn key(&self) -> String {
        match (self.steam, self.shop) {
            (Some(i), _) => i.to_string(),
            (_, Some(s)) => format!("{}/{}", s.runner(), self.id),
            _ => format!("={}", self.name),
        }
    }

    /// Where it is from, when that is not Steam.
    pub fn from(&self) -> Option<&'static str> {
        Some(match self.shop? {
            Shop::Epic => "Epic",
            Shop::Gog => "GOG",
            Shop::Amazon => "Amazon",
            Shop::Own => "Heroic",
        })
    }
}

/// The verdict's sign, how it is, and its words. Red is only what does not run: a step is no fault.
pub fn says(w: Word) -> (&'static str, Level, &'static str) {
    match w {
        Word::RunsWell => ("check", Level::Ok, tr("g7.v_well")),
        Word::Runs => ("check", Level::Ok, tr("g7.v_runs")),
        Word::Step(_) => ("tool", Level::Warn, tr("g7.v_step")),
        Word::May => ("warn", Level::Warn, tr("g7.v_may")),
        Word::RunsAlone => ("info", Level::Warn, tr("g7.v_alone")),
        Word::NoOnline => ("win-close", Level::Warn, tr("g7.v_off")),
        Word::DoesNotRun => ("win-close", Level::Fail, tr("g7.v_no")),
        Word::Unknown => ("help", Level::Info, tr("g7.v_unknown")),
    }
}

/// How wide a picture is read, in rem: the person's own stand upright, the others lie.
fn across(mine: bool) -> f64 {
    if mine { 12.0 } else { 21.0 }
}

/// A medal's name and its style.
pub fn medal_name(m: Medal) -> (&'static str, &'static str) {
    match m {
        Medal::Native => ("native", tr("g7.m_native")),
        Medal::Platinum => ("platinum", tr("g7.m_platinum")),
        Medal::Gold => ("gold", tr("g7.m_gold")),
        Medal::Silver => ("silver", tr("g7.m_silver")),
        Medal::Bronze => ("bronze", tr("g7.m_bronze")),
        Medal::Borked => ("borked", tr("g7.m_borked")),
    }
}

/// What stands under a game: ProtonDB's medal; for a game without one, whether it runs. Then what
/// has to be known besides: a step to take first, no online play, or that it changed lately.
pub struct Said {
    pub medal: Option<Medal>,
    pub word: (&'static str, Level, &'static str),
    pub besides: Option<(&'static str, Level, String)>,
}

impl Said {
    /// Both in one line, for a reader.
    pub fn whole(&self) -> String {
        let first = self.medal.map_or(self.word.2, |m| medal_name(m).1);
        self.besides.as_ref().map_or_else(|| first.to_string(), |b| format!("{first}, {}", b.2))
    }

    pub fn line(&self) -> gtk::Box {
        let (sign, l, words) = self.word;
        let Some((class, name)) = self.medal.map(medal_name) else { return verdict_line(sign, l, words) };
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        for c in ["g7-verdict", "medal", class] {
            b.add_css_class(c);
        }
        let t = label(name, &[]);
        t.set_wrap(false);
        b.append(&t);
        b
    }
}

/// A sign and its words, only the sign in a colour.
pub fn verdict_line(sign: &str, l: Level, text: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("g7-verdict");
    b.add_css_class(match l {
        Level::Ok => "ok",
        Level::Warn => "warn",
        Level::Fail => "fail",
        Level::Info => "calm",
    });
    b.append(&crate::glyph::Glyph::new(sign, 16));
    let t = label(text, &[]);
    t.set_wrap(false);
    t.set_ellipsize(gtk::pango::EllipsizeMode::End);
    b.append(&t);
    b
}

pub fn now() -> i64 {
    glib::real_time() / 1_000_000
}

pub fn fail_text(f: &Fail) -> &'static str {
    tr(match f {
        Fail::NoCurl => "gl.f_curl",
        Fail::Offline => "gl.f_offline",
        Fail::Server(_) => "gl.f_server",
        Fail::Strange => "gl.f_strange",
        Fail::Disk(_) => "gl.f_disk",
    })
}

/// Something became known.
#[derive(Debug, Clone)]
pub enum News {
    /// the table came, or could not be had
    Table,
    /// the internet was turned on or off
    Online,
    Ratings,
    /// the picture of the game with this key
    Picture(String),
}

/// What still has to come from the internet.
#[derive(Default)]
struct Want {
    ratings: HashSet<u32>,
    pictures: HashMap<u32, (String, bool)>,
    /// asked in this visit: an answer that did not come is not asked for again and again
    asked: HashSet<u32>,
    asked_pictures: HashSet<u32>,
    timer: bool,
}

/// False: it is not there any more.
type Hears = Rc<dyn Fn(&News) -> bool>;

pub struct Know {
    st: Weak<Studio>,
    pub table: RefCell<Option<Table>>,
    pub ratings: RefCell<BTreeMap<u32, Rating>>,
    pictures: RefCell<HashMap<String, Art>>,
    want: RefCell<Want>,
    /// what the internet answered last, when it was no
    pub net: RefCell<Option<Fail>>,
    pub fail: RefCell<Option<Fail>>,
    pub loading: Cell<bool>,
    hears: RefCell<Vec<Hears>>,
}

impl Know {
    /// The page holds it (`st.keep`).
    pub fn new(st: &Rc<Studio>) -> Rc<Know> {
        let k = Rc::new(Know {
            st: Rc::downgrade(st),
            table: RefCell::default(),
            ratings: RefCell::default(),
            pictures: RefCell::default(),
            want: RefCell::default(),
            net: RefCell::default(),
            fail: RefCell::default(),
            loading: Cell::new(false),
            hears: RefCell::default(),
        });
        st.keep(k.clone());
        k
    }

    /// `f` must hold what it needs weakly; it says whether that is still there.
    pub fn hear(&self, f: impl Fn(&News) -> bool + 'static) {
        self.hears.borrow_mut().push(Rc::new(f));
    }

    fn tell(&self, n: &News) {
        let all = self.hears.borrow().clone();
        let gone: Vec<Hears> = all.into_iter().filter(|f| !f(n)).collect();
        self.hears.borrow_mut().retain(|h| !gone.iter().any(|g| Rc::ptr_eq(g, h)));
    }

    pub fn online(&self) -> bool {
        self.st.upgrade().is_some_and(|st| st.settings.borrow().games_online)
    }

    /// The person turned the internet on or off.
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
        self.tell(&News::Online);
    }

    pub fn rating(&self, g: &Game) -> Option<Rating> {
        g.steam.and_then(|i| self.ratings.borrow().get(&i).copied())
    }

    pub fn word(&self, g: &Game) -> Word {
        gameword::word(g.verdict, self.rating(g).as_ref(), g.linux)
    }

    pub fn medal(&self, g: &Game) -> Option<Medal> {
        gameword::medal(self.rating(g).as_ref(), g.linux)
    }

    pub fn said(&self, g: &Game) -> Said {
        let (w, medal) = (self.word(g), self.medal(g));
        let step = || Some(("tool", Level::Warn, tr("g7.b_step").to_string()));
        let off = || Some(("info", Level::Warn, tr("g7.v_off").to_string()));
        match (w, medal) {
            // (nobody rated it: it runs, and what it takes)
            (Word::Step(_), None) => Said { medal, word: says(Word::Runs), besides: step() },
            (Word::NoOnline, None) => Said { medal, word: says(w), besides: None },
            (Word::Step(_), _) => Said { medal, word: says(w), besides: step() },
            (Word::NoOnline | Word::RunsAlone, _) => Said { medal, word: says(w), besides: off() },
            _ => {
                let new = gameword::lately(self.rating(g).as_ref(), g.linux);
                let worse = new.filter(|n| medal.is_some_and(|m| *n > m) && *n >= Medal::Bronze);
                Said { medal, word: says(w), besides: worse.map(|n| ("warn", Level::Warn, trf("g7.b_new", &[&medal_name(n).1]))) }
            }
        }
    }

    /// Why, in a sentence, and what is said lately when that is another medal.
    pub fn why(&self, g: &Game) -> String {
        let why = self.reason(g);
        let new = gameword::lately(self.rating(g).as_ref(), g.linux).filter(|_| !matches!(self.word(g), Word::Step(_)));
        new.map_or_else(|| why.clone(), |n| format!("{why} {}", trf("g7.w_new", &[&medal_name(n).1])))
    }

    /// Why, in a sentence.
    fn reason(&self, g: &Game) -> String {
        let status = g.entry.as_ref().map(|e| e.status);
        let closed = tr(match status {
            Some(Status::Denied) => "g7.w_denied",
            Some(Status::Planned) => "g7.w_planned",
            _ => "g7.w_broken",
        });
        let medal = self.rating(g).and_then(|r| r.now()).is_some_and(|t| t != gamedb::Tier::Pending);
        match self.word(g) {
            Word::RunsWell if g.linux => tr("g7.w_linux").into(),
            Word::RunsWell => tr("g7.w_well").into(),
            Word::Runs if medal => tr("g7.w_runs").into(),
            Word::Runs => tr("g7.w_runs_ac").into(),
            Word::May => tr("g7.w_may").into(),
            Word::DoesNotRun => tr("g7.w_no").into(),
            Word::RunsAlone => format!("{} {closed}", tr("g7.w_alone")),
            Word::NoOnline => closed.into(),
            Word::Step(Way::Guide) => tr("g7.w_guide").into(),
            Word::Step(Way::App) => tr("g7.w_app").into(),
            Word::Step(Way::Proton) => tr("g7.w_proton").into(),
            Word::Step(Way::Line) => tr("g7.w_line").into(),
            Word::Step(Way::Remark) => tr("g7.w_remark").into(),
            Word::Unknown if g.shop.is_some() => tr("g7.w_shop").into(),
            Word::Unknown if !self.online() => tr("g7.w_ask").into(),
            Word::Unknown => tr("g7.w_nobody").into(),
        }
    }

    // ------------------------------------------------------------------------------ pictures

    pub fn picture(&self, g: &Game) -> Option<Art> {
        self.pictures.borrow().get(&g.key()).cloned()
    }

    fn has_picture(&self, key: String, a: Art) {
        {
            let mut all = self.pictures.borrow_mut();
            if all.len() >= HELD {
                all.clear();
            }
            all.insert(key.clone(), a);
        }
        self.tell(&News::Picture(key));
    }

    /// Look for its picture on this PC, then (when that is turned on) in Steam's store. It comes as
    /// [`News::Picture`].
    pub fn find_picture(self: &Rc<Self>, g: &Game) {
        let Some(st) = self.st.upgrade() else { return };
        if self.pictures.borrow().contains_key(&g.key()) {
            return;
        }
        let (me, g, wide) = (Rc::downgrade(self), g.clone(), theme::rem(across(g.mine)) * st.win.scale_factor());
        st.spawn(async move {
            let g2 = g.clone();
            let a = engine::bg(move || {
                let home = andalus_core::data::home();
                let of_heroic = || {
                    g2.art.iter().find_map(|u| {
                        let sum = |u: &str| glib::compute_checksum_for_string(glib::ChecksumType::Sha256, u).and_then(|s| heroic::picture(&home, &s));
                        // (Heroic asks Epic for a smaller one)
                        sum(&format!("{u}?h=400&resize=1&w=300")).or_else(|| sum(u))
                    })
                };
                let of_steam = |i: u32| {
                    let own = |f: fn(&std::path::Path, u32) -> Option<std::path::PathBuf>| if g2.mine { f(&home, i) } else { None };
                    own(gamedb::steams_upright).or_else(|| gamedb::picture_here(i, g2.mine)).or_else(|| own(gamedb::steams_own))
                };
                g2.steam.map_or_else(of_heroic, of_steam).and_then(|p| decode(&p, wide))
            })
            .await;
            let Some(me) = me.upgrade() else { return };
            let upright = matches!(a, Some(Art::Upright(_)));
            let none = a.is_none();
            if let Some(a) = a {
                me.has_picture(g.key(), a);
            }
            // (the person's own games have the upright one where the store has it)
            if let Some(i) = g.steam.filter(|_| !upright && (g.mine || none)) {
                me.need(i, false, Some((g.pic.clone(), g.mine)));
            }
        });
    }

    // ------------------------------------------------------------------------------ the internet

    /// Its players' reports, when they are not here or old.
    pub fn find_rating(self: &Rc<Self>, g: &Game) {
        if let Some(i) = g.steam.filter(|_| self.rating(g).is_none_or(|r| r.is_old(now()))) {
            self.need(i, true, None);
        }
    }

    /// Something of this game has to come from the internet: with that of the others, in a moment.
    fn need(self: &Rc<Self>, id: u32, rating: bool, picture: Option<(String, bool)>) {
        if !self.online() {
            return;
        }
        let mut w = self.want.borrow_mut();
        if rating && w.asked.insert(id) {
            w.ratings.insert(id);
        }
        if let Some(p) = picture {
            if w.asked_pictures.insert(id) {
                w.pictures.insert(id, p);
            }
        }
        if w.timer || w.ratings.is_empty() && w.pictures.is_empty() {
            return;
        }
        w.timer = true;
        let me = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || {
            if let Some(me) = me.upgrade() {
                me.fetch();
            }
        });
    }

    /// Ask for what is needed, a page's worth at a time.
    fn fetch(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let (ids, pics) = {
            let mut w = self.want.borrow_mut();
            let ids: Vec<u32> = w.ratings.iter().copied().take(gamedb::PAGE).collect();
            let pics: Vec<gamedb::Wanted> = w.pictures.iter().take(gamedb::PAGE).map(|(k, v)| (*k, v.0.clone(), v.1)).collect();
            for i in &ids {
                w.ratings.remove(i);
            }
            for p in &pics {
                w.pictures.remove(&p.0);
            }
            (ids, pics)
        };
        let (me, one) = (Rc::downgrade(self), st.win.scale_factor());
        let wide: HashMap<u32, i32> = pics.iter().map(|p| (p.0, theme::rem(across(p.2)) * one)).collect();
        st.spawn(async move {
            let r = engine::bg(move || gamedb::ratings(&ids)).await;
            {
                let Some(me) = me.upgrade().filter(|m| m.online()) else { return };
                match r {
                    Ok(new) => {
                        let any = !new.is_empty();
                        me.ratings.borrow_mut().extend(new);
                        me.net.replace(None);
                        if any {
                            me.tell(&News::Ratings);
                        }
                    }
                    Err(f) => {
                        me.net.replace(Some(f));
                        me.tell(&News::Ratings);
                    }
                }
            }
            let p = engine::bg(move || gamedb::pictures(&pics).map(|v| v.into_iter().filter_map(|(i, p)| Some((i, decode(&p, *wide.get(&i)?)?))).collect::<Vec<_>>())).await;
            let Some(me) = me.upgrade().filter(|m| m.online()) else { return };
            for (id, a) in p.unwrap_or_default() {
                me.has_picture(id.to_string(), a);
            }
            let left = {
                let mut w = me.want.borrow_mut();
                w.timer = !(w.ratings.is_empty() && w.pictures.is_empty());
                w.timer
            };
            if left {
                me.fetch();
            }
        });
    }

    /// The person pressed the button that says what is downloaded.
    pub fn download(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        if self.loading.replace(true) {
            return;
        }
        self.fail.replace(None);
        self.tell(&News::Table);
        let me = Rc::downgrade(self);
        st.spawn(async move {
            let r = engine::bg(anticheat::download).await;
            let Some(me) = me.upgrade() else { return };
            me.loading.set(false);
            match r {
                Ok(t) => drop(me.table.replace(Some(t))),
                Err(f) => drop(me.fail.replace(Some(f))),
            }
            me.tell(&News::Table);
        });
    }

    // ------------------------------------------------------------------------------ the sources

    /// How the answers stand, for the link that leads to [`Know::sources`].
    pub fn sources_line(&self) -> String {
        let net = tr(if self.online() { "g7.src_on" } else { "g7.src_off" });
        let table = match self.table.borrow().as_ref() {
            None => tr("g7.src_none").to_string(),
            Some(t) if t.is_old(now()) => trf("g7.src_old", &[&widgets::day(&t.fetched.to_string())]),
            Some(t) => trf("g7.src_table", &[&widgets::day(&t.fetched.to_string())]),
        };
        format!("{net} · {table}")
    }

    /// "Where the answers come from": the switch for the internet with what it sends, and the table.
    pub fn sources(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let s = sheet(tr("g7.l_src"), 38.0);
        let g = group("", "");
        let net = switch_row(Sign::Glyph("globe"), tr("g7.net"), tr("gl.net_d"), self.online());
        let me = Rc::downgrade(self);
        net.on_change(move |on| {
            if let Some(me) = me.upgrade() {
                me.set_online(on);
            }
        });
        g.add(&net.row);
        s.body.append(&g.root);
        let g = group(tr("g7.table"), tr("g7.table_d"));
        let get = do_row(Sign::Glyph("shield"), tr("g7.table_row"), "", tr("g7.get"));
        let me = Rc::downgrade(self);
        get.on_press(move || {
            if let Some(me) = me.upgrade() {
                me.download();
            }
        });
        g.add(&get.row);
        g.add_free(&label(&format!("{} {}", trf("gl.from", &[&ltr(anticheat::HOST)]), trf("gl.credit", &[&ltr(CREDIT)])), &["g7-fine"]));
        s.body.append(&g.root);
        let (me, row, button) = (Rc::downgrade(self), get.row.downgrade(), get.button.downgrade());
        let show = move || {
            let (Some(me), Some(row), Some(button)) = (me.upgrade(), row.upgrade(), button.upgrade()) else { return false };
            row.busy(me.loading.get());
            let table = me.table.borrow();
            button.set_label(&if table.is_some() { tr("g7.get_again").to_string() } else { trf("g7.get_size", &[&ltr(SIZE)]) });
            let fail = me.fail.borrow();
            match (fail.as_ref(), table.as_ref()) {
                (Some(f), t) => row.what_is(&format!("{} {}", fail_text(f), if t.is_some() { tr("gl.f_kept") } else { "" }), Level::Fail),
                (_, Some(t)) if t.is_old(now()) => row.what_is(tr("gl.old"), Level::Warn),
                (_, Some(t)) => row.what_is(&format!("{} · {}", trf("gl.date", &[&widgets::date_in(&t.fetched.to_string())]), trn("gl.in_table", t.len(), &[])), Level::Info),
                (_, None) => row.what_is(tr("g7.table_no"), Level::Info),
            }
            true
        };
        show();
        self.hear(move |_| show());
        s.dialog.present(Some(&st.host));
    }
}

/// Start it: Steam or Heroic does, as if it was pressed there.
pub fn play(st: &Rc<Studio>, g: &Game) {
    let uri = match (g.steam, g.shop) {
        (Some(i), _) => format!("steam://rungameid/{i}"),
        (_, Some(s)) => format!("heroic://launch/{}/{}", s.runner(), glib::Uri::escape_string(&g.id, None, false)),
        _ => return,
    };
    st.toast(&trf(if g.steam.is_some() { "g7.starts_steam" } else { "g7.starts_heroic" }, &[&g.name]));
    super::eac::open_uri(st, &uri);
}
