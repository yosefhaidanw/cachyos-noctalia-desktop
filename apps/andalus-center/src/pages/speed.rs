//! Speed: whether something slows the PC down, how it should run, and which programs use it most now.
//! The rows of that list stay in their places for ten seconds at least (`apps_now::Steady`).
use super::part::MONITORS;
use super::tweaks;
use crate::apps_now::{self, Reader, Steady};
use crate::court::{Areas, Plan, Track, GAP};
use crate::engine::{self, TState};
use crate::i18n::{tr, trf};
use crate::kit::{self, do_row, group, link_row, links, quiet_button, status, Ask, DoRow, Sign, Status, To};
use crate::studio::Studio;
use crate::theme::Width;
use crate::widgets::{label, ltr};
use adw::prelude::*;
use andalus_core::health::{self, What};
use andalus_core::live::{self, Values};
use andalus_core::procs::{self, App, Sort, Top};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

/// So many programs are shown, those that use at least so many per cent of something.
const ROWS: usize = 5;
const WORTH: f64 = 3.0;
/// A program that uses this much of the processor for so many seconds is what the heading speaks of,
/// until it falls under the second figure.
const BUSY: (f64, f64) = (50.0, 40.0);
const LASTS: f64 = 10.0;
/// Memory: this little left (per cent), and programs already wait for it (per cent of a minute).
const TIGHT: (f64, f64) = (8.0, 5.0);

/// m: how it should run, l: what uses it most, x: more.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto, Auto], map: &[&["m"], &["l"], &["x"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Fr(1.15)], rows: &[Auto, Auto], map: &[&["m", "l"], &["x", "l"]] };
    if w == Width::Small { &S } else { &N }
}

/// What a program strains most, as a share of the PC.
fn most(a: &App, memory: f64) -> (f64, &'static str) {
    let mem = if memory > 0.0 { a.mem as f64 * 100.0 / memory } else { 0.0 };
    [(a.cpu_avg, "sd.of_cpu"), (a.gpu_avg, "sd.of_gpu"), (mem, "sd.of_ram")].into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, "sd.of_cpu"))
}

fn name(a: &App) -> String {
    if a.key == procs::SYSTEM { tr("sd.system").into() } else { ltr(&a.name) }
}

/// Per cent of the last minute in which programs waited for memory; 0 where the kernel does not say.
fn pressure(text: &str) -> f64 {
    text.lines().find_map(|l| l.strip_prefix("some ")).and_then(|l| l.split_whitespace().find_map(|w| w.strip_prefix("avg60="))).and_then(|v| v.parse().ok()).unwrap_or(0.0)
}

/// What the heading rests on.
struct Facts<'a> {
    values: &'a Values,
    top: Option<&'a Top>,
    /// the program that has kept half the processor busy for a while
    busy: Option<&'a str>,
    pressure: f64,
    quiet: bool,
}

/// The heading and its line. A game that uses the whole graphics card is no finding: it is for that.
fn verdict(f: &Facts) -> (String, String) {
    let m = &f.values.memory;
    let left = m.used.zip(m.total).filter(|t| t.1 > 0).map(|(u, t)| (t.saturating_sub(u), t));
    if left.is_some_and(|(l, t)| l as f64 * 100.0 / (t as f64) < TIGHT.0) && f.pressure > TIGHT.1 {
        let who = f.top.and_then(|t| t.apps.iter().max_by_key(|a| a.mem)).map(|a| trf("sd.memory_d", &[&name(a)]));
        return (tr("sd.memory").into(), who.unwrap_or_default());
    }
    let disks = health::Reports::new();
    let found = health::findings(f.values, &disks);
    if let Some(l) = found.iter().find_map(|x| if let What::Full(p, l) = x.what { (p >= 97.0).then_some(l) } else { None }) {
        return (tr("sd.full").into(), trf("pc.left", &[&super::machine::space(l)]));
    }
    if let Some(p) = found.iter().find_map(|x| if let What::Hot(p) = x.what { Some(p) } else { None }) {
        return (trf("sd.hot", &[&super::machine::part_name(p)]), tr("sd.hot_d").into());
    }
    if let Some(a) = f.busy.and_then(|k| f.top?.apps.iter().find(|a| a.key == k)) {
        return (trf(if a.cpu_avg >= 75.0 { "sd.busy_most" } else { "sd.busy" }, &[&name(a)]), tr("sd.busy_d").into());
    }
    let free = left.map(|(l, _)| trf("sd.free", &[&super::machine::memory(l)])).unwrap_or_default();
    if f.quiet {
        return (tr("sd.quiet").into(), free);
    }
    (tr("sd.fine").into(), free)
}

