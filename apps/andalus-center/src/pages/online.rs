//! Games → Online games: which well-known ones let Linux play, any other by its name, and the
//! one-time setup of Fortnite (pages/eac.rs has its guide). The answers are the table's; without it
//! nothing is claimed.
use super::eac::{self, Eac};
use super::gamedetails;
use super::gameknow::{verdict_line, Game, Know, News};
use crate::engine::{self, Level};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf};
use crate::kit::*;
use crate::studio::Studio;
use crate::widgets;
use adw::prelude::*;
use andalus_core::anticheat::{self, Status as Lets, Table, Verdict, Way};
use andalus_core::{gameready as core, live, steamlib};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

/// Games many people ask about: only their names and Steam's numbers. What is so stands in the table.
const KNOWN: [(&str, Option<u32>); 12] = [
    ("Counter-Strike 2", Some(730)),
    ("Overwatch 2", Some(2_357_570)),
    ("Dead by Daylight", Some(381_210)),
    ("Marvel Rivals", Some(2_767_030)),
    ("Helldivers 2", Some(553_850)),
    ("Apex Legends", Some(1_172_470)),
    ("PUBG: Battlegrounds", Some(578_080)),
    ("Rust", Some(252_490)),
    ("Grand Theft Auto V", Some(271_590)),
    ("Battlefield 6", Some(2_807_960)),
    ("Valorant", None),
    ("League of Legends", None),
];

/// What the table weighs.
const SIZE: &str = "0.5 MB";

/// So many of the table's games by a typed name.
const MOST: usize = 24;

/// The answer on playing with others, in the table's own sense: "Not allowed" will not change by
/// trying, "Does not work" may. With its place in the list.
fn online(g: &Game) -> (u8, &'static str, Level, &'static str) {
    match (g.verdict, g.entry.as_ref().map(|e| e.status)) {
        (Verdict::Setting(_), _) => (1, "warn", Level::Warn, tr("g7.v_step")),
        (_, Some(Lets::Supported | Lets::Running)) => (0, "check", Level::Ok, tr("g7.o_works")),
        (_, Some(Lets::Planned)) => (2, "clock", Level::Info, tr("g7.o_plan")),
        (_, Some(Lets::Broken)) => (3, "win-close", Level::Fail, tr("g7.o_no")),
        (_, Some(Lets::Denied)) => (4, "win-close", Level::Fail, tr("g7.denied")),
        _ => (5, "help", Level::Info, tr("g7.v_unknown")),
    }
}

/// The well-known games, or those a typed name finds; the ones that work first.
fn list(q: &str, t: Option<&Table>, mine: &HashSet<u32>) -> Vec<Game> {
    let p = anticheat::plain(q);
    let of = |name: &str, id: Option<u32>, e| Game { mine: id.is_some_and(|i| mine.contains(&i)), ..Game::new(name, id, e) };
    let entry = |name: &str, id: Option<u32>| {
        let t = t?;
        let plain = anticheat::plain(name);
        id.and_then(|i| t.steam(i, name)).or_else(|| t.search(name, MOST).into_iter().find(|e| anticheat::plain(&e.name) == plain))
    };
    let mut v: Vec<Game> = KNOWN.iter().map(|(n, i)| of(n, *i, entry(n, *i))).filter(|g| anticheat::plain(&g.name).contains(&p)).collect();
    if !p.is_empty() {
        for e in t.map(|t| t.search(q, MOST)).unwrap_or_default() {
            if !v.iter().any(|g| g.steam.is_some() && g.steam == e.steam || anticheat::plain(&g.name) == anticheat::plain(&e.name)) {
                v.push(of(&e.name, e.steam, Some(e)));
            }
        }
        if "fortnite".starts_with(&p) && !v.iter().any(|g| anticheat::has_guide(&g.name)) {
            v.push(of("Fortnite", None, None));
        }
    }
    v.sort_by_cached_key(|g| (online(g).0, g.name.to_lowercase()));
    v
}

struct Ui {
    st: std::rc::Weak<Studio>,
    know: Rc<Know>,
    head: Rc<Status>,
    entry: gtk::SearchEntry,
    list: gtk::Box,
    get: gtk::Button,
    fortnite: gtk::Box,
    source: RefCell<Option<Row>>,
    mine: RefCell<HashSet<u32>>,
    ge: RefCell<Option<String>>,
    read: Cell<bool>,
    /// the list, or the guide
    both: gtk::Stack,
    guide: gtk::Box,
}

