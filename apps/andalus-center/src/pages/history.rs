//! What changed: one line of time with what Andalus did here and the updates of the system in it, by
//! day, names first. Beside it (in a narrow window under it) what the chosen one did, and for each
//! thing the one right way back. Nothing here is a fault; nothing is counted against anybody.
use super::center::{confirm_undo, take_back, key_text, kind_name, one_undo, short, undo_to};
use super::did::{self, Names, Thing};
use super::{backups, dashinfo};
use crate::court::{Areas, Plan, Track, GAP};
use crate::engine;
use crate::i18n::{tr, trf, trn};
use crate::kit::*;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::apply::{self, Undo};
use andalus_core::journal::Entry;
use andalus_core::part::{self, Refusal};
use andalus_core::profile::Profile;
use andalus_core::sysupdates::{self, SystemUpdate};
use andalus_core::told::What;
use andalus_core::tweaks::Tweak;
use andalus_core::updates::{Env, Kind, Need};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// So many lines at first; older ones on request.
const SHOWN: usize = 40;

/// c: the list, r: the room beside it, never wider than the list.
fn plan(w: Width) -> &'static Plan {
    use Track::{Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Fr(1.0)], map: &[&["c"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(30.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(40.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide | Width::Widest => &W,
    }
}

/// How wide the court is in a window of this width: the light falls on it.
pub fn court(window: i32) -> i32 {
    plan(theme::width()).lit(window, GAP)
}

/// A run and what it changed, each thing once (the first entry has the value from before it).
#[derive(Debug, Clone, Default)]
struct Run {
    id: String,
    did: Vec<Thing>,
    entries: Vec<Entry>,
    undone: bool,
    /// everything in it is an option of the look
    look: bool,
    /// installing something brought the whole system up to date
    with: Option<SystemUpdate>,
    /// other options of the same choice that were tried just before
    tried: Vec<Run>,
}

#[derive(Debug, Clone)]
enum Item {
    Run(Run),
    System(SystemUpdate),
}

impl Item {
    fn id(&self) -> String {
        match self {
            Item::Run(r) => r.id.clone(),
            Item::System(u) => u.at.to_string(),
        }
    }

    fn at(&self) -> i64 {
        match self {
            Item::Run(r) => r.id.parse().unwrap_or(0),
            Item::System(u) => u.at,
        }
    }

    fn name(&self) -> String {
        match self {
            Item::Run(r) => did::line(&r.did),
            Item::System(u) => trn("ut.h_system", u.packages, &[]),
        }
    }

    /// Of what kind it is, as a sign.
    fn sign(&self) -> &'static str {
        match self {
            Item::System(_) => "up",
            Item::Run(r) if r.look => "look",
            Item::Run(r) => match r.did.first().map(|t| &t.what) {
                Some(What::Installed(_) | What::Removed(_)) => "apps",
                Some(What::Undo) => "undo",
                Some(What::Other) if r.entries.iter().any(|e| e.kind == "packages") => "apps",
                _ => "tune",
            },
        }
    }

    /// Is this in the name of anything in it?
    fn says(&self, q: &str) -> bool {
        let has = |s: &str| crate::find::plain(s).contains(q);
        match self {
            Item::Run(r) => r.did.iter().chain(r.tried.iter().flat_map(|t| &t.did)).any(|t| has(&t.name)),
            Item::System(u) => has(&self.name()) || u.what.iter().any(|w| has(w)),
        }
    }

    fn holds(&self, id: &str) -> bool {
        self.id() == id || matches!(self, Item::Run(r) if r.tried.iter().any(|t| t.id == id))
    }
}

/// The runs (newest first) and the updates as one line of time, newest first. An update that a run
/// brought along is a part of it; tries of one choice on one day are one line. `choice`: the group
/// of an option; `day`: the day of a run.
fn together(runs: Vec<Run>, updates: Vec<SystemUpdate>, choice: impl Fn(&str) -> Option<String>, day: impl Fn(&str) -> String) -> Vec<Item> {
    let mut left = updates;
    let mut out: Vec<Run> = vec![];
    for mut r in runs {
        let from: i64 = r.id.parse().unwrap_or(0);
        let to = r.entries.iter().map(|e| e.time as i64).max().unwrap_or(from) + 60;
        if r.did.iter().any(|t| matches!(t.what, What::Installed(_))) || r.entries.iter().any(|e| e.kind == "packages") {
            if let Some(i) = left.iter().position(|u| (from..=to).contains(&u.at)) {
                r.with = Some(left.remove(i));
            }
        }
        let group = |r: &Run| match r.did.as_slice() {
            [t] => t.setting().and_then(&choice),
            _ => None,
        };
        // (what comes now was tried before the last one)
        match out.last_mut() {
            Some(l) if group(l).is_some() && group(l) == group(&r) && day(&l.id) == day(&r.id) => l.tried.push(r),
            _ => out.push(r),
        }
    }
    let mut v: Vec<Item> = out.into_iter().map(Item::Run).chain(left.into_iter().map(Item::System)).collect();
    v.sort_by_key(|i| std::cmp::Reverse(i.at()));
    v
}

pub(super) fn system_updates() -> Vec<SystemUpdate> {
    if !dashinfo::fake() {
        return sysupdates::all(&Env::here());
    }
    made_up_updates()
}

/// Two updates for pictures and tests, whatever the log of this PC says.
pub(super) fn made_up_updates() -> Vec<SystemUpdate> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let now = now - now % 86_400 + 30_000;
    let what = ["linux-cachyos (7.3.9-1 -> 7.3.10-1)", "mesa (1:26.0.0-1 -> 1:26.0.1-1)", "firefox (145.0-1 -> 146.0-1)"].map(String::from).to_vec();
    let u = |ago: i64, packages, kinds: &[Kind], need, snapshot, took| SystemUpdate { at: now - ago, done: now - ago + 300, packages, what: what.clone(), kinds: kinds.to_vec(), need, snapshot, took };
    vec![u(9 * 86_400, 108, &[Kind::Kernel, Kind::Graphics], Need::Restart, Some(478), 79), u(17 * 86_400, 53, &[Kind::Desktop], Need::SignOut, Some(471), 52)]
}

