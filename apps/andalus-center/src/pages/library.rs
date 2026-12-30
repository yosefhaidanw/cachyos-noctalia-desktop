//! Games → My games: the person's own games, the last played first, each with one word on whether it
//! runs; a press opens what is known and "Play" (gamedetails.rs). Steam's and Heroic's games are read
//! on this PC. The same field finds any other game, in the table of games with an anti-cheat and,
//! once the internet is turned on here, in Steam's store.
use super::cover::Cover;
use super::gamedetails;
use super::gameknow::{fail_text, medal_name, verdict_line, Game, Know, News};
use super::gameready::{self, Point};
use crate::engine::{self, Level};
use crate::glyph::Glyph;
use crate::i18n::{tr, trn};
use crate::kit::*;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::anticheat::{self, Entry, Table};
use andalus_core::gamedb::{self, Hit};
use andalus_core::gameword::{Kind, Medal};
use andalus_core::steamlib::{self, Library};
use andalus_core::{gameready as core, heroic, live};
use gtk::{glib, pango};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// So many games of the table that are not in the library, when a name is typed.
const OTHERS: usize = 30;
/// So many games that are not on Steam stand before Steam's own: the others after its first page.
const AHEAD: usize = 4;
/// So many covers are made at once; the next ones when the end comes near.
const AT_ONCE: usize = 48;

/// What Steam's store has by the typed name.
#[derive(Debug, Clone, Default)]
struct Hits {
    games: Vec<Hit>,
    total: usize,
    /// so many of its places were asked for
    asked: usize,
}

/// The games of both, the last played first, then by name.
fn mine(lib: &Library, other: &heroic::Library, t: Option<&Table>) -> Vec<Game> {
    let steam = lib.games.iter().map(|g| Game { mine: true, played: g.played, ..Game::new(&g.name, Some(g.id), t.and_then(|t| t.steam(g.id, &g.name))) });
    let of_heroic = other.games.iter().map(|g| {
        let p = anticheat::plain(&g.name);
        let e = t.and_then(|t| t.search(&g.name, OTHERS).into_iter().find(|e| anticheat::plain(&e.name) == p));
        Game { mine: true, played: g.played, shop: Some(g.shop), id: g.id.clone(), art: g.art.clone(), ..Game::new(&g.name, None, e) }
    });
    let mut v: Vec<Game> = steam.chain(of_heroic).collect();
    v.sort_by_cached_key(|g| (std::cmp::Reverse(g.played), g.name.to_lowercase()));
    v
}

/// What the typed name finds: in the library, then in Steam (`hits`, when it was asked), then in the
/// table.
fn found(q: &str, mine: &[Game], t: Option<&Table>, hits: Option<&Hits>) -> Vec<Game> {
    let p = anticheat::plain(q);
    if p.is_empty() {
        return mine.to_vec();
    }
    let mut v: Vec<Game> = mine.iter().filter(|l| anticheat::plain(&l.name).contains(&p)).cloned().collect();
    v.sort_by_key(|l| !anticheat::plain(&l.name).starts_with(&p));
    let had: HashSet<String> = mine.iter().filter_map(|l| l.entry.as_ref()).map(|e| e.name.clone()).collect();
    let of_table = |e: &Entry| Game::new(&e.name, e.steam, Some(e));
    let table = t.map(|t| t.search(q, OTHERS + had.len())).unwrap_or_default().into_iter().filter(|e| !had.contains(&e.name));
    match hits {
        None => v.extend(table.take(OTHERS).map(of_table)),
        Some(h) => {
            let ids: HashSet<u32> = h.games.iter().map(|g| g.id).collect();
            let names: HashSet<String> = h.games.iter().map(|g| anticheat::plain(&g.name)).collect();
            // (a game with a number that Steam did not name may be on its next page)
            let whole = h.asked >= h.total;
            let (mut first, last): (Vec<&Entry>, Vec<&Entry>) = table
                .filter(|e| !names.contains(&anticheat::plain(&e.name)) && e.steam.is_none_or(|i| whole && !ids.contains(&i)))
                .take(OTHERS)
                .partition(|e| e.steam.is_none() && anticheat::plain(&e.name).starts_with(&p));
            // (the shortest name is the nearest to what was typed)
            first.sort_by_key(|e| anticheat::plain(&e.name).chars().count());
            let mut later: Vec<Game> = first.iter().skip(AHEAD).map(|e| of_table(e)).collect();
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
                    Some(l) => Game { linux: g.linux, ..l.clone() },
                    None => Game { pic: g.pic.clone(), linux: g.linux, ..Game::new(&g.name, Some(g.id), t.and_then(|t| t.steam(g.id, &g.name))) },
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
        v.insert(0, Game::new("Fortnite", None, None));
    }
    // (and these are played through an app of our catalogue)
    for name in ["Minecraft", "Roblox"] {
        let plain = anticheat::plain(name);
        if p.len() > 3 && plain.starts_with(&p) && !v.iter().any(|l| anticheat::plain(&l.name) == plain) {
            v.insert(0, Game::new(name, None, None));
        }
    }
    // (the person's own first, whoever found them)
    v.sort_by_key(|g| !g.mine);
    v
}

impl Drop for Ui {
    fn drop(&mut self) {
        if let (Some(st), Some(h)) = (self.st.upgrade(), self.active.take()) {
            st.win.disconnect(h);
        }
    }
}

/// What the games can be narrowed down to: ProtonDB's medals in its order, those without one, and
/// what has to be known besides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Only {
    Medal(Medal),
    Unrated,
    Kind(Kind),
}

