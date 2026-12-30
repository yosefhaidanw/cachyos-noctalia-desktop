//! Help: one question, "What is wrong?", answered in one's own words or from the ten troubles most
//! people come with; then the others by what they belong to. A trouble opens as a visit (visit.rs), step
//! by step. "Check everything" is for those who do not know. Nothing here changes anything.
//!
//! Everything stands on this one page: the way back leads through what was open on it, then to where one
//! came from.
use super::trouble::{self as tools, lt, msg};
use super::visit::{self, Visit};
use crate::column::Cols;
use crate::engine;
use crate::i18n::{tr, trf, trn};
use crate::kit::*;
use crate::order::Part;
use crate::studio::Studio;
use crate::widgets::{self, date};
use adw::prelude::*;
use andalus_core::l10n::Lang;
use andalus_core::paclog::{self, Full};
use andalus_core::report::Own;
use andalus_core::symptom::{self, Matcher, Symptom, Symptoms};
use andalus_core::trouble::{Level as TLevel, Manifest, Report};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// Looked at so shortly ago, it is not looked at again.
const FRESH: Duration = Duration::from_secs(20);
/// The quick look when the page opens: these are done in a moment and ask nobody outside.
const QUICK: [&str; 10] = ["audio", "stutter", "sleep", "freeze", "crashes", "slow", "steam", "gpu", "display", "failed-units"];
/// One that takes longer is left out of the quick look.
const PATIENCE: Duration = Duration::from_secs(3);

/// What the page knows of this PC and of all troubles.
pub(super) struct Data {
    pub m: Manifest,
    pub s: Symptoms,
    words: Matcher,
    fits: BTreeSet<String>,
    has: BTreeSet<&'static str>,
    pub tests: BTreeSet<&'static str>,
    update: Option<Full>,
}

/// Reads files and asks the tools: not on the window's thread.
fn read() -> Result<Data, String> {
    let root = Path::new("/");
    let m = Manifest::load()?;
    let s = Symptoms::load()?;
    let tests = std::thread::spawn(super::ttests::fitting);
    let fits = m.tool.iter().zip(tools::detect(&m)).filter(|(_, f)| *f).map(|(t, _)| t.id.clone()).collect();
    let words = Matcher::load(&s)?.with_games(crate::find::games().iter().map(String::as_str));
    let has = if tools::faked() { symptom::NEEDS.into_iter().collect() } else { symptom::has(root) };
    Ok(Data { words, fits, has, tests: tests.join().unwrap_or_default(), update: paclog::last_new(&paclog::tail(root)), m, s })
}

/// The troubles a sentence is about, the closest first, whatever this PC has: by what the words mean,
/// then by the names.
pub(crate) fn closest<'a>(s: &'a Symptoms, words: &'a Matcher, q: &str) -> Vec<&'a str> {
    let mut v = words.rank(q, false);
    // (a word that is only half typed yet: by the names. In a sentence "ate" would find "update")
    if v.is_empty() || q.split_whitespace().count() <= 2 {
        let names: Vec<(String, String)> = s.symptom.iter().map(|s| (format!("{}\n{}", s.name.get(Lang::En), s.name.get(Lang::Ar)), String::new())).collect();
        for i in crate::find::fitting(q, &names) {
            if !v.contains(&s.symptom[i].id.as_str()) {
                v.push(&s.symptom[i].id);
            }
        }
    }
    v
}

impl Data {
    pub fn fits(&self, tool: &str) -> bool {
        self.fits.contains(tool)
    }

    pub fn possible(&self, s: &Symptom) -> bool {
        self.s.possible(s, &self.has, &|t| self.fits(t))
    }

    fn ten(&self) -> Vec<&Symptom> {
        self.s.ten(&self.has, &|t| self.fits(t))
    }

    /// What was found for this trouble, in words.
    fn finding(&self, s: &Symptom, seen: &BTreeMap<String, Report>) -> Option<(String, Level)> {
        let plan = self.s.plan(s, &self.m, &|t| self.fits(t), seen);
        self.s.finding(s, &plan, seen).map(|f| (msg(&self.m, &f.key, &f.args), tools::level(f.level)))
    }