/// (Reads files: not on the window's thread.)
fn read(tweaks: &[Tweak]) -> Vec<Item> {
    let (runs, journal, (_, undone), names) = (apply::runs(), apply::read_journal(), apply::undo_records(), Names::read());
    let mut runs: Vec<Run> = runs
        .into_iter()
        .map(|id| {
            let entries = andalus_core::told::entries(&journal, &id);
            let did = names.of(&id, &entries);
            let look = !did.is_empty() && did.iter().all(|t| t.setting().and_then(|s| tweaks.iter().find(|t| t.id == s)).is_some_and(|t| t.category == "look"));
            Run { undone: undone.contains(&id), did, look, entries, id, ..Run::default() }
        })
        .collect();
    runs.sort_by_key(|r| std::cmp::Reverse(r.id.parse::<i64>().unwrap_or(0)));
    together(runs, system_updates(), |id| tweaks.iter().find(|t| t.id == id).and_then(|t| t.choice.clone()), widgets::day)
}

/// A line of the list, and the place under it.
struct Line {
    id: String,
    button: gtk::ToggleButton,
    place: gtk::Box,
}

struct Page {
    st: Weak<Studio>,
    status: Rc<Status>,
    tools: gtk::Box,
    filter: Choice,
    find: gtk::SearchEntry,
    list: gtk::Box,
    older: gtk::Button,
    /// what the chosen one did: in `holder` beside the list, in a narrow window under its line
    room: gtk::Box,
    holder: gtk::Box,
    all: RefCell<Vec<Item>>,
    lines: RefCell<Vec<Line>>,
    chosen: RefCell<Option<String>>,
    /// the ways back of the line that opens after a reading, so that its buttons are there with it
    ready: RefCell<Option<(String, Ways)>>,
    most: Cell<usize>,
    narrow: Cell<bool>,
    /// counts what is shown: an answer that comes later is for another line
    turn: Cell<u32>,
    size: RefCell<Option<glib::SignalHandlerId>>,
}