struct Page {
    st: std::rc::Weak<Studio>,
    head: Rc<Status>,
    list: gtk::Box,
    rest: gtk::Label,
    rows: RefCell<HashMap<String, DoRow>>,
    steady: RefCell<Steady>,
    order: RefCell<Vec<String>>,
    top: RefCell<Option<Top>>,
    values: RefCell<Values>,
    /// since when each program has been busy
    since: RefCell<HashMap<String, f64>>,
    /// what was asked to close: when, and its processes
    asked: RefCell<HashMap<String, (f64, Vec<procs::Id>)>>,
    pressure: Cell<f64>,
}

fn now() -> f64 {
    glib::monotonic_time() as f64 / 1e6
}

impl Page {
    fn say(&self) {
        let Some(st) = self.st.upgrade() else { return };
        let (v, top) = (self.values.borrow(), self.top.borrow());
        let t = now();
        let busy = self.since.borrow().iter().filter(|(_, s)| t - **s >= LASTS).map(|(k, _)| k.clone()).min();
        let (a, b) = verdict(&Facts { values: &v, top: top.as_ref(), busy: busy.as_deref(), pressure: self.pressure.get(), quiet: st.power.active() == "power-saver" });
        self.head.say(&a, &b);
    }

    fn take(self: &Rc<Self>, t: Top) {
        let at = now();
        let total = self.values.borrow().memory.total.unwrap_or(0);
        {
            let mut since = self.since.borrow_mut();
            let mine: Vec<&App> = t.apps.iter().filter(|a| a.key != procs::SYSTEM).collect();
            since.retain(|k, _| mine.iter().any(|a| a.key == *k && a.cpu_avg >= BUSY.1));
            for a in mine.iter().filter(|a| a.cpu_avg >= BUSY.0) {
                since.entry(a.key.clone()).or_insert(at);
            }
        }
        let sorted = procs::order(&t.apps, &self.order.borrow(), Sort::Overall, total);
        self.order.replace(sorted.iter().map(|a| a.key.clone()).collect());
        let best: Vec<String> = sorted.iter().filter(|a| most(a, total as f64).0 >= WORTH).take(ROWS).map(|a| a.key.clone()).collect();
        let changed = self.steady.borrow_mut().next(at, &best);
        self.top.replace(Some(t));
        if changed {
            self.lay();
        }
        self.fill(at, total as f64);
        self.say();
    }

    /// The rows in their new order; those that stay are the same ones, and keep the keyboard.
    fn lay(self: &Rc<Self>) {
        let shown = self.steady.borrow().shown.clone();
        let mut rows = self.rows.borrow_mut();
        rows.retain(|k, r| {
            let stays = shown.contains(k);
            if !stays {
                self.list.remove(&r.row);
            }
            stays
        });
        let mut after: Option<kit::Row> = None;
        let top = self.top.borrow();
        for k in &shown {
            let Some(a) = top.as_ref().and_then(|t| t.apps.iter().find(|a| a.key == *k)) else { continue };
            let r = rows.entry(k.clone()).or_insert_with(|| {
                let r = self.row(a);
                self.list.append(&r.row);
                r
            });
            self.list.reorder_child_after(&r.row, after.as_ref());
            after = Some(r.row.clone());
        }
        self.rest.set_visible(shown.is_empty());
        self.rest.set_text(tr("sd.resting"));
    }

    fn row(self: &Rc<Self>, a: &App) -> DoRow {
        let there = |i: &str| i.starts_with('/') || gtk::gdk::Display::default().is_some_and(|d| gtk::IconTheme::for_display(&d).has_icon(i));
        let icon = if a.key == procs::SYSTEM { "studio-computer-symbolic" } else if !a.icon.is_empty() && there(&a.icon) { &a.icon } else { "application-x-executable" };
        let r = do_row(Sign::Icon(icon.into()), &name(a), " ", tr("sd.close"));
        // (where nothing can be closed, the place stays free: the lines end alike)
        let can = apps_now::demo().is_some() && a.key != procs::SYSTEM || !a.procs.is_empty() && !apps_now::is_us(a);
        r.button.set_sensitive(can);
        r.button.set_opacity(if can { 1.0 } else { 0.0 });
        let (me, key) = (Rc::downgrade(self), a.key.clone());
        r.on_press(move || {
            if let Some(p) = me.upgrade() {
                p.ask(&key);
            }
        });
        r
    }

