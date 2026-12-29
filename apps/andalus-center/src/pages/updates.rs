//! Updates: is there something new, what will it change, does it ask anything of me, must I
//! restart? One answer in the court over the groups and the news; in the room what the last update
//! left behind. Opened from Home and "All checks".
//!
//! The network is used only by the button Check (`andalus_core::updates::check`, which asks with a
//! private copy of the package lists); all else is read from what that left in our cache folder.
//! Update… opens the person's terminal: nothing is installed from here.
use super::{dashboard, dashinfo, home};
use crate::engine::{self, Level};
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::news::{From, Item};
use andalus_core::times;
use andalus_core::updates::{self, After, Beside, Changed, Env, Kind, Need, Pending, Restart, Said, Source, Update, Waiting};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// so many packages of a group are shown by name
const SHOWN: usize = 40;
/// so many news
const NEWS: usize = 6;

thread_local! {
    /// a check that runs: it goes on when the page is left
    static RUN: RefCell<Option<Arc<Run>>> = const { RefCell::new(None) };
    /// the page that is open, told when a check ends
    static OPEN: RefCell<Weak<Page>> = const { RefCell::new(Weak::new()) };
}

#[derive(Default)]
struct Run {
    stop: AtomicBool,
    /// its programs have ended
    ended: AtomicBool,
}