impl Drop for Page {
    fn drop(&mut self) {
        if let (Some(st), Some(id)) = (self.st.upgrade(), self.size.take()) {
            st.win.disconnect(id);
        }
    }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let page = Areas::new(GAP, plan);
    page.add_css_class("pg");
    page.add_css_class("runs");
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let s = status(st);
    s.say(tr("or.changed"), tr("ut.h_sub"));
    c.append(&s.root);
    let tools = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    tools.add_css_class("time-tools");
    let filter = seg(tr("ut.h_filter"), &[("all", tr("ut.h_all")), ("you", tr("ut.h_you")), ("system", tr("ut.h_sys"))], "all");
    tools.append(filter.widget());
    let find = gtk::SearchEntry::builder().placeholder_text(tr("ut.h_find")).hexpand(true).valign(gtk::Align::Center).build();
    tools.append(&find);
    tools.set_sensitive(false);
    c.append(&tools);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.add_css_class("time");
    list.append(&loading(4));
    let older = button(tr("ut.h_older"));
    older.set_halign(gtk::Align::Start);
    older.set_visible(false);
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 0);
    inner.append(&list);
    inner.append(&older);
    inner.add_css_class("runs-end");
    c.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&inner).build());
    page.put("c", &c);
    let holder = super::home::room();
    holder.set_valign(gtk::Align::Start);
    holder.set_visible(false);
    page.put("r", &holder);

    let p = Rc::new(Page {
        st: Rc::downgrade(st),
        status: s,
        tools,
        filter,
        find,
        list,
        older,
        room: gtk::Box::new(gtk::Orientation::Vertical, 0),
        holder,
        all: RefCell::default(),
        lines: RefCell::default(),
        chosen: RefCell::new(st.take_at()),
        ready: RefCell::default(),
        most: Cell::new(SHOWN),
        narrow: Cell::new(theme::width() == Width::Small),
        turn: Cell::new(0),
        size: RefCell::default(),
    });
    let again = |w: Weak<Page>| {
        move || {
            if let Some(p) = w.upgrade() {
                p.most.set(SHOWN);
                p.show();
            }
        }
    };
    let f = again(Rc::downgrade(&p));
    p.filter.on_change(move |_| f());
    let f = again(Rc::downgrade(&p));
    p.find.connect_search_changed(move |_| f());
    let w = Rc::downgrade(&p);
    p.older.connect_clicked(move |_| {
        if let Some(p) = w.upgrade() {
            p.most.set(p.most.get() + 200);
            p.show();
        }
    });
    // (beside the list or under a line: the window decides, also while it is dragged)
    let w = Rc::downgrade(&p);
    let id = st.win.connect_default_width_notify(move |_| {
        let w = w.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
            if let Some(p) = w.upgrade().filter(|p| p.narrow.get() != (theme::width() == Width::Small)) {
                p.narrow.set(!p.narrow.get());
                let id = p.chosen.borrow().clone();
                p.choose(id);
            }
        });
    });
    p.size.replace(Some(id));
    // what was switched, here or elsewhere: read anew, the chosen line stays
    let w = Rc::downgrade(&p);
    crate::now::listen(st, &page, move || {
        if let Some(p) = w.upgrade() {
            p.read();
        }
    });
    p.read();
    st.keep(p);
    page.upcast()
}

impl Page {
    fn read(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let w = Rc::downgrade(self);
        let st2 = st.clone();
        st.spawn(async move {
            // (names and records are read without it; only the groups of the look need it)
            let tweaks = st2.ctx_ready().await.map(|c| c.tweaks.clone()).unwrap_or_default();
            let Some(chosen) = w.upgrade().map(|p| p.chosen.borrow().clone()) else { return };
            let (all, ready) = engine::bg(move || {
                let all = read(&tweaks);
                let opens = all.iter().find(|i| chosen.as_deref().is_none_or(|c| i.holds(c))).or(all.first());
                let run = match opens {
                    Some(Item::Run(r)) => r.tried.iter().find(|t| chosen.as_deref() == Some(&t.id)).or(Some(r)),
                    _ => None,
                };
                let ready = run.filter(|r| !r.undone).map(|r| (r.id.clone(), ways(&r.id, &r.did)));
                (all, ready)
            })
            .await;
            if let Some(p) = w.upgrade() {
                p.all.replace(all);
                p.ready.replace(ready);
                p.show();
            }
        });
    }

    fn show(self: &Rc<Self>) {
        let all = self.all.borrow().clone();
        self.lines.borrow_mut().clear();
        self.take_room();
        widgets::clear(&self.list);
        self.older.set_visible(false);
        self.tools.set_visible(!all.is_empty());
        self.tools.set_sensitive(true);
        let Some(newest) = all.first() else {
            self.status.say(tr("or.changed"), "");
            self.holder.set_visible(false);
            self.list.append(&void(Void::Empty, tr("hist.none"), tr("ut.h_none_d"), None));
            return;
        };
        self.status.say(&trf("ut.h_last", &[&widgets::date_in(&newest.at().to_string())]), tr("ut.h_sub"));
        let (q, which) = (crate::find::plain(self.find.text().trim()), self.filter.now());
        let of = |i: &Item| match i {
            Item::Run(_) => which != "system",
            Item::System(_) => which != "you",
        };
        let v: Vec<&Item> = all.iter().filter(|i| of(i) && (q.is_empty() || i.says(&q))).collect();
        if v.is_empty() {
            self.holder.set_visible(false);
            self.list.append(&void(Void::Empty, tr("ut.h_nothing"), "", None));
            return;
        }
        // (a try that is asked for by its own id opens the line it stands under)
        let want = self.chosen.borrow().clone();
        let at = want.as_deref().and_then(|id| v.iter().position(|i| i.holds(id)));
        let most = self.most.get().max(at.map_or(0, |a| a + 1));
        let mut day = String::new();
        for i in v.iter().take(most) {
            let secs = i.at().to_string();
            let d = widgets::day(&secs);
            if d != day {
                self.list.append(&day_heading(&secs));
                day = d;
            }
            self.line(i);
        }
        self.older.set_visible(v.len() > most);
        // beside the list there is always one; under a line only the one that was pressed
        self.choose(match at {
            Some(_) => want,
            None => (!self.narrow.get()).then(|| v[0].id()),
        });
    }

