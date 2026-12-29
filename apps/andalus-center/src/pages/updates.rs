//! Updates: can I press it now, what does it cost me, and what if it goes wrong? One look: the answer,
//! what stands in the way (only when something does), one button. What is in it, what the terminal
//! will ask and what the last update left behind stand under it, folded.
//!
//! The network is used only by the button Check (`andalus_core::updates::check`, which asks with a
//! private copy of the package lists); all else is read from what that left in our cache folder.
//! "Update now" opens the person's terminal: nothing is installed from here.
use super::{backups, dashboard, dashinfo, history};
use crate::engine::{self, Level};
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::kit::{self, *};
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::guard::{self, Stop};
use andalus_core::lock::Lock;
use andalus_core::news::{From, Item};
use andalus_core::sysupdates::{self, SystemUpdate};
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
/// an answer older than this says little about today
const OLD: i64 = 7 * 86_400;
/// so long after an update the page says that it was done
const JUST: i64 = 3600;

thread_local! {
    /// a check that runs: it goes on when the page is left
    static RUN: RefCell<Option<Arc<Run>>> = const { RefCell::new(None) };
    /// the page that is open, told when a check ends
    static OPEN: RefCell<Weak<Page>> = const { RefCell::new(Weak::new()) };
    /// the page was opened to check at once
    static ASKED: Cell<bool> = const { Cell::new(false) };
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

/// All the page says, read at once.
#[derive(Clone, Default)]
struct Known {
    pending: Pending,
    after: After,
    /// the updates before this one, newest first
    before: Vec<SystemUpdate>,
    /// a snapshot is taken before each
    snapshot: bool,
    stop: Option<Stop>,
    /// pacman's: a program that changes packages is at work, or it was left behind
    lock: Lock,
}

/// (Files, and `df`: not on the window's thread.)
fn read() -> Known {
    if made_up() {
        return invented();
    }
    let env = Env::here();
    std::thread::scope(|s| {
        let after = s.spawn(|| updates::after(&env));
        let before = s.spawn(|| sysupdates::all(&env));
        let stop = s.spawn(|| guard::what_stops(&env.root, &|p| guard::free(env.root.join(p.trim_start_matches('/')).to_str()?)));
        Known {
            pending: known(),
            snapshot: sysupdates::back(&env).before_each,
            lock: super::unlock::now(),
            after: after.join().unwrap_or_default(),
            before: before.join().unwrap_or_default(),
            stop: stop.join().unwrap_or_default(),
        }
    })
}

struct Page {
    st: Weak<Studio>,
    status: Rc<Status>,
    page: kit::Page,
    /// the filled button, and what it does now
    main: gtk::Button,
    does: Cell<Does>,
    /// "Check again" or "Stop"
    check: gtk::Button,
    when: gtk::Label,
    known: RefCell<Option<Known>>,
    /// what the page was last filled from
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

/// What the page's one filled button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Does {
    Check,
    Update,
    Restart,
    /// the lock that was left behind, with its question
    Unlock,
    /// nothing is to be done
    Nothing,
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    dashboard::load_css();
    let s = status(st);
    let page = kit::page(st, &s);
    page.wide(&loading(3));
    let widget = page.widget();
    let p = Rc::new(Page {
        st: Rc::downgrade(st),
        status: s,
        page,
        main: main_button(""),
        does: Cell::new(Does::Nothing),
        check: quiet_button(""),
        when: label("", &["k-what"]),
        known: RefCell::default(),
        seen: Cell::new(0),
        active: RefCell::default(),
    });
    let w = Rc::downgrade(&p);
    p.main.connect_clicked(move |_| {
        let Some(p) = w.upgrade() else { return };
        match (p.does.get(), p.st.upgrade()) {
            (Does::Check, _) => p.press(),
            (Does::Update, _) => p.update(),
            (Does::Restart, Some(st)) => crate::restart::ask(&st),
            // (then it checks by itself, if one is still here)
            (Does::Unlock, Some(st)) => super::unlock::remove(&st, |_| {
                if let Some(p) = OPEN.with(|o| o.borrow().upgrade()).filter(|_| !Page::asking()) {
                    p.press();
                }
            }),
            _ => {}
        }
    });
    let w = Rc::downgrade(&p);
    p.check.connect_clicked(move |_| {
        if let Some(p) = w.upgrade() {
            p.press();
        }
    });
    // back from the terminal: what was installed there is not waiting any more
    let w = Rc::downgrade(&p);
    p.active.replace(Some(st.win.connect_is_active_notify(move |win| {
        if let Some(p) = w.upgrade().filter(|_| win.is_active()) {
            p.read();
        }
    })));
    // (and while it stands beside the terminal: that it began, that it is done)
    let w = Rc::downgrade(&p);
    glib::timeout_add_seconds_local(3, move || {
        let Some(p) = w.upgrade() else { return glib::ControlFlow::Break };
        if let Some(was) = p.known.borrow().as_ref().map(|k| k.lock).filter(|_| !made_up()) {
            let w = w.clone();
            glib::spawn_future_local(async move {
                if engine::bg(super::unlock::now).await != was {
                    if let Some(p) = w.upgrade() {
                        p.read();
                    }
                }
            });
        }
        glib::ControlFlow::Continue
    });
    OPEN.with(|o| o.replace(Rc::downgrade(&p)));
    p.read();
    match std::env::var("ANDALUS_CENTER_UPD_PRESS").as_deref() {
        Ok("files") => files_dialog(st, &sample().1.changed),
        Ok(_) => p.press(),
        Err(_) => {}
    }
    if ASKED.take() && !Page::asking() {
        p.press();
    }
    st.keep(p);
    widget
}

/// Go there and check at once: who pressed "Look for updates" need not press it a second time.
pub(crate) fn look(st: &Rc<Studio>) {
    ASKED.set(true);
    st.go("updates");
}

impl Page {
    fn asking() -> bool {
        RUN.with(|r| r.borrow().is_some())
    }

    /// Read what is known, and show it when it is new.
    fn read(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let w = Rc::downgrade(self);
        st.spawn(async move {
            let k = engine::bg(read).await;
            let Some(p) = w.upgrade() else { return };
            // (an open row stays open while nothing changed)
            let mark = {
                use std::hash::{Hash, Hasher};
                let mut h = std::hash::DefaultHasher::new();
                (updates::mark(&Env::here()), k.lock, k.before.first().map(|u| u.done), format!("{:?}{:?}", k.after, k.stop)).hash(&mut h);
                h.finish().max(1)
            };
            p.known.replace(Some(k));
            if p.seen.replace(mark) == mark {
                p.say_state();
            } else {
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

    /// The heading and the buttons.
    fn say_state(&self) {
        let k = self.known.borrow();
        let Some(k) = k.as_ref() else { return };
        let asking = Page::asking();
        let f = face(k, times::now());
        if asking {
            self.status.say(tr("upd.asking"), tr("upd.asking_d"));
        } else {
            self.status.say(&f.title, &f.sub);
        }
        self.does.set(f.does);
        self.main.set_label(tr(match f.does {
            Does::Check => "ut.u_check",
            Does::Restart => "ut.restart",
            Does::Unlock => "ut.u_unlock",
            _ => "ut.u_go",
        }));
        self.main.set_visible(f.does != Does::Nothing);
        self.main.set_sensitive(!asking);
        self.main.set_tooltip_text((f.does == Does::Update).then(|| tr("upd.go_d")));
        self.check.set_label(tr(if asking { "upd.stop" } else { "ut.u_again" }));
        self.check.set_visible(asking || (!matches!(f.does, Does::Check | Does::Unlock) && k.lock != Lock::AtWork));
        let at = k.pending.saved.lists_at;
        self.when.set_text(&if at > 0 { trf("upd.at_alone", &[&dashboard::ago(times::now() - at)]) } else { String::new() });
        self.when.set_visible(at > 0 && !asking);
    }

    fn show(&self) {
        let Some(st) = self.st.upgrade() else { return };
        for b in [self.main.upcast_ref::<gtk::Widget>(), self.check.upcast_ref(), self.when.upcast_ref()] {
            if let Some(p) = b.parent().and_downcast::<gtk::Box>() {
                p.remove(b);
            }
        }
        self.page.clear();
        self.say_state();
        let k = self.known.borrow();
        let Some(k) = k.as_ref() else { return };
        let p = &k.pending;
        let ready = !p.list.is_empty();

        // while it runs there is only what helps meanwhile
        if k.lock == Lock::AtWork {
            let g = group(tr("ut.u_while"), "");
            g.add(&terminal());
            g.add(&Row::new(Sign::Glyph("clock"), tr("ut.u_long"), &how_long(sysupdates::usual(&k.before))));
            g.add(&way_back(&st, k.snapshot));
            self.page.put(&g.root);
            return arrive(&st, &self.page);
        }

        // what stands in the way, then the button
        // (a lock comes before all of it, and is the only thing to be done)
        let locked = k.lock == Lock::LeftOver;
        let way = if locked { vec![] } else { in_the_way(&st, k) };
        if !way.is_empty() {
            let g = group("", "");
            way.iter().for_each(|r| g.add(r));
            self.page.wide(&g.root);
        }
        let acts = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        acts.add_css_class("upd-acts");
        acts.append(&self.main);
        self.when.set_valign(gtk::Align::Center);
        self.when.set_wrap(false);
        acts.append(&self.when);
        acts.append(&self.check);
        self.page.wide(&acts);

        if ready {
            if !locked {
                let g = group(tr("ut.u_before"), "");
                g.add(&Row::new(Sign::Glyph("clock"), tr("ut.u_long"), &how_long(sysupdates::usual(&k.before))));
                g.add(&terminal());
                g.add(&way_back(&st, k.snapshot));
                self.page.put(&g.root);
            }

            let g = group(tr("ut.u_in"), "");
            for kind in [Kind::Graphics, Kind::Kernel, Kind::Desktop, Kind::Apps, Kind::Rest] {
                let l: Vec<&Waiting> = p.list.iter().filter(|w| w.kind == kind).collect();
                if !l.is_empty() {
                    g.add(&of_kind(kind, &l));
                }
            }
            if !p.held.is_empty() {
                let names: Vec<_> = p.held.iter().map(|u| ltr(&u.name)).collect();
                g.add(&Row::new(Sign::Glyph("lock"), &trn("upd.held", p.held.len(), &[]), &trf("upd.held_d", &[&names.join(tr("dash7.sep"))])));
            }
            self.page.put(&g.root);
        }

        // (nothing waits and nothing is left to do: then the last one is all there is to say)
        let left = left_over(&st, k, ready);
        let g = group(if ready || !left.is_empty() { tr("upd.after") } else { "" }, "");
        left.iter().for_each(|r| g.add(r));
        let r = match k.before.first() {
            Some(u) => {
                let r = Row::new(Sign::Glyph("up"), tr("upd.last"), &format!("{} · {}", widgets::date(&u.at.to_string()), trn("p6.n_packages", u.packages, &[]))).at("last-update");
                let (w, id) = (Rc::downgrade(&st), u.at.to_string());
                r.leads(move || {
                    if let Some(st) = w.upgrade() {
                        st.go_at("history", Some(id.clone()));
                    }
                });
                r
            }
            None => Row::new(Sign::Glyph("up"), tr("upd.last"), tr("upd.last_na")),
        };
        g.add(&r);
        self.page.put(&g.root);

        let news: Vec<_> = p.news.iter().filter(|(i, n)| ready && p.fresh(i) && !marked(i, n)).take(NEWS).collect();
        if !news.is_empty() {
            let g = group(tr("upd.news"), "");
            news.into_iter().for_each(|(i, n)| g.add(&news_row(&st, i, n)));
            self.page.put(&g.root);
        }
        arrive(&st, &self.page);
    }

    fn update(&self) {
        let Some(st) = self.st.upgrade() else { return };
        let k = self.known.borrow();
        let Some(p) = k.as_ref().map(|k| &k.pending) else { return };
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
    let go = move |st: &Rc<Studio>| match crate::runner::open_in_terminal(&script(packages, flatpak)) {
        Ok(()) => st.toast(tr("upd.opened")),
        Err(e) => st.toast(&e),
    };
    if packages { super::unlock::when_free(st, go) } else { go(st) }
}

/// Update everything there is, from another page: in the same terminal, which asks before it begins.
pub(super) fn everything(st: &Rc<Studio>) {
    run_update(st, true, andalus_core::system::have("flatpak"));
}

fn script(packages: bool, flatpak: bool) -> String {
    const PACKAGES: &str = "if command -v paru >/dev/null 2>&1; then paru -Syu; else sudo pacman -Syu; fi\ns=$?\n";
    const FLATPAK: &str = "if [ \"$s\" -eq 0 ]; then printf '\\n\\033[1mFlatpak\\033[0m\\n'; flatpak update; s=$?; fi\n";
    // (what this update brought, not what was due before; also when Flatpak stopped after it)
    const NEEDS: &str = "command -v andalus >/dev/null 2>&1 && andalus needs-restart --since \"$t\" --kernel \"$k\"\n";
    format!(
        "printf '\\033[1mAndalus Center - system update\\033[0m\\n\\n'\ns=0\nt=$(date +%s)\nk=$(cat \"/usr/lib/modules/$(uname -r)/pkgbase\" 2>/dev/null)\n{}{}echo\n{}if [ \"$s\" -eq 0 ]; then echo \"Done. Press Enter to close this window.\"; else echo \"Stopped (code $s). Press Enter to close this window.\"; fi\nread -r _",
        if packages { PACKAGES } else { "" },
        if flatpak { FLATPAK } else { "" },
        if packages { NEEDS } else { "" }
    )
}

// ------------------------------------------------------------------------------------ in words

/// The heading, its line, and what is next.
#[derive(Debug, PartialEq)]
struct Face {
    title: String,
    sub: String,
    does: Does,
}

fn face(k: &Known, now: i64) -> Face {
    let p = &k.pending;
    let f = |title: String, sub: String, does| Face { title, sub, does };
    let at = p.saved.lists_at;
    match k.lock {
        Lock::AtWork => return f(tr("ut.u_busy").into(), tr("ut.u_busy_d").into(), Does::Nothing),
        Lock::LeftOver => return f(tr("ut.u_lock").into(), tr("ut.u_lock_d").into(), Does::Unlock),
        Lock::None => {}
    }
    if !p.list.is_empty() {
        let mut sub = vec![p.size.map_or(tr("upd.size_na").to_string(), |b| trf("upd.size", &[&amount(b)]))];
        sub.push(tr(match (p.need(), &k.after.restart) {
            // (one restart does for both)
            (Need::Restart, _) | (_, Some(_)) => "ut.u_restart",
            (Need::SignOut, _) => "ut.u_out",
            _ => "ut.u_no_restart",
        }).into());
        let sub = sub.join(" · ");
        return if now - at > OLD { f(trn("ut.u_were", waiting(p), &[&dashboard::ago(now - at)]), tr("ut.u_were_d").into(), Does::Check) } else { f(trn("upd.n", waiting(p), &[]), sub, Does::Update) };
    }
    // the last one was done a moment ago: that is what one comes back to read
    if let Some(u) = k.before.first().filter(|u| now - u.done < JUST) {
        let sub = match (&k.after.restart, k.after.desktop.is_empty()) {
            (Some(_), _) => "ut.u_now_restart",
            (_, false) => "ut.u_now_out",
            _ => "ut.u_now_none",
        };
        return f(trn("ut.u_done", u.packages, &[&dashboard::ago(now - u.done)]), tr(sub).into(), if k.after.restart.is_some() { restart() } else { Does::Nothing });
    }
    if k.after.restart.is_some() {
        return f(tr("ut.u_finish").into(), tr("ut.u_finish_d").into(), restart());
    }
    if p.saved.asked == 0 {
        return f(tr("upd.never").into(), tr("upd.never_d").into(), Does::Check);
    }
    // "nothing" only when the repositories did answer
    if at == 0 || p.unread {
        return f(tr("upd.s_unknown").into(), tr("upd.unknown_d").into(), Does::Check);
    }
    if now - at > OLD {
        return f(trf("upd.s_none", &[&dashboard::ago(now - at)]), tr("ut.u_were_d").into(), Does::Check);
    }
    // (what is new and not yet in use is not "nothing to do")
    let sub = match (k.after.desktop.is_empty(), k.after.apps.is_empty()) {
        (false, _) => "ut.u_now_out",
        (_, false) => "ut.u_now_apps",
        _ => "ut.u_none_d",
    };
    f(tr("upd.none").into(), tr(sub).into(), Does::Nothing)
}

/// (Only KDE has the question for it; elsewhere the words say it.)
fn restart() -> Does {
    if crate::restart::possible() || made_up() { Does::Restart } else { Does::Nothing }
}

/// How long, and what if one has to leave.
fn how_long(usual: Option<i64>) -> String {
    let leave = tr("ut.u_leave");
    usual.map_or(leave.to_string(), |s| format!("{} {leave}", trn("ut.u_min", (s.max(1) as usize).div_ceil(60), &[])))
}

/// How many wait: what is here and has a newer version. (What an update brings along besides is
/// shown, not counted.)
pub fn waiting(p: &Pending) -> usize {
    p.list.iter().filter(|w| !w.added).count()
}

/// The line in "All checks": (how it stands, title, sub).
pub fn in_short(p: &Pending, now: i64) -> (Level, String, String) {
    let at = p.saved.lists_at;
    let when = trf("upd.at_alone", &[&dashboard::ago(now - at)]);
    match waiting(p) {
        _ if p.saved.asked == 0 => (Level::Info, tr("upd.s_never").into(), tr("upd.never_d").into()),
        0 if at == 0 || p.unread => (Level::Info, tr("upd.s_unknown").into(), tr("upd.unknown_d").into()),
        // (an old "nothing" says little about today)
        0 if now - at > OLD => (Level::Info, trf("upd.s_none", &[&dashboard::ago(now - at)]), String::new()),
        0 => (Level::Ok, tr("upd.none").into(), when),
        n => {
            let much = p.size.map_or(when, |b| trf("upd.size", &[&amount(b)]));
            let need = match p.need() {
                Need::Restart => "ut.u_restart",
                Need::SignOut => "ut.u_out",
                Need::Nothing => "ut.u_no_restart",
            };
            (Level::Info, trn("upd.n", n, &[]), format!("{much} · {}", tr(need)))
        }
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

/// The news one should read before an update of this PC.
pub(super) fn first_to_read(p: &Pending) -> Option<String> {
    p.news.iter().find(|(i, n)| p.fresh(i) && marked(i, n)).map(|(i, _)| i.title.clone())
}

fn marked(i: &Item, names: &[String]) -> bool {
    i.act || !names.is_empty()
}

// ---------------------------------------------------------------------------------------- rows

/// What one should know before pressing, the gravest first. Empty on most days.
fn in_the_way(st: &Rc<Studio>, k: &Known) -> Vec<Row> {
    let p = &k.pending;
    let mut v = vec![];
    if let Some(s) = k.stop.as_ref().filter(|_| !p.list.is_empty()) {
        let (t, d, to) = match s {
            Stop::Battery(c) => (trf("ut.u_batt", &[&super::machine::percent(f64::from(*c))]), tr("ut.u_batt_d").to_string(), None),
            Stop::NotMounted(m) => (trf("ut.u_boot_no", &[&ltr(m)]), tr("ut.u_boot_no_d").into(), None),
            Stop::Disk(f) => (trf("ut.u_disk", &[&amount(*f)]), tr("ut.u_disk_d").into(), Some("space")),
            Stop::Boot { free, .. } => (trf("ut.u_boot", &[&amount(*free)]), tr("ut.u_boot_d").into(), Some("space")),
        };
        let r = Row::new(Sign::Glyph("warn"), &t, "");
        r.what_is(&d, Level::Info);
        if let Some(page) = to {
            let w = Rc::downgrade(st);
            r.leads(move || {
                if let Some(st) = w.upgrade() {
                    st.go(page);
                }
            });
        }
        v.push(r);
    }
    if !p.list.is_empty() {
        v.extend(p.news.iter().filter(|(i, n)| p.fresh(i) && marked(i, n)).take(NEWS).map(|(i, n)| news_row(st, i, n)));
        if !k.snapshot {
            let r = Row::new(Sign::Glyph("snap"), tr("ut.u_no_snap"), tr("ut.u_no_snap_d"));
            let w = Rc::downgrade(st);
            r.leads(move || {
                if let Some(st) = w.upgrade() {
                    st.go_at("safety", Some("backup-system".into()));
                }
            });
            v.push(r);
        }
    }
    v.extend(unanswered(p).into_iter().map(|(said, who)| no_answer(&who, said, p.saved.lists_at)));
    v
}

fn no_answer(who: &[String], said: Said, lists_at: i64) -> Row {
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
    Row::new(Sign::Glyph("globe"), &trf(t, &[&who.join(tr("dash7.sep"))]), &sub)
}

/// What this terminal asks, line by line, before one meets it.
fn terminal() -> Row {
    let r = Row::new(Sign::Glyph("ext"), tr("ut.u_term"), tr("ut.u_term_d"));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for (says, means) in [("[sudo] password", "ut.u_t_pw"), ("[Y/n]", "ut.u_t_yn"), ("Enter a number (default=1)", "ut.u_t_num"), ("Done. Press Enter…", "ut.u_t_done")] {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("upd-ask");
        b.append(&widgets::tech(says, &["was-key"]));
        b.append(&label(&widgets::rtl(tr(means)), &["k-what"]));
        v.append(&b);
    }
    r.opens(&v);
    r
}

fn way_back(st: &Rc<Studio>, snapshot: bool) -> Row {
    let r = Row::new(Sign::Glyph("undo"), tr("ut.u_wrong"), tr(if snapshot { "ut.u_wrong_d" } else { "ut.u_wrong_no" })).at("way-back");
    let w = Rc::downgrade(st);
    r.leads(move || {
        if let Some(st) = w.upgrade() {
            backups::before_update_sheet(&st);
        }
    });
    r
}

/// What the last update left to do.
fn left_over(st: &Rc<Studio>, k: &Known, ready: bool) -> Vec<Row> {
    let a = &k.after;
    let names = |v: &[String]| v.iter().take(6).map(|n| ltr(&program(n))).collect::<Vec<_>>().join(tr("dash7.sep"));
    let mut v = vec![];
    if let Some(r) = &a.restart {
        let d = match r {
            Restart::KernelGone(v) => trf("upd.a_gone", &[&ltr(v)]),
            Restart::Parts(v) => trf("upd.a_parts", &[&names(v)]),
        };
        // (the heading asks for it when nothing else waits; else one restart does for both)
        v.push(Row::new(Sign::Glyph("info"), tr(if ready { "ut.u_due" } else { "ut.u_why" }), &d));
    } else {
        if !a.desktop.is_empty() {
            v.push(Row::new(Sign::Glyph("window"), tr("upd.a_out"), &trf("upd.a_out_d", &[&names(&a.desktop)])));
        }
        if !a.apps.is_empty() {
            v.push(Row::new(Sign::Glyph("apps"), tr("upd.a_apps"), &names(&a.apps)));
        }
    }
    if !a.changed.is_empty() {
        let r = Row::new(Sign::Glyph("gear"), &trn("upd.files", a.changed.len(), &[]), tr("ut.u_files_d")).at("settings-files");
        let (w, l) = (Rc::downgrade(st), a.changed.clone());
        r.leads(move || {
            if let Some(st) = w.upgrade() {
                files_dialog(&st, &l);
            }
        });
        v.push(r);
    }
    v
}

fn of_kind(k: Kind, l: &[&Waiting]) -> Row {
    let (name, sign) = match k {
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
    let r = Row::new(Sign::Glyph(sign), tr(name), &sub.join(" · "));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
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
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("upd-ask");
        b.append(&label(&name, &["upd-name"]));
        b.append(&label(&change, &["k-what"]));
        v.append(&b);
    }
    if l.len() > SHOWN {
        v.append(&label(&trn("dash6.more", l.len() - SHOWN, &[]), &["k-what"]));
    }
    r.opens(&v);
    r
}

/// One of the news: written by others, shown as plain text only.
fn news_row(st: &Rc<Studio>, i: &Item, names: &[String]) -> Row {
    let first = marked(i, names);
    let title = widgets::plain(&i.title);
    let mut sub = vec![ltr(i.from.name()), dashboard::ago(times::now() - i.at)];
    match names {
        [] => {}
        [a] => sub.push(trf("upd.names", &[&ltr(a)])),
        v => sub.push(trf("upd.names_n", &[&v.iter().take(2).map(|n| ltr(n)).collect::<Vec<_>>().join(tr("dash7.sep"))])),
    }
    if i.act {
        sub.push(tr("upd.act").into());
    }
    let title = if first { trf("ut.u_first", &[&ltr(&title)]) } else { title };
    let r = Row::new(Sign::Glyph(if first { "warn" } else { "info" }), &title, &sub.join(" · "));
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.append(&label(&widgets::plain(&i.text), &["k-what"]));
    let url = if i.link.is_empty() { From::page(i.from).to_string() } else { i.link.clone() };
    let go = small_button(tr("upd.read"));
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
    r.opens(&b);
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
    widgets::show_there_is_more(&sc, &l, 170);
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

fn invented() -> Known {
    let (pending, after) = sample();
    let mut k = Known { pending, after, before: history::made_up_updates(), snapshot: true, lock: super::unlock::now(), ..Default::default() };
    // =none, never, old, done, restart, busy, bad, failed, left: the other states of the page (and
    // ANDALUS_CENTER_FAKE_LOCK=left)
    let now = times::now();
    match std::env::var("ANDALUS_CENTER_UPD_STATE").unwrap_or_default().as_str() {
        "none" => (k.pending.list, k.pending.news, k.after) = (vec![], vec![], After::default()),
        "never" => k = Known { snapshot: true, before: k.before, ..Default::default() },
        "old" => k.pending.saved.lists_at = now - 9 * 86_400,
        "done" => {
            (k.pending.list, k.pending.news) = (vec![], vec![]);
            k.before[0].done = now - 120;
            k.before[0].at = now - 400;
        }
        "restart" => (k.pending.list, k.pending.news) = (vec![], vec![]),
        "busy" => k.lock = Lock::AtWork,
        // (the first check got no answer at all)
        "failed" => {
            (k.pending, k.after) = (Pending::default(), After::default());
            (k.pending.saved.asked, k.pending.saved.repo, k.pending.saved.aur) = (now - 60, Said::Failed, Said::Failed);
        }
        // nothing waits, and the last one left something to do
        "left" => {
            (k.pending.list, k.pending.news) = (vec![], vec![]);
            (k.after.restart, k.after.desktop, k.after.apps) = (None, vec!["kwin".into()], vec!["firefox".into()]);
        }
        "bad" => {
            (k.stop, k.snapshot) = (Some(Stop::Battery(24)), false);
            k.pending.saved.repo = Said::Failed;
        }
        _ => {}
    }
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_is_honest() {
        let now = times::now();
        let mut k = Known::default();
        let title = |k: &Known| face(k, now).title;
        assert_eq!((title(&k).as_str(), face(&k, now).does), ("Not checked yet", Does::Check));
        assert_eq!(in_short(&k.pending, now).0, Level::Info);
        // asked, and the repositories never answered: nothing is claimed
        k.pending.saved.asked = now;
        k.pending.saved.repo = Said::Failed;
        assert_eq!(title(&k), "Updates: not known");
        assert_eq!(in_short(&k.pending, now).1, "Updates: not known");
        assert_eq!(unanswered(&k.pending), [(Said::Failed, vec!["The repositories".to_string()])]);
        k.pending.saved.lists_at = now - 60;
        k.pending.saved.repo = Said::Ok;
        assert_eq!((title(&k).as_str(), face(&k, now).does), ("Everything is up to date", Does::Nothing));
        assert_eq!(in_short(&k.pending, now).0, Level::Ok);
        k.pending.saved.lists_at = now - 9 * 86_400;
        assert_eq!(in_short(&k.pending, now), (Level::Info, "Nothing was waiting 9 days ago".into(), String::new()));
        assert_eq!(face(&k, now).does, Does::Check);
    }

    #[test]
    fn one_look_says_when_to_press() {
        let now = times::now();
        let mut k = invented();
        // what waits, how much, and the restart, before one begins
        let f = face(&k, now);
        assert_eq!((f.title.as_str(), f.does), ("13 updates are ready", Does::Update));
        assert!(f.sub.contains("MB") && f.sub.contains("restart"), "{}", f.sub);
        // up to date, and yet the old desktop still runs
        let mut l = Known { after: After { desktop: vec!["kwin".into()], ..Default::default() }, ..Default::default() };
        (l.pending.saved.asked, l.pending.saved.lists_at, l.pending.saved.repo) = (now, now, Said::Ok);
        assert_eq!(face(&l, now).sub, tr("ut.u_now_out"));
        // while it runs there is nothing to press
        k.lock = Lock::AtWork;
        assert_eq!(face(&k, now).does, Does::Nothing);
        k.lock = Lock::LeftOver;
        assert_eq!((face(&k, now).title.as_str(), face(&k, now).does), (tr("ut.u_lock"), Does::Unlock));
        k.lock = Lock::None;
        // done a moment ago: said, with what is left to do
        k.pending.list.clear();
        k.before[0].done = now - 120;
        assert!(face(&k, now).title.starts_with("108 packages were updated"), "{}", face(&k, now).title);
        k.before[0].done = now - 9 * 86_400;
        assert_eq!(face(&k, now).title, tr("ut.u_finish"));
        assert!(how_long(Some(79)).contains('2') && !how_long(None).is_empty());
    }

    #[test]
    fn the_terminal_updates_only_what_waits() {
        assert!(script(true, false).contains("paru -Syu") && !script(true, false).contains("flatpak"));
        assert!(script(true, true).contains("needs-restart --since") && !script(false, true).contains("needs-restart"));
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