impl Ui {
    fn fill(self: &Rc<Self>) {
        if !self.read.get() {
            return;
        }
        let q = self.entry.text();
        let table = self.know.table.borrow();
        let v = list(&q, table.as_ref(), &self.mine.borrow());
        // (the keyboard stays where it is while the answers come)
        widgets::clear(&self.list);
        let g = group(tr(if q.trim().is_empty() { "g7.known" } else { "g7.o_found" }), "");
        self.get.set_label(&if self.know.loading.get() { tr("gl.getting").to_string() } else { trf("g7.get_table", &[&widgets::ltr(SIZE)]) });
        self.get.set_sensitive(!self.know.loading.get());
        self.get.set_visible(table.is_none());
        self.head.say(tr("or.eac"), tr(if table.is_none() { "g7.o_none" } else { "g7.o_sub" }));
        let c = crate::column::Cols::with(330, 3, 2);
        for x in &v {
            let (_, sign, l, words) = online(x);
            let r = Row::new(Sign::None, &x.name, "");
            r.end_named(&verdict_line(sign, l, words), None);
            let b = gtk::Button::builder().child(&r).build();
            b.add_css_class("k-link");
            b.update_property(&[gtk::accessible::Property::Label(&format!("{}, {words}", x.name))]);
            let (u, x) = (Rc::downgrade(self), x.clone());
            b.connect_clicked(move |_| {
                if let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) {
                    if x.verdict == Verdict::Setting(Way::Guide) {
                        u.open(true);
                    } else {
                        gamedetails::open(&st, &u.know, &x, u.ge.borrow().as_deref());
                    }
                }
            });
            c.append(&b);
        }
        // (twelve times "not known" says nothing: the list comes with the table)
        if table.is_none() && q.trim().is_empty() {
            return self.say_source();
        }
        if v.is_empty() {
            self.list.append(&void(Void::Empty, tr("gl.no_match"), tr(if table.is_some() { "g7.o_not_in" } else { "g7.o_none" }), None));
        } else {
            g.add(&c);
            self.list.append(&g.root);
        }
        self.say_source();
    }

    fn say_source(&self) {
        if let Some(r) = self.source.borrow().as_ref() {
            r.set_what(&self.know.sources_line());
        }
    }

    fn say_fortnite(self: &Rc<Self>, e: &Eac) {
        widgets::clear(&self.fortnite);
        let g = group("", "");
        let (n, of) = e.progress();
        let state = if e.started() { trf("g7.f_n", &[&n, &of]) } else { String::new() };
        let r = thing_row(Sign::Glyph("shield"), "Fortnite", tr("g7.f_d"), Level::Info);
        r.row.state(&state, Level::Info);
        let u = Rc::downgrade(self);
        r.act(tr("g7.f_show"), move || {
            if let Some(u) = u.upgrade() {
                u.open(true);
            }
        });
        g.add(&r.row);
        self.fortnite.append(&g.root);
    }

    /// The guide in the page's place, or back to the list.
    fn open(&self, on: bool) {
        if let Some(st) = self.st.upgrade().filter(|_| on && self.guide.first_child().is_none()) {
            eac::load(&st, &self.guide);
        }
        self.both.set_visible_child_name(if on { "guide" } else { "list" });
    }
}

