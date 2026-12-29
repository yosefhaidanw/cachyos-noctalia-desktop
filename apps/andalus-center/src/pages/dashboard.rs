//! How this PC is doing and what needs the user: the checks behind the home page's column
//! (pages/home.rs shows them as a headline and a short list), and "All checks" with everything:
//!
//! 1. Status: one headline ("Everything looks good" / "2 things need your attention") over the
//!    checks, problems first: restart due, snapshots, disk space (only when low), failed services,
//!    drivers, the remembered profile, updates. A check that needs the user carries its button.
//! 2. This PC: name, system, processor, graphics, memory, kernel, uptime, drivers, storage bars.
//!
//! Everything is read on worker threads and only read, and nothing asks the network: what is known
//! about updates is what the page "Updates" (pages/updates.rs) last heard. Results are cached for
//! the session (one minute, the profile comparison until the context changes); "Check again"
//! refreshes them.
use super::dashinfo::{self, Health};
use crate::engine::{self, Ctx, Level};
use crate::i18n::{tr, trf, trn};
use crate::studio::Studio;
use crate::widgets::{self, ltr};
use adw::prelude::*;
use andalus_core::health;
use andalus_core::profile::Profile;
use andalus_core::safetynet::{Holds, Net, Report};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

const HEALTH_TTL: Duration = Duration::from_secs(60);
const SNAPSHOT_APP: &str = "btrfs-assistant.desktop";

#[derive(Clone)]
enum PlanState {
    Match,
    Pending(usize),
    Error(String),
}

