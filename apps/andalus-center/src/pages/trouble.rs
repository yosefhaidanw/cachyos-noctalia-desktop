//! Troubleshoot: one question, "what does not work?", with the problem areas as its answers, and a
//! room that checks the whole PC and keeps what was found, worst first. An area opens in the
//! page's place: one card per tool (only the tools whose `detect` says they fit this PC) and the
//! tests to do by hand. A tool checks first (read-only, in plain words,
//! with the raw output under Details), then offers the fixes that apply to what it found. Fixes
//! that remove something ask first and list what goes; root fixes go through the root helper
//! (pkexec), package installs and removals through its Install / Remove operations
//! (andalus_core::trouble explains the tools).
use super::home::{heading, room, short};
use crate::column::Cols;
use crate::court::{Areas, Basin, Plan, Track, GAP};
use crate::engine;
use crate::glyph::Glyph;
use crate::i18n::{is_arabic, lang, tr, trf, trn};
use crate::shelf::Shelf;
use crate::studio::Studio;
use crate::theme::Width;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::job::{Event, Job, RootOp};
use andalus_core::symptom::Symptoms;
use andalus_core::trouble::{self, Kind, Level as TLevel, Manifest, Report, Tool};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

/// c: the question and its answers, r: the check of this PC.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Fr(1.0), Auto], map: &[&["c"], &["r"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(22.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(28.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide | Width::Widest => &W,
    }
}

/// How wide the court is in a window of this width: the light falls on it.
pub fn court(window: i32) -> i32 {
    plan(crate::theme::width()).lit(window, GAP)
}

/// An area as an answer to the question.
struct Door {
    button: gtk::Button,
    sub: gtk::Label,
    /// what is wrong with it, before anything was checked
    says: String,
}

/// The styles of this page and of Game launch options (kept out of style.css).
pub fn load_css() {
    crate::theme::sheet(include_str!("../trouble.css"), 13);
}

/// The last fix of a tool: its action, what it printed, and whether it went through.
#[derive(Clone)]
struct Fixed {
    action: String,
    report: Report,
    /// None = done; Some(text) = failed or cancelled, in words
    error: Option<String>,
    nothing: bool,
}

#[derive(Default)]
struct ToolState {
    check: Option<Report>,
    fixed: Option<Fixed>,
    /// "check" or an action id while it runs
    running: Option<String>,
}

struct Ui {
    m: Rc<Manifest>,
    /// (group id, indexes into m.tool) for the groups with a tool that fits here
    groups: Vec<(String, Vec<usize>)>,
    doors: Vec<Door>,
    /// "all": the question; "area": one area
    both: gtk::Stack,
    /// the check of this PC and what it found
    found: gtk::Box,
    area_title: gtk::Label,
    area_sub: gtk::Label,
    list_box: Cols,
    area_scroll: gtk::ScrolledWindow,
    check_area: gtk::Button,
    /// the tools the check of the whole PC still has to do, and how many it had
    whole: Cell<usize>,
    checked: Cell<bool>,
    open: Cell<Option<usize>>,
    state: RefCell<HashMap<String, ToolState>>,
    /// the card of each shown tool, rebuilt from its state
    cards: RefCell<HashMap<String, gtk::Box>>,
    /// the hands-on tests that fit this PC, and those of the open area (dropping them stops them)
    tt_fits: BTreeSet<&'static str>,
    tests: RefCell<Option<Rc<crate::pages::ttests::Tests>>>,
    /// the page is this part of a place
    alone: Option<&'static crate::order::Part>,
}

/// A manifest text in the UI's language; an Arabic one that starts with a Latin word keeps
/// its paragraph right to left.
fn lt(l: &trouble::L) -> String {
    let s = l.get(lang()).to_string();
    if is_arabic() {
        andalus_core::l10n::rtl_start(s)
    } else {
        s
    }
}

/// A check that could not run is not "all fine".
const NOT_CHECKED: &str = "_not_checked";

/// A finding in words: the arguments (names, paths, sizes) stay left to right in Arabic.
fn msg(m: &Manifest, key: &str, args: &[String]) -> String {
    if key == NOT_CHECKED {
        return tr("ts.check_failed").into();
    }
    let args: Vec<String> = args.iter().map(|a| widgets::ltr(a)).collect();
    let s = m.text(key, &args, lang());
    if is_arabic() {
        andalus_core::l10n::rtl_start(s)
    } else {
        s
    }
}

fn level(l: TLevel) -> engine::Level {
    match l {
        TLevel::Ok | TLevel::Done => engine::Level::Ok,
        TLevel::Info => engine::Level::Info,
        TLevel::Warn => engine::Level::Warn,
        TLevel::Fail => engine::Level::Fail,
    }
}

fn level_word(l: TLevel) -> &'static str {
    match l {
        TLevel::Ok => tr("ts.lv_ok"),
        TLevel::Done => tr("ts.lv_done"),
        TLevel::Info => tr("ts.lv_info"),
        TLevel::Warn => tr("ts.lv_warn"),
        TLevel::Fail => tr("ts.lv_fail"),
    }
}