/// `at`: "guide", the setup of Fortnite.
pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let at = st.take_at();
    let head = status(st);
    head.say(tr("or.eac"), tr("common.looking"));
    let entry = gtk::SearchEntry::builder().placeholder_text(tr("gl.search")).build();
    entry.add_css_class("page-find");
    entry.update_property(&[gtk::accessible::Property::Label(tr("gl.search"))]);
    head.end(&entry);
    let p = page(st, &head);
    let v = || gtk::Box::new(gtk::Orientation::Vertical, 0);
    let (first, l, second, guide) = (v(), v(), v(), v());
    let get = main_button("");
    get.set_halign(gtk::Align::Start);
    get.set_visible(false);
    let fortnite = v();
    l.append(&loading(6));
    p.wide(&first);
    p.wide(&get);
    p.wide(&l);
    p.wide(&second);
    let both = gtk::Stack::builder().transition_type(gtk::StackTransitionType::None).vhomogeneous(false).build();
    both.add_named(&p.widget(), Some("list"));
    // ---- the guide's own view, with a way back
    let inside = v();
    inside.add_css_class("pg");
    inside.add_css_class("k-page");
    let back = widgets::up_button();
    inside.append(&back);
    inside.append(&super::title(tr("eac.title"), tr("eac.sub")));
    guide.add_css_class("eac-flow");
    inside.append(&guide);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&inside).vexpand(true).build();
    sc.add_css_class("shelf-in");
    both.add_named(&sc, Some("guide"));
    let know = Know::new(st);
    let ui = Rc::new(Ui { st: Rc::downgrade(st), know: know.clone(), head, entry: entry.clone(), list: l, get, fortnite, source: RefCell::default(), mine: RefCell::default(), ge: RefCell::default(), read: Cell::new(false), both: both.clone(), guide });
    st.keep(ui.clone());
    let u = Rc::downgrade(&ui);
    let up = move || {
        let Some(u) = u.upgrade().filter(|u| u.both.visible_child_name().as_deref() == Some("guide")) else { return false };
        u.open(false);
        true
    };
    st.on_up(up.clone());
    back.connect_clicked(move |_| {
        up();
    });
    let u = Rc::downgrade(&ui);
    ui.get.connect_clicked(move |_| {
        if let Some(u) = u.upgrade() {
            u.know.download();
        }
    });
    let src = {
        let r = Row::new(Sign::Glyph("globe"), tr("g7.l_src"), "");
        r.end_named(&Glyph::new("chev", 18), None);
        let b = gtk::Button::builder().child(&r).build();
        b.add_css_class("k-link");
        b.update_property(&[gtk::accessible::Property::Label(tr("g7.l_src"))]);
        let u = Rc::downgrade(&ui);
        b.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                u.know.sources();
            }
        });
        ui.source.replace(Some(r));
        b
    };
    p.last(&links("", &[src]));
    let u = Rc::downgrade(&ui);
    know.hear(move |n| {
        let Some(u) = u.upgrade() else { return false };
        if matches!(n, News::Table | News::Online) {
            u.fill();
            if let (Some(st), Some(f)) = (u.st.upgrade(), u.know.fail.borrow().as_ref()) {
                st.toast(super::gameknow::fail_text(f));
            }
        }
        true
    });
    entry.connect_stop_search(|e| e.set_text(""));
    let w = Rc::downgrade(st);
    entry.connect_map(move |e| {
        if let Some(st) = w.upgrade() {
            st.search.replace(Some(e.clone()));
        }
    });
    let u = Rc::downgrade(&ui);
    entry.connect_search_changed(move |_| {
        if let Some(u) = u.upgrade() {
            u.fill();
        }
    });
    if at.as_deref() == Some("guide") || std::env::var_os("ANDALUS_CENTER_EAC_RUN").is_some() {
        ui.open(true);
    }
    let u = Rc::downgrade(&ui);
    st.spawn(async move {
        let (table, lib, ratings, ge) = engine::bg(|| {
            let home = andalus_core::data::home();
            (Table::kept(), steamlib::read_home(&home), andalus_core::gamedb::kept(), core::proton_ge(&live::root(), &home))
        })
        .await;
        {
            let Some(u) = u.upgrade() else { return };
            u.know.table.replace(table);
            u.know.ratings.replace(ratings);
            u.mine.replace(lib.games.iter().map(|g| g.id).collect());
            u.ge.replace(ge);
            u.read.set(true);
            u.fill();
        }
        // (begun, or started in its own start-up: it comes first)
        let e = engine::bg(eac::read_state).await;
        let Some(u) = u.upgrade() else { return };
        u.say_fortnite(&e);
        if e.started() { first.append(&u.fortnite) } else { second.append(&u.fortnite) }
        if e.in_eac {
            u.open(true);
        }
    });
    both.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        Table::parse(
            r#"[{"name":"Apex Legends","status":"Denied","storeIds":{"steam":"1172470"}},
                {"name":"PUBG: BATTLEGROUNDS","status":"Broken","storeIds":{"steam":"578080"}},
                {"name":"VALORANT","status":"Denied"},
                {"name":"Fortnite","status":"Running"},
                {"name":"Counter-Strike 2","status":"Supported","storeIds":{"steam":"730"}},
                {"name":"War Thunder","status":"Supported","storeIds":{"steam":"236390"}}]"#
                .as_bytes(),
            0,
            1,
        )
        .unwrap()
    }

    #[test]
    fn what_works_comes_first_and_the_words_keep_no_apart() {
        let v = list("", Some(&table()), &HashSet::from([730]));
        assert_eq!(v.len(), KNOWN.len());
        assert_eq!((v[0].name.as_str(), v[0].mine, online(&v[0]).3), ("Counter-Strike 2", true, tr("g7.o_works")));
        let of = |n: &str| online(v.iter().find(|g| g.name == n).unwrap()).3;
        assert_eq!((of("PUBG: Battlegrounds"), of("Apex Legends"), of("Valorant")), (tr("g7.o_no"), tr("g7.denied"), tr("g7.denied")));
        assert_eq!(of("Rust"), tr("g7.v_unknown"), "not in the table: nothing is claimed");
    }

    #[test]
    fn without_the_table_nothing_is_known_and_our_data_has_no_answers() {
        assert!(list("", None, &HashSet::new()).iter().all(|g| online(g).0 == 5));
        assert_eq!(list("fortn", None, &HashSet::new())[0].verdict, Verdict::Setting(Way::Guide));
    }

    #[test]
    fn a_name_finds_what_the_table_has() {
        let t = table();
        let names = |q: &str| list(q, Some(&t), &HashSet::new()).into_iter().map(|g| g.name).collect::<Vec<_>>();
        assert_eq!(names("war th"), ["War Thunder"]);
        assert_eq!(names("apex"), ["Apex Legends"], "not twice");
        assert!(names("zzz").is_empty());
    }
}