/// The app closes: a check ends with it, and leaves no program behind.
pub fn close() {
    let Some(run) = RUN.with(|r| r.take()) else { return };
    run.stop.store(true, Ordering::Relaxed);
    for _ in 0..100 {
        if run.ended.load(Ordering::Acquire) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

struct Page {
    st: Weak<Studio>,
    title: gtk::Label,
    todo: gtk::Label,
    when: gtk::Label,
    check: gtk::Button,
    /// "check" or "stop"
    word: gtk::Stack,
    go: gtk::Button,
    list: gtk::Box,
    room: gtk::Box,
    pending: RefCell<Pending>,
    after: RefCell<Option<After>>,
    /// what the page was last filled from: it is filled anew only when that changed
    seen: Cell<u64>,
    active: RefCell<Option<glib::SignalHandlerId>>,
}

impl Drop for Page {
    fn drop(&mut self) {
        if let (Some(st), Some(id)) = (self.st.upgrade(), self.active.take()) {
            st.win.disconnect(id);
        }
    }
}

/// What is waiting, from what is known without asking anybody. (Reads files: off the UI thread.)
pub fn known() -> Pending {
    static LAST: std::sync::Mutex<Option<(u64, Pending)>> = std::sync::Mutex::new(None);
    if made_up() {
        return sample().0;
    }
    let env = Env::here();
    let now = updates::mark(&env);
    // (two pages asking at once: the second waits for the first's answer)
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    match last.as_ref().filter(|(m, _)| *m == now) {
        Some((_, p)) => p.clone(),
        None => {
            let p = updates::pending(&env);
            *last = Some((now, p.clone()));
            p
        }
    }
}

/// Sample data for pictures (a made-up PC of its own is asked like a real one).
fn made_up() -> bool {
    dashinfo::fake() && std::env::var_os("ANDALUS_UPDATES_ROOT").is_none()
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    dashboard::load_css();
    let head = super::title(tr("upd.reading"), "");
    let (page, c, room) = super::court_and_room(&head);
    let Some(title) = head.first_child().and_downcast::<gtk::Label>() else { return page.upcast() };
    // the two lines under the answer and the buttons keep their place, whatever they say
    let say = gtk::Box::new(gtk::Orientation::Vertical, 0);
    say.add_css_class("upd-say");
    let (when, todo) = (label("", &["shelf-sub"]), label("", &["shelf-sub"]));
    say.append(&when);
    say.append(&todo);
    head.append(&say);
    let word = gtk::Stack::new();
    word.add_named(&gtk::Label::new(Some(tr("upd.check"))), Some("check"));
    word.add_named(&gtk::Label::new(Some(tr("upd.stop"))), Some("stop"));
    let check = gtk::Button::builder().child(&word).build();
    let go = gtk::Button::with_label(tr("upd.go"));
    go.set_tooltip_text(Some(tr("upd.go_d")));
    let acts = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    acts.set_homogeneous(true);
    acts.set_halign(gtk::Align::Start);
    acts.add_css_class("upd-acts");
    for b in [&check, &go] {
        b.add_css_class("ledge");
        acts.append(b);
    }
    c.append(&acts);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.append(&list);
    page.put("r", &room);

    let p = Rc::new(Page {
        st: Rc::downgrade(st),
        title,
        todo,
        when,
        check,
        word,
        go,
        list,
        room,
        pending: RefCell::default(),
        after: RefCell::default(),
        seen: Cell::new(0),
        active: RefCell::default(),
    });
    let w = Rc::downgrade(&p);
    p.check.connect_clicked(move |_| {
        if let Some(p) = w.upgrade() {
            p.press();
        }
    });
    let w = Rc::downgrade(&p);
    p.go.connect_clicked(move |_| {
        if let Some(p) = w.upgrade() {
            p.update();
        }
    });
    // back from the terminal: what was installed there is not waiting any more
    let w = Rc::downgrade(&p);
    p.active.replace(Some(st.win.connect_is_active_notify(move |win| {
        if let Some(p) = w.upgrade().filter(|_| win.is_active()) {
            p.read();
        }
    })));
    OPEN.with(|o| o.replace(Rc::downgrade(&p)));
    p.say_state();
    p.read();
    match std::env::var("ANDALUS_CENTER_UPD_PRESS").as_deref() {
        Ok("files") => files_dialog(st, &sample().1.changed),
        Ok(_) => p.press(),
        Err(_) => {}
    }
    st.keep(p);
    page.upcast()
}

impl Page {
    fn asking() -> bool {
        RUN.with(|r| r.borrow().is_some())
    }

    /// Read what is known, and show it when it is new.
    fn read(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let w = Rc::downgrade(self);
        let seen = self.seen.get();
        st.spawn(async move {
            let (now, pending, after) = engine::bg(move || {
                if made_up() {
                    let (p, a) = sample();
                    return (1, (seen != 1).then_some(p), a);
                }
                let env = Env::here();
                let now = updates::mark(&env);
                std::thread::scope(|s| {
                    let a = s.spawn(|| updates::after(&env));
                    let p = (now != seen).then(known);
                    (now, p, a.join().unwrap_or_default())
                })
            })
            .await;
            let Some(p) = w.upgrade() else { return };
            if p.after.borrow().as_ref() != Some(&after) {
                p.show_after(&after);
                p.after.replace(Some(after));
            }
            if let Some(new) = pending {
                p.seen.set(now);
                p.pending.replace(new);
                p.show();
            }
        });
    }

    /// Check, or Stop while one runs.
    fn press(self: &Rc<Self>) {
        let running = RUN.with(|r| r.borrow().clone());
        if let Some(run) = running {
            run.stop.store(true, Ordering::Relaxed);
            return;
        }
        let Some(st) = self.st.upgrade() else { return };
        let run = Arc::new(Run::default());
        RUN.with(|r| r.replace(Some(run.clone())));
        self.say_state();
        st.spawn(async move {
            engine::bg(move || {
                if made_up() {
                    std::thread::sleep(std::time::Duration::from_millis(600));
                } else {
                    updates::check(&Env::here(), &run.stop);
                }
                run.ended.store(true, Ordering::Release);
            })
            .await;
            RUN.with(|r| r.replace(None));
            // (the page may have been left, and opened again)
            if let Some(p) = OPEN.with(|o| o.borrow().upgrade()) {
                p.say_state();
                p.read();
            }
        });
    }

    /// The headline, its two lines and the buttons.
    fn say_state(&self) {
        let p = self.pending.borrow();
        let (title, when, todo) = if Page::asking() {
            (tr("upd.asking").to_string(), tr("upd.asking_d").to_string(), String::new())
        } else if self.seen.get() == 0 {
            (tr("upd.reading").to_string(), String::new(), String::new())
        } else {
            answer(&p, times::now())
        };
        self.title.set_text(&title);
        for (l, t) in [(&self.when, &when), (&self.todo, &todo)] {
            l.set_text(t);
            l.set_visible(!t.is_empty());
        }
        self.word.set_visible_child_name(if Page::asking() { "stop" } else { "check" });
        self.check.update_property(&[gtk::accessible::Property::Label(tr(if Page::asking() { "upd.stop" } else { "upd.check" }))]);
        // the button for what is next: ask first, then update
        let (next, other) = if p.list.is_empty() { (&self.check, &self.go) } else { (&self.go, &self.check) };
        next.add_css_class("next");
        other.remove_css_class("next");
    }

    fn show(&self) {
        self.say_state();
        widgets::clear(&self.list);
        let Some(st) = self.st.upgrade() else { return };
        let p = self.pending.borrow();
        if p.saved.asked == 0 {
            return;
        }
        let rows = list();
        for (said, who) in unanswered(&p) {
            rows.append(&no_answer(&who, said, p.saved.lists_at));
        }
        for k in [Kind::Graphics, Kind::Kernel, Kind::Desktop, Kind::Apps, Kind::Rest] {
            let l: Vec<&Waiting> = p.list.iter().filter(|w| w.kind == k).collect();
            if !l.is_empty() {
                rows.append(&group(k, &l));
            }
        }
        if !p.held.is_empty() {
            let names: Vec<_> = p.held.iter().map(|u| ltr(&u.name)).collect();
            rows.append(&sign(widgets::action_row(&trn("upd.held", p.held.len(), &[]), &trf("upd.held_d", &[&names.join(tr("dash7.sep"))])), Level::Info));
        }
        if rows.first_child().is_some() {
            self.list.append(&rows);
        }
        let h = label(tr("upd.news"), &["upd-h"]);
        h.set_accessible_role(gtk::AccessibleRole::Heading);
        self.list.append(&h);
        let rows = list();
        let mut news: Vec<_> = p.news.iter().filter(|(i, _)| p.fresh(i)).collect();
        // the ones that concern this PC first; each newest first, as they come
        news.sort_by_key(|(i, n)| !marked(i, n));
        for (i, n) in news.into_iter().take(NEWS) {
            rows.append(&news_row(&st, i, n));
        }
        if rows.first_child().is_none() {
            let none = p.news.is_empty() && p.saved.news.values().any(|s| s.bad());
            rows.append(&sign(widgets::action_row(tr(if none { "upd.unknown" } else { "upd.news_none" }), ""), Level::Info));
        }
        self.list.append(&rows);
    }

    /// What the last update left to do.
    fn show_after(&self, a: &After) {
        let Some(st) = self.st.upgrade() else { return };
        widgets::clear(&self.room);
        self.room.append(&home::heading(tr("upd.after")));
        let names = |v: &[String]| v.iter().take(6).map(|n| ltr(&program(n))).collect::<Vec<_>>().join(tr("dash7.sep"));
        let mut none = true;
        let add = |l: Level, t: &str, d: &str| self.room.append(&know(l, t, d));
        if let Some(r) = &a.restart {
            none = false;
            let d = match r {
                Restart::KernelGone(v) => trf("upd.a_gone", &[&ltr(v)]),
                Restart::Parts(v) => trf("upd.a_parts", &[&names(v)]),
            };
            add(Level::Warn, tr("upd.a_restart"), &d);
        } else {
            // (a restart renews these too)
            if !a.desktop.is_empty() {
                none = false;
                add(Level::Warn, tr("upd.a_out"), &trf("upd.a_out_d", &[&names(&a.desktop)]));
            }
            if !a.apps.is_empty() {
                none = false;
                add(Level::Info, tr("upd.a_apps"), &names(&a.apps));
            }
        }
        if none {
            add(Level::Ok, tr("upd.a_none"), tr("upd.a_none_d"));
        }
        let closed = if a.closed > 0 { tr("upd.f_closed") } else { "" };
        if a.changed.is_empty() {
            add(if a.closed > 0 { Level::Info } else { Level::Ok }, tr("upd.f_none"), closed);
        } else {
            add(Level::Info, &trn("upd.files", a.changed.len(), &[]), &[tr("upd.f_d"), closed].join(" "));
            let b = gtk::Button::with_label(tr("upd.f_go"));
            b.add_css_class("ledge");
            b.add_css_class("upd-in-room");
            b.set_halign(gtk::Align::Start);
            let (w, v) = (self.st.clone(), a.changed.clone());
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    files_dialog(&st, &v);
                }
            });
            self.room.append(&b);
        }
        let last = a.last_update.map(|t| dashboard::ago(times::now() - t));
        self.room.append(&know(Level::Info, &format!("{}: {}", tr("upd.last"), last.as_deref().unwrap_or(tr("upd.last_na"))), tr("upd.last_d")));
        self.room.append(&link(&st, tr("upd.net"), "safety"));
    }

    fn update(&self) {
        let Some(st) = self.st.upgrade() else { return };
        let p = self.pending.borrow();
        let flat = p.count(Source::Flatpak) > 0;
        run_update(&st, !flat || p.count(Source::Repo) + p.count(Source::Aur) > 0, flat);
    }
}