    fn line(self: &Rc<Self>, i: &Item) {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let undone = matches!(i, Item::Run(r) if r.undone);
        let g = crate::glyph::Glyph::new(i.sign(), 18);
        g.add_css_class("when-sign");
        b.append(&g);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        v.set_valign(gtk::Align::Center);
        let said = i.name();
        let l = label(&said, &["need-title"]);
        l.set_lines(2);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        v.append(&l);
        if let Item::Run(Run { with: Some(u), .. }) = i {
            v.append(&label(&trn("ut.h_with", u.packages, &[]), &["need-sub"]));
        }
        b.append(&v);
        if let Item::Run(r) = i {
            if !r.tried.is_empty() {
                let l = label(&trn("ut.h_tried", r.tried.len(), &[]), &["need-sub", "when-at"]);
                l.set_wrap(false);
                b.append(&l);
            }
        }
        if undone {
            let u = label(tr("hist.undone"), &["card-word", "quiet"]);
            u.set_wrap(false);
            u.set_margin_start(12);
            b.append(&u);
        }
        let secs = i.at().to_string();
        let t = label(&clock(&secs), &["need-sub", "when-at"]);
        t.set_wrap(false);
        b.append(&t);
        let button = gtk::ToggleButton::builder().child(&b).build();
        button.add_css_class("when");
        if undone {
            button.add_css_class("undone");
        }
        button.set_tooltip_text(Some(&widgets::date_exact(&secs)));
        button.update_property(&[gtk::accessible::Property::Label(&format!("{said}, {}", widgets::date(&secs)))]);
        let (w, id) = (Rc::downgrade(self), i.id());
        button.connect_clicked(move |_| {
            let Some(p) = w.upgrade() else { return };
            // (under the list a second press closes it again)
            let close = p.narrow.get() && p.chosen.borrow().as_deref() == Some(id.as_str());
            p.choose((!close).then(|| id.clone()));
        });
        let all = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let place = gtk::Box::new(gtk::Orientation::Vertical, 0);
        place.add_css_class("when-open");
        place.set_visible(false);
        all.append(&button);
        all.append(&place);
        self.list.append(&all);
        self.lines.borrow_mut().push(Line { id: i.id(), button, place });
    }

    /// What was tried just before it, folded; from one of them a way back to where it stands.
    fn tries(self: &Rc<Self>, r: &Run, at: Option<&str>) {
        let go = |row: &Row, id: &str| {
            let (w, id) = (Rc::downgrade(self), id.to_string());
            row.leads(move || {
                let w = w.clone();
                let id = id.clone();
                // (what is pressed goes away with it)
                glib::idle_add_local_once(move || {
                    if let Some(p) = w.upgrade() {
                        p.choose(Some(id));
                    }
                });
            });
        };
        if let Some(i) = at.filter(|a| *a != r.id).and_then(|a| self.item(a)) {
            let row = Row::new(Sign::None, tr("ut.h_after"), &i.name());
            go(&row, &i.id());
            self.room.append(&row);
        }
        if !r.tried.is_empty() {
            let f = fold(tr("ut.h_before"), "");
            for t in &r.tried {
                let row = Row::new(Sign::None, &did::line(&t.did), &widgets::date(&t.id));
                go(&row, &t.id);
                f.add(&row);
            }
            self.room.append(&f.row);
        }
    }

    fn item(&self, id: &str) -> Option<Item> {
        self.all.borrow().iter().find_map(|i| match i {
            i if i.id() == id => Some(i.clone()),
            Item::Run(r) => r.tried.iter().find(|t| t.id == id).cloned().map(Item::Run),
            _ => None,
        })
    }

    fn take_room(&self) {
        if let Some(b) = self.room.parent().and_downcast::<gtk::Box>() {
            b.remove(&self.room);
        }
        widgets::clear(&self.room);
    }