impl Only {
    fn all() -> impl Iterator<Item = Only> {
        Medal::ALL.into_iter().map(Only::Medal).chain([Only::Unrated, Only::Kind(Kind::Step), Only::Kind(Kind::NoOnline)])
    }

    fn id(self) -> &'static str {
        match self {
            Only::Medal(m) => medal_name(m).0,
            Only::Unrated => "unrated",
            Only::Kind(Kind::Step) => "step",
            Only::Kind(Kind::NoOnline) => "off",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Only::Medal(m) => medal_name(m).1,
            Only::Unrated => tr("g7.m_none"),
            Only::Kind(Kind::Step) => tr("g7.f_step"),
            Only::Kind(Kind::NoOnline) => tr("g7.f_off"),
        }
    }

    fn has(self, k: &Know, g: &Game) -> bool {
        match self {
            Only::Medal(m) => k.medal(g) == Some(m),
            Only::Unrated => k.medal(g).is_none(),
            Only::Kind(x) => k.word(g).kind() == Some(x),
        }
    }
}

/// A game's cover, its name and its word; the whole of it is one button.
struct Card {
    root: gtk::FlowBoxChild,
    cover: Cover,
    says: gtk::Box,
    said: RefCell<String>,
    game: Game,
}

impl Card {
    fn new(g: &Game, shop: bool) -> Card {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        // (Steam has the upright picture for the games of a library; what is looked up has the wide one)
        let cover = if g.mine { Cover::new(&g.name, wide(theme::width())) } else { Cover::lying(&g.name, wide_lying(theme::width())) };
        b.append(&cover);
        let one = |t: &str, c: &str| {
            let l = label(t, &[c]);
            l.set_wrap(false);
            l.set_ellipsize(pango::EllipsizeMode::End);
            l.set_max_width_chars(1);
            l.set_hexpand(true);
            l.set_tooltip_text(Some(t));
            l
        };
        b.append(&one(&g.name, "g7-name"));
        let says = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.append(&says);
        if let Some(s) = g.from().filter(|_| shop) {
            b.append(&one(s, "g7-shop"));
        }
        let root = gtk::FlowBoxChild::new();
        root.add_css_class("g7-card");
        root.set_child(Some(&b));
        Card { root, cover, says, said: RefCell::default(), game: g.clone() }
    }

    fn show(&self, k: &Know) {
        let said = k.said(&self.game);
        let words = said.whole();
        // (nobody was asked about any of them: said once over the games, not under each)
        self.says.set_visible(k.online() || k.table.borrow().is_some() || said.medal.is_some() || k.word(&self.game).kind().is_some());
        if self.said.replace(words.clone()) == words {
            return;
        }
        widgets::clear(&self.says);
        let besides = said.besides.as_ref().map(|(sign, l, t)| verdict_line(sign, *l, t));
        for v in [Some(said.line()), besides].into_iter().flatten() {
            if let Some(t) = v.last_child().and_downcast::<gtk::Label>().filter(|_| !v.has_css_class("medal")) {
                t.set_max_width_chars(1);
                t.set_hexpand(true);
                v.set_hexpand(true);
                t.set_tooltip_text(Some(&t.text()));
            }
            self.says.append(&v);
        }
        self.root.update_property(&[gtk::accessible::Property::Label(&format!("{}, {words}", self.game.name))]);
    }
}

/// How wide a cover is at least, in rem; what is left over is shared among them.
fn wide(w: Width) -> f64 {
    match w {
        Width::Small => 8.2,
        Width::Normal => 10.5,
        Width::Wide => 11.5,
        Width::Widest => 12.5,
    }
}

/// The same for one that lies.
fn wide_lying(w: Width) -> f64 {
    match w {
        Width::Small => 13.5,
        Width::Normal => 16.0,
        Width::Wide => 17.5,
        Width::Widest => 19.0,
    }
}