/// The project's one way of updating: the person's terminal, with everything asked there.
fn run_update(st: &Rc<Studio>, packages: bool, flatpak: bool) {
    if dashinfo::fake() || std::env::var_os("ANDALUS_UPDATES_ROOT").is_some() {
        st.toast(tr("upd.opened"));
        return;
    }
    match crate::runner::open_in_terminal(&script(packages, flatpak)) {
        Ok(()) => st.toast(tr("upd.opened")),
        Err(e) => st.toast(&e),
    }
}

fn script(packages: bool, flatpak: bool) -> String {
    const PACKAGES: &str = "if command -v paru >/dev/null 2>&1; then paru -Syu; else sudo pacman -Syu; fi\ns=$?\n";
    const FLATPAK: &str = "if [ \"$s\" -eq 0 ]; then printf '\\n\\033[1mFlatpak\\033[0m\\n'; flatpak update; s=$?; fi\n";
    format!(
        "printf '\\033[1mAndalus Center - system update\\033[0m\\n\\n'\ns=0\n{}{}echo\nif [ \"$s\" -eq 0 ]; then echo \"Done. Press Enter to close this window.\"; else echo \"Stopped (code $s). Press Enter to close this window.\"; fi\nread -r _",
        if packages { PACKAGES } else { "" },
        if flatpak { FLATPAK } else { "" }
    )
}