    fn fill(&self, at: f64, total: f64) {
        let top = self.top.borrow();
        let Some(t) = top.as_ref() else { return };
        let mut asked = self.asked.borrow_mut();
        // (forgotten when it has gone, and after a while)
        asked.retain(|k, (s, had)| at - *s < 60.0 && t.apps.iter().any(|a| a.key == *k && (had.is_empty() || a.procs.iter().any(|p| had.contains(p)))));
        for (k, r) in self.rows.borrow().iter() {
            let a = t.apps.iter().find(|a| a.key == *k);
            r.row.set_sensitive(a.is_some());
            let text = match (a, asked.get(k)) {
                (None, _) => tr("sd.gone").to_string(),
                (_, Some((s, _))) => tr(if at - s < 10.0 { "sd.asked" } else { "sd.stays" }).to_string(),
                (Some(a), _) => {
                    let (v, what) = most(a, total);
                    trf(what, &[&format!("{:.0} %", v.max(1.0))])
                }
            };
            r.row.set_what(&text);
        }
    }

    fn ask(self: &Rc<Self>, key: &str) {
        let Some(st) = self.st.upgrade() else { return };
        let Some(a) = self.top.borrow().as_ref().and_then(|t| t.apps.iter().find(|a| a.key == key)).cloned() else { return };
        let me = Rc::downgrade(self);
        kit::ask(&st, Ask { title: trf("sd.close_q", &[&name(&a)]), text: tr("sd.close_d").into(), verb: tr("sd.close_yes").into(), danger: false }, move |_| {
            let Some(p) = me.upgrade() else { return };
            p.asked.borrow_mut().insert(a.key.clone(), (now(), a.procs.clone()));
            let total = p.values.borrow().memory.total.unwrap_or(0) as f64;
            p.fill(now(), total);
            if a.procs.is_empty() {
                return;
            }
            let (me, a) = (Rc::downgrade(&p), a.clone());
            glib::spawn_future_local(async move {
                let Err(e) = apps_now::close(&a).await else { return };
                if !e.is_empty() {
                    eprintln!("andalus-center: closing {}: {e}", a.name);
                }
                let Some(p) = me.upgrade() else { return };
                p.asked.borrow_mut().remove(&a.key);
                if let Some(st) = p.st.upgrade() {
                    st.toast(&trf("sd.failed", &[&name(&a)]));
                }
            });
        });
    }
}