    /// The troubles a sentence is about, the closest first.
    fn about(&self, q: &str) -> Vec<&Symptom> {
        let mut v: Vec<&Symptom> = closest(&self.s, &self.words, q).into_iter().filter_map(|id| self.s.get(id)).filter(|s| self.possible(s)).collect();
        // (one word alone says only what it is about: what most people come with goes first)
        if q.split_whitespace().count() == 1 {
            let ten: Vec<&str> = self.ten().iter().map(|s| s.id.as_str()).collect();
            v.sort_by_key(|s| !ten.contains(&s.id.as_str()));
        }
        v.truncate(5);
        v
    }
}

struct Left {
    id: String,
    trail: Vec<View>,
    linked: bool,
}

/// What a tool said, and when.
type Seen = BTreeMap<String, (Instant, Report)>;

thread_local! {
    static DATA: RefCell<Option<(Instant, Rc<Data>)>> = const { RefCell::new(None) };
    static SEEN: RefCell<Seen> = const { RefCell::new(BTreeMap::new()) };
    /// what was open when a step led to another page, and the way that led there: one comes back to it
    static LEFT: RefCell<Option<Left>> = const { RefCell::new(None) };
    static OWN: RefCell<Own> = RefCell::default();
}

/// What the tools said lately (at most so long ago).
pub(super) fn seen(within: Duration) -> BTreeMap<String, Report> {
    SEEN.with(|s| s.borrow().iter().filter(|(_, (t, _))| t.elapsed() < within).map(|(k, (_, r))| (k.clone(), r.clone())).collect())
}

pub(super) fn remember(tool: &str, r: Report) {
    SEEN.with(|s| s.borrow_mut().insert(tool.into(), (Instant::now(), r)));
}

/// Something was repaired: what was seen before it says nothing any more.
pub(super) fn forget() {
    SEEN.with(|s| s.borrow_mut().clear());
}

/// What the report takes from here: the sentence, the trouble, and what was tried for it.
pub fn own() -> Own {
    let mut o = OWN.with(|o| o.borrow().clone());
    o.tried = o.symptom.as_deref().map(visit::tried).unwrap_or_default();
    o
}

pub(super) fn own_symptom(id: Option<&str>) {
    OWN.with(|o| o.borrow_mut().symptom = id.map(Into::into));
}

pub fn own_text(t: &str) {
    OWN.with(|o| o.borrow_mut().text = t.into());
}

#[derive(Clone)]
enum View {
    Front,
    /// some troubles that belong together: their heading, and their ids
    About(String, Vec<String>),
    Visit(String),
    All,
    /// all of them, or one
    Tests(Option<String>),
}

pub(super) struct Help {
    pub st: Weak<Studio>,
    pub s: Rc<Status>,
    pub p: Page,
    pub data: Rc<Data>,
    /// another page led here: the way back from the first thing shown is the window's
    linked: Cell<bool>,
    trail: RefCell<Vec<View>>,
    /// counts what was shown: an answer that comes later belongs to something else
    turn: Cell<u32>,
    tests: RefCell<Option<Rc<super::ttests::Tests>>>,
    visit: RefCell<Option<Rc<Visit>>>,
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let s = status(st);
    s.say(tr("hp.ask"), tr("hp.ask_d"));
    let p = page(st, &s);
    let w = p.widget();
    w.add_css_class("h7");
    let at = st.take_at();
    let left = LEFT.with(|l| l.take()).filter(|_| at.is_none());
    let known = DATA.with(|d| d.borrow().as_ref().filter(|(t, _)| t.elapsed() < Duration::from_secs(300)).map(|(_, d)| d.clone()));
    if let Some(d) = known {
        fill(st, s, p, d, at, left);
        return w;
    }
    p.wide(&loading(5));
    let (weak, root) = (Rc::downgrade(st), w.downgrade());
    st.spawn(async move {
        let r = engine::bg(read).await;
        let (Some(st), Some(_)) = (weak.upgrade(), root.upgrade().filter(|w| w.root().is_some())) else { return };
        p.clear();
        match r {
            Ok(d) => {
                let d = Rc::new(d);
                DATA.with(|x| x.replace(Some((Instant::now(), d.clone()))));
                fill(&st, s, p, d, at, left);
            }
            Err(e) => p.wide(&failed(tr("hp.load_failed"), tr("hp.load_failed_d"), &e, None)),
        }
    });
    w
}