// ------------------------------------------------------------------------------------ in words

/// (the answer, how much and how fresh, what to do)
fn answer(p: &Pending, now: i64) -> (String, String, String) {
    if p.saved.asked == 0 {
        return (tr("upd.never").into(), tr("upd.never_d").into(), String::new());
    }
    if p.list.is_empty() && (p.saved.lists_at == 0 || p.unread) {
        // "nothing" only when the repositories did answer
        return (tr("upd.s_unknown").into(), tr("upd.unknown_d").into(), trf("upd.asked", &[&dashboard::ago(now - p.saved.asked)]));
    }
    let at = |k| trf(k, &[&dashboard::ago(now - p.saved.lists_at)]);
    if p.list.is_empty() {
        return (tr("upd.none").into(), at("upd.at_alone"), String::new());
    }
    let much = p.size.map_or(tr("upd.size_na").to_string(), |b| trf("upd.size", &[&amount(b)]));
    let todo = match p.need() {
        _ if p.asks() > 0 => "upd.read_first",
        Need::Restart => "upd.restart",
        Need::SignOut => "upd.sign_out",
        Need::Nothing => "upd.nothing",
    };
    (trn("upd.n", waiting(p), &[]), format!("{much} · {}", at("upd.at")), tr(todo).into())
}

/// How many wait: what is here and has a newer version. (What an update brings along besides is
/// shown, not counted.)
pub fn waiting(p: &Pending) -> usize {
    p.list.iter().filter(|w| !w.added).count()
}

/// Home's link: "Updates (13)".
#[allow(dead_code)] // (Home has a row for the updates now)
pub fn link_text(p: &Pending) -> String {
    match waiting(p) {
        0 => tr("page.updates").into(),
        n => trf("upd.link_n", &[&n]),
    }
}