/// Screenshots and tests: ANDALUS_CENTER_TS_FAKE=<dir> runs no script. Every tool fits, a
/// check prints `<dir>/<tool>.txt` (the scripts' protocol; missing = nothing found), a fix
/// prints `<dir>/<tool>.<action>.txt`; ANDALUS_CENTER_TS_FAKE_SLOW=<ms> makes each run take that
/// long (the running state).
fn fake() -> Option<std::path::PathBuf> {
    std::env::var_os("ANDALUS_CENTER_TS_FAKE").filter(|v| !v.is_empty()).map(Into::into)
}

fn fake_run(dir: &std::path::Path, tool: &str, arg: &str) -> Result<(i32, Report), String> {
    if let Some(ms) = std::env::var("ANDALUS_CENTER_TS_FAKE_SLOW").ok().and_then(|v| v.parse().ok()) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    let f = if arg == "check" { format!("{tool}.txt") } else { format!("{tool}.{arg}.txt") };
    Ok((0, trouble::parse(&std::fs::read_to_string(dir.join(f)).unwrap_or_default())))
}

pub(super) fn run_user(tool: &str, arg: &str) -> Result<(i32, Report), String> {
    match fake() {
        Some(d) => fake_run(&d, tool, arg),
        None => trouble::run_user(tool, arg),
    }
}

/// The tools of this PC: every tool whose `detect` exits 0 (in parallel; each is quick).
pub fn detect(m: &Manifest) -> Vec<bool> {
    if fake().is_some() {
        return vec![true; m.tool.len()];
    }
    let handles: Vec<_> = m.tool.iter().map(|t| {
        let id = t.id.clone();
        std::thread::spawn(move || trouble::applies(&id))
    }).collect();
    handles.into_iter().map(|h| h.join().unwrap_or(false)).collect()
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    load(st, None)
}

/// One area on the page of what it is about (sound with Sound), under `top`.
#[allow(dead_code)] // (goes with the new Help page)
pub fn part(st: &Rc<Studio>, p: &'static crate::order::Part, top: &gtk::Box) -> gtk::Widget {
    load(st, Some((p, top.clone())))
}

