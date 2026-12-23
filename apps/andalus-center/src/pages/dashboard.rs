//! How this PC is doing and what needs the user: the checks behind the home page's column
//! (pages/home.rs shows them as a headline and a short list), and "All checks" with everything:
//!
//! 1. Status: one headline ("Everything looks good" / "2 things need your attention") over the
//!    checks, problems first: updates, restart due, snapshots, disk space (only when low), failed
//!    services, drivers, the remembered profile. A check that needs the user carries its button.
//! 2. Quick actions: update the system (in the user's terminal), snapshots (Btrfs Assistant, when
//!    installed), install apps, desktop look.
//! 3. This PC: name, system, processor, graphics, memory, kernel, uptime, drivers, storage bars;
//!    the package counts as one quiet line.
//! 4. The last change, with History.
//!
//! Everything is read on worker threads and only read: the update check uses checkupdates' own
//! copy of the sync databases. Results are cached for the session (updates 20 min, the rest one
//! minute, the profile comparison until the context changes); "Check again" refreshes them.
use super::dashinfo::{self, Health, Snap, Updates};
use crate::engine::{self, Ctx, Level};
use crate::i18n::{tr, trf, trn};
use crate::studio::{Mode, Studio};
use crate::widgets::{self, ltr};
use adw::prelude::*;
use andalus_core::apply;
use andalus_core::profile::Profile;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

const UPDATES_TTL: Duration = Duration::from_secs(20 * 60);
const HEALTH_TTL: Duration = Duration::from_secs(60);
/// a snapshot older than this is worth a look
const SNAP_OLD_DAYS: i64 = 14;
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
    updates: Option<(Instant, String, Updates)>,
    updating: bool,
    health: Option<(Instant, Health)>,
    /// the context it was computed with, the profile (TOML), the result
    plan: Option<(Weak<Ctx>, String, PlanState)>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::default();
    static CSS: Cell<bool> = const { Cell::new(false) };
}

fn load_css() {
    if CSS.with(|c| c.replace(true)) {
        return;
    }
    let Some(d) = gdk::Display::default() else { return };
    let p = gtk::CssProvider::new();
    p.load_from_string(include_str!("../dashboard.css"));
    gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 12);
}

#[derive(Clone, PartialEq)]
pub enum Act {
    Update,
    Review,
    Setup,
    Snapshots,
    /// the failed units: their status in a dialog
    Services(Vec<String>),
}

#[derive(Clone)]
pub struct Check {
    /// None = still checking
    pub level: Option<Level>,
    pub title: String,
    pub sub: String,
    pub act: Option<Act>,
    /// (title, subtitle) rows shown when the check is opened (the updates)
    details: Vec<(String, String)>,
    /// an icon of its own instead of the level's (updates, restart), with its colour class
    icon: Option<(&'static str, &'static str)>,
    /// its place in the list when not the level's (see [`rank`])
    prio: Option<u8>,
    /// the check itself could not be done: nothing is known, which is not "fine"
    pub unsure: bool,
}