pub fn build(st: &Rc<Studio>, opened: bool) -> gtk::Widget {
    let head = status(st);

    let room = group(tr("sd.now"), "");
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // (as high as its rows will be: what is under it does not move when they come)
    list.add_css_class("sd-list");
    room.add(&list);
    let rest = label(tr("sd.looking"), &["know-d", "sd-rest"]);
    list.append(&rest);
    if let Some(app) = MONITORS.iter().find_map(|m| gio::DesktopAppInfo::new(m)) {
        let b = quiet_button(tr("sd.all"));
        b.set_tooltip_text(Some(&app.display_name()));
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let (Some(st), Err(e)) = (w.upgrade(), app.launch(&[], gio::AppLaunchContext::NONE)) {
                st.toast(&e.to_string());
            }
        });
        room.beside(&b);
    }

    // settings few people need
    let more_room = group("", "");
    let more = more_room.fold(tr("sd.more"), tr("sd.more_d"));
    if opened {
        more.open(true);
    }
    let into = more.clone();
    st.with_ctx(move |st, ctx| {
        // (the last two are not offered any more: whoever has one can still see it and undo it)
        let mut rows = vec![];
        for id in ["cachyos-services", "performance-power", "scx-loader"] {
            let here = id == "cachyos-services" || matches!(ctx.state(id), TState::Applied);
            if let Some(r) = here.then(|| kit::setting_row(st, id)).flatten() {
                into.add(r.row());
                rows.push(r);
            }
        }
        if let Some(says) = tweaks::scheduler_state() {
            into.add(&link_row(st, Sign::Glyph("cpu"), tr("sys.sched"), &says, To::App("cachyos-kernel-manager")));
        }
        st.waits(move || rows.iter().for_each(|r| r.sync()));
    });

    let areas = Areas::new(GAP, plan);
    areas.put("m", &crate::mode::room(st));
    areas.put("l", &room.root);
    areas.put("x", &more_room.root);
    let out = kit::page(st, &head);
    out.wide(&areas);
    out.last(&links(tr("sd.also"), &[link_row(st, Sign::Glyph("clock"), tr("page.startup"), tr("sd.startup_d"), To::Page("startup", None)), link_row(st, Sign::Glyph("ssd"), tr("or.space"), tr("sd.space_d"), To::Page("space", None))]));
    let sc = out.widget();

    let page = Rc::new(Page {
        st: Rc::downgrade(st),
        head,
        list,
        rest,
        rows: RefCell::default(),
        steady: RefCell::default(),
        order: RefCell::default(),
        top: RefCell::default(),
        values: RefCell::default(),
        since: RefCell::default(),
        asked: RefCell::default(),
        pressure: Cell::new(0.0),
    });
    let me = Rc::downgrade(&page);
    super::machine::follow(st, &sc, move |v| {
        if let Some(p) = me.upgrade() {
            p.values.replace(v.clone());
            p.pressure.set(pressure(&std::fs::read_to_string(live::root().join("proc/pressure/memory")).unwrap_or_default()));
            p.say();
        }
    });
    let me = Rc::downgrade(&page);
    st.power.watch(move |_| me.upgrade().map(|p| p.say()).is_some());
    let (me, weak) = (Rc::downgrade(&page), sc.downgrade());
    glib::spawn_future_local(async move {
        let reader = Reader::default();
        let mut wait = 0;
        loop {
            glib::timeout_future(Duration::from_millis(wait)).await;
            let (Some(p), Some(w)) = (me.upgrade(), weak.upgrade()) else { return };
            // nobody looks: nothing is read
            let seen = w.is_mapped() && w.root().and_downcast::<gtk::Window>().is_some_and(|w| !w.is_suspended());
            let gpu = p.values.borrow().main_gpu().and_then(|g| g.load);
            // (memory is compared with what there is of it)
            let ready = p.values.borrow().memory.total.is_some();
            drop((p, w));
            if !seen || !ready {
                wait = 500;
                continue;
            }
            let r = reader.clone();
            let top = match apps_now::demo() {
                Some(t) => Some(t),
                None => engine::bg(move || r.look(gpu)).await,
            };
            // (two looks are compared: the second one comes soon)
            wait = if top.is_some() { Reader::every() } else { 2000 };
            if let (Some(p), Some(t)) = (me.upgrade(), top) {
                p.take(t);
            }
        }
    });
    st.keep(page);
    sc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(v: &Values, busy: Option<&'static str>, top: Option<&'static Top>, p: f64, quiet: bool) -> String {
        verdict(&Facts { values: v, top, busy, pressure: p, quiet }).0
    }

    #[test]
    fn the_heading_names_what_slows_the_pc_down() {
        let app = |key: &str, cpu: f64, gpu: f64| App { key: key.into(), name: key.into(), cpu_avg: cpu, gpu_avg: gpu, ..App::default() };
        let top: &'static Top = Box::leak(Box::new(Top { apps: vec![app("Game", 30.0, 97.0), app("Encoder", 81.0, 0.0)], gpu_by_apps: None }));
        let mut v = Values::default();
        v.memory.total = Some(100);
        v.memory.used = Some(50);
        assert_eq!(facts(&v, None, Some(top), 0.0, false), tr("sd.fine"), "a game may use the whole card");
        assert_eq!(facts(&v, Some("Encoder"), Some(top), 0.0, false), trf("sd.busy_most", &[&name(&top.apps[1])]));
        assert_eq!(facts(&v, None, None, 0.0, true), tr("sd.quiet"));
        v.memory.used = Some(95);
        assert_eq!(facts(&v, None, None, 0.0, false), tr("sd.fine"), "full, but nobody waits");
        assert_eq!(facts(&v, None, None, 9.0, false), tr("sd.memory"));
    }

    #[test]
    fn a_program_is_shown_with_what_it_strains_most() {
        let a = App { cpu_avg: 21.0, gpu_avg: 62.0, mem: 10, ..App::default() };
        assert_eq!(most(&a, 100.0), (62.0, "sd.of_gpu"));
        assert_eq!(most(&App { mem: 40, ..a.clone() }, 50.0).1, "sd.of_ram");
        assert_eq!(pressure("some avg10=0.00 avg60=7.25 avg300=1 total=5\nfull avg10=0 avg60=1"), 7.25);
        assert_eq!(pressure(""), 0.0);
    }
}