type Alone = Option<(&'static crate::order::Part, gtk::Box)>;

fn load(st: &Rc<Studio>, alone: Alone) -> gtk::Widget {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let spin = widgets::spinner_box(tr("common.looking"));
    body.append(&spin);
    let at = st.take_at();
    let own = alone.as_ref().and_then(|(p, _)| p.fix.first().copied());
    let (st2, body2) = (st.clone(), body.clone());
    st.spawn(async move {
        let r = engine::bg(move || Manifest::load().map(|m| {
            let tests = std::thread::spawn(crate::pages::ttests::fitting);
            let fits = detect(&m);
            // (a symptom's name leads to the area that has its checks)
            let area = |a: &str| if m.tool(a).is_some() { None } else { Symptoms::load().ok()?.at(a).map(|s| s.thing.clone()) };
            let at = at.map(|a| area(&a).unwrap_or(a));
            let own = own.and_then(area);
            (m, (fits, tests.join().unwrap_or_default()), at, own)
        })).await;
        body2.remove(&spin);
        let (m, (fits, tt_fits), at, own) = match r {
            Ok(x) => x,
            Err(e) => {
                body2.add_css_class("pg");
                body2.append(&widgets::notice(engine::Level::Fail, tr("ts.load_failed"), &e));
                return;
            }
        };
        fill(&st2, &body2, Rc::new(m), (fits, tt_fits), at, alone.map(|(p, top)| (p, top, own.unwrap_or_default())));
    });
    body.upcast()
}

/// One area: its icon, its name, what is wrong with it.
fn door(icon: &str, name: &str, says: &str) -> Door {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.append(&gtk::Image::from_icon_name(icon));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.add_css_class("app-words");
    v.set_hexpand(true);
    v.set_valign(gtk::Align::Center);
    v.append(&short(name, "need-title"));
    let sub = label(says, &["need-sub"]);
    sub.set_lines(2);
    sub.set_tooltip_text(Some(says));
    sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
    v.append(&sub);
    b.append(&v);
    let button = gtk::Button::builder().child(&b).build();
    for c in ["ledge", "door", "area"] {
        button.add_css_class(c);
    }
    button.update_property(&[gtk::accessible::Property::Label(&format!("{name}, {says}"))]);
    Door { button, sub, says: says.to_string() }
}

fn fill(st: &Rc<Studio>, body: &gtk::Box, m: Rc<Manifest>, (fits, tt_fits): (Vec<bool>, BTreeSet<&'static str>), at: Option<String>, alone: Option<(&'static crate::order::Part, gtk::Box, String)>) {
    let mut groups: Vec<(String, Vec<usize>)> = vec![];
    for g in &m.group {
        let ids: Vec<usize> = m.tool.iter().enumerate().filter(|(i, t)| t.group == g.id && fits[*i]).map(|(i, _)| i).collect();
        if !ids.is_empty() {
            groups.push((g.id.clone(), ids));
        }
    }
    // the question and its answers
    let all = Areas::new(GAP, plan);
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.append(&super::title(tr("ts.ask"), tr("ts.sub")));
    let shelf = Shelf::new(19.0, 14.5);
    shelf.update_property(&[gtk::accessible::Property::Label(tr("ts.grid"))]);
    let doors: Vec<Door> = groups.iter().filter_map(|(gid, _)| m.group.iter().find(|g| &g.id == gid)).map(|g| door(&g.icon, &lt(&g.name), &lt(&g.desc))).collect();
    for d in &doors {
        shelf.put(&d.button);
    }
    c.append(&shelf);
    all.put("c", &c);
    let found = room();
    found.add_css_class("found-room");
    found.set_valign(gtk::Align::Start);
    all.put("r", &found);

    // one area
    let area = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let back = widgets::up_button();
    area.append(&back);
    let head = super::title("", "");
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let area_title = label("", &["shelf-title"]);
    area_title.set_accessible_role(gtk::AccessibleRole::Heading);
    let area_sub = label("", &["shelf-sub"]);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    words.append(&area_title);
    words.append(&area_sub);
    line.append(&words);
    let check_area = gtk::Button::with_label(tr("ts.check_area"));
    check_area.add_css_class("ledge");
    check_area.set_valign(gtk::Align::Center);
    check_area.set_tooltip_text(Some(tr("ts.check_area_d")));
    line.append(&check_area);
    widgets::clear(&head);
    head.append(&line);
    area.append(&head);
    let own = alone.as_ref().map(|(_, _, own)| groups.iter().position(|(g, _)| g == own));
    if let Some((p, top, _)) = &alone {
        back.set_visible(false);
        area.append(top);
        if own == Some(None) {
            // (nothing to repair on this PC: no Bluetooth, no printing)
            area_title.set_label(tr(p.name));
            area_sub.set_label(p.said());
            check_area.set_visible(false);
            let s = super::scrolls(&area);
            s.set_vexpand(true);
            body.append(&s);
            return;
        }
        // (what checks them all stands with them, not beside the page's name)
        let l = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        l.add_css_class("wrong-line");
        let h = heading(tr("or.wrong"));
        h.set_hexpand(true);
        h.set_valign(gtk::Align::Center);
        l.append(&h);
        line.remove(&check_area);
        l.append(&check_area);
        area.append(&l);
    }
    let list_box = Cols::new();
    list_box.set_vexpand(true);
    area.append(&list_box);

    let both = gtk::Stack::new();
    both.set_hhomogeneous(false);
    both.set_vhomogeneous(false);
    both.set_vexpand(true);
    both.add_named(&super::scrolls(&all), Some("all"));
    let area_page = super::scrolls(&area);
    both.add_named(&area_page, Some("area"));
    body.append(&both);
    let Ok(area_scroll) = area_page.downcast::<gtk::ScrolledWindow>() else { return };

    let ui = Rc::new(Ui {
        m,
        groups,
        doors,
        both,
        found,
        area_title,
        area_sub,
        list_box,
        area_scroll,
        check_area,
        whole: Cell::new(0),
        checked: Cell::new(false),
        open: Cell::new(None),
        state: RefCell::new(HashMap::new()),
        cards: RefCell::new(HashMap::new()),
        tt_fits,
        tests: RefCell::new(None),
        alone: alone.as_ref().map(|(p, ..)| *p),
    });
    for (i, d) in ui.doors.iter().enumerate() {
        let (w, u) = (Rc::downgrade(st), Rc::downgrade(&ui));
        d.button.connect_clicked(move |_| {
            if let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) {
                open(&st, &u, Some(i));
            }
        });
    }
    let (w, u) = (Rc::downgrade(st), Rc::downgrade(&ui));
    back.connect_clicked(move |_| {
        if let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) {
            open(&st, &u, None);
        }
    });
    let (w, u) = (Rc::downgrade(st), Rc::downgrade(&ui));
    ui.check_area.connect_clicked(move |_| {
        let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) else { return };
        let Some((_, ids)) = u.open.get().and_then(|i| u.groups.get(i)) else { return };
        let ids: Vec<String> = ids.iter().map(|i| u.m.tool[*i].id.clone()).collect();
        for id in ids {
            run_check(&st, &u, &id);
        }
    });
    // screenshots and tests: ANDALUS_CENTER_OPEN=<area> opens it, ANDALUS_CENTER_TS_RUN=<tools|all>
    // runs those checks, ANDALUS_CENTER_TS_CONFIRM=<tool>/<action> then asks that fix's question
    // (an area, or a tool: its area opens and the tool's check runs)
    let first = own.flatten().or_else(|| at.as_ref().and_then(|w| ui.groups.iter().position(|(g, ids)| g == w || ids.iter().any(|i| ui.m.tool[*i].id == *w))));
    // (a link led straight to an area: the way back is the one to where it was)
    let linked = first.is_some() && st.came_by_link();
    if linked {
        back.set_visible(false);
    }
    show_found(st, &ui);
    open(st, &ui, first);
    if alone.is_some() {
        st.keep(ui);
        return;
    }
    if let Some(w) = at.filter(|w| ui.m.tool(w).is_some()) {
        run_check(st, &ui, &w);
    }
    match std::env::var("ANDALUS_CENTER_TS_RUN") {
        Ok(v) if v == "all" => check_all(st, &ui),
        Ok(v) => {
            let ids: Vec<String> = every(&ui).into_iter().filter(|id| v.split(',').any(|x| x == id)).collect();
            for id in ids {
                run_check(st, &ui, &id);
            }
        }
        Err(_) => {}
    }
    // Esc leaves an area before it leaves the page
    let u = Rc::downgrade(&ui);
    let w = Rc::downgrade(st);
    st.on_up(move || {
        let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) else { return false };
        let inside = u.open.get().is_some() && !linked;
        if inside {
            open(&st, &u, None);
        }
        inside
    });
    st.keep(ui);
}