    /// Show this one; None: none is open.
    fn choose(self: &Rc<Self>, id: Option<String>) {
        self.chosen.replace(id.clone());
        self.turn.set(self.turn.get().wrapping_add(1));
        self.take_room();
        let narrow = self.narrow.get();
        // (a try stands in the line of what it was tried before)
        let at = id.as_deref().and_then(|id| self.all.borrow().iter().find(|i| i.holds(id)).map(Item::id));
        for l in self.lines.borrow().iter() {
            let this = Some(&l.id) == at.as_ref();
            l.button.set_active(this);
            l.place.set_visible(this && narrow);
            if this && narrow {
                l.place.append(&self.room);
            }
        }
        self.holder.set_visible(id.is_some() && !narrow);
        if !narrow {
            self.holder.append(&self.room);
        }
        let (Some(i), Some(st)) = (id.and_then(|id| self.item(&id)), self.st.upgrade()) else { return };
        self.bring_into_view();
        match &i {
            Item::Run(r) => {
                self.show_run(&st, r);
                self.tries(r, at.as_deref());
            }
            Item::System(u) => {
                self.head(&i.name(), &widgets::date(&u.at.to_string()));
                self.room.append(&fact_row(tr("ut.h_took"), &crate::apply_view::duration_words(u.took.max(1) as u64)).row);
                self.show_update(&st, u);
            }
        }
    }

    /// The chosen line, when it was asked for from elsewhere and is not on the screen.
    fn bring_into_view(self: &Rc<Self>) {
        self.look_for_it(20);
    }

