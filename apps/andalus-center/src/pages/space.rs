//! Storage: how much is free, one bar that shows where the rest went, what can be cleaned safely, and
//! the families of files with their kinds and folders. The count (andalus_core::space has the rules)
//! begins by itself on an SSD, gives way to all other work, and stops when the page is left. Only what
//! can be made again, or is in the bin already, is deleted here, and only after a question; one's own
//! files are opened in the file manager.
use super::trouble as fixes;
use super::windows::open_folder;
use crate::court::{Areas, Plan, Track, GAP};
use crate::engine;
use crate::i18n::{tr, trf, try_tr};
use crate::kit::{self, do_row, group, quiet_button, status, DoRow, Fold, Group, Row, Sign, Status};
use crate::measure::{swatch, Shares};
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr, stat_text};
use adw::prelude::*;
use andalus_core::live::{self, Disk, Space, Values};
use andalus_core::space::{self, Counting, End, Family, Folder, Kind, Report};
use andalus_core::trouble::{self, Manifest};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The tool whose fixes are the rows of "Safe to clean", and its fixes in the page's order.
const TOOL: &str = "disk-space";
const CLEAN: [&str; 5] = ["clean-packages", "empty-trash", "vacuum-journal", "clear-thumbnails", "remove-orphans"];

pub fn load_css() {
    theme::sheet(include_str!("../space.css"), 15);
}

/// b: the bar, c: safe to clean, w: where it is.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto, Auto], map: &[&["b"], &["w"], &["c"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Fr(1.0)], rows: &[Auto, Auto], map: &[&["b", "b"], &["w", "c"]] };
    if w == Width::Small { &S } else { &N }
}

/// The same where space is short: what can go stands first.
fn plan_short(w: Width) -> &'static Plan {
    use Track::{Auto, Fr};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto, Auto], map: &[&["b"], &["c"], &["w"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Fr(1.0)], rows: &[Auto, Auto], map: &[&["b", "b"], &["c", "w"]] };
    if w == Width::Small { &S } else { &N }
}

fn named(k: Kind, what: char) -> &'static str {
    try_tr(&format!("sp.{what}_{}", k.id())).unwrap_or("")
}

fn family_name(f: Family) -> &'static str {
    try_tr(&format!("sp.f_{}", f.id())).unwrap_or("")
}

/// In the units disks are sold in.
fn size(b: u64) -> String {
    let g = b as f64 / 1e9;
    stat_text(&match g {
        g if g >= 1000.0 => format!("{:.2} TB", g / 1000.0),
        g if g >= 9.95 => format!("{g:.0} GB"),
        g if g >= 0.9995 => format!("{g:.1} GB"),
        g => format!("{:.0} MB", (g * 1000.0).ceil()),
    })
}

/// 1811226 → "1,811,226"
fn grouped(n: u64) -> String {
    let d = n.to_string().into_bytes();
    let parts: Vec<String> = d.rchunks(3).rev().map(|c| String::from_utf8_lossy(c).into_owned()).collect();
    stat_text(&parts.join(","))
}

/// "~/Videos"
fn place(p: &Path, home: &Path) -> String {
    ltr(&match p.strip_prefix(home) {
        Ok(r) if r.as_os_str().is_empty() => "~".into(),
        Ok(r) => format!("~/{}", r.display()),
        Err(_) => p.display().to_string(),
    })
}

/// "9.1 GiB", as the fix's script writes sizes → bytes.
fn iec(s: &str) -> Option<u64> {
    let (n, unit) = s.trim().split_once(' ').unwrap_or((s.trim(), "B"));
    let of = match unit.chars().next()? {
        'K' => 1u64 << 10,
        'M' => 1 << 20,
        'G' => 1 << 30,
        'T' => 1 << 40,
        'B' => 1,
        _ => return None,
    };
    n.parse::<f64>().ok().filter(|v| *v >= 0.0).map(|v| (v * of as f64) as u64)
}

/// The disk with the home folder: it is the one that fills up.
fn home_disk(v: &Values) -> Option<(&Disk, &Space)> {
    let home = andalus_core::data::home();
    v.disks.iter().flat_map(|d| d.spaces.iter().map(move |s| (d, s))).filter(|(_, s)| home.starts_with(&s.mount)).max_by_key(|(_, s)| s.mount.len()).or_else(|| v.system_disk().and_then(|d| Some((d, d.spaces.first()?))))
}

/// The heading: how much is free, or that it is too little.
fn heading_of(s: &Space) -> String {
    let left = size(s.available);
    match s.percent() {
        Some(p) if p >= 97.0 => trf("sp.h_full", &[&left]),
        Some(p) if p >= 90.0 => trf("sp.h_nearly", &[&left]),
        _ => trf("pc.free", &[&left]),
    }
}