/// The tools shown on this PC.
fn every(ui: &Ui) -> Vec<String> {
    ui.groups.iter().flat_map(|(_, ids)| ids.iter().map(|i| ui.m.tool[*i].id.clone())).collect()
}

fn check_all(st: &Rc<Studio>, ui: &Rc<Ui>) {
    // (what asks a server is for whoever presses it)
    let all: Vec<String> = every(ui).into_iter().filter(|id| ui.m.tool(id).is_some_and(|t| !t.net)).collect();
    ui.whole.set(all.len());
    ui.checked.set(true);
    for id in all {
        run_check(st, ui, &id);
    }
}

fn open(st: &Rc<Studio>, ui: &Rc<Ui>, g: Option<usize>) {
    let was = ui.open.replace(g);
    // the tests of the area that was open stop here
    if let Some(t) = ui.tests.take() {
        t.stop_all();
    }
    ui.list_box.clear();
    ui.cards.borrow_mut().clear();
    ui.both.set_visible_child_name(if g.is_some() { "area" } else { "all" });
    if let Some(i) = g {
        let (gid, ids) = &ui.groups[i];
        if let Some(gr) = ui.m.group.iter().find(|x| &x.id == gid) {
            let own = ui.alone;
            ui.area_title.set_label(&own.map_or_else(|| lt(&gr.name), |p| tr(p.name).into()));
            ui.area_sub.set_label(&own.map_or_else(|| lt(&gr.desc), |p| p.said().into()));
        }
        for &ti in ids {
            let t = &ui.m.tool[ti];
            let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
            ui.list_box.append(&card);
            ui.cards.borrow_mut().insert(t.id.clone(), card);
            render(st, ui, &t.id);
        }
        // after the checks: the tests of this area
        if let Some((w, t)) = crate::pages::ttests::card(st, gid, &ui.tt_fits) {
            ui.list_box.append(&w);
            ui.tests.replace(Some(t));
        }
        ui.area_scroll.vadjustment().set_value(0.0);
        if ui.alone.is_none() {
            ui.check_area.grab_focus();
        }
    } else if let Some(d) = was.and_then(|w| ui.doors.get(w)) {
        d.button.grab_focus();
    }
}

/// The room of the check: what it does, how far it is, or what it found.
fn show_found(st: &Rc<Studio>, ui: &Rc<Ui>) {
    let r = &ui.found;
    widgets::clear(r);
    let state = ui.state.borrow();
    let tools: Vec<&Tool> = ui.groups.iter().flat_map(|(_, ids)| ids.iter().map(|i| &ui.m.tool[*i])).collect();
    let checked: Vec<(&Tool, &Report)> = tools.iter().filter_map(|t| state.get(&t.id).and_then(|s| s.check.as_ref()).map(|c| (*t, c))).collect();
    let left = tools.iter().filter(|t| state.get(&t.id).is_some_and(|s| s.running.is_some())).count();
    if ui.checked.get() && ui.whole.get() > 0 && left > 0 {
        // while it runs: the water rises
        let all = ui.whole.get().max(1);
        let done = all.saturating_sub(left);
        r.append(&heading(tr("ts.checking_all")));
        r.append(&label(&trf("ts.so_far", &[&done, &all]), &["basket-sub"]));
        let b = Basin::new(tr("ts.checking_all"));
        b.add_css_class("so-far");
        b.set(Some(done as f64 / all as f64));
        r.append(&b);
        // (a new basin for every tool that is through: the water goes on moving)
        b.swell().run(&b, true, true);
        return;
    }
    let button = |text: &str, main: bool| {
        let b = gtk::Button::with_label(text);
        b.add_css_class(if main { "basket-go" } else { "ledge" });
        b.add_css_class("room-end");
        let (w, u) = (Rc::downgrade(st), Rc::downgrade(ui));
        b.connect_clicked(move |_| {
            if let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) {
                check_all(&st, &u);
            }
        });
        b
    };
    if !ui.checked.get() {
        r.append(&heading(tr("ts.not_sure")));
        r.append(&label(tr("ts.check_all_d"), &["basket-sub"]));
        r.append(&button(tr("ts.check_all"), true));
        r.append(&super::settings::way(st, "page", tr("rep.make_one"), |st| st.go("report")));
        return;
    }
    // what was found, worst first
    let mut wrong: Vec<(&Tool, &trouble::Status)> = checked.iter().filter_map(|(t, c)| c.statuses.iter().filter(|s| s.level >= TLevel::Warn).max_by_key(|s| s.level).map(|s| (*t, s))).collect();
    wrong.sort_by_key(|(_, s)| std::cmp::Reverse(s.level));
    let n = wrong.len();
    r.append(&heading(&if n == 0 { tr("ts.all_fine").to_string() } else { trn("ts.n_attention", n, &[]) }));
    r.append(&label(&trf("ts.of_checks", &[&checked.len()]), &["basket-sub"]));
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for (t, s) in wrong {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let i = widgets::level_icon(level(s.level));
        i.set_valign(gtk::Align::Center);
        b.append(&i);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        v.append(&short(&lt(&t.name), "need-title"));
        let what = label(&msg(&ui.m, &s.key, &s.args), &["need-sub"]);
        what.set_lines(2);
        what.set_tooltip_text(Some(&what.label()));
        what.set_ellipsize(gtk::pango::EllipsizeMode::End);
        v.append(&what);
        b.append(&v);
        b.append(&Glyph::new("chev", 16));
        let row = gtk::Button::builder().child(&b).build();
        row.add_css_class("way-row");
        row.add_css_class("way-in");
        let (w, u, g, id) = (Rc::downgrade(st), Rc::downgrade(ui), t.group.clone(), t.id.clone());
        row.connect_clicked(move |_| {
            let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) else { return };
            let Some(i) = u.groups.iter().position(|(x, _)| *x == g) else { return };
            open(&st, &u, Some(i));
            let card = u.cards.borrow().get(&id).cloned();
            if let Some(c) = card {
                crate::shelf::show(&c);
            }
        });
        list.append(&row);
    }
    // a long list scrolls in its room
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&list).build();
    sc.set_min_content_height(crate::theme::rem(if n == 0 { 0.0 } else { 4.0 * n.min(4) as f64 }));
    r.append(&sc);
    r.append(&button(tr("ts.check_again"), false));
    r.append(&super::settings::way(st, "page", tr("rep.make_one"), |st| st.go("report")));
}