/// The line in "All checks": (how it stands, title, sub).
pub fn in_short(p: &Pending, now: i64) -> (Level, String, String) {
    let (_, when, todo) = answer(p, now);
    match waiting(p) {
        _ if p.saved.asked == 0 => (Level::Info, tr("upd.s_never").into(), tr("upd.never_d").into()),
        0 if p.saved.lists_at == 0 || p.unread => (Level::Info, tr("upd.s_unknown").into(), tr("upd.unknown_d").into()),
        // (an old "nothing" says little about today)
        0 if now - p.saved.lists_at > 7 * 86_400 => (Level::Info, trf("upd.s_none", &[&dashboard::ago(now - p.saved.lists_at)]), String::new()),
        0 => (Level::Ok, tr("upd.none").into(), when),
        n => (Level::Info, trn("upd.n", n, &[]), if p.asks() > 0 { when } else { format!("{when} · {todo}") }),
    }
}

/// Bytes, small ones too: "0.3 MB", "24 MB", "1.3 GB".
pub(crate) fn amount(b: u64) -> String {
    let mb = b as f64 / 1e6;
    let t = match mb {
        m if m >= 100_000.0 => trf("dash6.gib", &[&format!("{:.0}", m / 1000.0)]),
        m if m >= 1000.0 => trf("dash6.gib", &[&format!("{:.1}", m / 1000.0)]),
        m if m >= 10.0 => trf("upd.mb", &[&format!("{m:.0}")]),
        m => trf("upd.mb", &[&format!("{:.1}", m.max(0.1))]),
    };
    if is_arabic() { t } else { widgets::stat_text(&t) }
}

/// A program by the name in the menu; else as it is called.
fn program(id: &str) -> String {
    gio::DesktopAppInfo::new(&format!("{id}.desktop")).or_else(|| gio::DesktopAppInfo::new(id)).map_or(id.to_string(), |a| a.name().to_string())
}

/// Who gave no answer, those with the same reason together.
fn unanswered(p: &Pending) -> Vec<(Said, Vec<String>)> {
    let s = &p.saved;
    let [aur, flatpak] = ["AUR", "Flatpak"].map(ltr);
    let mut all = vec![(tr("upd.repos").to_string(), s.repo), (aur, s.aur), (flatpak, s.flatpak)];
    all.extend(s.news.iter().map(|(n, x)| (trf("upd.news_of", &[&ltr(n)]), *x)));
    let mut v: Vec<(Said, Vec<String>)> = vec![];
    for (who, x) in all.into_iter().filter(|(_, x)| x.bad()) {
        match v.iter_mut().find(|(y, _)| *y == x) {
            Some((_, l)) => l.push(who),
            None => v.push((x, vec![who])),
        }
    }
    v
}

fn marked(i: &Item, names: &[String]) -> bool {
    i.act || !names.is_empty()
}

// ---------------------------------------------------------------------------------------- rows

fn list() -> gtk::ListBox {
    let l = widgets::boxed_list();
    l.add_css_class("dash-checks");
    l
}

/// A sign as wide as the groups' icons: the words stand under each other.
fn icon(l: Level) -> gtk::Image {
    let i = widgets::level_icon(l);
    i.set_size_request(crate::theme::px(22), -1);
    i
}

fn sign(r: adw::ActionRow, l: Level) -> adw::ActionRow {
    r.add_prefix(&icon(l));
    r
}

fn no_answer(who: &[String], said: Said, lists_at: i64) -> adw::ActionRow {
    let (t, d) = match said {
        Said::Slow => ("upd.slow", "upd.slow_d"),
        Said::Stopped => ("upd.stopped", ""),
        Said::Tool => ("upd.tool", "upd.tool_d"),
        _ => ("upd.no_answer", "upd.no_answer_d"),
    };
    let mut sub = if d.is_empty() { String::new() } else { tr(d).to_string() };
    if who.iter().any(|w| w == tr("upd.repos")) && lists_at > 0 {
        sub = format!("{sub} {}", trf("upd.lists_of", &[&dashboard::ago(times::now() - lists_at)])).trim().into();
    }
    sign(widgets::action_row(&trf(t, &[&who.join(tr("dash7.sep"))]), &sub), if said == Said::Stopped { Level::Info } else { Level::Warn })
}