    /// (`tries`: a page that is just turning in has no height yet)
    fn look_for_it(self: &Rc<Self>, tries: u32) {
        let w = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
            let Some(p) = w.upgrade() else { return };
            let lines = p.lines.borrow();
            let Some(b) = lines.iter().find(|l| l.button.is_active()).map(|l| &l.button) else { return };
            let Some(sc) = p.list.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>() else { return };
            let (a, Some(at)) = (sc.vadjustment(), b.compute_point(&p.list, &gtk::graphene::Point::zero())) else { return };
            let (y, h) = (f64::from(at.y()), f64::from(b.height()));
            if h < 1.0 || a.page_size() < 3.0 * h {
                if tries > 0 {
                    p.look_for_it(tries - 1);
                }
                return;
            }
            // (what the first screenful holds is shown from the top, with its day)
            if y + h <= a.page_size() {
                a.set_value(0.0);
            } else if y < a.value() || y + h > a.value() + a.page_size() {
                a.set_value(y - a.page_size() / 3.0);
            }
        });
    }

    /// (Under its line the name has just been said.)
    fn head(&self, title: &str, sub: &str) {
        let id = self.chosen.borrow().clone();
        let own = self.lines.borrow().iter().any(|l| Some(&l.id) == id.as_ref());
        if !self.narrow.get() || !own {
            self.room.append(&super::home::heading(title));
            self.room.append(&label(sub, &["basket-sub"]));
        }
    }

    fn show_update(&self, st: &Rc<Studio>, u: &SystemUpdate) {
        let kinds: Vec<&str> = u.kinds.iter().filter_map(|k| Some(tr(match k {
            Kind::Kernel => "upd.kernel",
            Kind::Graphics => "upd.graphics",
            Kind::Desktop => "upd.desktop",
            _ => return None,
        }))).collect();
        if !kinds.is_empty() {
            self.room.append(&fact_row(tr("ut.h_among"), &kinds.join(tr("dash7.sep"))).row);
        }
        let way = Row::new(Sign::None, tr("ut.h_back"), &u.snapshot.map_or(tr("ut.h_no_snap").to_string(), |n| trf("ut.h_snap", &[&n])));
        let w = Rc::downgrade(st);
        way.leads(move || {
            if let Some(st) = w.upgrade() {
                backups::before_update_sheet(&st);
            }
        });
        self.room.append(&way);
        let f = fold(tr("ut.h_what"), "");
        f.add(&scroll(&widgets::tech(&u.what.join("\n"), &["was-key"])));
        self.room.append(&f.row);
    }

    fn show_run(self: &Rc<Self>, st: &Rc<Studio>, run: &Run) {
        let date = widgets::date(&run.id);
        self.head(&did::line(&run.did), &if run.undone { format!("{date} · {}", tr("hist.undone")) } else { date });
        // (one thing alone is the heading: its line would say it twice)
        let mut rows = vec![];
        for t in &run.did {
            let r = Row::new(Sign::None, &t.name, "");
            r.set_visible(run.did.len() > 1);
            self.room.append(&r);
            rows.push((t.clone(), r));
        }
        let why = label("", &["was-why"]);
        why.set_visible(false);
        self.room.append(&why);
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        foot.add_css_class("when-foot");
        self.room.append(&foot);
        if let Some(u) = &run.with {
            self.room.append(&label(&trn("ut.h_with", u.packages, &[]), &["was-part"]));
            self.show_update(st, u);
        }
        let f = fold(tr("ut.tech"), "");
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let line = widgets::tech(&format!("andalus undo {}", run.id), &["was-key"]);
        line.set_selectable(true);
        line.set_can_focus(false);
        v.append(&line);
        run.entries.iter().for_each(|e| v.append(&detail(e)));
        f.add(&scroll(&v));
        self.room.append(&f.row);
        if run.undone {
            return self.set_again(st, &run.did, |b| foot.append(b));
        }
        if let Some((_, w)) = self.ready.take().filter(|x| x.0 == run.id) {
            return self.show_ways(&run.id, rows, &why, &foot, w);
        }
        let (w, turn, id, did) = (Rc::downgrade(self), self.turn.get(), run.id.clone(), run.did.clone());
        st.spawn(async move {
            let i = id.clone();
            let ways = engine::bg(move || ways(&i, &did)).await;
            if let Some(p) = w.upgrade().filter(|p| p.turn.get() == turn) {
                p.show_ways(&id, rows, &why, &foot, ways);
            }
        });
    }

    /// The way back of each thing at the end of its line, and of all of them under the lines.
    fn show_ways(self: &Rc<Self>, run: &str, rows: Vec<(Thing, Row)>, why: &gtk::Label, foot: &gtk::Box, w: Ways) {
        let Some(st) = self.st.upgrade() else { return };
        let Some(ctx) = st.ctx.borrow().clone() else { return };
        let alone = rows.len() == 1;
        let say = |s: &str| {
            why.set_label(s);
            why.set_visible(true);
        };
        // (all of them only together: the button under them says it)
        let all_or_none = w.each.iter().all(|x| matches!(x, Way::Together(_)));
        // (one reason for all of them is said once)
        let whys: Vec<&str> = w.each.iter().filter_map(|x| if let Way::No(s, _) | Way::Changed(s) = x { Some(s.as_str()) } else { None }).collect();
        let once = whys.len() == rows.len() && whys.len() > 1 && whys.iter().all(|x| *x == whys[0]);
        if once {
            say(whys[0]);
        }
        // (none of it is as it was left: there is nothing to undo, only to set again)
        if once && w.each.iter().all(|x| matches!(x, Way::Changed(_))) {
            let all: Vec<Thing> = rows.iter().map(|r| r.0.clone()).collect();
            return self.set_again(&st, &all, |b| foot.append(b));
        }
        let mut own = false;
        for ((t, r), way) in rows.iter().zip(&w.each) {
            let end = |b: &gtk::Button| if alone { foot.append(b) } else { r.end_named(b, Some(b.upcast_ref())) };
            let note = |s: &str| if alone { say(s) } else { r.set_what(s) };
            let s = Rc::downgrade(&st);
            match (&t.what, way) {
                (What::Installed(app), _) => {
                    if !ctx.installed.contains_key(app) {
                        note(tr("ut.h_gone_since"));
                    } else if crate::removal::can_go(&ctx, app) {
                        let b = small_button(tr("ut.h_remove"));
                        let app = app.clone();
                        b.connect_clicked(move |_| {
                            if let Some(st) = s.upgrade() {
                                crate::removal::ask_app(&st, &app);
                            }
                        });
                        end(&b);
                        own = true;
                    }
                }
                (What::Removed(pkg), _) => {
                    let Some(a) = ctx.cat.apps.iter().find(|a| a.packages.pacman.first().or(a.packages.aur.first()) == Some(pkg)) else { continue };
                    if ctx.installed.contains_key(&a.id) {
                        note(tr("ut.h_back_since"));
                        continue;
                    }
                    let b = small_button(tr("ut.h_install"));
                    let (id, name) = (a.id.clone(), crate::i18n::app_name(a));
                    b.connect_clicked(move |_| {
                        if let Some(st) = s.upgrade() {
                            st.review(Profile { name: "Apps".into(), apps: vec![id.clone()], ..Default::default() }, name.to_string());
                        }
                    });
                    end(&b);
                    own = true;
                }
                (_, Way::Undo { last, simple }) => {
                    let id = t.setting().unwrap_or_default().to_string();
                    let now = *last && crate::now::can_be_now(&st, &id);
                    let b = small_button(tr(if now || *simple { "hist.undo" } else { "hist.undo_btn" }));
                    let run = run.to_string();
                    b.connect_clicked(move |b| {
                        let Some(st) = s.upgrade() else { return };
                        if now {
                            b.set_sensitive(false);
                            crate::now::do_now(&st, std::slice::from_ref(&id), false);
                        } else if alone {
                            // (nothing else is in it: no "only", no "the others stay")
                            confirm_undo(&st, run.clone());
                        } else {
                            undo_one(&st, run.clone(), id.clone());
                        }
                    });
                    end(&b);
                    own = true;
                }
                (_, Way::No(s, later)) => {
                    // (alone in its run: then the run has to wait for the later one, too)
                    own = true;
                    if !once {
                        note(s);
                    }
                    if let Some(to) = later.clone().filter(|l| self.item(l).is_some()) {
                        // (undoing goes newest first: this leads there)
                        let b = small_button(tr("ut.h_show"));
                        let p = Rc::downgrade(self);
                        b.connect_clicked(move |_| {
                            if let Some(p) = p.upgrade() {
                                p.filter.set("all");
                                p.find.set_text("");
                                p.chosen.replace(Some(to.clone()));
                                p.show();
                            }
                        });
                        end(&b);
                    }
                }
                (_, Way::Together(s)) => {
                    if !all_or_none {
                        note(s);
                    }
                }
                (_, Way::Changed(s)) => {
                    note(s);
                    own = true;
                    self.set_again(&st, std::slice::from_ref(t), end);
                }
                (_, Way::None) => {}
            }
        }
        // (a part of it was undone or changed since: "all 3" would no longer be true, and a last one has its own button)
        let left = w.each.iter().filter(|x| matches!(x, Way::Undo { .. } | Way::Together(_))).count();
        let part = rows.iter().all(|r| r.0.setting().is_some()) && left < rows.len();
        if !w.whole || (alone && own) || (!alone && part && left < 2) {
            return;
        }
        let b = button(&if alone { tr(if w.simple { "hist.undo" } else { "hist.undo_btn" }).to_string() } else if part { tr("ut.h_undo_left").to_string() } else { trn("ut.h_undo_all", rows.len(), &[]) });
        let (s, run, simple) = (Rc::downgrade(&st), run.to_string(), alone && w.simple);
        let ids: Vec<String> = rows.iter().filter_map(|r| r.0.setting()).map(String::from).collect();
        b.connect_clicked(move |b| {
            let Some(st) = s.upgrade() else { return };
            if simple {
                b.set_sensitive(false);
                crate::now::put_back(&st, vec![run.clone()], ids.clone());
            } else {
                confirm_undo(&st, run.clone());
            }
        });
        foot.append(&b);
    }

    /// "Set again": at once where that is possible, else through the review.
    fn set_again(&self, st: &Rc<Studio>, did: &[Thing], put: impl Fn(&gtk::Button)) {
        let Some(ctx) = st.ctx.borrow().clone() else { return };
        let ids: Vec<String> = did.iter().filter_map(|t| t.setting()).filter(|id| ctx.tweak(id).is_some()).map(String::from).collect();
        if ids.is_empty() {
            return;
        }
        let b = small_button(tr("ut.h_again"));
        let (w, name) = (Rc::downgrade(st), did::line(did));
        b.connect_clicked(move |b| {
            let Some(st) = w.upgrade() else { return };
            if ids.iter().all(|i| crate::now::can_be_now(&st, i)) {
                b.set_sensitive(false);
                crate::now::do_now(&st, &ids, true);
            } else {
                st.review(Profile { name: "Again".into(), tweaks: ids.clone(), ..Default::default() }, name.clone());
            }
        });
        put(&b);
    }
}