/// The areas say what to look at in them once they were checked.
fn update(st: &Rc<Studio>, ui: &Rc<Ui>) {
    {
        let state = ui.state.borrow();
        for ((_, ids), door) in ui.groups.iter().zip(&ui.doors) {
            let checked: Vec<&Report> = ids.iter().filter_map(|t| state.get(&ui.m.tool[*t].id).and_then(|s| s.check.as_ref())).collect();
            let n: usize = checked.iter().map(|r| r.statuses.iter().filter(|s| s.level >= TLevel::Warn).count()).sum();
            // (only when all of it was checked is it fine)
            let text = match (n, checked.len() == ids.len()) {
                (0, false) => door.says.clone(),
                (0, true) => tr("ts.all_fine").to_string(),
                _ => trn("ts.n_attention", n, &[]),
            };
            door.sub.set_label(&text);
            door.sub.set_tooltip_text(Some(&text));
            if n > 0 { door.button.add_css_class("needs") } else { door.button.remove_css_class("needs") }
        }
        let busy = state.values().any(|s| s.running.is_some());
        ui.check_area.set_sensitive(!busy);
        ui.check_area.set_label(if busy { tr("ts.checking_all") } else { tr("ts.check_area") });
    }
    show_found(st, ui);
}

fn run_check(st: &Rc<Studio>, ui: &Rc<Ui>, id: &str) {
    {
        let mut s = ui.state.borrow_mut();
        let e = s.entry(id.to_string()).or_default();
        if e.running.is_some() {
            return;
        }
        e.running = Some("check".into());
    }
    render(st, ui, id);
    update(st, ui);
    let (st2, u, id2) = (st.clone(), Rc::downgrade(ui), id.to_string());
    st.spawn(async move {
        let i3 = id2.clone();
        let r = engine::bg(move || run_user(&i3, "check")).await;
        let Some(ui) = u.upgrade() else { return };
        {
            let mut s = ui.state.borrow_mut();
            let e = s.entry(id2.clone()).or_default();
            e.running = None;
            e.check = Some(match r {
                Ok((_, rep)) => rep,
                Err(e) => Report { raw: vec![e], statuses: vec![trouble::Status { level: TLevel::Warn, key: NOT_CHECKED.into(), args: vec![] }], ..Default::default() },
            });
        }
        render(&st2, &ui, &id2);
        update(&st2, &ui);
        // a confirmation to look at (screenshots)
        if let Ok(v) = std::env::var("ANDALUS_CENTER_TS_CONFIRM") {
            if let Some((t, a)) = v.split_once('/') {
                if t == id2 {
                    ask(&st2, &ui, &id2, a);
                }
            }
        }
    });
}

/// The fixes to show: the tool's actions, those marked `on_offer` only when the check offered them.
fn fixes<'a>(t: &'a Tool, check: Option<&Report>) -> Vec<&'a trouble::Action> {
    t.action.iter().filter(|a| !a.on_offer || check.is_some_and(|c| c.offers.contains(&a.id))).collect()
}