fn group(k: Kind, l: &[&Waiting]) -> adw::ExpanderRow {
    let (name, icon) = match k {
        Kind::Graphics => ("upd.graphics", "gpu"),
        Kind::Kernel => ("upd.kernel", "cpu"),
        Kind::Desktop => ("upd.desktop", "window"),
        Kind::Apps => ("upd.apps", "apps"),
        Kind::Rest => ("upd.rest", "gear"),
    };
    let mut sub = vec![trn("p6.n_packages", l.len(), &[])];
    let known: u64 = l.iter().filter_map(|w| w.what.size).sum();
    if known > 0 {
        sub.push(amount(known));
    }
    match l.iter().map(|w| w.need).max() {
        Some(Need::Restart) => sub.push(tr("upd.g_restart").into()),
        Some(Need::SignOut) => sub.push(tr("upd.g_sign_out").into()),
        _ => {}
    }
    let r = adw::ExpanderRow::new();
    r.set_use_markup(false);
    r.set_title(tr(name));
    r.set_subtitle(&sub.join(" · "));
    let g = crate::glyph::Glyph::new(icon, 22);
    g.add_css_class("upd-kind");
    r.add_prefix(&g);
    let arrow = if is_arabic() { "←" } else { "→" };
    for w in l.iter().take(SHOWN) {
        let u = &w.what;
        let mut name = ltr(&u.name);
        match w.from {
            Source::Aur => name += " · AUR",
            Source::Flatpak => name += " · Flatpak",
            Source::Repo => {}
        }
        let change = match (w.added, u.old.is_empty()) {
            (true, _) => format!("{} {}", tr("upd.new"), ltr(&u.new)),
            (_, true) => tr("upd.flat_new").to_string(),
            _ => format!("{} {arrow} {}", ltr(&u.old), ltr(&u.new)),
        };
        let d = widgets::action_row(&name, &change);
        d.add_css_class("dash-detail");
        r.add_row(&d);
    }
    if l.len() > SHOWN {
        r.add_row(&widgets::action_row(&trn("dash6.more", l.len() - SHOWN, &[]), ""));
    }
    r
}

/// One of the news: written by others, shown as plain text only.
fn news_row(st: &Rc<Studio>, i: &Item, names: &[String]) -> adw::ExpanderRow {
    let r = adw::ExpanderRow::new();
    r.set_use_markup(false);
    r.set_title(&i.title);
    r.set_tooltip_text(Some(&i.title));
    r.set_title_lines(2);
    let mut sub = vec![ltr(i.from.name()), dashboard::ago(times::now() - i.at)];
    match names {
        [] => {}
        [a] => sub.push(trf("upd.names", &[&ltr(a)])),
        v => sub.push(trf("upd.names_n", &[&v.iter().take(2).map(|n| ltr(n)).collect::<Vec<_>>().join(tr("dash7.sep"))])),
    }
    if i.act {
        sub.push(tr("upd.act").into());
    }
    r.set_subtitle(&sub.join(" · "));
    r.add_prefix(&icon(if marked(i, names) { Level::Warn } else { Level::Info }));
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.add_css_class("upd-news");
    let t = label(&i.text, &["know-d"]);
    b.append(&t);
    let url = if i.link.is_empty() { From::page(i.from).to_string() } else { i.link.clone() };
    let go = gtk::Button::with_label(tr("upd.read"));
    go.add_css_class("flat");
    go.add_css_class("more-link");
    go.set_halign(gtk::Align::Start);
    go.set_tooltip_text(Some(&url));
    let w = Rc::downgrade(st);
    go.connect_clicked(move |_| {
        let Some(st) = w.upgrade() else { return };
        let st2 = st.clone();
        gtk::UriLauncher::new(&url).launch(Some(&st.win), gio::Cancellable::NONE, move |r| {
            if let Err(e) = r {
                st2.toast(&e.to_string());
            }
        });
    });
    b.append(&go);
    let row = gtk::ListBoxRow::builder().child(&b).activatable(false).focusable(false).build();
    r.add_row(&row);
    r
}

/// A sign, a line and what it means, in a room.
pub(super) fn know(l: Level, t: &str, d: &str) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    r.add_css_class("know");
    let i = widgets::level_icon(l);
    i.set_valign(gtk::Align::Start);
    r.append(&i);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.set_hexpand(true);
    v.append(&label(t, &["know-t"]));
    if !d.trim().is_empty() {
        v.append(&label(d.trim(), &["know-d"]));
    }
    r.append(&v);
    r
}