fn fill(st: &Rc<Studio>, s: Rc<Status>, p: Page, data: Rc<Data>, at: Option<String>, left: Option<Left>) {
    let mut first = at.as_deref().and_then(|a| address(&data, a));
    // (opened at once at some place: the question is the way back, unless another page led here)
    let (mut trail, mut linked) = (vec![], first.is_some() && st.came_by_link());
    if first.is_some() && !linked {
        trail.push(View::Front);
    }
    let back_again = left.is_some();
    if let Some(l) = left {
        (first, trail, linked) = (Some(View::Visit(l.id)), l.trail, l.linked);
    }
    let h = Rc::new(Help { st: Rc::downgrade(st), s, p, data, linked: Cell::new(linked), trail: RefCell::new(trail), turn: Cell::new(0), tests: RefCell::default(), visit: RefCell::default() });
    let w = Rc::downgrade(&h);
    st.on_up(move || w.upgrade().is_some_and(|h| h.up()));
    h.open(first.unwrap_or(View::Front));
    if back_again && linked {
        // (Help was opened anew since, by the rail: no page is behind it any more. The window knows its
        // own way back only when this page stands)
        let w = Rc::downgrade(&h);
        glib::idle_add_local_once(move || {
            if let Some((h, st)) = w.upgrade().and_then(|h| Some((h.clone(), h.st.upgrade()?))) {
                if h.linked.get() && !st.came_by_link() {
                    h.linked.set(false);
                    h.trail.borrow_mut().insert(0, View::Front);
                    h.say_back(&st);
                }
            }
        });
    }
    st.keep(h);
}

/// Where a link, the search or "Something wrong?" of a part leads.
fn address(d: &Data, at: &str) -> Option<View> {
    if at == "tests" {
        return Some(View::Tests(None));
    }
    if at == "everything" {
        return Some(View::All);
    }
    if let Some(t) = at.strip_prefix("test-") {
        return Some(View::Tests(Some(t.into())));
    }
    let some = |name: &str, ids: Vec<String>| {
        let ids: Vec<String> = ids.into_iter().filter(|i| d.s.get(i).is_some_and(|s| d.possible(s))).collect();
        match ids.len() {
            0 => View::Front,
            1 => View::Visit(ids[0].clone()),
            _ => View::About(name.into(), ids),
        }
    };
    if let Some((_, p)) = at.strip_prefix("about-").and_then(crate::order::by_id) {
        return Some(some(tr(p.name), p.fix.iter().map(|f| f.to_string()).collect()));
    }
    if d.s.get(at).is_none() {
        if let Some(g) = d.m.group.iter().find(|g| g.id == at) {
            return Some(some(&lt(&g.name), d.s.symptom.iter().filter(|s| s.thing == at).map(|s| s.id.clone()).collect()));
        }
    }
    d.s.at(at).map(|s| View::Visit(s.id.clone()))
}

/// "Something wrong?" of a part: the address of its troubles here.
pub fn of_part(p: &Part) -> String {
    format!("about-{}", p.id)
}

/// Help is opened at its front the next time. (What was tried for a trouble is kept with it.)
pub fn at_front() {
    LEFT.take();
}

impl Help {
    fn go(self: &Rc<Self>, now: View, to: View) {
        self.trail.borrow_mut().push(now);
        self.open(to);
    }

    /// The window's Back says where it leads: to what was open here before, or (None) out of Help.
    fn say_back(&self, st: &Studio) {
        st.inside(self.trail.borrow().last().map(|v| match v {
            View::Front => tr(crate::order::place("troubleshoot").map_or("nav.back", |p| p.name)),
            View::About(..) => tr("hp.b_about"),
            View::Visit(_) => tr("hp.b_visit"),
            View::All => tr("hp.b_all"),
            View::Tests(_) => tr("hp.b_tests"),
        }));
    }

    /// A step leads to another page: one comes back to this trouble, and from it the way one came.
    pub fn leave(&self, id: &str) {
        LEFT.with(|l| l.replace(Some(Left { id: id.into(), trail: self.trail.borrow().clone(), linked: self.linked.get() })));
    }

    /// One back. False: the page itself is left.
    fn up(self: &Rc<Self>) -> bool {
        let Some(v) = self.trail.borrow_mut().pop() else { return false };
        self.open(v);
        true
    }

    pub fn home(self: &Rc<Self>) {
        self.trail.borrow_mut().clear();
        self.open(View::Front);
    }