impl Check {
    fn new(level: Level, title: &str, sub: &str) -> Check {
        Check { level: Some(level), title: title.into(), sub: sub.into(), act: None, details: vec![], icon: None, prio: None, unsure: false }
    }
    fn pending(title: &str) -> Check {
        Check { level: None, title: title.into(), sub: String::new(), act: None, details: vec![], icon: None, prio: None, unsure: false }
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
    /// Whether it waits for the user: a problem, or an important update. (Ordinary updates come
    /// every day here; they are mentioned, not counted.)
    pub fn waits(&self) -> bool {
        matches!(self.level, Some(Level::Warn | Level::Fail)) || (self.act == Some(Act::Update) && place(self) == 2)
    }
}

/// Problems first; then important updates, what is still being checked, notes, and what is fine.
fn rank(l: Option<Level>) -> u8 {
    match l {
        Some(Level::Fail) => 0,
        Some(Level::Warn) => 1,
        None => 3,
        Some(Level::Info) => 4,
        Some(Level::Ok) => 5,
    }
}

/// Where a check goes in the list: its own place (important updates: 2) or its level's.
pub fn place(c: &Check) -> u8 {
    c.prio.unwrap_or_else(|| rank(c.level))
}

/// Ordinary updates (neutral), important ones (ink, their own icon), and the restart after a
/// kernel update (the attention colour): the update rows' icons.
const ICON_UPDATES: (&str, &str) = ("studio-update-symbolic", "level-info");
const ICON_IMPORTANT: (&str, &str) = ("studio-update-important-symbolic", "level-notice");
const ICON_RESTART: (&str, &str) = ("studio-system-reboot-symbolic", "level-warn");
/// CachyOS's announcements (big changes are posted there first)
const NEWS_URL: &str = "https://cachyos.org/blog/";

/// Shows the checks another way than the status card (the home page).
pub type View = Box<dyn Fn(&Rc<Board>, &BTreeMap<&'static str, Check>)>;

pub struct Board {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    head_icon: gtk::Box,
    head_title: gtk::Label,
    head_sub: gtk::Label,
    list: gtk::ListBox,
    storage: gtk::Box,
    /// "Last full update: 9 days ago", under the storage
    foot: gtk::Label,
    /// the good-practice line under the checks, while updates are waiting
    tip: gtk::Box,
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
    let board = status_card(st, ctx, &crate::column::Cols::new());
    board.view.replace(Some(view));
    board.set_static_checks();
    board.render();
    board.load_profile();
    board.load_health(false);
    board.load_updates(false);
    board
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    load_css();
    let (sc, body) = widgets::page(tr("page.status"), tr("dash6.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let cols = crate::column::Cols::new();
        body.append(&cols);
        let board = status_card(st, ctx, &cols);
        let g = widgets::group(tr("dash.system"), "");
        g.add(&this_pc(ctx, &board.storage, &board.foot));
        cols.append(&g);
        cols.append(&last_change(st));
        st.keep(board.clone());
        board.set_static_checks();
        board.render();
        board.load_profile();
        board.load_health(false);
        board.load_updates(false);
    });
    sc.upcast()
}

// ---------------------------------------------------------------- status

fn status_card(st: &Rc<Studio>, ctx: &Rc<Ctx>, body: &crate::column::Cols) -> Rc<Board> {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("card");
    card.add_css_class("dash-status");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    head.add_css_class("dash-head");
    let icon = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    icon.set_valign(gtk::Align::Center);
    icon.add_css_class("dash-head-icon");
    head.append(&icon);
    let txt = gtk::Box::new(gtk::Orientation::Vertical, 2);
    txt.set_hexpand(true);
    txt.set_valign(gtk::Align::Center);
    let title = widgets::label("", &["dash-headline"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    let sub = widgets::label("", &["dash-checked"]);
    txt.append(&title);
    txt.append(&sub);
    head.append(&txt);
    let again = gtk::Button::from_icon_name("studio-view-refresh-symbolic");
    again.add_css_class("flat");
    again.set_valign(gtk::Align::Center);
    again.set_tooltip_text(Some(tr("dash6.check_again")));
    again.update_property(&[gtk::accessible::Property::Label(tr("dash6.check_again"))]);
    head.append(&again);
    card.append(&head);
    let list = widgets::boxed_list();
    list.add_css_class("dash-checks");
    card.append(&list);
    let tip = update_tip(st);
    card.append(&tip);
    body.append(&card);
    let storage = gtk::Box::new(gtk::Orientation::Vertical, 14);
    let profile = crate::config::last_profile().map(|p| {
        let name = crate::config::display_name(&p.name);
        (p, name)
    });
    let b = Rc::new(Board {
        st: Rc::downgrade(st),
        ctx: ctx.clone(),
        head_icon: icon,
        head_title: title,
        head_sub: sub,
        list,
        storage,
        foot: {
            let f = widgets::label("", &["dash-foot"]);
            f.set_visible(false);
            f
        },
        tip,
        checks: RefCell::default(),
        profile,
        checked_at: RefCell::default(),
        view: RefCell::new(None),
    });
    let w = Rc::downgrade(&b);
    again.connect_clicked(move |_| {
        if let Some(b) = w.upgrade() {
            b.load_health(true);
            b.load_updates(true);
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
        self.set("1-updates", Some(Check::pending(tr("dash6.upd_checking"))));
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

    fn render(self: &Rc<Self>) {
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
        if c.details.is_empty() {
            let r = widgets::action_row(&c.title, &c.sub);
            r.add_prefix(&prefix);
            if let Some(b) = button {
                r.add_suffix(&b);
            }
            r.upcast()
        } else {
            let r = adw::ExpanderRow::new();
            r.set_use_markup(false);
            r.set_title(&c.title);
            r.set_subtitle(&c.sub);
            r.add_prefix(&prefix);
            if let Some(b) = button {
                r.add_suffix(&b);
            }
            for (t, s) in &c.details {
                let d = widgets::action_row(t, s);
                d.add_css_class("dash-detail");
                r.add_row(&d);
            }
            r.upcast()
        }
    }

    pub fn button(self: &Rc<Self>, a: &Act) -> Option<gtk::Button> {
        let text = match a {
            Act::Update => tr("dash6.update"),
            Act::Review => tr("dash.review"),
            Act::Setup => tr("dash.start_setup"),
            Act::Snapshots => {
                gio::DesktopAppInfo::new(SNAPSHOT_APP)?;
                tr("dash6.snaps")
            }
            Act::Services(_) => tr("p6.details"),
        };
        let b = widgets::pill_button(text, false);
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
            Act::Update => update_system(&st),
            Act::Snapshots => open_snapshots(&st),
            Act::Setup => st.set_mode(Mode::Wizard, "welcome"),
            Act::Services(units) => services_dialog(&st, units.clone()),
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
            PlanState::Pending(n) => Check::new(Level::Warn, &trn("dash.pending", n, &[]), &trf("dash.pending_d", &[&name])).act(Act::Review),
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
            c.health.as_ref().filter(|(t, _)| t.elapsed() < HEALTH_TTL).map(|(_, h)| h.clone())
        });
        if let Some(h) = hit {
            self.show_health(&h);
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
            CACHE.with(|c| c.borrow_mut().health = Some((Instant::now(), h.clone())));
            b.show_health(&h);
        });
    }

    fn show_health(self: &Rc<Self>, h: &Health) {
        self.set("0-restart", h.restart.as_ref().map(|k| Check::new(Level::Warn, tr("dash6.restart"), &trf("dash6.restart_d", &[&ltr(k)])).icon(ICON_RESTART.0, ICON_RESTART.1)));
        let snap = match &h.snap {
            Snap::Last(date, desc) => {
                let age = age_secs(date);
                let rel = age.map(ago).unwrap_or_else(|| ltr(date));
                // snapper's own words for its automatic snapshots say nothing to a user
                let desc = match desc.as_str() {
                    "" => String::new(),
                    "timeline" | "boot" => tr("p6.snap_auto").to_string(),
                    d => ltr(d),
                };
                if age.is_some_and(|a| a > SNAP_OLD_DAYS * 86_400) {
                    Check::new(Level::Warn, &trf("dash6.snap_last", &[&rel]), &trf("dash6.snap_old_d", &[&desc])).act(Act::Snapshots)
                } else {
                    Check::new(Level::Ok, &trf("dash6.snap_last", &[&rel]), &desc)
                }
            }
            Snap::On => Check::new(Level::Ok, tr("dash6.snap_on"), tr("dash6.snap_on_d")),
            Snap::Off => Check::new(Level::Warn, tr("dash6.snap_off"), tr("pre.snapshots.hint")),
        };
        self.set("3-snapshots", Some(snap));
        let low = h.disks.iter().find(|d| d.avail < 20 << 30 || d.avail * 10 < d.size);
        self.set(
            "4-disk",
            low.map(|d| Check::new(if d.avail < 5 << 30 { Level::Fail } else { Level::Warn }, tr("dash6.disk_low"), &trf("dash6.disk_low_d", &[&size(d.avail), &ltr(&d.mount)]))),
        );
        let svc = if h.failed_units.is_empty() {
            Check::new(Level::Ok, tr("dash6.svc_ok"), tr("dash6.svc_ok_d"))
        } else {
            Check::new(Level::Fail, &trn("dash6.failed", h.failed_units.len(), &[]), &ltr(&h.failed_units.join(", "))).act(Act::Services(h.failed_units.clone()))
        };
        self.set("5-services", Some(svc));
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

    fn load_updates(self: &Rc<Self>, force: bool) {
        let (hit, busy) = CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if force && !c.updating {
                c.updates = None;
            }
            (c.updates.as_ref().filter(|(t, _, _)| t.elapsed() < UPDATES_TTL).map(|(_, at, u)| (at.clone(), u.clone())), c.updating)
        });
        if let Some((at, u)) = hit {
            self.show_updates(&at, &u);
            return;
        }
        let Some(st) = self.st.upgrade() else { return };
        self.set("1-updates", Some(Check::pending(tr("dash6.upd_checking"))));
        self.render();
        let b = self.clone();
        if busy {
            // a check from an earlier visit is still running: wait for its result
            st.spawn(async move {
                loop {
                    glib::timeout_future(Duration::from_millis(250)).await;
                    let r = CACHE.with(|c| {
                        let c = c.borrow();
                        if c.updating {
                            None
                        } else {
                            Some(c.updates.as_ref().map(|(_, at, u)| (at.clone(), u.clone())))
                        }
                    });
                    if let Some(r) = r {
                        let (at, u) = r.unwrap_or_else(|| (String::new(), Updates { failed: true, ..Default::default() }));
                        b.show_updates(&at, &u);
                        return;
                    }
                }
            });
            return;
        }
        CACHE.with(|c| c.borrow_mut().updating = true);
        st.spawn(async move {
            let u = engine::bg(dashinfo::updates).await;
            let at = glib::DateTime::now_local().ok().and_then(|d| d.format("%H:%M").ok()).map(|s| s.to_string()).unwrap_or_default();
            CACHE.with(|c| {
                let mut c = c.borrow_mut();
                c.updating = false;
                c.updates = Some((Instant::now(), at.clone(), u.clone()));
            });
            b.show_updates(&at, &u);
        });
    }

    fn show_updates(self: &Rc<Self>, at: &str, u: &Updates) {
        self.checked_at.replace(at.to_string());
        let (imp, rest) = dashinfo::split_updates(&u.repo);
        let n = u.total();
        self.tip.set_visible(n > 0);
        if n == 0 {
            let c = if u.failed { Check::new(Level::Info, tr("dash6.upd_fail"), tr("dash6.upd_fail_d")).unsure() } else { Check::new(Level::Ok, tr("dash6.upd_none"), tr("dash6.upd_none_d")) };
            self.set("1-updates", Some(c));
            self.set("1-updates-imp", None);
            self.render();
            return;
        }
        // the important ones by name, with the Update button
        if imp.is_empty() {
            self.set("1-updates-imp", None);
        } else {
            let names = dashinfo::important_names(&imp);
            let mut c = Check::new(Level::Info, &important_title(&names), tr("dash7.imp_d")).icon(ICON_IMPORTANT.0, ICON_IMPORTANT.1).act(Act::Update);
            c.prio = Some(2);
            c.details = details(imp.iter().map(|(_, p)| p), &[]);
            self.set("1-updates-imp", Some(c));
        }
        // everything else, quietly: the repositories' and the AUR's
        let others = rest.len() + u.aur.len();
        if others == 0 {
            self.set("1-updates", None);
        } else {
            let title = if imp.is_empty() { trn("dash6.updates", others, &[]) } else { trn("dash7.others", others, &[]) };
            let src = match (rest.len(), u.aur.len()) {
                (_, 0) => tr("dash6.upd_repo").to_string(),
                (0, _) => tr("dash6.upd_aur").to_string(),
                (r, a) => trf("dash6.upd_src", &[&r, &a]),
            };
            let mut c = Check::new(Level::Info, &title, &src).icon(ICON_UPDATES.0, ICON_UPDATES.1);
            if imp.is_empty() {
                c = c.act(Act::Update);
            }
            c.details = details(rest.iter(), &u.aur);
            self.set("1-updates", Some(c));
        }
        self.render();
    }
}

/// The packages of an update row: name, "old → new" (AUR ones marked), at most 40.
fn details<'a>(repo: impl Iterator<Item = &'a dashinfo::Update>, aur: &'a [dashinfo::Update]) -> Vec<(String, String)> {
    const SHOWN: usize = 40;
    let arrow = if crate::i18n::is_arabic() { "←" } else { "→" };
    let all: Vec<(&dashinfo::Update, bool)> = repo.map(|p| (p, false)).chain(aur.iter().map(|p| (p, true))).collect();
    let mut v: Vec<(String, String)> = all
        .iter()
        .take(SHOWN)
        .map(|(p, is_aur)| {
            let name = if *is_aur { format!("{} · AUR", p.name) } else { p.name.clone() };
            (ltr(&name), format!("{} {arrow} {}", ltr(&p.old), ltr(&p.new)))
        })
        .collect();
    if all.len() > SHOWN {
        v.push((trn("dash6.more", all.len() - SHOWN, &[]), String::new()));
    }
    v
}

/// "Kernel 7.3.11 and Mesa are waiting"; three names at most, then "and 2 more".
fn important_title(names: &[dashinfo::Name]) -> String {
    use dashinfo::Name;
    let word = |n: &Name| -> String {
        match n {
            Name::Kernel(v) => trf("dash7.kernel_v", &[&ltr(v)]),
            Name::Nvidia => tr("dash7.nvidia").into(),
            Name::Vulkan => tr("dash7.vulkan").into(),
            Name::Keyrings => tr("dash7.keyrings").into(),
            Name::Firmware => tr("dash7.firmware").into(),
            Name::Microcode => tr("dash7.microcode").into(),
            Name::Plain(p) => ltr(p),
        }
    };
    let words: Vec<String> = names.iter().map(word).collect();
    let (sep, and) = (tr("dash7.sep"), tr("dash7.and"));
    let list = if words.len() > 3 {
        format!("{} {}", words[..2].join(sep), trn("dash6.more", words.len() - 2, &[]))
    } else {
        match words.as_slice() {
            [] => String::new(),
            [a] => a.clone(),
            [rest @ .., last] => format!("{}{and}{last}", rest.join(sep)),
        }
    };
    let t = if names.len() == 1 && !matches!(names[0], Name::Keyrings | Name::Vulkan) { trf("dash7.imp_one", &[&list]) } else { trf("dash7.imp_many", &[&list]) };
    // English starts with a capital ("Kernel 7.3.11 …"); a product name keeps its own ("systemd")
    if matches!(names.first(), Some(Name::Plain(_))) {
        return t;
    }
    let mut c = t.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => t,
    }
}

/// One quiet line of good practice under the checks, while updates are waiting: how often, the
/// news before big ones, a snapshot first.
fn update_tip(st: &Rc<Studio>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.add_css_class("dash-tip");
    let i = gtk::Image::from_icon_name("studio-tip-symbolic");
    i.set_pixel_size(16);
    i.set_valign(gtk::Align::Center);
    i.add_css_class("level-info");
    b.append(&i);
    let l = widgets::label(tr("dash7.tip"), &["dash-tip-text"]);
    l.set_wrap(true);
    l.set_hexpand(true);
    l.set_valign(gtk::Align::Center);
    b.append(&l);
    let news = gtk::Button::with_label(tr("dash7.news"));
    news.add_css_class("flat");
    news.add_css_class("dash-tip-link");
    news.set_valign(gtk::Align::Center);
    news.set_tooltip_text(Some(NEWS_URL));
    let w = Rc::downgrade(st);
    news.connect_clicked(move |_| {
        let Some(st) = w.upgrade() else { return };
        let st2 = st.clone();
        gtk::UriLauncher::new(NEWS_URL).launch(Some(&st.win), gio::Cancellable::NONE, move |r| {
            if let Err(e) = r {
                st2.toast(&e.to_string());
            }
        });
    });
    b.append(&news);
    b.set_visible(false);
    b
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

fn update_system(st: &Rc<Studio>) {
    if dashinfo::fake() {
        st.toast(tr("dash6.update_opened"));
        return;
    }
    const SCRIPT: &str = r#"printf '\033[1mAndalus Center - system update\033[0m\n\n'
if command -v paru >/dev/null 2>&1; then paru -Syu; else sudo pacman -Syu; fi
s=$?; echo
if [ "$s" -eq 0 ]; then echo "Done. Press Enter to close this window."; else echo "Stopped (code $s). Press Enter to close this window."; fi
read -r _"#;
    match crate::runner::open_in_terminal(SCRIPT) {
        Ok(()) => {
            // the next visit (or Check again) looks again
            CACHE.with(|c| c.borrow_mut().updates = None);
            st.toast(tr("dash6.update_opened"));
        }
        Err(e) => st.toast(&e),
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

fn fact(k: &str, v: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
    b.set_hexpand(true);
    b.append(&widgets::label(k, &["dash-k"]));
    let l = widgets::label(if v.is_empty() { "—" } else { v }, &["dash-v"]);
    l.set_selectable(true);
    l.set_can_focus(false);
    b.append(&l);
    b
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

fn this_pc(ctx: &Rc<Ctx>, storage: &gtk::Box, foot: &gtk::Label) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 18);
    card.add_css_class("card");
    card.add_css_class("dash-pc");
    // name and system
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    let tile = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tile.add_css_class("dash-pc-icon");
    tile.set_valign(gtk::Align::Center);
    tile.set_hexpand(false);
    let i = gtk::Image::from_icon_name("studio-computer-symbolic");
    i.set_pixel_size(24);
    i.set_size_request(44, 44);
    tile.append(&i);
    head.append(&tile);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 2);
    t.set_valign(gtk::Align::Center);
    // screenshots (ANDALUS_CENTER_FAKE_DASH) show no real machine name
    let name = if dashinfo::fake() { "andalus-pc".to_string() } else if ctx.hostname.is_empty() { "—".to_string() } else { ctx.hostname.clone() };
    t.append(&widgets::label(&name, &["dash-pc-name"]));
    let sys = [ctx.sys.os_name.clone(), desktop_name(&ctx.sys.desktop)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    t.append(&widgets::label(&sys, &["dash-k"]));
    head.append(&t);
    card.append(&head);
    // facts, two a line
    let hw = &ctx.hw;
    let gpus: Vec<String> = hw.gpus.iter().map(|g| dashinfo::short_gpu(g)).collect();
    let facts = [
        (tr("dash6.cpu"), dashinfo::short_cpu(&hw.cpu)),
        (tr("dash6.gpu"), gpus.join("\n")),
        // installed memory as sold (the kernel reports a little less: 46.7 GiB of 48 GB)
        (tr("dash6.memory"), if hw.memory_gb > 0.0 { trf("dash6.gib", &[&((hw.memory_gb / 2.0).ceil() * 2.0)]) } else { String::new() }),
        (tr("dash6.kernel"), ctx.sys.kernel.clone()),
        (tr("dash6.uptime"), uptime_text(dashinfo::uptime())),
        (tr("dash6.drivers"), if hw.chwd_installed.is_empty() { String::new() } else { widgets::driver_sets(&hw.chwd_installed) }),
    ];
    let grid = gtk::Grid::new();
    grid.set_column_spacing(24);
    grid.set_row_spacing(14);
    grid.set_column_homogeneous(true);
    for (n, (k, v)) in facts.iter().enumerate() {
        let f = fact(k, v);
        if *k == tr("dash6.gpu") && !hw.gpus.is_empty() {
            f.set_tooltip_text(Some(&hw.gpus.join("\n")));
        }
        grid.attach(&f, (n % 2) as i32, (n / 2) as i32, 1, 1);
    }
    card.append(&grid);
    card.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    // storage: filled when the disks are read
    let s = adw::Spinner::new();
    s.set_size_request(16, 16);
    s.set_halign(gtk::Align::Start);
    storage.append(&s);
    card.append(storage);
    // what a user acts on, not package counts: how long since the last full update
    card.append(foot);
    card
}

fn fill_storage(b: &gtk::Box, disks: &[dashinfo::Disk]) {
    widgets::clear(b);
    if disks.is_empty() {
        b.append(&fact(tr("dash6.storage"), ""));
        return;
    }
    for d in disks {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let k = if disks.len() > 1 { format!("{} · {}", tr("dash6.storage"), ltr(&d.mount)) } else { tr("dash6.storage").to_string() };
        let kl = widgets::label(&k, &["dash-v", "dash-storage-k"]);
        kl.set_hexpand(true);
        top.append(&kl);
        let used = widgets::label(&trf("dash6.used_of", &[&size(d.used), &size(d.size)]), &["dash-k"]);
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
        v.append(&widgets::label(&trf("dash6.free", &[&size(d.avail)]), &["dash-foot"]));
        b.append(&v);
    }
}

// ---------------------------------------------------------------- the last change

fn last_change(st: &Rc<Studio>) -> adw::PreferencesGroup {
    let h = widgets::group(tr("dash.last"), "");
    let (st3, h2) = (st.clone(), h.clone());
    st.spawn(async move {
        let (runs, journal) = engine::bg(|| (apply::runs(), apply::read_journal())).await;
        match runs.first() {
            Some(r) => {
                let n = journal.iter().filter(|e| &e.run == r).count();
                let row = widgets::action_row(&widgets::date(r), &trn("hist.changes", n, &[r]));
                row.add_prefix(&widgets::sym("studio-document-open-recent-symbolic"));
                let b = widgets::row_button(tr("dash.history"));
                let w = Rc::downgrade(&st3);
                b.connect_clicked(move |_| {
                    if let Some(st) = w.upgrade() {
                        st.go("history");
                    }
                });
                row.add_suffix(&b);
                h2.add(&row);
            }
            None => h2.add(&widgets::action_row(tr("hist.none"), tr("hist.none_d"))),
        }
    });
    h
}

/// A failed service's status (read-only `systemctl status`), and how to try it again.
fn services_dialog(st: &Rc<Studio>, units: Vec<String>) {
    let d = adw::AlertDialog::new(Some(&trn("dash6.failed", units.len(), &[])), Some(tr("p6.svc_d")));
    let l = widgets::label(tr("rev.working"), &["mono", "plan-text"]);
    l.set_selectable(true);
    l.set_direction(gtk::TextDirection::Ltr);
    l.set_xalign(0.0);
    l.set_valign(gtk::Align::Start);
    l.set_margin_start(10);
    l.set_margin_end(10);
    l.set_margin_top(8);
    l.set_margin_bottom(8);
    let sc = gtk::ScrolledWindow::builder().child(&l).min_content_height(200).max_content_height(320).min_content_width(520).build();
    let f = gtk::Frame::new(None);
    f.add_css_class("log-frame");
    f.set_child(Some(&sc));
    d.set_extra_child(Some(&f));
    d.add_response("close", tr("common.close"));
    d.set_close_response("close");
    d.present(Some(&st.win));
    st.spawn(async move {
        let text = engine::bg(move || units.iter().map(|u| dashinfo::unit_status(u)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")).await;
        l.set_label(if text.trim().is_empty() { tr("a6.no_log") } else { &text });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn problems_come_first() {
        let mut v = [Some(Level::Ok), None, Some(Level::Info), Some(Level::Fail), Some(Level::Warn)];
        v.sort_by_key(|l| rank(*l));
        assert_eq!(v, [Some(Level::Fail), Some(Level::Warn), None, Some(Level::Info), Some(Level::Ok)]);
        // important updates: after problems, before what is still being checked
        let mut imp = Check::new(Level::Info, "", "");
        imp.prio = Some(2);
        assert!(place(&imp) > rank(Some(Level::Warn)) && place(&imp) < rank(None));
    }

    #[test]
    fn important_updates_in_words() {
        use dashinfo::Name;
        assert_eq!(important_title(&[Name::Kernel("7.3.11".into()), Name::Plain("Mesa".into())]), "Kernel 7.3.11 and Mesa are waiting");
        assert_eq!(important_title(&[Name::Nvidia]), "NVIDIA driver is waiting");
        assert_eq!(important_title(&[Name::Plain("systemd".into())]), "systemd is waiting");
        assert_eq!(important_title(&[Name::Kernel("7.3.11".into()), Name::Plain("Mesa".into()), Name::Keyrings]), "Kernel 7.3.11, Mesa and package keyrings are waiting");
        assert_eq!(
            important_title(&[Name::Kernel("7.3.11".into()), Name::Plain("Mesa".into()), Name::Keyrings, Name::Firmware]),
            "Kernel 7.3.11, Mesa and 2 more are waiting"
        );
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