fn render(st: &Rc<Studio>, ui: &Rc<Ui>, id: &str) {
    let Some(card) = ui.cards.borrow().get(id).cloned() else { return };
    let Some(t) = ui.m.tool(id) else { return };
    widgets::clear(&card);
    let state = ui.state.borrow();
    let s = state.get(id);
    let running = s.and_then(|s| s.running.clone());
    let check = s.and_then(|s| s.check.as_ref());
    let list = widgets::boxed_list();
    list.add_css_class("ts-card");

    // the tool: picture, name, one line, Check
    let head = widgets::action_row(&lt(&t.name), &lt(&t.desc));
    head.add_css_class("ts-head");
    head.add_prefix(&crate::changes::sym_bubble(&t.icon));
    if let Some(c) = check {
        if running.is_none() {
            let w = c.worst();
            let pill = widgets::status(level_word(w), level(w));
            head.add_suffix(&pill);
        }
    }
    if running.is_some() {
        let sp = adw::Spinner::new();
        sp.set_size_request(20, 20);
        sp.set_valign(gtk::Align::Center);
        head.add_suffix(&sp);
        let l = label(if running.as_deref() == Some("check") { tr("ts.checking") } else { tr("ts.working") }, &["dim-label"]);
        l.set_valign(gtk::Align::Center);
        l.set_wrap(false);
        head.add_suffix(&l);
    } else {
        let b = gtk::Button::with_label(if check.is_some() { tr("ts.check_again") } else { tr("ts.check") });
        b.add_css_class("ledge");
        b.set_valign(gtk::Align::Center);
        let (w, u, id2) = (Rc::downgrade(st), Rc::downgrade(ui), id.to_string());
        b.connect_clicked(move |_| {
            if let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) {
                run_check(&st, &u, &id2);
            }
        });
        head.add_suffix(&b);
        head.set_activatable_widget(Some(&b));
    }
    list.append(&head);
    // (this tool repairs what sleep broke; speed, size and scale are set on their own page)
    if id == "display" {
        let r = widgets::action_row(tr("scr.from_fixes"), "");
        r.add_suffix(&crate::glyph::Glyph::new("chev", 16));
        r.set_activatable(true);
        let w = Rc::downgrade(st);
        r.connect_activated(move |_| {
            if let Some(st) = w.upgrade() {
                st.go_at("devices", Some("screens".into()));
            }
        });
        list.append(&r);
    }

    // the last fix, in words
    if let Some(f) = s.and_then(|s| s.fixed.as_ref()) {
        let (lv, text) = match (&f.error, f.nothing) {
            (Some(e), _) => (engine::Level::Fail, e.clone()),
            (None, true) => (engine::Level::Info, tr("ts.nothing_to_do").to_string()),
            (None, false) => {
                let done: Vec<String> = f.report.statuses.iter().map(|x| msg(&ui.m, &x.key, &x.args)).collect();
                (if f.report.worst() >= TLevel::Warn { level(f.report.worst()) } else { engine::Level::Ok }, if done.is_empty() { tr("ts.fixed").to_string() } else { done.join("\n") })
            }
        };
        let an = t.action(&f.action).map(|a| lt(&a.name)).unwrap_or_default();
        let r = widgets::action_row(&an, &text);
        r.add_css_class("ts-fixed");
        r.add_prefix(&widgets::level_icon(lv));
        r.set_subtitle_lines(6);
        list.append(&r);
    }

    if let Some(c) = check {
        if c.statuses.is_empty() && c.facts.is_empty() {
            let r = widgets::action_row(tr("ts.nothing_found"), "");
            r.add_prefix(&widgets::level_icon(engine::Level::Ok));
            list.append(&r);
        }
        // the findings, worst first
        let mut sts = c.statuses.clone();
        sts.sort_by_key(|x| std::cmp::Reverse(x.level));
        for x in &sts {
            let text = msg(&ui.m, &x.key, &x.args);
            if is_arabic() && !x.args.is_empty() {
                // a finding with names or paths in it: they are labels of their own, so a
                // wrapped Arabic line never cuts one in two (widgets::rich)
                let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                b.add_css_class("ts-finding-box");
                let i = widgets::level_icon(level(x.level));
                i.set_valign(gtk::Align::Center);
                b.append(&i);
                b.append(&widgets::rich(&text, &["ts-finding-text"]));
                let r = gtk::ListBoxRow::new();
                r.set_activatable(false);
                r.add_css_class("ts-finding");
                r.set_child(Some(&b));
                list.append(&r);
                continue;
            }
            let r = widgets::action_row(&text, "");
            r.set_title_lines(4);
            r.add_css_class("ts-finding");
            r.add_prefix(&widgets::level_icon(level(x.level)));
            list.append(&r);
        }
        // the facts as small chips: "Driver  btusb"
        if !c.facts.is_empty() {
            let wb = adw::WrapBox::new();
            wb.set_child_spacing(6);
            wb.set_line_spacing(6);
            wb.add_css_class("ts-facts");
            for (k, v) in &c.facts {
                let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                b.add_css_class("ts-fact");
                b.append(&label(&msg(&ui.m, k, &[]), &["ts-fact-key"]));
                // a left-to-right label of its own: an isolate in a cut-short label loses its order
                let vl = widgets::tech(v, &["ts-fact-value"]);
                vl.set_wrap(false);
                vl.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                vl.set_max_width_chars(40);
                vl.set_tooltip_text(Some(v));
                b.append(&vl);
                wb.append(&b);
            }
            let row = gtk::ListBoxRow::new();
            row.set_activatable(false);
            row.set_child(Some(&wb));
            list.append(&row);
        }
        // the fixes that fit what was found
        for a in fixes(t, Some(c)) {
            list.append(&fix_row(st, ui, id, a, running.is_none()));
        }
        // the raw output
        let raw: Vec<&String> = s.and_then(|s| s.fixed.as_ref()).map(|f| f.report.raw.iter().collect::<Vec<_>>()).unwrap_or_default().into_iter().chain(c.raw.iter()).collect();
        if !raw.is_empty() {
            let ex = adw::ExpanderRow::new();
            ex.set_title(tr("ts.details"));
            ex.set_subtitle(tr("ts.details_d"));
            ex.add_css_class("ts-details");
            // screenshots: ANDALUS_CENTER_DETAILS=<tool id> opens its Details
            if std::env::var("ANDALUS_CENTER_DETAILS").is_ok_and(|v| v == id) {
                ex.set_expanded(true);
            }
            // the last lines only: a long log would make the page heavy
            let start = raw.len().saturating_sub(300);
            let text: String = raw[start..].iter().map(|l| l.as_str()).collect::<Vec<_>>().join("\n");
            let l = label(&text, &["mono", "ts-raw"]);
            l.set_selectable(true);
            l.set_wrap(true);
            l.set_wrap_mode(gtk::pango::WrapMode::Char);
            l.set_direction(gtk::TextDirection::Ltr);
            l.set_xalign(0.0);
            l.set_margin_top(10);
            l.set_margin_bottom(10);
            l.set_margin_start(14);
            l.set_margin_end(14);
            let row = gtk::ListBoxRow::new();
            row.set_activatable(false);
            row.set_child(Some(&l));
            ex.add_row(&row);
            list.append(&ex);
        }
    } else if running.is_none() {
        // not checked yet: the fixes that are always there, so a known problem is one click
        for a in fixes(t, None) {
            list.append(&fix_row(st, ui, id, a, true));
        }
    }
    card.append(&list);
}