/// A quiet way to another page.
#[allow(dead_code)]
pub(super) fn link(st: &Rc<Studio>, text: &str, page: &'static str) -> gtk::Button {
    let b = gtk::Button::builder().label(text).halign(gtk::Align::Start).build();
    b.add_css_class("flat");
    b.add_css_class("more-link");
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go(page);
        }
    });
    b
}

// -------------------------------------------------------------------------- the settings files

/// What pacdiff is to compare with.
fn compares() -> Option<&'static str> {
    let have = andalus_core::system::have;
    ["meld", "kdiff3"].into_iter().find(|p| have("pacdiff") && have(p))
}

/// What the files are, which there are, and the tool for them, if it is here.
fn files_dialog(st: &Rc<Studio>, files: &[Changed]) {
    let tool = if made_up() { Some("meld") } else { compares() };
    let d = adw::AlertDialog::new(Some(&trn("upd.files", files.len(), &[])), Some(tr("upd.files_d")));
    d.set_prefer_wide_layout(true);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let l = gtk::Box::new(gtk::Orientation::Vertical, 2);
    for f in files {
        l.append(&widgets::tech(if f.kind == Beside::New { &f.file } else { &f.beside }, &["mono"]));
    }
    l.set_margin_start(10);
    l.set_margin_end(10);
    l.set_margin_top(8);
    l.set_margin_bottom(8);
    let sc = gtk::ScrolledWindow::builder().child(&l).propagate_natural_height(true).max_content_height(170).hscrollbar_policy(gtk::PolicyType::Never).build();
    let f = gtk::Frame::new(None);
    f.add_css_class("log-frame");
    f.set_child(Some(&sc));
    v.append(&f);
    v.append(&label(&tool.map_or(tr("upd.files_missing").to_string(), |t| trf("upd.files_tool_d", &[&ltr(if t == "meld" { "Meld" } else { "KDiff3" })])), &["know-d"]));
    d.set_extra_child(Some(&v));
    d.add_response("close", tr("common.close"));
    d.set_close_response("close");
    if let Some(t) = tool {
        d.add_response("go", tr("upd.files_tool"));
        d.set_response_appearance("go", adw::ResponseAppearance::Suggested);
        let w = Rc::downgrade(st);
        d.connect_response(Some("go"), move |_, _| {
            let Some(st) = w.upgrade() else { return };
            if made_up() {
                return;
            }
            // (-s: it asks for the password itself, only for the files it has to write)
            if let Err(e) = crate::runner::open_in_terminal(&format!("DIFFPROG={t} pacdiff -s\necho; echo \"Press Enter to close this window.\"\nread -r _")) {
                st.toast(&e);
            }
        });
    }
    d.present(Some(&st.host));
}

// ------------------------------------------------------------------------------------- samples