    pub fn turn(&self) -> u32 {
        self.turn.get()
    }

    fn open(self: &Rc<Self>, v: View) {
        let Some(st) = self.st.upgrade() else { return };
        self.turn.set(self.turn.get() + 1);
        self.hold(None);
        self.visit.replace(None);
        self.p.clear();
        self.p.root.vadjustment().set_value(0.0);
        self.s.level(None);
        self.say_back(&st);
        match v {
            View::Front => front(&st, self),
            View::About(name, ids) => about(&st, self, &name, &ids),
            View::Visit(id) => {
                let v = visit::open(&st, self, &id);
                self.visit.replace(v);
            }
            View::All => everything(&st, self),
            View::Tests(one) => tests(&st, self, one),
        }
    }

    /// The tests that are on the page now; those before are stopped.
    pub fn hold(&self, t: Option<Rc<super::ttests::Tests>>) {
        if let Some(old) = self.tests.replace(t) {
            old.stop_all();
        }
    }

    /// From one trouble to another one; the way back leads to the one before it.
    pub fn other(self: &Rc<Self>, from: &str, to: &str) {
        self.go(View::Visit(from.into()), View::Visit(to.into()));
    }

    /// A trouble as a row that opens it.
    fn row(self: &Rc<Self>, now: &View, sign: Sign, s: &Symptom, what: &str) -> Row {
        let r = Row::new(sign, &lt(&s.name), what);
        let (w, now, id) = (Rc::downgrade(self), now.clone(), s.id.clone());
        r.leads(move || {
            if let Some(h) = w.upgrade() {
                h.go(now.clone(), View::Visit(id.clone()));
            }
        });
        r
    }
}

/// The sign of a trouble that stands large.
pub(super) fn glyph(s: &Symptom) -> &'static str {
    match s.id.as_str() {
        "no-sound" | "crackle" => "sound-off",
        "mic" => "sound",
        "no-internet" => "globe",
        "wifi" => "net",
        "game-start" | "game-slow" | "controller" => "game",
        "update-fails" | "since-update" => "undo",
        "get-app" | "app-crash" => "window",
        "slow-pc" | "slow-start" | "clock" => "clock",
        "freeze" | "no-start" => "warn",
        "no-wake" | "shutdown" => "moon",
        "battery" => "bat",
        "printer" => "print",
        "bt-pair" | "bt-sound" => "headset",
        "keyboard" => "keys",
        "mouse" => "mouse",
        "disk-full" => "ssd",
        "hot-loud" => "fan",
        _ => "dev",
    }
}

fn label_in(w: &gtk::Widget, class: &str) -> Option<gtk::Label> {
    let mut c = w.first_child();
    while let Some(x) = c {
        if x.has_css_class(class) {
            return x.downcast().ok();
        }
        if let Some(l) = label_in(&x, class) {
            return Some(l);
        }
        c = x.next_sibling();
    }
    None
}