/// A fix: its name and one line, a lock when it asks for the password, one Run button. The
/// buttons look alike (a column of red buttons reads as danger before anything happened); the
/// question before a fix that removes something is where red belongs.
fn fix_row(st: &Rc<Studio>, ui: &Rc<Ui>, id: &str, a: &trouble::Action, sensitive: bool) -> adw::ActionRow {
    let r = widgets::action_row(&lt(&a.name), &lt(&a.desc));
    r.add_css_class("ts-fix");
    r.add_prefix(&widgets::sym(if a.root { "studio-system-lock-screen-symbolic" } else { "studio-tools-symbolic" }));
    if a.root {
        r.set_tooltip_text(Some(tr("ts.admin")));
    }
    let b = gtk::Button::with_label(tr("ts.run"));
    b.set_valign(gtk::Align::Center);
    b.add_css_class("ledge");
    b.add_css_class("ts-run");
    b.update_property(&[gtk::accessible::Property::Label(&lt(&a.name))]);
    b.set_sensitive(sensitive);
    let (w, u, id2, aid) = (Rc::downgrade(st), Rc::downgrade(ui), id.to_string(), a.id.clone());
    b.connect_clicked(move |_| {
        if let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) {
            ask(&st, &u, &id2, &aid);
        }
    });
    r.add_suffix(&b);
    r.set_activatable_widget(Some(&b));
    r
}

/// Before a fix: a question when it removes something, installs packages or has its own
/// confirmation text; the items (paths, packages) listed, packages to remove each with a tick.
fn ask(st: &Rc<Studio>, ui: &Rc<Ui>, id: &str, action: &str) {
    let Some(t) = ui.m.tool(id) else { return };
    let Some(a) = t.action(action) else { return };
    let items: Vec<trouble::Item> = ui.state.borrow().get(id).and_then(|s| s.check.as_ref()).map(|c| c.items_for(action).into_iter().cloned().collect()).unwrap_or_default();
    let needs_items = a.kind != Kind::Script;
    if needs_items && items.is_empty() {
        // nothing listed (not checked yet): check first
        run_check(st, ui, id);
        return;
    }
    if a.confirm.is_none() && !a.destructive && a.kind == Kind::Script {
        run_fix(st, ui, id, action, vec![]);
        return;
    }
    let (w, u, id2, aid) = (Rc::downgrade(st), Rc::downgrade(ui), id.to_string(), action.to_string());
    question(st, a, items, move |picked| {
        if let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) {
            run_fix(&st, &u, &id2, &aid, picked);
        }
    });
}

/// The question itself; `yes` gets the items that were left ticked. (Also for a page that has such a
/// fix as a row of its own.)
pub(super) fn question(st: &Rc<Studio>, a: &trouble::Action, items: Vec<trouble::Item>, yes: impl Fn(Vec<String>) + 'static) {
    let needs_items = a.kind != Kind::Script;
    let mut body = a.confirm.as_ref().map(lt).unwrap_or_default();
    if a.kind == Kind::InstallPackages {
        body.push_str(&format!("\n\n{}", tr("ts.install_note")));
    }
    if a.root {
        body.push_str(&format!("\n\n{}", tr("ts.pw_note")));
    }
    let d = adw::AlertDialog::new(Some(&lt(&a.name)), Some(&body));
    let chosen: Rc<RefCell<BTreeSet<String>>> = Rc::new(RefCell::new(items.iter().map(|i| i.text.clone()).collect()));
    if !items.is_empty() {
        let lb = widgets::boxed_list();
        for it in &items {
            let r = widgets::action_row(&widgets::ltr(&it.text), &it.detail);
            r.set_title_lines(2);
            if a.kind == Kind::RemovePackages {
                // every package can be kept
                let cb = gtk::CheckButton::new();
                cb.set_active(true);
                cb.set_valign(gtk::Align::Center);
                let (c, name) = (chosen.clone(), it.text.clone());
                cb.connect_toggled(move |b| {
                    if b.is_active() {
                        c.borrow_mut().insert(name.clone());
                    } else {
                        c.borrow_mut().remove(&name);
                    }
                });
                r.add_prefix(&cb);
                r.set_activatable_widget(Some(&cb));
            }
            lb.append(&r);
        }
        let sw = gtk::ScrolledWindow::new();
        sw.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        sw.set_propagate_natural_height(true);
        sw.set_max_content_height(260);
        sw.set_child(Some(&lb));
        d.set_extra_child(Some(&sw));
    }
    d.add_response("cancel", tr("common.cancel"));
    let go = if a.destructive { tr("ts.confirm_remove") } else { tr("ts.confirm_go") };
    d.add_response("go", go);
    d.set_response_appearance("go", if a.destructive { adw::ResponseAppearance::Destructive } else { adw::ResponseAppearance::Suggested });
    d.set_default_response(Some("cancel"));
    d.set_close_response("cancel");
    let w = Rc::downgrade(st);
    d.connect_response(None, move |_, resp| {
        if resp != "go" {
            return;
        }
        let Some(st) = w.upgrade() else { return };
        let picked: Vec<String> = chosen.borrow().iter().cloned().collect();
        if needs_items && picked.is_empty() {
            st.toast(tr("ts.confirm_none"));
            return;
        }
        yes(picked);
    });
    d.present(Some(&st.host));
}