/// The bytes of the five families.
fn families(of: impl Fn(Kind) -> u64) -> [u64; 5] {
    Family::ALL.map(|f| f.kinds().map(&of).sum())
}

/// "Downloads 61 GB, other files 35 GB": the largest kinds of a family, when it has several.
fn largest(f: Family, of: impl Fn(Kind) -> u64) -> String {
    let mut k: Vec<(Kind, u64)> = f.kinds().map(|k| (k, of(k))).filter(|k| k.1 > 0).collect();
    k.sort_by_key(|k| std::cmp::Reverse(k.1));
    if f.kinds().count() < 2 {
        return String::new();
    }
    k.iter().take(2).map(|(k, b)| format!("{} {}", named(*k, 'k'), size(*b))).collect::<Vec<_>>().join(if crate::i18n::is_arabic() { "، " } else { ", " })
}

thread_local! {
    /// what was cleaned since the count that is shown: (that count's time, bytes)
    static CLEANED: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

/// A family in the list: its size at the end, its kinds under it.
struct Kin {
    row: Row,
    size: gtk::Label,
    inner: gtk::Box,
}

/// Whether it counts without being asked: on a disk without turning parts, where that takes seconds
/// and is not heard, when there is no count or it is older than a day (`age`, seconds).
fn by_itself(ssd: Option<bool>, age: Option<i64>) -> bool {
    ssd == Some(true) && age.is_none_or(|a| a > 24 * 3600)
}

/// So often it is looked whether a game runs.
const GAME: Duration = Duration::from_secs(5);

/// (pictures: ANDALUS_CENTER_GAME=<file> stands in: one runs while the file is there)
fn game() -> bool {
    match std::env::var_os("ANDALUS_CENTER_GAME") {
        Some(f) => Path::new(&f).exists(),
        None => andalus_core::link::game_runs(Path::new("/proc")),
    }
}

struct Page {
    st: std::rc::Weak<Studio>,
    head: Rc<Status>,
    bar: Shares,
    shares: gtk::Label,
    /// the five families and what was not counted, in the bar's order
    rows: Vec<Kin>,
    list: gtk::Box,
    folders: Fold,
    count: gtk::Button,
    when: gtk::Label,
    others: gtk::Label,
    clean: Group,
    areas: Areas,
    /// in the last row: the system's programs, and what is left after them
    left: RefCell<Option<(Option<Row>, gtk::Label)>>,
    manifest: RefCell<Option<Rc<Manifest>>>,
    runs: RefCell<Option<Counting>>,
    /// (size, used) of the disk with the home folder
    disk: Cell<Option<(u64, u64)>>,
    shown: RefCell<Option<Arc<Report>>>,
    /// a count has been begun, or somebody stopped it: not again by itself
    begun: Cell<bool>,
    /// it began by itself: a game ends it
    alone: Cell<bool>,
    /// it is being asked whether a game runs; when that was last asked
    asking: Cell<bool>,
    asked: Cell<Option<Instant>>,
    foot: gtk::Box,
}

impl Page {
    fn live(self: &Rc<Self>, v: &Values) {
        let Some((d, s)) = home_disk(v) else { return };
        let name = d.model.as_deref().map(super::machine::disk_name).unwrap_or_default();
        let on = tr(if d.system { "sp.on_system" } else { "sp.on_home" });
        self.head.say(&heading_of(s), &[trf("sp.of_size", &[&size(s.size), &on]), name].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · "));
        self.head.level(s.percent().filter(|p| *p >= 90.0).map(|p| if p >= 97.0 { kit::Level::Fail } else { kit::Level::Warn }));
        self.areas.arrange(if s.percent().is_some_and(|p| p >= 90.0) { plan_short } else { plan });
        let was = self.disk.replace(Some((s.size, s.used)));
        if self.runs.borrow().is_none() && was != self.disk.get() {
            self.draw();
        }
        let more: Vec<String> = v
            .disks
            .iter()
            .filter(|x| x.dev != d.dev)
            .filter_map(|x| {
                let (free, all) = x.spaces.iter().fold((0, 0), |a, s| (a.0 + s.available, a.1 + s.size));
                let name = x.model.as_deref().map_or_else(|| ltr(&x.dev), super::machine::disk_name);
                (all > 0).then(|| trf("sp.other", &[&name, &size(free), &size(all)]))
            })
            .collect();
        self.others.set_text(&trf("sp.others", &[&more.join(" · ")]));
        self.others.set_visible(!more.is_empty());
        if self.begun.get() {
            return;
        }
        let age = self.shown.borrow().as_ref().map(|r| (glib::real_time() / 1_000_000).saturating_sub(r.at as i64));
        if by_itself(d.ssd, age) {
            self.when_no_game();
        } else if age.is_none() {
            self.offer();
        }
    }

    /// Count, unless a game runs: then it waits for its end. (A press counts all the same.)
    fn when_no_game(self: &Rc<Self>) {
        if self.asked.get().is_some_and(|t| t.elapsed() < GAME) || self.asking.replace(true) {
            return;
        }
        let me = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let game = engine::bg(game).await;
            let Some(p) = me.upgrade() else { return };
            p.asking.set(false);
            p.asked.set(Some(Instant::now()));
            if p.begun.get() {
                return;
            }
            if game {
                p.when.set_text(tr("sp.game"));
                p.count.set_visible(true);
            } else {
                p.begin();
                p.alone.set(true);
            }
        });
    }

    /// It would take minutes, and be heard: a button that is seen, over the rows it fills.
    fn offer(&self) {
        self.begun.set(true);
        self.when.set_text(tr("sp.slow"));
        self.count.remove_css_class("k-quiet");
        self.count.add_css_class("k-main");
        self.count.set_visible(true);
        if let Some(b) = self.list.parent().and_downcast::<gtk::Box>() {
            // (the kit has put a box around it)
            if let Some(f) = self.foot.parent().filter(|f| f.parent().as_ref() == Some(b.upcast_ref())) {
                b.reorder_child_after(&f, self.list.prev_sibling().as_ref());
            }
        }
    }

    /// The bar and the sizes in the rows, from what is known now.
    fn draw(&self) {
        let r = self.shown.borrow().clone();
        let run = self.runs.borrow();
        let of = |k: Kind| match (run.as_ref(), &r) {
            (Some(c), _) => c.kind(k),
            (_, Some(r)) => r.kinds.iter().find(|x| x.0 == k).map_or(0, |x| x.1),
            _ => 0,
        };
        let known = run.is_some() || r.is_some();
        let mut f = families(of);
        if let (Some(r), None) = (&r, run.as_ref()) {
            let (at, bytes) = CLEANED.get();
            if at == r.at {
                f[4] = f[4].saturating_sub(bytes);
            }
        }
        let sum = f.iter().sum();
        let (all, used) = match self.disk.get() {
            Some(d) => d,
            None if known => (sum, sum),
            None => return,
        };
        let p = space::pieces(f, all, used);
        let rest = (p[5] * all as f64) as u64;
        let mut says = vec![];
        for (i, row) in self.rows.iter().enumerate() {
            let b = if i < 5 { f[i] } else { rest };
            let text = if i < 5 && (!known || (run.is_some() && b == 0)) { "–".to_string() } else if b == 0 { tr("sp.nothing").into() } else { size(b) };
            row.size.set_text(&text);
            let name = if i < 5 { family_name(Family::ALL[i]) } else { tr("sp.f_system") };
            if known && i < 5 {
                let l = largest(Family::ALL[i], of);
                row.row.set_what(if l.is_empty() { try_tr(&format!("sp.fd_{}", Family::ALL[i].id())).unwrap_or("") } else { &l });
            }
            if known && b > 0 {
                says.push(format!("{name} {text}"));
            }
        }
        // (where copies share their data there may be nothing left over)
        self.rows[5].row.set_visible(!known || rest > 0);
        // (the last count is there before the disk is read: both follow here)
        if let Some((own, l)) = self.left.borrow().as_ref() {
            let p = r.as_ref().map_or(0, |r| programs(r, rest));
            if let Some(o) = own {
                o.set_visible(p > 0);
            }
            l.set_text(&size(rest.saturating_sub(p)));
        }
        self.bar.set(p, &says.join(", "));
    }

    fn sort(&self) {
        let Some(r) = self.shown.borrow().clone() else { return };
        let f = families(|k| r.kinds.iter().find(|x| x.0 == k).map_or(0, |x| x.1));
        let mut order: Vec<usize> = (0..5).collect();
        order.sort_by_key(|i| std::cmp::Reverse(f[*i]));
        let mut after: Option<Row> = None;
        for i in order.into_iter().chain([5]) {
            self.list.reorder_child_after(&self.rows[i].row, after.as_ref());
            after = Some(self.rows[i].row.clone());
        }
    }

    fn button(&self, text: &str) {
        self.count.set_label(text);
    }

    fn begin(self: &Rc<Self>) {
        self.begun.set(true);
        self.alone.set(false);
        self.count.set_visible(true);
        if self.count.has_css_class("k-main") {
            // (as high as before: the rows under it stay where they are)
            self.foot.set_height_request(self.foot.measure(gtk::Orientation::Vertical, -1).0);
            self.count.remove_css_class("k-main");
            self.count.add_css_class("k-quiet");
        }
        self.shown.replace(None);
        for r in &self.rows[..5] {
            only(&r.inner, tr("sp.counting"));
        }
        self.runs.replace(Some(space::start()));
        self.button(tr("sp.stop"));
        self.when.set_text(tr("sp.counting"));
        let me = Rc::downgrade(self);
        // (it looks at counters in memory, and only until the count is over or the page is left)
        glib::spawn_future_local(async move {
            loop {
                let Some(p) = me.upgrade() else { return };
                let Some(end) = p.runs.borrow().as_ref().map(Counting::end) else { return };
                if let Some(end) = end {
                    p.runs.replace(None);
                    match end {
                        End::Done(r) => p.show(&r, false),
                        End::Stopped => p.rest(),
                        End::Failed(e) => {
                            p.rest();
                            p.when.set_text(&format!("{}: {}", tr("sp.not_read"), ltr(&e)));
                        }
                    }
                    return;
                }
                p.draw();
                let look = p.alone.get() && p.asked.get().is_none_or(|t| t.elapsed() >= GAME);
                if look {
                    p.asked.set(Some(Instant::now()));
                }
                drop(p);
                if look && engine::bg(game).await {
                    // a game has begun meanwhile: later, by itself
                    let Some(p) = me.upgrade() else { return };
                    p.runs.replace(None);
                    p.begun.set(false);
                    p.rest();
                    p.when.set_text(tr("sp.game"));
                    return;
                }
                glib::timeout_future(Duration::from_millis(400)).await;
            }
        });
    }

    /// What there is without counting: the last answer, or nothing yet.
    fn rest(self: &Rc<Self>) {
        match space::last() {
            Some(r) => self.show(&r, true),
            None => {
                self.button(tr("sp.count"));
                for r in &self.rows[..5] {
                    only(&r.inner, tr("sp.not_yet"));
                }
                self.when.set_text(if self.begun.get() { tr("sp.ready_d") } else { "" });
                self.draw();
            }
        }
    }

    /// `order`: the largest first. Not under the eyes of somebody who watched the rows fill.
    fn show(self: &Rc<Self>, r: &Arc<Report>, order: bool) {
        let Some(st) = self.st.upgrade() else { return };
        self.count.set_visible(true);
        self.shown.replace(Some(r.clone()));
        if self.disk.get().is_none() {
            self.disk.set(r.disk);
        }
        self.shares.set_visible(r.shares);
        self.button(tr("sp.again"));
        self.when.set_text(&trf("sp.at", &[&widgets::date_in(&r.at.to_string())]));
        for (i, f) in Family::ALL.iter().enumerate() {
            let row = &self.rows[i];
            widgets::clear(&row.inner);
            let mut kinds: Vec<_> = r.kinds.iter().filter(|k| k.0.family() == *f && k.1 > 0).collect();
            kinds.sort_by_key(|k| std::cmp::Reverse(k.1));
            if kinds.is_empty() {
                only(&row.inner, tr("sp.nothing"));
            }
            for (k, bytes, at) in kinds {
                row.inner.append(&leads(&st, named(*k, 'k'), named(*k, 't'), *bytes, at.as_deref()));
            }
        }
        self.uncounted(&st, r);
        let name = |p: &Path| place(p, &r.home);
        self.folders.clear();
        self.folders.row.set_visible(!r.folders.is_empty());
        for Folder { path, bytes } in &r.folders {
            self.folders.add(&leads(&st, &name(path), "", *bytes, Some(path)));
        }
        self.draw();
        if order {
            self.sort();
        }
    }

    /// What the sum leaves out is said, not hidden: the system's programs, and then what nobody but
    /// the administrator could count, by name.
    fn uncounted(&self, st: &Rc<Studio>, r: &Report) {
        let b = &self.rows[5].inner;
        widgets::clear(b);
        let own = r.programs.map(|p| leads(st, tr("sp.programs"), tr("sp.programs_d"), p, None));
        if let Some(o) = &own {
            b.append(o);
        }
        let more = Row::new(Sign::None, tr(if r.snapshots.is_empty() { "sp.hidden" } else { "sp.hidden_snaps" }), "");
        more.add_css_class("sp-in");
        let left = gtk::Label::new(None);
        left.add_css_class("sp-size");
        more.end_named(&left, None);
        self.left.replace(Some((own, left)));
        b.append(&more);
        let name = |p: &Path| place(p, &r.home);
        let mut words: Vec<String> = vec![];
        if !r.snapshots.is_empty() {
            words.push(tr("sp.snaps").into());
        }
        words.extend(r.system_closed.iter().map(|p| trf("sp.root_only", &[&name(p)])));
        words.extend(r.closed_in.iter().take(CLOSED).map(|(p, n)| trf("sp.closed_in", &[&grouped(*n), &name(p)])));
        let more = r.closed.saturating_sub(r.closed_in.iter().take(CLOSED).map(|c| c.1).sum());
        if more > 0 {
            words.push(trf("sp.closed_more", &[&grouped(more)]));
        }
        words.push(tr("sp.books").into());
        if r.shares {
            words.push(tr("sp.twice").into());
        }
        words.extend(r.mounts.iter().map(|p| trf("sp.mount", &[&name(p)])));
        words.iter().for_each(|t| b.append(&label(t, &["sp-note"])));
    }

    /// Look what can go, and make a row of each. `said`: what the last one did, in its row.
    fn check(self: &Rc<Self>, st: &Rc<Studio>, said: Option<(&'static str, String, kit::Level)>) {
        let me = Rc::downgrade(self);
        st.spawn(async move {
            let (m, found) = engine::bg(|| (Manifest::load(), fixes::run_user(TOOL, "check"))).await;
            let Some(p) = me.upgrade() else { return };
            let Some(st) = p.st.upgrade() else { return };
            p.clean.clear();
            let (Ok(m), Ok((_, found))) = (m, found) else {
                p.clean.add_free(&label(tr("sp.clean_failed"), &["know-d"]));
                return;
            };
            let m = Rc::new(m);
            p.manifest.replace(Some(m.clone()));
            let mut any = false;
            for id in CLEAN {
                let items: Vec<trouble::Item> = found.items_for(id).into_iter().cloned().collect();
                let of = said.as_ref().filter(|s| s.0 == id);
                if let Some((_, t, kit::Level::Ok)) = of {
                    let r = Row::new(Sign::None, try_tr(&format!("sp.c_{id}")).unwrap_or(""), "");
                    r.what_is(t, kit::Level::Ok);
                    p.clean.add(&r);
                    any = true;
                } else if found.offers.iter().any(|o| o == id) && !items.is_empty() {
                    let r = p.clean_row(&st, id, items);
                    // (what went wrong stands in the row until the next try)
                    if let Some((_, t, l)) = of {
                        r.said(t, *l);
                    }
                    p.clean.add(&r.row);
                    any = true;
                }
            }
            if !any {
                p.clean.add_free(&label(tr("sp.clean_none"), &["know-d"]));
            }
        });
    }

    fn clean_row(self: &Rc<Self>, st: &Rc<Studio>, id: &'static str, items: Vec<trouble::Item>) -> DoRow {
        let packages = id == "remove-orphans";
        let bytes = if packages { 0 } else { items.iter().filter_map(|i| iec(&i.detail)).sum() };
        let name = if packages { crate::i18n::trn("sp.orphans", items.len(), &[]) } else { try_tr(&format!("sp.c_{id}")).unwrap_or("").to_string() };
        let verb = if packages { tr("sp.v_look").to_string() } else { trf(if id == "empty-trash" { "sp.v_empty" } else if id == "vacuum-journal" { "sp.v_shorten" } else { "sp.v_clean" }, &[&size(bytes)]) };
        let row = do_row(Sign::None, &name, try_tr(&format!("sp.cd_{id}")).unwrap_or(""), &verb);
        let (me, w) = (Rc::downgrade(self), Rc::downgrade(st));
        let here = row.row.downgrade();
        // (where it lies: packages are the system's own files)
        let at = PathBuf::from(if packages { "/usr" } else { items.first().map_or("/", |i| i.text.as_str()) });
        row.on_press(move || {
            let (Some(p), Some(st)) = (me.upgrade(), w.upgrade()) else { return };
            let Some(a) = p.manifest.borrow().as_ref().and_then(|m| m.tool(TOOL)).and_then(|t| t.action(id)).cloned() else { return };
            let (me, w, here, a2, at) = (me.clone(), w.clone(), here.clone(), a.clone(), at.clone());
            // (the question names the same amount as the button, in the same unit)
            let shown = items.iter().cloned().map(|mut i| {
                if let Some(b) = iec(&i.detail) {
                    i.detail = size(b);
                }
                i
            });
            fixes::question(&st, &a, shown.collect(), move |picked| {
                let (Some(p), Some(st)) = (me.upgrade(), w.upgrade()) else { return };
                if let Some(r) = here.upgrade() {
                    r.busy(true);
                    r.set_what(tr("sp.cleaning"));
                }
                p.run(&st, id, a2.clone(), picked, bytes, at.clone());
            });
        });
        row
    }

    fn run(self: &Rc<Self>, st: &Rc<Studio>, id: &'static str, a: trouble::Action, picked: Vec<String>, bytes: u64, at: PathBuf) {
        let (me, w) = (Rc::downgrade(self), Rc::downgrade(st));
        st.spawn(async move {
            let used = || live::disk_of(&live::root(), &andalus_core::data::home()).map(|d| d.1);
            let (before, (report, error, nothing), after, kept) = engine::bg(move || {
                let b = used();
                let out = fixes::perform(TOOL.into(), &a, picked);
                (b, out, used(), space::in_snapshots(&live::root(), &at))
            })
            .await;
            let (Some(p), Some(st)) = (me.upgrade(), w.upgrade()) else { return };
            let failed = report.statuses.iter().find(|s| s.level == trouble::Level::Fail);
            // (the script's own words speak of Details, which this page does not have)
            let said = match (&error, failed) {
                (Some(e), _) if e == tr("ts.cancelled") => Some((e.clone(), kit::Level::Info)),
                (Some(e), _) if e == tr("ts.no_helper") => Some((e.clone(), kit::Level::Fail)),
                (_, Some(f)) if f.key == "disk_not_all" => Some((trf("sp.not_all", &[&size(f.args.first().and_then(|a| iec(a)).unwrap_or(0))]), kit::Level::Fail)),
                (None, None) => None,
                _ => Some((tr("sp.not_cleaned").into(), kit::Level::Fail)),
            };
            if let Some((s, l)) = said {
                return p.check(&st, Some((id, s, l)));
            }
            // What was deleted, as the button said it. What the disk shows is less sure: some file
            // systems give the room back later, and other programs write meanwhile.
            let known = !nothing && !matches!(id, "remove-orphans" | "vacuum-journal");
            let freed = if known { bytes } else { before.zip(after).map_or(0, |(b, a)| b.saturating_sub(a)) };
            // (packages are the system's, not a family of files that was counted)
            if let Some(r) = p.shown.borrow().as_ref().filter(|_| id != "remove-orphans" && id != "vacuum-journal") {
                let (at, was) = CLEANED.get();
                CLEANED.set((r.at, freed + if at == r.at { was } else { 0 }));
            }
            if let Some((d, a)) = p.disk.get().zip(after) {
                p.disk.set(Some((d.0, a)));
            }
            p.draw();
            // (some file systems give the room back a little later: the heading looks once more)
            let late = me.clone();
            glib::timeout_add_seconds_local_once(35, move || {
                let Some((p, st)) = late.upgrade().and_then(|p| p.st.upgrade().map(|st| (p, st))) else { return };
                let late = Rc::downgrade(&p);
                st.spawn(async move {
                    let now = engine::bg(used).await;
                    let Some(p) = late.upgrade() else { return };
                    if let Some((d, a)) = p.disk.get().zip(now) {
                        p.disk.set(Some((d.0, a)));
                        p.draw();
                    }
                });
            });
            let text = if nothing || freed < 1_000_000 { tr("sp.cleaned").to_string() } else { trf("sp.freed", &[&size(freed)]) };
            // (the title does not grow then, and nobody should wonder)
            let text = if kept && !nothing { format!("{text}. {}", tr("sp.kept")) } else { text };
            p.check(&st, Some((id, text, kit::Level::Ok)));
        });
    }
}

/// What the system's programs take of what was not counted. (Their list has the sizes before the
/// disk packs them: where that is more than there is, it says nothing.)
fn programs(r: &Report, rest: u64) -> u64 {
    r.programs.filter(|p| *p <= rest).unwrap_or(0)
}

/// One line in what a row opens.
fn only(b: &gtk::Box, text: &str) {
    widgets::clear(b);
    b.append(&label(text, &["sp-note"]));
}

/// So many places with closed folders are named.
const CLOSED: usize = 4;

/// A line under a family: it opens the folder in the file manager.
fn leads(st: &Rc<Studio>, name: &str, what: &str, bytes: u64, at: Option<&Path>) -> Row {
    let r = Row::new(Sign::None, name, "");
    r.add_css_class("sp-in");
    let v = gtk::Label::new(Some(&size(bytes)));
    v.add_css_class("sp-size");
    r.end_named(&v, None);
    r.set_tooltip_text(Some(what).filter(|w| !w.is_empty()));
    if let Some(p) = at.map(Path::to_path_buf) {
        let w = Rc::downgrade(st);
        r.set_tooltip_text(Some(&[what, tr("sp.open")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(". ")));
        r.leads(move || {
            if let Some(st) = w.upgrade() {
                open_folder(&st, &p);
            }
        });
    }
    r
}

/// Made-up sizes for pictures: ANDALUS_CENTER_SPACE_SAMPLE=1.
fn sample() -> Option<Arc<Report>> {
    std::env::var_os("ANDALUS_CENTER_SPACE_SAMPLE")?;
    let home = andalus_core::data::home();
    let gb = [212u64, 23, 18, 61, 38, 9, 27, 14, 61, 3, 2, 35];
    let at = [".local/share/Steam", "Videos", "Pictures", "Downloads", ".var/app", "", ".local/share/libvirt", "Projects", ".config", ".cache", ".local/share/Trash", "Documents"];
    let kinds: Vec<(Kind, u64, Option<PathBuf>)> = Kind::ALL.into_iter().zip(gb).zip(at).map(|((k, g), a)| (k, g * 1_000_000_000, (!a.is_empty()).then(|| home.join(a)))).collect();
    let folders = [(".local/share/Steam/steamapps", 208u64), ("Downloads", 61), ("Videos", 23), (".var/app", 38)].map(|(p, g)| Folder { path: home.join(p), bytes: g * 1_000_000_000 }).to_vec();
    let bytes = kinds.iter().map(|k| k.1).sum();
    Some(Arc::new(Report { home, bytes, files: 1_204_312, kinds, folders, snapshots: vec!["/.snapshots".into()], closed: 12, programs: Some(18_100_000_000), shares: true, closed_in: vec![("/home/x/Private".into(), 12)], system_closed: vec!["/var/lib/docker".into()], at: 1_798_538_400, ..Default::default() }))
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let head = status(st);

    let bar = Shares::new(tr("sp.bar"));
    let shares = label(tr("sp.shares"), &["know-d"]);
    shares.set_visible(false);
    let top = gtk::Box::new(gtk::Orientation::Vertical, 6);
    top.append(&bar);

    let room = group(tr("sp.where"), "");
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    room.add(&list);
    let rows: Vec<Kin> = (0..6)
        .map(|i| {
            let (name, what) = match Family::ALL.get(i) {
                Some(f) => (family_name(*f), try_tr(&format!("sp.fd_{}", f.id())).unwrap_or("")),
                None => (tr("sp.f_system"), tr("sp.fd_system")),
            };
            let row = Row::new(Sign::Pic(swatch(i).upcast()), name, what);
            let size = gtk::Label::new(Some("–"));
            size.add_css_class("sp-size");
            row.end_named(&size, None);
            let inner = gtk::Box::new(gtk::Orientation::Vertical, 0);
            only(&inner, tr("sp.not_yet"));
            row.opens(&inner);
            list.append(&row);
            Kin { row, size, inner }
        })
        .collect();
    only(&rows[5].inner, tr("sp.sys_d"));
    // pointing at a row lifts its piece of the bar, and the other way round
    for (i, r) in rows.iter().enumerate() {
        let on = Rc::new(Cell::new((false, false)));
        let b = bar.downgrade();
        let lift = move |hover: Option<bool>, focus: Option<bool>| {
            let (h, f) = on.get();
            on.set((hover.unwrap_or(h), focus.unwrap_or(f)));
            if let Some(b) = b.upgrade() {
                b.lift((on.get().0 || on.get().1).then_some(i));
            }
        };
        let m = gtk::EventControllerMotion::new();
        let l = lift.clone();
        m.connect_enter(move |_, _, _| l(Some(true), None));
        let l = lift.clone();
        m.connect_leave(move |_| l(Some(false), None));
        r.row.add_controller(m);
        let f = gtk::EventControllerFocus::new();
        let l = lift.clone();
        f.connect_enter(move |_| l(None, Some(true)));
        f.connect_leave(move |_| lift(None, Some(false)));
        r.row.add_controller(f);
    }
    let weak: Vec<_> = rows.iter().map(|r| r.row.downgrade()).collect();
    bar.connect_pointed(move |i| {
        for (n, b) in weak.iter().enumerate() {
            let Some(b) = b.upgrade() else { continue };
            if i == Some(n) { b.add_css_class("sp-lit") } else { b.remove_css_class("sp-lit") }
        }
    });
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    foot.add_css_class("sp-foot");
    let when = label("", &["know-d"]);
    when.set_hexpand(true);
    let count = quiet_button(tr("sp.count"));
    // (until it is known whether it counts by itself)
    count.set_visible(false);
    foot.append(&when);
    foot.append(&count);
    room.add_free(&foot);
    // (what comes with the count stands under it, so that nothing above moves)
    let folders = room.fold(tr("sp.folders"), "");
    folders.row.set_visible(false);
    room.add_free(&shares);

    let clean = group(tr("sp.safe"), tr("sp.safe_d"));
    clean.add_free(&label(tr("sp.looking"), &["know-d"]));

    let areas = Areas::new(GAP, plan);
    areas.put("b", &top);
    areas.put("w", &room.root);
    areas.put("c", &clean.root);
    let others = label("", &["know-d", "sp-others"]);
    others.set_visible(false);
    let out = kit::page(st, &head);
    out.wide(&areas);
    out.last(&others);
    let sc = out.widget();

    let page = Rc::new(Page { st: Rc::downgrade(st), head, bar, shares, rows, list, folders, count, when, others, clean, areas, left: RefCell::default(), manifest: RefCell::default(), runs: RefCell::default(), disk: Cell::new(None), shown: RefCell::default(), begun: Cell::new(false), alone: Cell::new(false), asking: Cell::new(false), asked: Cell::new(None), foot });
    let me = Rc::downgrade(&page);
    page.count.connect_clicked(move |_| {
        let Some(p) = me.upgrade() else { return };
        // (what counts is told to stop, and says itself when it has)
        let runs = p.runs.borrow().as_ref().map(Counting::stop).is_some();
        if !runs {
            p.begin();
        }
    });
    match sample() {
        Some(r) => {
            page.begun.set(true);
            page.show(&r, true);
        }
        None => page.rest(),
    }
    page.check(st, None);
    let me = Rc::downgrade(&page);
    super::machine::follow(st, &sc, move |v| {
        if let Some(p) = me.upgrade() {
            p.live(v);
        }
    });
    // (no disk was named: then it is not known what kind it is either)
    let me = Rc::downgrade(&page);
    glib::timeout_add_seconds_local_once(5, move || {
        let Some(p) = me.upgrade().filter(|p| p.disk.get().is_none()) else { return };
        p.head.say(tr("or.space"), tr("sp.no_disk"));
        if !p.begun.get() {
            p.offer();
        }
    });
    st.keep(page.clone());
    // ANDALUS_CENTER_OPEN=space-system: what was not counted is open (pictures)
    if std::env::var("ANDALUS_CENTER_OPEN").is_ok_and(|v| v == "space-system") {
        if let Some(r) = page.rows.last() {
            r.row.open(true);
        }
    }
    if let Ok(v) = std::env::var("ANDALUS_CENTER_SPACE_RUN") {
        page.begin();
        let go = page.count.downgrade();
        glib::timeout_add_local_once(Duration::from_millis(600), move || {
            if let Some(b) = go.upgrade().filter(|_| v == "stop") {
                b.emit_clicked();
            }
        });
    }
    sc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_people_read_them() {
        let t = |s: String| s.trim_matches(|c| ('\u{200e}'..='\u{200f}').contains(&c) || ('\u{2066}'..='\u{2069}').contains(&c)).replace('\u{a0}', " ");
        assert_eq!([0, 7, 999, 1000, 65_536, 1_811_226].map(|n| t(grouped(n))), ["0", "7", "999", "1,000", "65,536", "1,811,226"]);
        assert_eq!([1, 512_000_000, 999_600_000, 1_540_000_000, 166_754_000_000, 1_250_000_000_000].map(|n| t(size(n))), ["1 MB", "512 MB", "1.0 GB", "1.5 GB", "167 GB", "1.25 TB"]);
    }

    #[test]
    fn it_counts_by_itself_only_where_nobody_notices() {
        assert!(by_itself(Some(true), None) && by_itself(Some(true), Some(90_000)));
        assert!(!by_itself(Some(true), Some(3600)), "a count of today is enough");
        assert!(!by_itself(Some(false), None) && !by_itself(None, None) && !by_itself(None, Some(90_000)));
    }

    #[test]
    fn sizes_of_the_script_are_understood() {
        assert_eq!([iec("9.0 GiB"), iec("512.0 MiB"), iec("12 B"), iec("0 B"), iec("?")], [Some(9 << 30), Some(512 << 20), Some(12), Some(0), None]);
    }

    #[test]
    fn every_clean_up_exists_and_says_what_stays() {
        let m = Manifest::parse(include_str!("../../../../data/troubleshoot/manifest.toml")).unwrap();
        for id in CLEAN {
            assert!(m.tool(TOOL).unwrap().action(id).is_some_and(|a| a.confirm.is_some()), "{id} asks first");
            assert!(try_tr(&format!("sp.cd_{id}")).is_some() && (id == "remove-orphans" || try_tr(&format!("sp.c_{id}")).is_some()), "{id}");
        }
    }

    #[test]
    fn a_family_names_its_largest_kinds() {
        let t = largest(Family::Files, |k| if k == Kind::Downloads { 61_000_000_000 } else { 35_000_000_000 });
        assert!(t.find(named(Kind::Downloads, 'k')) < t.find(named(Kind::Other, 'k')), "{t}");
        assert_eq!(largest(Family::Games, |_| 1), "", "it has one kind only");
    }

    #[test]
    fn every_kind_has_its_words() {
        for f in Family::ALL {
            assert!(!family_name(f).is_empty() && try_tr(&format!("sp.fd_{}", f.id())).is_some(), "{f:?}");
        }
        for k in Kind::ALL {
            assert!(!named(k, 'k').is_empty() && !named(k, 't').is_empty(), "{k:?}");
        }
    }
}