fn shelf(name: &str) -> gtk::FlowBox {
    let f = gtk::FlowBox::builder().homogeneous(true).selection_mode(gtk::SelectionMode::None).activate_on_single_click(true).min_children_per_line(2).max_children_per_line(24).build();
    f.add_css_class("g7-grid");
    f.update_property(&[gtk::accessible::Property::Label(name)]);
    f
}

struct Ui {
    st: std::rc::Weak<Studio>,
    know: Rc<Know>,
    head: Rc<Status>,
    page: Page,
    entry: gtk::SearchEntry,
    lib: RefCell<Library>,
    other: RefCell<heroic::Library>,
    ge: RefCell<Option<String>>,
    mine: RefCell<Vec<Game>>,
    /// what Steam found, by the typed name (typing back and forth asks once)
    hits: RefCell<HashMap<String, Hits>>,
    /// the name Steam is being asked for
    asking: RefCell<Option<String>>,
    /// what the games are narrowed down to
    only: Cell<Option<Only>>,
    /// the games shown, and the cards made of the first of them
    shown: RefCell<Vec<Game>>,
    cards: RefCell<Vec<Rc<Card>>>,
    /// over the games: what is wrong with this PC; the choices and the PC's line; a suggestion
    alert: gtk::Box,
    choices: gtk::Box,
    chosen: RefCell<Option<Rc<Choice>>>,
    ready: gtk::Box,
    offer: gtk::Box,
    own: gtk::FlowBox,
    away: gtk::Label,
    others: gtk::FlowBox,
    /// in place of the games, when there are none
    empty: gtk::Box,
    /// under them: what could not be read
    sum: gtk::Label,
    points: RefCell<Option<Vec<Point>>>,
    source: RefCell<Option<Row>>,
    /// the links
    ends: gtk::Box,
    /// the game the keyboard was at when it went on to the links: it comes back to that one
    was_at: RefCell<glib::WeakRef<gtk::Widget>>,
    read: Cell<bool>,
    active: RefCell<Option<glib::SignalHandlerId>>,
}

impl Ui {
    /// The typed name as the search uses it.
    fn typed(&self) -> String {
        self.entry.text().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
    }

    fn answer(self: &Rc<Self>) {
        self.mine.replace(mine(&self.lib.borrow(), &self.other.borrow(), self.know.table.borrow().as_ref()));
        for g in self.mine.borrow().iter() {
            self.know.find_rating(g);
        }
        self.fill();
    }