/// What a fix did: (report, error in words, nothing to do).
pub(super) type FixOut = (Report, Option<String>, bool);

fn root_job(ops: Vec<RootOp>) -> FixOut {
    if !andalus_core::apply::helper_available() {
        return (Report::default(), Some(tr("ts.no_helper").to_string()), false);
    }
    let run = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).to_string();
    let job = Job { run, ops };
    let mut text = String::new();
    let (mut failed, mut skipped, mut total) = (vec![], 0, 0);
    let r = andalus_core::apply::run_root(&job, |e| match e {
        Event::Log { line, .. } => {
            text.push_str(line);
            text.push('\n');
        }
        Event::Done { ok, skipped: sk, error, .. } => {
            total += 1;
            if *sk {
                skipped += 1;
            }
            if !ok {
                failed.push(error.clone().unwrap_or_default());
            }
        }
        _ => {}
    });
    let mut rep = trouble::parse(&text);
    match r {
        Err(e) if e.contains("cancelled") => (rep, Some(tr("ts.cancelled").to_string()), false),
        Err(e) => {
            rep.raw.push(e);
            (rep, Some(tr("ts.failed").to_string()), false)
        }
        Ok(_) if !failed.is_empty() => {
            rep.raw.extend(failed);
            // the script's own words when it said what failed
            let said = rep.statuses.iter().any(|s| s.level == TLevel::Fail);
            (rep, if said { None } else { Some(tr("ts.failed").to_string()) }, false)
        }
        Ok(_) => (rep, None, total > 0 && skipped == total),
    }
}

/// Run a fix, off the window's thread; `items`: the packages it is about.
pub(super) fn perform(tool: String, a: &trouble::Action, items: Vec<String>) -> FixOut {
    let action = a.id.clone();
    match (a.kind, a.root) {
        _ if fake().is_some() => match fake().map(|d| fake_run(&d, &tool, &action)) {
            Some(Ok((_, rep))) => (rep, None, false),
            _ => (Report::default(), None, true),
        },
        (Kind::Script, false) => match run_user(&tool, &action) {
            Ok((0, rep)) => (rep, None, false),
            Ok((3, rep)) => (rep, None, true),
            Ok((_, rep)) => {
                let said = rep.statuses.iter().any(|s| s.level == TLevel::Fail);
                (rep, if said { None } else { Some(tr("ts.failed").to_string()) }, false)
            }
            Err(e) => (Report { raw: vec![e.clone()], ..Default::default() }, Some(e), false),
        },
        (Kind::Script, true) => root_job(vec![RootOp::Troubleshoot { tool, action }]),
        // a full update first: installing from a stale package list is a partial upgrade
        (Kind::InstallPackages, _) => root_job(vec![RootOp::Upgrade, RootOp::Install { packages: items }]),
        (Kind::RemovePackages, _) => root_job(vec![RootOp::Remove { packages: items }]),
    }
}

fn run_fix(st: &Rc<Studio>, ui: &Rc<Ui>, id: &str, action: &str, items: Vec<String>) {
    let Some(a) = ui.m.tool(id).and_then(|t| t.action(action)).cloned() else { return };
    {
        let mut s = ui.state.borrow_mut();
        let e = s.entry(id.to_string()).or_default();
        if e.running.is_some() {
            return;
        }
        e.running = Some(action.to_string());
    }
    render(st, ui, id);
    update(st, ui);
    let (st2, u, id2, aid) = (st.clone(), Rc::downgrade(ui), id.to_string(), action.to_string());
    st.spawn(async move {
        let i3 = id2.clone();
        let out: FixOut = engine::bg(move || perform(i3, &a, items)).await;
        let Some(ui) = u.upgrade() else { return };
        {
            let mut s = ui.state.borrow_mut();
            let e = s.entry(id2.clone()).or_default();
            e.running = None;
            e.fixed = Some(Fixed { action: aid, report: out.0, error: out.1, nothing: out.2 });
        }
        // look again: the card shows what the fix changed
        run_check(&st2, &ui, &id2);
    });
}