/// "11:18"
fn clock(secs: &str) -> String {
    secs.parse().ok().and_then(|t| glib::DateTime::from_unix_local(t).ok()).and_then(|d| d.format("%H:%M").ok()).map(|s| ltr(&s)).unwrap_or_default()
}

fn undo_one(st: &Rc<Studio>, run: String, id: String) {
    let st2 = st.clone();
    st.spawn(async move {
        match engine::bg(move || one_undo(&run, &id)).await {
            Ok(a) => take_back(&st2, a),
            Err(why) => st2.toast(&why),
        }
    });
}

enum Way {
    /// it is no setting, or it is the whole run
    None,
    /// `last`: nothing set it since, so switching it off is this undo
    /// `simple`: no password, so it needs no question
    Undo { last: bool, simple: bool },
    /// why not alone, and the later run that is in the way
    No(String, Option<String>),
    /// it goes back, but only with the rest of its run; why
    Together(String),
    /// it was changed since, and not by us
    Changed(String),
}

struct Ways {
    /// for each thing
    each: Vec<Way>,
    /// the whole run has something to put back
    whole: bool,
    /// no password, nothing of it stays, no question of its own
    simple: bool,
}

/// (Reads the records: not on the window's thread.)
fn ways(run: &str, did: &[Thing]) -> Ways {
    let undo = apply::plan_undo(run);
    let whole = !undo.job.ops.is_empty() || !undo.user.is_empty();
    let (known, names) = (part::Known::read(), Names::read());
    let each = did
        .iter()
        .map(|t| {
            let Some(id) = t.setting() else { return Way::None };
            match known.plan_undo(run, id) {
                Ok(u) => Way::Undo { simple: simple(&u), last: andalus_core::now::run_of(id).is_some_and(|s| s.run == run) },
                // (the only thing in it: then the whole run is this thing)
                Err(Refusal::Old | Refusal::Packages | Refusal::Steps | Refusal::Shared(_)) if did.len() == 1 && whole => Way::None,
                Err(Refusal::Steps) if whole => Way::Together(tr("ut.h_together").into()),
                Err(r @ (Refusal::Old | Refusal::Packages | Refusal::Shared(_))) if whole => Way::Together(did::why(&r, &names)),
                Err(r @ Refusal::Changed) => Way::Changed(did::why(&r, &names)),
                Err(r) => Way::No(did::why(&r, &names), if let Refusal::Later(l) = &r { Some(l.clone()) } else { None }),
            }
        })
        .collect();
    Ways { each, whole, simple: simple(&undo) }
}