    /// The name was typed: what is known at once, then Steam's answer.
    fn look(self: &Rc<Self>) {
        self.fill();
        let q = self.typed();
        if self.know.online() && !anticheat::plain(&q).is_empty() && !self.hits.borrow().contains_key(&q) {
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
                    u.know.net.replace(None);
                    let mut all = u.hits.borrow_mut();
                    let h = all.entry(q.clone()).or_default();
                    h.asked = start + gamedb::PAGE;
                    h.total = f.total;
                    h.games.extend(f.games);
                }
                Err(e) => drop(u.know.net.replace(Some(e))),
            }
            if u.typed() == q {
                u.fill();
            }
        });
    }

    /// The end comes near: more covers, or more of what Steam has.
    fn more(self: &Rc<Self>) {
        if self.cards.borrow().len() < self.shown.borrow().len() {
            self.make(AT_ONCE);
            return;
        }
        let q = self.typed();
        let more = self.hits.borrow().get(&q).is_some_and(|h| h.asked < h.total);
        if more && self.know.online() && self.asking.borrow().is_none() {
            self.ask(q);
        }
    }

    /// How it is with the person's games, in the heading.
    fn say_head(&self) {
        let all = self.mine.borrow();
        if all.is_empty() {
            return self.head.say(tr("g7.head_none"), tr("g7.head_none_d"));
        }
        let games = trn("g7.games", all.len(), &[]);
        let n = all.iter().filter(|g| self.know.word(g).kind() == Some(Kind::Step)).count();
        let title = if n == 0 { games } else { trn("g7.head_step", n, &[&games]) };
        self.head.say(&title, tr(if all[0].played > 0 { "g7.sub" } else { "g7.sub_name" }));
    }

    /// The choices over the games: only those that leave some, with how many. Where they do not all
    /// fit beside each other they are a list.
    fn say_choices(self: &Rc<Self>) {
        let all = self.mine.borrow();
        let mut there: Vec<(Only, usize)> = Only::all().map(|o| (o, all.iter().filter(|g| o.has(&self.know, g)).count())).filter(|x| x.1 > 0).collect();
        // (when none has a medal, that is no choice)
        if !there.iter().any(|x| matches!(x.0, Only::Medal(_))) {
            there.retain(|x| x.0 != Only::Unrated);
        }
        self.choices.set_visible(!there.is_empty() && self.typed().is_empty());
        let row = there.len() <= [2, 4, 6, 9][theme::width() as usize];
        let now = self.only.get().map_or("all", Only::id);
        let words = |name: &str, n: usize| if row { name.to_string() } else { format!("{name} ({n})") };
        let mut v = vec![("all".to_string(), words(tr("g7.f_all"), all.len()))];
        v.extend(there.iter().map(|(o, n)| (o.id().to_string(), words(o.name(), *n))));
        // (the one that was chosen leaves nothing any more: it stays to be left)
        if let Some(o) = self.only.get().filter(|o| !there.iter().any(|x| x.0 == *o)) {
            v.push((o.id().to_string(), words(o.name(), 0)));
        }
        let made = format!("{row} {}", v.iter().map(|x| format!("{}={}", x.0, x.1)).collect::<Vec<_>>().join(" "));
        if self.choices.widget_name() != made || self.chosen.borrow().is_none() {
            self.choices.set_widget_name(&made);
            widgets::clear(&self.choices);
            let c = Rc::new(if row {
                seg(tr("g7.f"), &v.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect::<Vec<_>>(), now)
            } else {
                list(v, now)
            });
            if !row {
                list_is(c.widget(), tr("g7.f"));
            }
            let u = Rc::downgrade(self);
            c.on_change(move |id| {
                if let Some(u) = u.upgrade() {
                    u.only.set(Only::all().find(|o| o.id() == id));
                    // (not while the choice itself is still being made)
                    let u = Rc::downgrade(&u);
                    glib::idle_add_local_once(move || {
                        if let Some(u) = u.upgrade() {
                            u.fill();
                        }
                    });
                }
            });
            self.choices.append(c.widget());
            self.chosen.replace(Some(c));
        }
        if let Some(c) = self.chosen.borrow().as_ref() {
            c.count("all", Some(all.len()));
            for (o, n) in &there {
                c.count(o.id(), Some(*n));
            }
        }
    }

    /// Under the games: what is not there or could not be read, or how the search goes.
    fn say_sum(&self) {
        let q = self.typed();
        let mut sum = vec![];
        if self.know.online() && !anticheat::plain(&q).is_empty() {
            let n = self.hits.borrow().get(&q).map(|h| h.total);
            if self.asking.borrow().is_some() {
                sum.push(tr("gl.asking").to_string());
            } else if let Some(f) = self.know.net.borrow().as_ref() {
                sum.push(fail_text(f).to_string());
            } else if let Some(n) = n {
                sum.push(trn("gl.hits", n, &[]));
            }
        } else if q.is_empty() {
            let lib = self.lib.borrow();
            if lib.broken > 0 {
                sum.push(trn("gl.broken", lib.broken, &[]));
            }
            if self.other.borrow().broken > 0 {
                sum.push(tr("g7.heroic_broken").into());
            }
            if lib.away > 0 {
                sum.push(trn("gl.away", lib.away, &[]));
            }
        }
        self.sum.set_label(&sum.join(" · "));
        self.sum.set_visible(!sum.is_empty());
    }

    /// Show the games that belong here now. Those that are there already stay as they are.
    fn fill(self: &Rc<Self>) {
        if !self.read.get() {
            return;
        }
        let key = self.typed();
        self.say_head();
        self.say_choices();
        let all = {
            let hits = self.hits.borrow();
            found(&key, &self.mine.borrow(), self.know.table.borrow().as_ref(), hits.get(&key).filter(|_| self.know.online()))
        };
        let only = self.only.get().filter(|_| key.is_empty());
        let all: Vec<Game> = all.into_iter().filter(|g| only.is_none_or(|o| o.has(&self.know, g))).collect();
        let stays = self.cards.borrow().iter().zip(&all).take_while(|(c, g)| c.game.key() == g.key() && c.game.verdict == g.verdict && c.game.linux == g.linux).count();
        for c in self.cards.borrow_mut().drain(stays..) {
            if let Some(f) = c.root.parent().and_downcast::<gtk::FlowBox>() {
                f.remove(&c.root);
            }
        }
        for c in self.cards.borrow().iter() {
            c.show(&self.know);
        }
        let none = all.is_empty();
        self.shown.replace(all);
        self.make(AT_ONCE.saturating_sub(stays));
        let shown = self.shown.borrow();
        self.own.set_visible(shown.iter().any(|g| g.mine));
        let others = shown.iter().any(|g| !g.mine);
        self.others.set_visible(others);
        self.away.set_visible(others);
        self.empty.set_visible(none && self.asking.borrow().is_none());
        if none {
            self.say_empty(&key);
        }
        self.say_sum();
        self.say_offer();
        if let Some(r) = self.source.borrow().as_ref() {
            r.set_what(&self.know.sources_line());
        }
    }

    /// Make the next `n` cards.
    fn make(self: &Rc<Self>, n: usize) {
        let shown = self.shown.borrow();
        let had = self.cards.borrow().len();
        let shops: HashSet<Option<&str>> = self.mine.borrow().iter().map(Game::from).collect();
        for g in shown.iter().skip(had).take(n) {
            let c = Rc::new(Card::new(g, shops.len() > 1));
            c.show(&self.know);
            c.cover.set(self.know.picture(g));
            if g.mine { self.own.append(&c.root) } else { self.others.append(&c.root) }
            self.cards.borrow_mut().push(c);
            self.know.find_picture(g);
            self.know.find_rating(g);
        }
    }

    fn say_empty(self: &Rc<Self>, typed: &str) {
        widgets::clear(&self.empty);
        let Some(st) = self.st.upgrade() else { return };
        if !typed.is_empty() {
            let on = self.know.online();
            let me = Rc::downgrade(self);
            let go = move || {
                if let Some(u) = me.upgrade() {
                    u.know.sources();
                }
            };
            let what = tr(match (on, self.know.net.borrow().is_some()) {
                (true, true) => "gl.no_answer_d",
                (true, false) => "gl.no_match_on",
                _ => "g7.no_match_off",
            });
            self.empty.append(&void(Void::Empty, tr("gl.no_match"), what, if on { None } else { Some((tr("g7.look_go"), Box::new(go))) }));
            return;
        }
        // (no games at all: where they come from)
        let me = Rc::downgrade(self);
        st.with_ctx(move |st, ctx| {
            // (what was typed meanwhile, or found, counts)
            if let Some(u) = me.upgrade().filter(|u| u.typed().is_empty() && u.mine.borrow().is_empty()) {
                widgets::clear(&u.empty);
                u.empty.append(&gameready::first_game(st, ctx, &u.lib.borrow()).root);
            }
        });
    }

    /// Back in this window without a game so far: perhaps Steam was signed in or has one now.
    fn again(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade().filter(|_| self.read.get() && self.mine.borrow().is_empty()) else { return };
        let u = Rc::downgrade(self);
        st.spawn(async move {
            let (lib, other) = engine::bg(|| {
                let home = andalus_core::data::home();
                (steamlib::read_home(&home), heroic::read(&home))
            })
            .await;
            let Some(u) = u.upgrade() else { return };
            if *u.lib.borrow() == lib && other.games.is_empty() {
                return;
            }
            u.lib.replace(lib);
            u.other.replace(other);
            u.answer();
        });
    }

    /// Nobody was asked yet whether these run: offered once, and gone for good when it is not wanted.
    fn say_offer(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let wanted = !self.know.online() && self.know.table.borrow().is_none() && !st.settings.borrow().games_look_gone && !self.mine.borrow().is_empty() && self.typed().is_empty();
        self.offer.set_visible(wanted);
        if !wanted || self.offer.first_child().is_some() {
            return;
        }
        let g = group("", "");
        let r = thing_row(Sign::Glyph("globe"), tr("g7.look"), tr("g7.look_d"), Level::Info);
        let u = Rc::downgrade(self);
        r.act(tr("g7.look_go"), move || {
            if let Some(u) = u.upgrade() {
                u.know.sources();
            }
        });
        let no = gtk::Button::builder().child(&Glyph::new("win-close", 16)).build();
        no.add_css_class("flat");
        no.add_css_class("g7-no");
        no.set_tooltip_text(Some(tr("g7.not_wanted")));
        no.update_property(&[gtk::accessible::Property::Label(tr("g7.not_wanted"))]);
        let u = Rc::downgrade(self);
        no.connect_clicked(move |_| {
            if let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) {
                st.settings.borrow_mut().games_look_gone = true;
                st.settings.borrow().save();
                u.offer.set_visible(false);
            }
        });
        r.row.beside(&no);
        g.add(&r.row);
        self.offer.append(&g.root);
    }

    /// Whether this PC is ready: a quiet line beside the choices, or a row of its own when not.
    fn say_ready(self: &Rc<Self>) {
        let small = theme::width() == Width::Small;
        widgets::clear(&self.ready);
        widgets::clear(&self.alert);
        let points = self.points.borrow();
        let (l, text) = points.as_ref().map_or((Level::Info, tr(if small { "g7.ready_s_look" } else { "g7.ready_look" }).to_string()), |p| gameready::line(p, small));
        let u = Rc::downgrade(self);
        let open = move || {
            if let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) {
                if let Some(p) = u.points.borrow().as_ref() {
                    gameready::show(&st, p);
                }
            }
        };
        let wrong = l == Level::Fail;
        self.alert.set_visible(wrong);
        self.ready.set_visible(!wrong);
        if wrong {
            let g = group("", "");
            let r = thing_row(Sign::Glyph("warn"), &text, tr("g7.ready_no_d"), Level::Fail);
            r.act(tr("g7.see"), open);
            g.add(&r.row);
            self.alert.append(&g.root);
            return;
        }
        let v = verdict_line(if l == Level::Ok { "check" } else { "info" }, l, &text);
        v.append(&Glyph::new("chev", 16));
        let b = gtk::Button::builder().child(&v).sensitive(points.is_some()).build();
        b.add_css_class("flat");
        b.add_css_class("g7-ready");
        b.update_property(&[gtk::accessible::Property::Label(&text)]);
        b.connect_clicked(move |_| open());
        self.ready.append(&b);
    }

    /// The keyboard goes to what comes after (or before) this shelf.
    fn leave(&self, from: &gtk::FlowBox, back: bool) {
        let first = |f: &gtk::FlowBox| f.is_visible() && f.first_child().is_some_and(|c| c.grab_focus());
        if back {
            let _ = *from == self.others && first(&self.own) || crate::tab::step(self.ready.upcast_ref(), gtk::DirectionType::TabBackward) || crate::tab::step(self.choices.upcast_ref(), gtk::DirectionType::TabBackward) || self.entry.grab_focus();
        } else {
            self.was_at.replace(from.focus_child().map(|c| c.downgrade()).unwrap_or_default());
            let _ = *from == self.own && first(&self.others) || crate::tab::step(self.ends.upcast_ref(), gtk::DirectionType::TabForward);
        }
    }

    fn details(&self, g: &Game) {
        if let Some(st) = self.st.upgrade() {
            gamedetails::open(&st, &self.know, g, self.ge.borrow().as_deref());
        }
    }
}