#[derive(Default)]
struct Cache {
    /// (when, the local time it was checked, result)
    health: Option<(Instant, String, Health)>,
    /// the context it was computed with, the profile (TOML), the result
    plan: Option<(Weak<Ctx>, String, PlanState)>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::default();
    static CSS: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn load_css() {
    if CSS.with(|c| c.replace(true)) {
        return;
    }
    crate::theme::sheet(include_str!("../dashboard.css"), 12);
    // (over frame.css: the button for what is next has the colour of the thing to do)
    crate::theme::sheet(include_str!("../nets.css"), 15);
}

#[derive(Clone, PartialEq)]
pub enum Act {
    /// the page "Updates"
    Updates,
    /// the page "Safety net"
    Safety,
    Review,
    Setup,
    /// KDE's own question whether to restart
    Restart,
    /// the tool for services that failed, in Fixes: what each says, and what can be done
    Services,
    /// the tool for temporary files, in Fixes
    Temp,
    /// the page that makes room on the disk
    Room,
    /// the page of the fans
    Fans,
    /// the services that were not to be spoken of: speak of them again
    Loud,
}

#[derive(Clone)]
pub struct Check {
    /// None = still checking
    pub level: Option<Level>,
    pub title: String,
    pub sub: String,
    pub act: Option<Act>,
    /// an icon of its own instead of the level's (the restart), with its colour class
    icon: Option<(&'static str, &'static str)>,
    /// the check itself could not be done: nothing is known, which is not "fine"
    pub unsure: bool,
    /// what it is called behind the scenes ("bluetooth.service")
    pub tip: Option<String>,
}

impl Check {
    fn new(level: Level, title: &str, sub: &str) -> Check {
        Check { level: Some(level), title: title.into(), sub: sub.into(), act: None, icon: None, unsure: false, tip: None }
    }
    fn pending(title: &str) -> Check {
        Check { level: None, title: title.into(), sub: String::new(), act: None, icon: None, unsure: false, tip: None }
    }
    fn icon(mut self, name: &'static str, class: &'static str) -> Check {
        self.icon = Some((name, class));
        self
    }
    fn act(mut self, a: Act) -> Check {
        self.act = Some(a);
        self
    }
    fn unsure(mut self) -> Check {
        self.unsure = true;
        self
    }
    /// Whether it waits for the user: a problem. (Updates come every day here; they are mentioned,
    /// not counted.)
    pub fn waits(&self) -> bool {
        matches!(self.level, Some(Level::Warn | Level::Fail))
    }
}

/// The findings that are checks here: a disk's fault, a full disk, a fan that stands still.
const FOUND: [&str; 3] = ["2-disk", "4-full", "4-fan"];

/// Services that failed, by what they do; what the system calls them is behind.
fn stopped(units: &[(String, String)]) -> Check {
    let l = crate::i18n::is_arabic();
    let names: Vec<String> = units.iter().map(|(u, about)| andalus_core::named::service(u).map_or_else(|| ltr(about), |(en, ar)| if l { ar } else { en }.to_string())).collect();
    let mut c = match names.as_slice() {
        [one] => Check::new(Level::Warn, &trf("h7.stopped", &[one]), tr("h7.stopped_d")),
        _ => Check::new(Level::Warn, &trn("dash6.failed", names.len(), &[]), &names.join(if l { "، " } else { ", " })),
    };
    c.tip = Some(units.iter().map(|u| ltr(&u.0)).collect::<Vec<_>>().join("\n"));
    c
}

/// Problems first; then what is still being checked, notes, and what is fine.
fn rank(l: Option<Level>) -> u8 {
    match l {
        Some(Level::Fail) => 0,
        Some(Level::Warn) => 1,
        None => 3,
        Some(Level::Info) => 4,
        Some(Level::Ok) => 5,
    }
}

/// Where a check goes in the list.
pub fn place(c: &Check) -> u8 {
    rank(c.level)
}

/// The restart after a kernel update has an icon of its own, in the attention colour.
const ICON_RESTART: (&str, &str) = ("studio-system-reboot-symbolic", "level-warn");

/// Shows the checks another way than the status card (the home page).
pub type View = Box<dyn Fn(&Rc<Board>, &BTreeMap<&'static str, Check>)>;

pub struct Board {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    card: gtk::Box,
    head_icon: gtk::Box,
    head_title: gtk::Label,
    head_sub: gtk::Label,
    list: gtk::ListBox,
    storage: gtk::Box,
    /// "Last full update: 9 days ago", under the storage
    foot: gtk::Label,
    /// check id (fixed order within a rank) -> check
    checks: RefCell<BTreeMap<&'static str, Check>>,
    profile: Option<(Profile, String)>,
    checked_at: RefCell<String>,
    /// what draws the checks instead of the card
    view: RefCell<Option<View>>,
}

/// The checks for another page: they are read as on "All checks" and given to `view` whenever one
/// changes.
pub fn checks(st: &Rc<Studio>, ctx: &Rc<Ctx>, view: View) -> Rc<Board> {
    let board = status_card(st, ctx);
    board.view.replace(Some(view));
    board.set_static_checks();
    board.render();
    board.load_profile();
    board.load_health(false);
    board.load_updates();
    board
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    load_css();
    let head = super::title(tr("page.status"), "");
    let (page, c, r) = super::court_and_room(&head);
    c.remove(&head);
    let page2 = page.clone();
    st.fill_when_ready(&c, move |st, ctx, c| {
        let board = status_card(st, ctx);
        c.append(&board.card);
        this_pc(ctx, &r, &board.storage, &board.foot);
        page2.put("r", &r);
        st.keep(board.clone());
        board.set_static_checks();
        board.render();
        board.load_profile();
        board.load_health(false);
        board.load_updates();
    });
    page.upcast()
}

// ---------------------------------------------------------------- status

/// The checks: the heading is what they come to.
fn status_card(st: &Rc<Studio>, ctx: &Rc<Ctx>) -> Rc<Board> {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    head.add_css_class("answer-line");
    let icon = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    icon.set_valign(gtk::Align::Center);
    head.append(&icon);
    let top = super::title("", "");
    top.set_hexpand(true);
    let title = widgets::label("", &["shelf-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    let sub = widgets::label("", &["shelf-sub"]);
    widgets::clear(&top);
    top.append(&title);
    top.append(&sub);
    head.append(&top);
    let again = gtk::Button::with_label(tr("dash6.check_again"));
    again.add_css_class("ledge");
    again.set_valign(gtk::Align::Center);
    head.append(&again);
    card.append(&head);
    let list = widgets::boxed_list();
    list.add_css_class("dash-checks");
    card.append(&list);
    let storage = gtk::Box::new(gtk::Orientation::Vertical, 14);
    let profile = crate::config::last_profile().map(|mut p| {
        // (what is done once is not a state to keep: there are orphans again after any update)
        p.tweaks.retain(|id| !super::tweaks::is_once(id));
        let name = crate::config::display_name(&p.name);
        (p, name)
    });
    let b = Rc::new(Board {
        st: Rc::downgrade(st),
        ctx: ctx.clone(),
        card,
        head_icon: icon,
        head_title: title,
        head_sub: sub,
        list,
        storage,
        foot: {
            let f = widgets::label("", &["know-d"]);
            f.set_visible(false);
            f
        },
        checks: RefCell::default(),
        profile,
        checked_at: RefCell::default(),
        view: RefCell::new(None),
    });
    let w = Rc::downgrade(&b);
    again.connect_clicked(move |_| {
        if let Some(b) = w.upgrade() {
            b.load_health(true);
            b.load_updates();
        }
    });
    b
}

impl Board {
    fn set(&self, id: &'static str, c: Option<Check>) {
        match c {
            Some(c) => self.checks.borrow_mut().insert(id, c),
            None => self.checks.borrow_mut().remove(id),
        };
    }

    /// What was read from the machine itself and is not as it should be ([`health`]), in the words of
    /// the overview. Very hot parts have a place of their own on the page.
    pub fn found(self: &Rc<Self>, all: &[health::Finding]) {
        let of = |f: &health::Finding| {
            let (t, d) = super::perf::said(&f.what);
            Check::new(if f.weight == health::Weight::Fault { Level::Fail } else { Level::Warn }, &t, &d)
        };
        let mut new = false;
        for id in FOUND {
            let is = |w: &health::What| match w {
                health::What::Disk(_) => id == "2-disk",
                health::What::Full(..) => id == "4-full",
                health::What::Still(_) => id == "4-fan",
                _ => false,
            };
            let act = match id {
                "2-disk" => Act::Safety,
                "4-full" => Act::Room,
                _ => Act::Fans,
            };
            let c = all.iter().find(|f| f.weight > health::Weight::Note && is(&f.what)).map(|f| of(f).act(act));
            let same = match (self.checks.borrow().get(id), &c) {
                (Some(a), Some(b)) => (&a.title, &a.sub) == (&b.title, &b.sub),
                (None, None) => true,
                _ => false,
            };
            if !same {
                self.set(id, c);
                new = true;
            }
        }
        if new {
            self.render();
        }
    }

    /// What the context already knows: drivers, microcode.
    fn set_static_checks(&self) {
        let hw = &self.ctx.hw;
        let drv = if !hw.chwd_available {
            Check::new(Level::Info, tr("dash6.drv_na"), tr("dash6.drv_na_d")).unsure()
        } else if hw.chwd_installed.is_empty() {
            Check::new(Level::Warn, tr("dash6.drv_none"), tr("dash6.drv_none_d"))
        } else {
            Check::new(Level::Ok, tr("dash6.drv_ok"), &trf("dash6.drv_ok_d", &[&widgets::driver_sets(&hw.chwd_installed)]))
        };
        self.set("6-drivers", Some(drv));
        let ucode = match &hw.microcode {
            Some((pkg, false)) => Some(Check::new(Level::Warn, tr("dash6.ucode"), &trf("dash6.ucode_d", &[&ltr(pkg)]))),
            _ => None,
        };
        self.set("7-microcode", ucode);
        self.set("1-updates", Some(Check::pending(tr("page.updates"))));
        self.set("3-snapshots", Some(Check::pending(tr("pre.snapshots"))));
        self.set("5-services", Some(Check::pending(tr("dash6.svc_ok"))));
        if self.profile.is_none() {
            self.set("8-profile", Some(Check::new(Level::Info, tr("dash.no_profile"), tr("dash.no_profile_d")).act(Act::Setup)));
        } else {
            self.set("8-profile", Some(Check::pending(tr("dash.checking"))));
        }
    }

    pub fn checked_at(&self) -> String {
        self.checked_at.borrow().clone()
    }

    pub fn render(self: &Rc<Self>) {
        let checks = self.checks.borrow();
        if let Some(v) = self.view.borrow().as_ref() {
            v(self, &checks);
            return;
        }
        let mut v: Vec<&Check> = checks.values().collect();
        v.sort_by_key(|c| place(c));
        let pending = v.iter().any(|c| c.level.is_none());
        let fails = v.iter().filter(|c| c.level == Some(Level::Fail)).count();
        // the same number as on the home page
        let n = v.iter().filter(|c| c.waits()).count();
        // a check that could not be done is not "good"
        let unsure = n == 0 && !pending && v.iter().any(|c| c.unsure);
        widgets::clear(&self.head_icon);
        let icon: gtk::Widget = if n == 0 && pending {
            let s = adw::Spinner::new();
            s.set_size_request(28, 28);
            s.upcast()
        } else {
            let i = widgets::level_icon(if fails > 0 { Level::Fail } else if n > 0 { Level::Warn } else if unsure { Level::Info } else { Level::Ok });
            i.set_pixel_size(28);
            i.upcast()
        };
        self.head_icon.append(&icon);
        self.head_title.set_text(&if n > 0 {
            trn("dash6.attention", n, &[])
        } else if pending {
            tr("dash6.checking").to_string()
        } else if unsure {
            tr("home.unsure").to_string()
        } else {
            tr("dash6.all_good").to_string()
        });
        let at = self.checked_at.borrow().clone();
        let sub = if unsure { tr("home.unsure_d").to_string() } else if pending { if n > 0 { tr("dash6.checking").to_string() } else { String::new() } } else if at.is_empty() { String::new() } else { trf("dash6.checked_at", &[&ltr(&at)]) };
        self.head_sub.set_text(&sub);
        self.head_sub.set_visible(!sub.is_empty());
        self.list.remove_all();
        for c in v {
            self.list.append(&self.row(c));
        }
    }

    fn row(self: &Rc<Self>, c: &Check) -> gtk::Widget {
        let prefix: gtk::Widget = match c.level {
            None => {
                let s = adw::Spinner::new();
                s.set_size_request(16, 16);
                s.set_valign(gtk::Align::Center);
                s.upcast()
            }
            Some(l) => match c.icon {
                Some((name, class)) => {
                    let i = widgets::level_icon(l);
                    i.set_icon_name(Some(name));
                    for k in ["level-ok", "level-warn", "level-fail", "level-info"] {
                        i.remove_css_class(k);
                    }
                    i.add_css_class(class);
                    i.upcast()
                }
                None => widgets::level_icon(l).upcast(),
            },
        };
        let button = c.act.as_ref().and_then(|a| self.button(a));
        let r = widgets::action_row(&c.title, &c.sub);
        r.set_tooltip_text(c.tip.as_deref());
        r.add_prefix(&prefix);
        if let Some(b) = button {
            r.add_suffix(&b);
        }
        r.upcast()
    }

    pub fn button(self: &Rc<Self>, a: &Act) -> Option<gtk::Button> {
        let text = match a {
            Act::Updates => tr("page.updates"),
            Act::Safety => tr("page.safety"),
            Act::Review => tr("dash.review"),
            Act::Setup => tr("dash.start_setup"),
            Act::Restart => tr("dash6.restart_go"),
            Act::Services => tr("h7.repair"),
            Act::Temp => tr("dash6.temp_go"),
            Act::Room => tr("h7.make_room"),
            Act::Fans => tr("part.fans"),
            Act::Loud => tr("h7.loud"),
        };
        let b = widgets::pill_button(text, false);
        b.add_css_class("ledge");
        let (w, a) = (Rc::downgrade(self), a.clone());
        b.connect_clicked(move |_| {
            if let Some(b) = w.upgrade() {
                b.run(&a);
            }
        });
        Some(b)
    }

    fn run(self: &Rc<Self>, a: &Act) {
        let Some(st) = self.st.upgrade() else { return };
        match a {
            Act::Updates => st.go("updates"),
            Act::Safety => st.go("safety"),
            Act::Setup => st.open_tour(),
            Act::Temp => st.go_at("troubleshoot", Some("temp-files".into())),
            Act::Restart => crate::restart::ask(&st),
            Act::Room => st.go("space"),
            Act::Fans => st.go("part-fans"),
            Act::Loud => self.hush(false),
            Act::Services => st.go_at("troubleshoot", Some("failed-units".into())),
            Act::Review => {
                if let Some((p, name)) = &self.profile {
                    st.review(p.clone(), name.clone());
                }
            }
        }
    }

    // ------------------------------------------------------------ the remembered profile

    fn load_profile(self: &Rc<Self>) {
        let Some((p, _)) = &self.profile else { return };
        let key = p.to_toml();
        let hit = CACHE.with(|c| match &c.borrow().plan {
            Some((w, k, s)) if *k == key && w.upgrade().is_some_and(|c| Rc::ptr_eq(&c, &self.ctx)) => Some(s.clone()),
            _ => None,
        });
        if let Some(s) = hit {
            self.show_plan(s);
            return;
        }
        let Some(st) = self.st.upgrade() else { return };
        let (b, p) = (self.clone(), p.clone());
        st.spawn(async move {
            let s = match engine::plan(&b.ctx, p).await {
                Ok(plan) if plan.is_empty() => PlanState::Match,
                Ok(plan) => PlanState::Pending(plan.apps.len() + plan.remove.len() + plan.tweaks.len() + plan.pacman.len().min(1)),
                Err(e) => PlanState::Error(e),
            };
            CACHE.with(|c| c.borrow_mut().plan = Some((Rc::downgrade(&b.ctx), key, s.clone())));
            b.show_plan(s);
        });
    }

    fn show_plan(self: &Rc<Self>, s: PlanState) {
        let name = self.profile.as_ref().map(|p| p.1.clone()).unwrap_or_default();
        let c = match s {
            PlanState::Match => Check::new(Level::Ok, tr("dash.match"), &trf("dash.match_d", &[&name])),
            // (a difference from what was once chosen is no problem of the PC: it is told here, and
            // neither counted on the rail nor in the headline)
            PlanState::Pending(n) => Check::new(Level::Info, &trn("dash.pending", n, &[]), &trf("dash.pending_d", &[&name])).act(Act::Review),
            PlanState::Error(e) => Check::new(Level::Info, tr("dash.error"), &e).unsure(),
        };
        self.set("8-profile", Some(c));
        self.render();
    }

    // ------------------------------------------------------------ snapshots, services, disk

    fn load_health(self: &Rc<Self>, force: bool) {
        let hit = CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if force {
                c.health = None;
            }
            c.health.as_ref().filter(|(t, _, _)| t.elapsed() < HEALTH_TTL).map(|(_, at, h)| (at.clone(), h.clone()))
        });
        if let Some((at, h)) = hit {
            self.show_health(&at, &h);
            return;
        }
        let Some(st) = self.st.upgrade() else { return };
        if force {
            self.set("3-snapshots", Some(Check::pending(tr("pre.snapshots"))));
            self.set("5-services", Some(Check::pending(tr("dash6.svc_ok"))));
            self.render();
        }
        let b = self.clone();
        st.spawn(async move {
            let h = engine::bg(dashinfo::health).await;
            let at = glib::DateTime::now_local().ok().and_then(|d| d.format("%H:%M").ok()).map(|s| s.to_string()).unwrap_or_default();
            CACHE.with(|c| c.borrow_mut().health = Some((Instant::now(), at.clone(), h.clone())));
            b.show_health(&at, &h);
        });
    }

    /// Do not speak of the services that have stopped now; or speak of all of them again.
    pub fn hush(self: &Rc<Self>, on: bool) {
        let Some(st) = self.st.upgrade() else { return };
        let Some((at, h)) = CACHE.with(|c| c.borrow().health.as_ref().map(|(_, at, h)| (at.clone(), h.clone()))) else { return };
        {
            let mut s = st.settings.borrow_mut();
            s.hushed = if on { h.failed_units.iter().map(|u| u.0.clone()).chain(s.hushed.clone()).collect() } else { vec![] };
            s.hushed.sort();
            s.hushed.dedup();
        }
        st.settings.borrow().save();
        self.show_health(&at, &h);
    }

    fn show_health(self: &Rc<Self>, at: &str, h: &Health) {
        self.checked_at.replace(at.to_string());
        self.set("0-restart", h.restart.as_ref().map(|_| Check::new(Level::Warn, tr("h7.restart"), tr("h7.restart_d")).icon(ICON_RESTART.0, ICON_RESTART.1)).map(|c| if crate::restart::possible() { c.act(Act::Restart) } else { c }));
        let (l, t, d) = super::safety::in_short(&h.nets, andalus_core::times::now());
        self.set("3-snapshots", Some(Check::new(counted(l, &h.nets, andalus_core::times::now()), &t, &d).act(Act::Safety)));
        // (the system's own disk is one of the findings, with the temperatures and the fans)
        let low = h.disks.iter().filter(|d| d.mount != "/").find(|d| d.avail < 20 << 30 || d.avail * 10 < d.size);
        self.set(
            "4-disk",
            low.map(|d| Check::new(if d.avail < 5 << 30 { Level::Fail } else { Level::Warn }, tr("dash6.disk_low"), &trf("dash6.disk_low_d", &[&size(d.avail), &ltr(&d.mount)]))),
        );
        self.set("4-temp", h.temp.as_ref().map(|n| Check::new(Level::Warn, tr("dash6.temp"), &trf("dash6.temp_d", &[n])).act(Act::Temp)));
        let hushed = self.st.upgrade().map(|st| st.settings.borrow().hushed.clone()).unwrap_or_default();
        let (quiet, loud): (Vec<_>, Vec<_>) = h.failed_units.iter().cloned().partition(|u| hushed.contains(&u.0));
        let svc = match (loud.is_empty(), quiet.is_empty()) {
            (false, _) => Some(stopped(&loud).act(Act::Services)),
            (true, true) => Some(Check::new(Level::Ok, tr("dash6.svc_ok"), tr("dash6.svc_ok_d"))),
            // (not "all run": the other line says which does not)
            (true, false) => None,
        };
        self.set("5-services", svc);
        self.set("5-hushed", (!quiet.is_empty()).then(|| Check { level: Some(Level::Info), sub: tr("h7.hushed").into(), ..stopped(&quiet) }.act(Act::Loud)));
        self.render();
        fill_storage(&self.storage, &h.disks);
        let foot = match h.last_update.as_deref().and_then(age_secs) {
            Some(a) => trf("p6.last_update", &[&ago(a)]),
            None => String::new(),
        };
        self.foot.set_label(&foot);
        self.foot.set_visible(!foot.is_empty());
    }

    // ------------------------------------------------------------ updates

    /// What the page "Updates" last heard. Asks nobody.
    fn load_updates(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let b = self.clone();
        st.spawn(async move {
            let p = engine::bg(super::updates::known).await;
            let (l, t, d) = super::updates::in_short(&p, andalus_core::times::now());
            b.set("1-updates", Some(Check::new(l, &t, &d).act(Act::Updates)));
            b.render();
        });
    }
}

/// Snapshots wait for the user only when some that came by themselves stopped coming: who has none, or
/// makes them by hand, has chosen so (it is told in "All checks", not counted).
fn counted(l: Level, r: &Report, now: i64) -> Level {
    let stopped = r.list.iter().any(|f| f.net == Net::System && f.by_itself == Some(true) && f.holds(now) == Holds::Weak);
    if l == Level::Warn && !stopped {
        Level::Info
    } else {
        l
    }
}

/// Seconds since a local "YYYY-MM-DD HH:MM:SS".
pub fn age_secs(date: &str) -> Option<i64> {
    let n: Vec<i32> = date.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect();
    let [y, mo, d, h, mi, s] = n.as_slice() else { return None };
    let t = glib::DateTime::from_local(*y, *mo, *d, *h, *mi, f64::from(*s)).ok()?;
    let now = glib::DateTime::now_local().ok()?;
    Some((now.to_unix() - t.to_unix()).max(0))
}

/// "5 minutes ago", "3 hours ago", "9 days ago".
pub fn ago(secs: i64) -> String {
    let s = secs.max(0) as usize;
    match s {
        0..90 => tr("dash6.just_now").to_string(),
        90..5400 => trn("dash6.ago_min", s.div_ceil(60).max(2), &[]),
        5400..129_600 => trn("dash6.ago_h", (s + 1800) / 3600, &[]),
        _ => trn("dash6.ago_d", (s + 43_200) / 86_400, &[]),
    }
}

/// Bytes in decimal units, as disks are sold: "538 GB", "1.9 TB".
pub fn size(b: u64) -> String {
    let gb = b as f64 / 1e9;
    let t = if gb >= 1000.0 { trf("dash6.tib", &[&format!("{:.1}", gb / 1000.0)]) } else { trf("dash6.gib", &[&format!("{gb:.0}")]) };
    if crate::i18n::is_arabic() {
        t
    } else {
        ltr(&t)
    }
}

/// Whether the snapshot program is installed.
pub fn has_snapshots_app() -> bool {
    gio::DesktopAppInfo::new(SNAPSHOT_APP).is_some()
}

pub fn open_snapshots(st: &Rc<Studio>) {
    let Some(app) = gio::DesktopAppInfo::new(SNAPSHOT_APP) else { return };
    if let Err(e) = app.launch(&[], gio::AppLaunchContext::NONE) {
        st.toast(&e.to_string());
    }
}

fn uptime_text(s: u64) -> String {
    let (d, h, m) = (s / 86_400, s % 86_400 / 3600, s % 3600 / 60);
    if d > 0 {
        trf("dash6.up_dh", &[&d, &h])
    } else if h > 0 {
        trf("dash6.up_hm", &[&h, &m])
    } else {
        trf("dash6.up_m", &[&m])
    }
}

fn desktop_name(d: &str) -> String {
    let d = match d {
        "KDE" | "plasma" | "kde" => "KDE Plasma",
        "" => "",
        other => other,
    };
    let session = match std::env::var("XDG_SESSION_TYPE").unwrap_or_default().as_str() {
        "wayland" => "Wayland",
        "x11" => "X11",
        _ => "",
    };
    [d, session].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ")
}

/// What this PC is, one fact a line.
fn this_pc(ctx: &Rc<Ctx>, room: &gtk::Box, storage: &gtk::Box, foot: &gtk::Label) {
    // screenshots (ANDALUS_CENTER_FAKE_DASH) show no real machine name
    let name = if dashinfo::fake() { "andalus-pc".to_string() } else if ctx.hostname.is_empty() { tr("dash.system").to_string() } else { ctx.hostname.clone() };
    room.append(&super::home::heading(&name));
    let hw = &ctx.hw;
    let mut facts = vec![(tr("pre.os"), [ctx.sys.os_name.clone(), desktop_name(&ctx.sys.desktop)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "), String::new()), (tr("dash6.cpu"), dashinfo::short_cpu(&hw.cpu), hw.cpu.clone())];
    facts.extend(hw.gpus.iter().map(|g| (tr("dash6.gpu"), dashinfo::short_gpu(g), g.clone())));
    facts.extend([
        // installed memory as sold (the kernel reports a little less: 46.7 GiB of 48 GB)
        (tr("dash6.memory"), if hw.memory_gb > 0.0 { trf("dash6.gib", &[&((hw.memory_gb / 2.0).ceil() * 2.0)]) } else { String::new() }, String::new()),
        (tr("dash6.kernel"), ctx.sys.kernel.clone(), String::new()),
        (tr("dash6.drivers"), if hw.chwd_installed.is_empty() { String::new() } else { widgets::driver_sets(&hw.chwd_installed) }, String::new()),
        (tr("dash6.uptime"), uptime_text(dashinfo::uptime()), String::new()),
    ]);
    for (k, v, tip) in facts.iter().filter(|f| !f.1.is_empty()) {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("was");
        b.append(&widgets::label(k, &["was-key"]));
        let l = super::home::short(v, "need-title");
        l.set_tooltip_text(Some(if tip.is_empty() { v } else { tip }));
        b.append(&l);
        room.append(&b);
    }
    // storage: filled when the disks are read
    let s = adw::Spinner::new();
    s.set_size_request(16, 16);
    s.set_halign(gtk::Align::Start);
    storage.append(&s);
    storage.add_css_class("dash-storage");
    room.append(storage);
    // what a user acts on, not package counts: how long since the last full update
    room.append(foot);
}

fn fill_storage(b: &gtk::Box, disks: &[dashinfo::Disk]) {
    widgets::clear(b);
    if disks.is_empty() {
        return;
    }
    for d in disks {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let k = if disks.len() > 1 { format!("{} · {}", tr("dash6.storage"), ltr(&d.mount)) } else { tr("dash6.storage").to_string() };
        let kl = widgets::label(&k, &["need-title"]);
        kl.set_hexpand(true);
        top.append(&kl);
        let used = widgets::label(&trf("dash6.used_of", &[&size(d.used), &size(d.size)]), &["know-d"]);
        used.set_xalign(1.0);
        top.append(&used);
        v.append(&top);
        let bar = gtk::LevelBar::new();
        bar.add_css_class("dash-disk");
        for o in ["low", "high", "full"] {
            bar.remove_offset_value(Some(o));
        }
        let frac = if d.size > 0 { d.used as f64 / d.size as f64 } else { 0.0 };
        bar.set_value(frac.clamp(0.0, 1.0));
        if d.avail * 10 < d.size {
            bar.add_css_class("low");
        }
        bar.update_property(&[gtk::accessible::Property::Label(&k)]);
        v.append(&bar);
        v.append(&widgets::label(&trf("dash6.free", &[&size(d.avail)]), &["know-d"]));
        b.append(&v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn problems_come_first() {
        let mut v = [Some(Level::Ok), None, Some(Level::Info), Some(Level::Fail), Some(Level::Warn)];
        v.sort_by_key(|l| rank(*l));
        assert_eq!(v, [Some(Level::Fail), Some(Level::Warn), None, Some(Level::Info), Some(Level::Ok)]);
    }

    #[test]
    fn only_snapshots_that_stopped_wait_for_the_user() {
        use andalus_core::safetynet::{Found, State, Where};
        let now = 1_798_139_455;
        let old = State::Last(now - 30 * 86_400);
        let says = |state: State, by_itself| {
            let f = Found { net: Net::System, app: "", name: "Snapper", state, to: Where::SameDisk, count: None, by_itself, desktop: "" };
            let r = Report { list: vec![f], btrfs: true };
            let (l, t, d) = super::super::safety::in_short(&r, now);
            Check::new(counted(l, &r, now), &t, &d)
        };
        assert!(says(old.clone(), Some(true)).waits(), "they came by themselves and stopped");
        assert!(!says(old.clone(), Some(false)).waits(), "made by hand");
        assert!(!says(old, None).waits(), "not known: not claimed");
        assert!(!says(State::NotSetUp, Some(false)).waits());
        assert_eq!(says(State::Last(now - 60), Some(true)).level, Some(Level::Ok));
        assert_eq!(counted(Level::Warn, &Report::default(), now), Level::Info, "no snapshots at all");
    }

    #[test]
    fn ages_in_words() {
        assert_eq!(ago(30), "just now");
        assert_eq!(ago(10 * 60), "10 minutes ago");
        assert_eq!(ago(3 * 3600), "3 hours ago");
        assert_eq!(ago(9 * 86_400), "9 days ago");
        assert_eq!(uptime_text(3 * 3600 + 12 * 60), "3 h 12 min");
        assert_eq!(uptime_text(2 * 86_400 + 4 * 3600), "2 d 4 h");
    }
}