/// Large choices in two rooms side by side. A finding takes the place of a choice's own sentence, and
/// both have the same room: nothing moves.
fn large(rows: &[Row]) -> Cols {
    let b = Cols::with(250, 2, 18);
    for half in rows.chunks(rows.len().div_ceil(2).max(1)) {
        let (g, v) = (group("", ""), gtk::Box::new(gtk::Orientation::Vertical, 0));
        for r in half {
            r.add_css_class("h7-large");
            if let Some(l) = label_in(r.upcast_ref(), "k-what") {
                l.set_lines(2);
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            v.append(r);
        }
        g.add(&v);
        b.append(&g.root);
    }
    b
}

/// A finding under a trouble's name: dark and strong, and coloured only where something is broken (most
/// of it is a button away, and a red page frightens).
fn found_on(r: &Row, (t, l): &(String, Level)) {
    r.what_is(t, if *l == Level::Fail { Level::Fail } else { Level::Info });
    r.add_css_class("h7-found");
}

/// The quick look: one tool after the other, and what it finds stands under its trouble.
fn look(h: &Rc<Help>, rows: Vec<(String, Row)>) {
    let d = h.data.clone();
    let mut left: VecDeque<&'static str> = QUICK.into_iter().filter(|t| d.fits(t) && rows.iter().any(|(id, _)| d.s.get(id).is_some_and(|s| s.looks().any(|(x, _)| x == *t)))).collect();
    let show = move |d: &Data| {
        let seen = seen(Duration::from_secs(600));
        for (s, r) in rows.iter().filter_map(|(id, r)| Some((d.s.get(id)?, r))) {
            if let Some(f) = d.finding(s, &seen) {
                found_on(r, &f);
                r.set_tooltip_text(Some(&f.0));
            }
        }
    };
    let had = seen(Duration::from_secs(60));
    left.retain(|t| !had.contains_key(*t));
    show(&d);
    let (w, turn) = (Rc::downgrade(h), h.turn());
    let Some(st) = h.st.upgrade() else { return };
    st.spawn(async move {
        // (a game has the PC for itself)
        if engine::bg(|| andalus_core::link::game_runs(Path::new("/proc"))).await {
            return;
        }
        for t in left {
            let r = glib::future_with_timeout(PATIENCE, engine::bg(move || tools::run_user(t, "check"))).await;
            let Some(h) = w.upgrade().filter(|h| h.turn() == turn) else { return };
            if let Ok(Ok((_, r))) = r {
                remember(t, r);
                show(&h.data);
            }
        }
    });
}

fn front(st: &Rc<Studio>, h: &Rc<Help>) {
    let d = &h.data;
    h.s.say(tr("hp.ask"), tr("hp.ask_d"));
    // the field, and what to press when one does not know
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("h7-line");
    let field = gtk::SearchEntry::builder().placeholder_text(tr("hp.say")).hexpand(true).valign(gtk::Align::Center).build();
    field.add_css_class("h7-field");
    field.update_property(&[gtk::accessible::Property::Label(tr("hp.say"))]);
    let all = button(tr("hp.all"));
    all.set_tooltip_text(Some(tr("hp.all_d")));
    let unknown = Rc::new(Cell::new(false));
    let (w, u) = (Rc::downgrade(h), unknown.clone());
    all.connect_clicked(move |_| {
        let Some(h) = w.upgrade() else { return };
        if !u.get() {
            h.go(View::Front, View::All);
        } else if let Some(st) = h.st.upgrade() {
            st.go_at("report", None);
        }
    });
    line.append(&field);
    line.append(&all);
    h.p.wide(&line);

    let ten: Vec<(String, Row)> = d.ten().into_iter().map(|s| (s.id.clone(), h.row(&View::Front, Sign::Glyph(glyph(s)), s, &s.what.as_ref().map(lt).unwrap_or_default()))).collect();
    let choices = large(&ten.iter().map(|x| x.1.clone()).collect::<Vec<_>>());
    choices.update_property(&[gtk::accessible::Property::Label(tr("hp.common"))]);
    let fits = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let both = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).transition_duration(120).build();
    both.add_named(&choices, Some("ten"));
    both.add_named(&fits, Some("fits"));
    h.p.wide(&both);
    typed(h, &field, &both, &fits, (&all, unknown));

    // the others, by what they belong to
    let large: BTreeSet<&str> = ten.iter().map(|x| x.0.as_str()).collect();
    let mut looked = ten.clone();
    for (title, ids) in SECTIONS {
        let v: Vec<&Symptom> = ids.iter().filter(|i| !large.contains(*i)).filter_map(|i| d.s.get(i)).filter(|s| d.possible(s)).collect();
        if v.is_empty() {
            continue;
        }
        let g = group(tr(title), "");
        for s in v {
            let last = d.update.as_ref().filter(|_| s.id == "since-update").map(|u| {
                let when = u.at.map_or_else(|| widgets::ltr(&u.day), |t| date(&t.to_string()));
                trf("hp.last_update", &[&when, &trn("hp.packages", u.packages, &[])])
            });
            // (the taskbar falls and comes back: said here, so its line has its room from the start)
            let bar = s.id == "desktop-gone";
            let what = last.or_else(|| s.what.as_ref().filter(|_| bar).map(lt)).unwrap_or_default();
            let r = h.row(&View::Front, Sign::None, s, &what);
            g.add(&r);
            if bar {
                looked.push((s.id.clone(), r));
            }
        }
        h.p.put(&g.root);
    }
    look(h, looked);
    h.p.last(&links(
        tr("kit.more"),
        &[link_row(st, Sign::Glyph("page"), tr("hp.to_report"), tr("hp.to_report_d"), To::Page("report", None)), {
            let b = link_row(st, Sign::Glyph("tune"), tr("hp.to_tests"), tr("hp.to_tests_d"), To::Page("troubleshoot", Some("tests")));
            b.set_visible(!d.tests.is_empty());
            b
        }],
    ));
    st.search.replace(Some(field.clone()));
    if let Ok(q) = std::env::var("ANDALUS_CENTER_TYPED") {
        field.set_text(&q);
        field.emit_activate();
    }
}