/// `at`: "does-not-start", "ready", "sources", "shops": the window of that name opens at once.
pub fn build(st: &Rc<Studio>, at: Option<String>) -> gtk::Widget {
    let head = status(st);
    head.say(tr("or.play"), tr("common.looking"));
    let entry = gtk::SearchEntry::builder().placeholder_text(tr("gl.search")).build();
    entry.add_css_class("page-find");
    entry.update_property(&[gtk::accessible::Property::Label(tr("gl.search"))]);
    head.end(&entry);
    let p = page(st, &head);
    let v = || gtk::Box::new(gtk::Orientation::Vertical, 0);
    let (alert, offer, empty) = (v(), v(), v());
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("g7-line");
    let choices = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let ready = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    ready.set_hexpand(true);
    ready.set_halign(gtk::Align::End);
    line.append(&choices);
    line.append(&ready);
    let (own, others) = (shelf(tr("or.play")), shelf(tr("g7.not_mine")));
    let away = label(tr("g7.not_mine"), &["g7-part"]);
    away.set_accessible_role(gtk::AccessibleRole::Heading);
    let sum = label("", &["g7-fine"]);
    let bones = bones();
    for w in [&alert, &offer] {
        w.set_visible(false);
        p.wide(w);
    }
    p.wide(&line);
    p.wide(&bones);
    for w in [own.upcast_ref::<gtk::Widget>(), away.upcast_ref(), others.upcast_ref(), empty.upcast_ref(), sum.upcast_ref()] {
        w.set_visible(false);
        p.wide(w);
    }
    let w = Rc::downgrade(st);
    let (shops, _) = link_open(Sign::Glyph("plus"), tr("g7.l_shops"), "", move || {
        if let Some(st) = w.upgrade() {
            gameready::other_shops(&st);
        }
    });
    let ends = v();
    let know = Know::new(st);
    let ui = Rc::new(Ui {
        st: Rc::downgrade(st),
        know: know.clone(),
        head,
        page: p,
        entry: entry.clone(),
        lib: RefCell::default(),
        other: RefCell::default(),
        ge: RefCell::default(),
        mine: RefCell::default(),
        hits: RefCell::default(),
        asking: RefCell::default(),
        only: Cell::default(),
        shown: RefCell::default(),
        cards: RefCell::default(),
        alert,
        choices,
        chosen: RefCell::default(),
        ready,
        offer,
        own,
        away,
        others,
        empty,
        sum,
        points: RefCell::default(),
        source: RefCell::default(),
        ends: ends.clone(),
        was_at: RefCell::default(),
        read: Cell::new(false),
        active: RefCell::default(),
    });
    st.keep(ui.clone());
    for f in [&ui.own, &ui.others] {
        let u = Rc::downgrade(&ui);
        f.connect_child_activated(move |_, c| {
            let Some(u) = u.upgrade() else { return };
            let g = u.cards.borrow().iter().find(|x| x.root == *c).map(|x| x.game.clone());
            if let Some(g) = g {
                u.details(&g);
            }
        });
    }
    // (the arrows go from game to game; Tab goes on, past a library of hundreds)
    for f in [&ui.own, &ui.others] {
        let k = gtk::EventControllerKey::new();
        k.set_propagation_phase(gtk::PropagationPhase::Capture);
        let u = Rc::downgrade(&ui);
        let me = f.downgrade();
        k.connect_key_pressed(move |_, key, _, m| {
            let (Some(u), Some(me)) = (u.upgrade(), me.upgrade()) else { return glib::Propagation::Proceed };
            let back = key == gtk::gdk::Key::ISO_Left_Tab;
            if !back && (key != gtk::gdk::Key::Tab || m.contains(gtk::gdk::ModifierType::CONTROL_MASK)) {
                return glib::Propagation::Proceed;
            }
            u.leave(&me, back);
            glib::Propagation::Stop
        });
        f.add_controller(k);
    }
    // ---- the end: windows of this page
    let act = |f: fn(&Rc<Ui>, &Rc<Studio>)| {
        let u = Rc::downgrade(&ui);
        move || {
            if let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) {
                f(&u, &st);
            }
        }
    };
    let (not, _) = link_open(Sign::Glyph("tool"), tr("g7.l_start"), "", act(|_, st| gameready::does_not_start(st, None)));
    let (src, row) = link_open(Sign::Glyph("globe"), tr("g7.l_src"), "", act(|u, _| u.know.sources()));
    ui.source.replace(Some(row));
    let mut all = vec![not, shops, src];
    if st.settings.borrow().lab.on {
        all.push(link_open(Sign::Glyph("game"), tr("lab.tab"), "", act(|_, st| st.go_at("games", Some("lab".into())))).0);
    }
    ends.append(&links("", &all));
    ui.page.last(&ends);
    let k = gtk::EventControllerKey::new();
    k.set_propagation_phase(gtk::PropagationPhase::Capture);
    let u = Rc::downgrade(&ui);
    let first = all.first().map(|b| b.downgrade());
    k.connect_key_pressed(move |_, key, _, _| {
        let at_first = first.as_ref().and_then(|b| b.upgrade()).is_some_and(|b| b.has_focus());
        let back = key == gtk::gdk::Key::ISO_Left_Tab && at_first;
        let to = u.upgrade().filter(|_| back).and_then(|u| u.was_at.borrow().upgrade()).filter(|c| c.is_mapped());
        if to.is_some_and(|c| c.grab_focus()) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
    });
    ends.add_controller(k);
    // ---- back from Steam, where one signed in or got a game
    let u = Rc::downgrade(&ui);
    ui.active.replace(Some(st.win.connect_is_active_notify(move |win| {
        if let Some(u) = u.upgrade().filter(|_| win.is_active()) {
            u.again();
        }
    })));
    // ---- the window's width
    let u = Rc::downgrade(&ui);
    theme::follow(&ui.own, move |w| {
        let Some(u) = u.upgrade() else { return };
        for c in u.cards.borrow().iter() {
            c.cover.set_least(if c.game.mine { wide(w) } else { wide_lying(w) });
        }
        u.say_choices();
        u.say_ready();
    });
    // ---- the end comes near
    let u = Rc::downgrade(&ui);
    ui.page.root.vadjustment().connect_value_changed(move |a| {
        if let Some(u) = u.upgrade().filter(|_| a.value() + 2.0 * a.page_size() > a.upper()) {
            u.more();
        }
    });
    // ---- news
    let u = Rc::downgrade(&ui);
    know.hear(move |n| {
        let Some(u) = u.upgrade() else { return false };
        match n {
            News::Table if u.know.loading.get() => {}
            News::Table => u.answer(),
            News::Online => {
                u.answer();
                u.look();
            }
            News::Ratings => u.fill(),
            News::Picture(k) => {
                for c in u.cards.borrow().iter().filter(|c| c.game.key() == *k) {
                    c.cover.set(u.know.picture(&c.game));
                }
            }
        }
        true
    });
    entry.set_search_delay(350);
    entry.connect_stop_search(|e| e.set_text(""));
    // Ctrl+F goes here while the page is open
    let w = Rc::downgrade(st);
    entry.connect_map(move |e| {
        if let Some(st) = w.upgrade() {
            st.search.replace(Some(e.clone()));
        }
    });
    let (u, ready_now) = (Rc::downgrade(&ui), at.as_deref() == Some("ready"));
    gameready::look(st, false, move |_, p| {
        if let Some(u) = u.upgrade() {
            u.points.replace(Some(p));
            u.say_ready();
            if ready_now {
                if let (Some(st), Some(p)) = (u.st.upgrade(), u.points.borrow().as_ref()) {
                    gameready::show(&st, p);
                }
            }
        }
    });
    let u = Rc::downgrade(&ui);
    st.spawn(async move {
        let (lib, other, table, ratings, ge) = engine::bg(|| {
            let home = andalus_core::data::home();
            (steamlib::read_home(&home), heroic::read(&home), Table::kept(), gamedb::kept(), core::proton_ge(&live::root(), &home))
        })
        .await;
        let Some(u) = u.upgrade() else { return };
        bones.set_visible(false);
        u.lib.replace(lib);
        u.other.replace(other);
        u.know.table.replace(table);
        u.know.ratings.replace(ratings);
        u.ge.replace(ge);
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
        let Some(st) = u.st.upgrade() else { return };
        match at.as_deref() {
            Some("does-not-start") => gameready::does_not_start(&st, None),
            Some("sources") => u.know.sources(),
            Some("shops") => gameready::other_shops(&st),
            _ => {}
        }
        // (pictures: as if the button, or the first game, was pressed)
        if std::env::var_os("ANDALUS_CENTER_AC_PRESS").is_some() && std::env::var_os("ANDALUS_CENTER_AC_TABLE").is_some() {
            u.know.download();
        }
        if let Ok(n) = std::env::var("ANDALUS_CENTER_DETAILS") {
            let g = found(&n, &u.mine.borrow(), u.know.table.borrow().as_ref(), None).into_iter().next();
            if let Some(g) = g {
                u.details(&g);
            }
        }
    });
    ui.page.widget()
}