/// An invented PC with some of everything (pictures).
fn sample() -> (Pending, After) {
    let now = times::now();
    let w = |kind, need, from, name: &str, old: &str, new: &str, mb: f64| Waiting {
        what: Update { name: name.into(), old: old.into(), new: new.into(), size: Some((mb * 1e6) as u64) },
        kind,
        need,
        from,
        added: false,
    };
    use {Kind::*, Need::*, Source::*};
    let list = vec![
        w(Graphics, SignOut, Repo, "mesa", "1:26.0.1-1", "1:26.0.2-1", 11.2),
        w(Graphics, SignOut, Repo, "lib32-mesa", "1:26.0.1-1", "1:26.0.2-1", 10.4),
        w(Kernel, Need::Restart, Repo, "linux-cachyos", "7.3.10-1", "7.3.11-1", 160.3),
        w(Kernel, Nothing, Repo, "linux-cachyos-headers", "7.3.10-1", "7.3.11-1", 74.8),
        w(Desktop, SignOut, Repo, "kwin", "6.7.4-1", "6.7.5-1", 13.1),
        w(Apps, Nothing, Repo, "firefox", "146.0-1", "146.0.1-1", 78.0),
        w(Apps, Nothing, Repo, "libreoffice-fresh", "25.8.3-1", "25.8.4-1", 162.0),
        w(Apps, Nothing, Flatpak, "Loupe", "", "", 4.2),
        w(Apps, Nothing, Aur, "localsend-bin", "1.18.2-2", "1.19.1-1", 0.0),
        w(Rest, Nothing, Repo, "python", "3.14.2-1", "3.14.3-1", 15.0),
        w(Rest, Nothing, Repo, "gtk4", "1:4.20.3-1", "1:4.20.4-1", 7.1),
        w(Rest, Nothing, Repo, "ffmpeg", "2:8.0.1-2", "2:8.0.1-3", 14.9),
        w(Rest, Nothing, Repo, "kio", "6.21.0-1", "6.22.0-1", 3.3),
    ];
    let n = |from, title: &str, text: &str, days: i64, act| Item { from, title: title.into(), text: text.into(), link: String::new(), at: now - days * 86_400, words: vec![], act };
    let mut saved = updates::Saved { asked: now - 3 * 3600, lists_at: now - 3 * 3600, repo: Said::Ok, aur: Said::Ok, flatpak: Said::Ok, ..Default::default() };
    saved.news.extend(From::ALL.map(|f| (f.name().to_string(), Said::Ok)));
    let p = Pending {
        size: Some(list.iter().filter_map(|w| w.what.size).sum()),
        list,
        news: vec![
            (n(From::Cachy, "December release: what is new", "An invented example of an announcement.", 2, false), vec![]),
            (n(From::Arch, "mesa 26.0.2 needs a manual step on some PCs", "An invented example: before updating, remove the old settings file it names.", 4, true), vec!["mesa".into()]),
        ],
        last_update: Some(now - 9 * 86_400),
        saved,
        ..Default::default()
    };
    let c = |f: &str| Changed { file: f.into(), beside: format!("{f}.pacnew"), kind: Beside::New };
    let a = After { restart: Some(andalus_core::updates::Restart::KernelGone("7.3.10-1-cachyos".into())), changed: vec![c("/etc/pacman.conf"), c("/etc/locale.gen")], last_update: Some(now - 9 * 86_400), ..Default::default() };
    (p, a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_is_honest() {
        let now = times::now();
        let mut p = Pending::default();
        assert_eq!(answer(&p, now).0, "Not checked yet");
        assert_eq!(in_short(&p, now).0, Level::Info);
        // asked, and the repositories never answered: nothing is claimed
        p.saved.asked = now;
        p.saved.repo = Said::Failed;
        assert_eq!(answer(&p, now).0, "Updates: not known");
        assert_eq!(in_short(&p, now).1, "Updates: not known");
        assert_eq!(unanswered(&p), [(Said::Failed, vec!["The repositories".to_string()])]);
        p.saved.lists_at = now - 60;
        p.saved.repo = Said::Ok;
        assert_eq!(answer(&p, now).0, "Nothing is waiting");
        assert_eq!(in_short(&p, now).0, Level::Ok);
        p.saved.lists_at = now - 9 * 86_400;
        assert_eq!(in_short(&p, now), (Level::Info, "Nothing was waiting 9 days ago".into(), String::new()));
        let (p, _) = sample();
        assert_eq!(answer(&p, now).0, "13 updates are waiting");
        assert_eq!(answer(&p, now).2, "Read the marked news below first.");
        assert_eq!(link_text(&p), "Updates (13)");
    }

    #[test]
    fn the_terminal_updates_only_what_waits() {
        assert!(script(true, false).contains("paru -Syu") && !script(true, false).contains("flatpak"));
        assert!(!script(false, true).contains("pacman") && script(false, true).contains("flatpak update"));
        // never a refresh without the update, never without being asked
        for s in [script(true, true), script(false, true)] {
            assert!(!s.contains("-Sy ") && !s.contains("noconfirm") && !s.contains(" -y"), "{s}");
            assert!(std::process::Command::new("bash").args(["-n", "-c", &s]).status().unwrap().success());
        }
    }

    #[test]
    fn sizes_in_words() {
        let s = |b| widgets::plain(&amount(b)).replace('\u{a0}', " ");
        assert_eq!([s(2824), s(4_272_388), s(160_258_454), s(1_279_961_767)], ["0.1 MB", "4.3 MB", "160 MB", "1.3 GB"]);
    }
}