/// Every trouble that is not among the large ones stands in one of these.
const SECTIONS: [(&str, &[&str]); 6] = [
    ("hp.g_updates", &["since-update", "update-fails", "get-app", "app-crash"]),
    ("hp.g_start", &["no-start", "slow-start", "no-wake", "shutdown", "boot-menu"]),
    ("hp.g_sound", &["no-sound", "crackle", "mic", "bt-pair", "bt-sound"]),
    ("hp.g_screen", &["black-flicker", "screen-wrong", "second-screen", "desktop-gone", "letters", "thumbnails"]),
    ("hp.g_devices", &["no-internet", "wifi", "keyboard", "mouse", "controller", "printer", "game-slow", "game-start"]),
    ("hp.g_pc", &["slow-pc", "freeze", "hot-loud", "battery", "disk-full", "clock"]),
];

/// The field: what fits takes the place of the ten while there is something in it.
fn typed(h: &Rc<Help>, field: &gtk::SearchEntry, both: &gtk::Stack, fits: &gtk::Box, (all, unknown): (&gtk::Button, Rc<Cell<bool>>)) {
    let first: Rc<RefCell<Option<String>>> = Rc::default();
    let show = {
        let (w, both, fits, first, all) = (Rc::downgrade(h), both.downgrade(), fits.downgrade(), first.clone(), all.downgrade());
        move |q: &str, sure: bool| {
            let (Some(h), Some(both), Some(fits), Some(all)) = (w.upgrade(), both.upgrade(), fits.upgrade(), all.upgrade()) else { return };
            let q = q.trim();
            first.replace(None);
            // (known again, or not said yet)
            if unknown.replace(false) {
                h.s.say(tr("hp.ask"), tr("hp.ask_d"));
                all.set_label(tr("hp.all"));
            }
            if q.chars().count() < 2 {
                both.set_visible_child_name("ten");
                own_text("");
                return;
            }
            let v = h.data.about(q);
            if v.is_empty() && !sure {
                both.set_visible_child_name("ten");
                return;
            }
            // (the sentence goes with the person into the report, never anywhere else)
            own_text(q);
            widgets::clear(&fits);
            first.replace(v.first().map(|s| s.id.clone()));
            if v.is_empty() {
                // (the choices stay where they are; the line above says it, and the button beside the
                // field takes the sentence along)
                own_symptom(None);
                unknown.set(true);
                both.set_visible_child_name("ten");
                h.s.say(tr("hp.ask"), tr("hp.unknown"));
                all.set_label(tr("hp.report_it"));
                crate::widgets::announce(&fits, tr("hp.unknown"));
                return;
            }
            let g = group(tr("hp.fits"), "");
            let seen = seen(Duration::from_secs(600));
            for s in v {
                let r = h.row(&View::Front, Sign::Glyph(glyph(s)), s, &s.what.as_ref().map(lt).unwrap_or_default());
                if let Some(f) = h.data.finding(s, &seen) {
                    found_on(&r, &f);
                }
                g.add(&r);
            }
            fits.append(&g.root);
            both.set_visible_child_name("fits");
        }
    };
    let show = Rc::new(show);
    let s2 = show.clone();
    field.connect_search_changed(move |e| {
        let q = e.text();
        s2(&q, false);
        // (a sentence that is through and fits nothing: said after a pause, not while one types)
        if q.trim().contains(' ') {
            let (e, s) = (e.downgrade(), s2.clone());
            glib::timeout_add_local_once(Duration::from_millis(900), move || {
                if let Some(e) = e.upgrade().filter(|e| e.text() == q) {
                    s(&e.text(), true);
                }
            });
        }
    });
    let w = Rc::downgrade(h);
    field.connect_activate(move |e| {
        show(&e.text(), true);
        let (Some(h), Some(id)) = (w.upgrade(), first.borrow().clone()) else { return };
        if std::env::var_os("ANDALUS_CENTER_TYPED").is_none() {
            h.go(View::Front, View::Visit(id));
        }
    });
}