/// Outlines of covers while the games are read; not at once, so that nothing flashes.
fn bones() -> gtk::FlowBox {
    let f = shelf(tr("common.loading"));
    f.set_opacity(0.0);
    f.set_can_focus(false);
    for _ in 0..12 {
        let c = gtk::FlowBoxChild::new();
        c.add_css_class("g7-card");
        c.set_focusable(false);
        c.set_child(Some(&Cover::new("", wide(theme::width()))));
        f.append(&c);
    }
    let w = f.downgrade();
    glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
        if let Some(f) = w.upgrade() {
            f.set_opacity(0.6);
        }
    });
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::anticheat::{Verdict, Way};
    use andalus_core::steamlib::Game as Steam;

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
        let g = |id, name: &str| Steam { id, name: name.into(), ..Default::default() };
        Library { steam: true, games: vec![g(413150, "Stardew Valley"), g(236390, "War Thunder"), g(1172470, "Apex Legends"), g(1097150, "Fall Guys")], ..Default::default() }
    }

    fn names(v: &[Game]) -> Vec<&str> {
        v.iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn the_last_played_comes_first_whoever_it_is_from() {
        let mut l = lib();
        l.games[2].played = 50;
        let other = heroic::Library { games: vec![heroic::Game { shop: heroic::Shop::Epic, id: "x".into(), name: "Alan Wake".into(), folder: "/g".into(), art: vec![], played: 90 }], broken: 0 };
        let v = mine(&l, &other, Some(&table()));
        assert_eq!(names(&v), ["Alan Wake", "Apex Legends", "Fall Guys", "Stardew Valley", "War Thunder"]);
        assert_eq!((v[0].from(), v[0].key().as_str(), v[1].from()), (Some("Epic"), "legendary/x", None));
        assert_eq!(v[2].verdict, Verdict::Setting(Way::Proton));
        // without the table nothing is claimed
        assert!(mine(&l, &other, None).iter().all(|l| l.verdict == Verdict::Unknown));
    }

    #[test]
    fn a_name_is_looked_for_in_the_library_then_in_the_table() {
        let t = table();
        let m = mine(&lib(), &heroic::Library::default(), Some(&t));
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
        let m = mine(&lib(), &heroic::Library::default(), Some(&t));
        let hit = |id, name: &str| Hit { id, name: name.into(), ..Default::default() };
        let mut h = Hits { games: vec![hit(236390, "War Thunder"), hit(7, "Warframe"), hit(413150, "Stardew Valley")], total: 90, asked: 50 };
        let v = found("war", &m, Some(&t), Some(&h));
        // (War of Rights has a number: it may be on Steam's next page)
        assert_eq!(names(&v), ["War Thunder", "Stardew Valley", "Warframe"]);
        assert!(v[1].mine && !v[2].mine, "found by Steam, and in the library");
        h.asked = 100;
        assert_eq!(names(&found("war", &m, Some(&t), Some(&h))).last(), Some(&"War of Rights"));
        assert_eq!(names(&found("fortnite", &m, Some(&t), None))[0], "Fortnite");
    }
}