pub(super) fn simple(u: &Undo) -> bool {
    // (screens go back with their own question on them)
    u.job.ops.is_empty() && !u.user.is_empty() && u.not_undone.is_empty() && !u.user.iter().any(|e| e.kind == "screens")
}

/// A long list scrolls in its own place: the room never gets longer than the list beside it.
fn scroll(w: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(theme::rem(13.0)).child(w).build()
}

/// What was there before, in a few words.
fn before(e: &Entry) -> String {
    match &e.before {
        // files keep the run id of their backup; everything else its old value
        Some(v) if matches!(e.kind.as_str(), "file" | "user_file") => trf("hist.backup", &[&ltr(v)]),
        _ if matches!(e.kind.as_str(), "autostart" | "autostart_unit") => tr("su.before").to_string(),
        _ if e.kind == "kshortcut" => trf("hist.before", &[&undo_to(&e.kind, e.before.as_deref())]),
        Some(v) if e.kind == "screens" => trf("hist.before", &[&super::screens::words(v)]),
        Some(v) if v.trim().is_empty() => tr("hist.before_none").to_string(),
        Some(v) => trf("hist.before", &[&ltr(&short(v))]),
        None => tr("hist.before_none").to_string(),
    }
}

/// An entry of the journal as it is: its kind, the value from before, the key.
fn detail(e: &Entry) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
    row.add_css_class("was");
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let k = label(kind_name(&e.kind), &["need-title"]);
    k.set_wrap(false);
    top.append(&k);
    let l = super::home::short(&before(e), "was-before");
    l.set_hexpand(true);
    l.set_xalign(1.0);
    top.append(&l);
    row.append(&top);
    // (a label of its own from left to right: a path keeps its order)
    let key = key_text(&e.kind, &e.key);
    let l = widgets::tech(&key, &["was-key"]);
    l.set_wrap(false);
    l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    l.set_tooltip_text(Some(&key));
    row.append(&l);
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: &str, what: What) -> Run {
        Run { id: id.into(), did: vec![Thing { name: format!("n{id}"), what }], ..Run::default() }
    }

    fn update(at: i64) -> SystemUpdate {
        SystemUpdate { at, done: at + 9, packages: 3, what: vec!["mesa (1 -> 2)".into()], kinds: vec![], need: Need::Nothing, snapshot: None, took: 9 }
    }

    #[test]
    fn one_line_of_time() {
        let set = |s: &str| What::Setting(s.into());
        let mut inst = run("5000", What::Installed("vlc".into()));
        inst.entries = vec![Entry { run: "5000".into(), time: 5200, kind: "packages".into(), key: "vlc".into(), ..Default::default() }];
        let runs = vec![run("9000", set("sw-c")), run("8000", set("sw-b")), run("7900", set("sw-a")), run("7000", set("other")), inst, run("100", set("sw-a"))];
        let v = together(runs, vec![update(6000), update(5100), update(50)], |id| id.starts_with("sw").then(|| "sw".into()), |id| if id.len() > 3 { "today".into() } else { "before".into() });
        let ids: Vec<String> = v.iter().map(Item::id).collect();
        // the three tries are one line, the update of the installation is a part of it, the rest stay
        assert_eq!(ids, ["9000", "7000", "6000", "5000", "100", "50"]);
        let Item::Run(r) = &v[0] else { panic!() };
        assert_eq!(r.tried.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["8000", "7900"]);
        let Item::Run(r) = &v[3] else { panic!() };
        assert_eq!(r.with.as_ref().map(|u| u.at), Some(5100));
        // found by its name, by a try inside it, and by a package
        assert!(v[0].says("n7900") && !v[0].says("n7000") && v[2].says("mesa"));
        assert!(v[0].holds("8000") && !v[1].holds("8000"));
    }
}