fn about(_st: &Rc<Studio>, h: &Rc<Help>, name: &str, ids: &[String]) {
    h.s.say(&trf("hp.about", &[&name]), tr("hp.about_d"));
    let now = View::About(name.into(), ids.to_vec());
    let rows: Vec<(String, Row)> = ids.iter().filter_map(|i| h.data.s.get(i)).map(|s| (s.id.clone(), h.row(&now, Sign::Glyph(glyph(s)), s, &s.what.as_ref().map(lt).unwrap_or_default()))).collect();
    h.p.wide(&large(&rows.iter().map(|x| x.1.clone()).collect::<Vec<_>>()));
    look(h, rows);
    let g = group("", "");
    let r = Row::new(Sign::Glyph("help"), tr("hp.else"), "");
    let w = Rc::downgrade(h);
    r.leads(move || {
        if let Some(h) = w.upgrade() {
            h.go(now.clone(), View::Front);
        }
    });
    g.add(&r);
    h.p.put(&g.root);
}

fn tests(st: &Rc<Studio>, h: &Rc<Help>, one: Option<String>) {
    h.s.say(tr("hp.to_tests"), tr("hp.tests_d"));
    let (w, t) = super::ttests::list(st, |id| h.data.tests.contains(id) && one.as_deref().is_none_or(|o| o == id));
    h.p.wide(&w);
    h.hold(Some(t));
}

/// Look at everything: how far it is, then only what was found, the most important first.
fn everything(st: &Rc<Studio>, h: &Rc<Help>) {
    let d = h.data.clone();
    let all: Vec<String> = d.m.tool.iter().filter(|t| d.fits(&t.id)).map(|t| t.id.clone()).collect();
    let n = all.len();
    h.s.say(tr("hp.checking"), &trf("hp.so_far", &[&0, &n]));
    let bar = gtk::ProgressBar::new();
    bar.add_css_class("h7-far");
    bar.update_property(&[gtk::accessible::Property::Label(tr("hp.checking"))]);
    h.p.wide(&bar);
    forget();
    // (three at a time; leaving the page ends it after those that run)
    let (tx, rx) = async_channel::unbounded();
    let left = std::sync::Arc::new(std::sync::Mutex::new(all.into_iter().collect::<VecDeque<_>>()));
    for _ in 0..3 {
        let (tx, left) = (tx.clone(), left.clone());
        std::thread::spawn(move || {
            while let Some(t) = left.lock().ok().and_then(|mut l| l.pop_front()) {
                let r = tools::run_user(&t, "check").map(|x| x.1);
                if tx.send_blocking((t, r)).is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);
    let (w, turn) = (Rc::downgrade(h), h.turn());
    st.spawn(async move {
        let mut bad = vec![];
        let mut i = 0;
        while let Ok((t, r)) = rx.recv().await {
            let Some(h) = w.upgrade().filter(|h| h.turn() == turn) else { return };
            i += 1;
            match r {
                Ok(r) => remember(&t, r),
                Err(_) => bad.push(t),
            }
            h.s.say(tr("hp.checking"), &trf("hp.so_far", &[&i, &n]));
            bar.set_fraction(i as f64 / n.max(1) as f64);
        }
        if let Some(h) = w.upgrade().filter(|h| h.turn() == turn) {
            h.p.clear();
            found(&h, &bad);
        }
    });
}

fn found(h: &Rc<Help>, bad: &[String]) {
    let d = &h.data;
    let seen = seen(Duration::from_secs(600));
    let name = |t: &str| d.m.tool(t).map(|t| lt(&t.name)).unwrap_or_default();
    // (one finding is said once, also when two tools have it)
    let mut wrong: Vec<(&String, &andalus_core::trouble::Status)> = vec![];
    for (t, s) in seen.iter().flat_map(|(t, r)| r.statuses.iter().filter(|s| s.level >= TLevel::Warn).map(move |s| (t, s))) {
        if !wrong.iter().any(|(_, x)| x.key == s.key && x.args == s.args) {
            wrong.push((t, s));
        }
    }
    wrong.sort_by_key(|(_, s)| std::cmp::Reverse(s.level));
    let title = if wrong.is_empty() { tr("hp.all_fine").to_string() } else { trn("hp.needs", wrong.len(), &[]) };
    h.s.say(&title, tr(if wrong.is_empty() { "hp.all_fine_d" } else { "hp.found_d" }));
    h.s.level(Some(if wrong.is_empty() { Level::Ok } else { Level::Warn }));
    crate::widgets::announce(&h.s.root, &title);
    if !wrong.is_empty() {
        let g = group(tr("hp.found"), "");
        for (t, s) in wrong {
            let to = visit::answers(d, &s.key, t);
            let text = msg(&d.m, &s.key, &s.args);
            let sign = Sign::Glyph(to.map_or("warn", glyph));
            let what = to.map_or_else(|| name(t), |x| lt(&x.name));
            let r = Row::new(sign, &text, &what);
            if let Some(id) = to.map(|s| s.id.clone()) {
                let w = Rc::downgrade(h);
                r.leads(move || {
                    if let Some(h) = w.upgrade() {
                        h.go(View::All, View::Visit(id.clone()));
                    }
                });
            }
            g.add(&r);
        }
        h.p.put(&g.root);
    }
    let g = group("", "");
    let fine: Vec<(&String, &Report)> = seen.iter().filter(|(_, r)| r.worst() < TLevel::Warn).collect();
    let f = g.fold(tr("hp.fine"), &trn("hp.n_fine", fine.len(), &[]));
    for (t, r) in fine {
        let says: Vec<String> = r.statuses.iter().take(2).map(|s| msg(&d.m, &s.key, &s.args)).collect();
        f.add(&Row::new(Sign::Glyph("check"), &name(t), &says.join(" ")));
    }
    if !bad.is_empty() {
        let f = g.fold(tr("hp.not_looked"), &trn("hp.n_fine", bad.len(), &[]));
        bad.iter().for_each(|t| f.add(&Row::new(Sign::Glyph("info"), &name(t), "")));
    }
    let again = do_row(Sign::None, tr("hp.again"), "", tr("hp.again"));
    let w = Rc::downgrade(h);
    again.on_press(move || {
        if let Some(h) = w.upgrade() {
            h.open(View::All);
        }
    });
    g.add(&again.row);
    h.p.put(&g.root);
    if let Some(st) = h.st.upgrade() {
        h.p.last(&links("", &[link_row(&st, Sign::Glyph("page"), tr("hp.to_report"), tr("hp.to_report_d"), To::Page("report", None))]));
    }
}

/// How fresh a check has to be for a visit.
pub(super) fn fresh() -> BTreeMap<String, Report> {
    seen(FRESH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_trouble_has_its_place_on_the_page() {
        let s = Symptoms::load().unwrap();
        for x in &s.symptom {
            assert_eq!(SECTIONS.iter().filter(|(_, ids)| ids.contains(&x.id.as_str())).count(), 1, "{}", x.id);
        }
        for id in SECTIONS.iter().flat_map(|x| x.1) {
            assert!(s.get(id).is_some(), "{id}");
        }
    }

    #[test]
    fn old_and_new_addresses_arrive() {
        let (m, s) = (Manifest::load().unwrap(), Symptoms::load().unwrap());
        let d = Data { words: Matcher::load(&s).unwrap(), fits: m.tool.iter().map(|t| t.id.clone()).collect(), has: symptom::NEEDS.into_iter().collect(), tests: BTreeSet::new(), update: None, m, s };
        for t in d.m.tool.iter().map(|t| &t.id).chain(d.m.group.iter().map(|g| &g.id)) {
            assert!(!matches!(address(&d, t), None | Some(View::Front)), "{t}");
        }
        for (_, p) in crate::order::all().filter(|(_, p)| !p.fix.is_empty()) {
            assert!(matches!(address(&d, &of_part(p)), Some(View::About(..) | View::Visit(_))), "{}", p.id);
        }
        assert!(matches!(address(&d, "about-sound"), Some(View::About(..))));
        assert!(matches!(address(&d, "test-mic"), Some(View::Tests(Some(_)))));
        assert!(address(&d, "nothing-like-it").is_none());
        // half a word is enough in the field
        assert_eq!(d.about("prin")[0].id, "printer");
        assert_eq!(d.about("الصوت ما يشتغل")[0].id, "no-sound");
        assert_eq!(d.about("الصوت")[0].id, "no-sound");
        assert!(d.about("xyzzy plugh").is_empty());
    }
}
