//! The window, its two shells (setup wizard with a step list, control center with a sidebar),
//! navigation, shared state and keyboard shortcuts.
use crate::leaf::Leaf;
use crate::apply_view::ApplyView;
use crate::config::Settings;
use crate::engine::{self, Ctx};
use crate::i18n::tr;
use crate::rail::{self, Rail};
use crate::court::Ground;
use crate::runner::Fake;
use crate::theme;
use crate::Args;
use adw::prelude::*;
use andalus_core::plan::Plan;
use andalus_core::profile::Profile;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::future::Future;
use std::rc::Rc;

pub const APP_ID: &str = "org.andalus.Center";

type Waiter = Box<dyn FnOnce(&Rc<Studio>, &Rc<Ctx>)>;
/// Called instead when the context could not be loaded.
type FailWaiter = Box<dyn FnOnce(&Rc<Studio>)>;
/// What `fill_when_ready` fills a page with, kept for Retry.
type Fill = Rc<RefCell<Option<Box<dyn FnOnce(&Rc<Studio>, &Rc<Ctx>, &gtk::Box)>>>>;
type OnPart = Rc<dyn Fn(&str) -> bool>;
type Handler = Box<dyn Fn(&Rc<Studio>)>;

/// The first setup, in order (steps.rs shows it, tour.rs has the answers).
pub const STEPS: &[&str] = &["welcome", "everyday", "uses", "look", "comfort", "review", "apply", "done"];
/// The Review step: one goes back from it and from those before it, never from a run or its end.
pub const REVIEW: usize = 5;
/// A page of the control center: a place in the rail or a page opened from one (and not a step).
pub fn is_center(page: &str) -> bool {
    page == crate::order::THING || (page == "kit" && crate::kit::on_show()) || crate::rail::places().any(|p| p == crate::rail::place_of(page))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Wizard,
    Center,
}

/// What the Review / Apply pages work on.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)] // one value at a time; a profile is the common case
pub enum Pending {
    /// a profile; `setup` = the full wizard profile (it replaces the remembered one); `next`: what
    /// there is to do when all of it worked, a button's text and the page it opens
    Profile { profile: Profile, setup: bool, title: String, next: Option<(String, String)> },
    /// `one`: only this setting of it
    Undo { run: String, one: Option<String> },
}

/// The result of the last apply, for the Done page.
#[derive(Debug, Clone)]
pub struct Summary {
    pub run: String,
    pub done: usize,
    pub skipped: usize,
    pub failed: usize,
    /// what it brought that is only in use after a restart or a new sign-in
    pub due: andalus_core::updates::Due,
    pub simulated: bool,
    pub undo: bool,
    /// it began with the full system update; and the person had added that
    pub updated: bool,
    pub update_added: bool,
    /// seconds the run took
    pub took: u64,
    /// item by item: apps, removals, settings, failures and the log (Done page)
    pub report: Option<Rc<crate::changes::Report>>,
}

/// Chosen but not reviewed: it stays when another page is opened, until it is applied or dropped.
#[derive(Default)]
pub struct Waiting {
    pub tweaks: BTreeSet<String>,
    /// the look: an option for each group
    pub look: std::collections::BTreeMap<String, String>,
    /// catalog apps to install, and installed ones to remove
    pub apps: BTreeSet<String>,
    pub remove: BTreeSet<String>,
    /// programs of "On this PC" to take out: by their id there, the name and the packages
    pub out: std::collections::BTreeMap<String, (String, Vec<String>)>,
    /// role -> the app of `apps` that becomes the default for it
    pub defaults: std::collections::BTreeMap<String, String>,
    /// other installed apps of these roles that are to go (ids of `roles::Other`)
    pub replace: BTreeSet<String>,
    /// the open tabs of the pages
    pub tweaks_tab: Option<String>,
    pub look_tab: Option<String>,
    pub apps_tab: Option<String>,
}

impl Waiting {
    pub fn len(&self) -> usize {
        self.tweaks.len() + self.look.len() + self.apps_len()
    }

    /// What waits on the Apps page (a new default belongs to its app).
    pub fn apps_len(&self) -> usize {
        self.apps.len() + self.remove.len() + self.replace.len() + self.out.len()
    }

    /// Another app for a job (it comes when it is missing), or none: `now` keeps it, and stays.
    pub fn pick(&mut self, role: &str, app: Option<&str>, now: &str) {
        if let Some(old) = self.defaults.remove(role) {
            if !self.defaults.values().any(|a| *a == old) {
                self.apps.remove(&old);
            }
        }
        match app {
            Some(a) => {
                self.apps.insert(a.into());
                self.remove.remove(a);
                self.defaults.insert(role.into(), a.into());
            }
            None => {
                self.replace.remove(now);
            }
        }
    }

    pub fn drop(&mut self) {
        self.tweaks.clear();
        self.look.clear();
        self.drop_apps();
    }

    pub fn drop_apps(&mut self) {
        self.apps.clear();
        self.remove.clear();
        self.out.clear();
        self.defaults.clear();
        self.replace.clear();
    }

    /// What was carried out meanwhile waits no longer.
    pub fn carried_out(&mut self, ctx: &Ctx) {
        self.apps.retain(|a| !ctx.installed.contains_key(a));
        self.remove.retain(|a| ctx.installed.contains_key(a));
        self.out.retain(|_, (_, p)| p.iter().any(|p| ctx.sys.packages.contains_key(p) || ctx.sys.flatpaks.contains(p)));
    }

    /// Nothing but programs to take out.
    pub fn only_out(&self) -> bool {
        !self.out.is_empty() && self.out.len() == self.len()
    }

    /// What waits, as the profile the review plans (its English name names the snapshot), and the
    /// title of that review.
    pub fn profile(&self, ctx: &Ctx) -> (Profile, String) {
        // in the order of the data
        // (a single step that a chosen bundle does already is left to the bundle)
        let own = |id: &str| self.tweaks.contains(id) && !ctx.included_in(id).is_some_and(|b| self.tweaks.contains(&b.id));
        let tweaks: Vec<String> = ctx.tweaks.iter().map(|t| &t.id).filter(|id| own(id) || self.look.values().any(|l| l == *id)).cloned().collect();
        let (name, title) = match (self.tweaks.is_empty(), self.look.is_empty()) {
            (true, true) => ("Apps".to_string(), tr("capps.profile")),
            _ if self.apps_len() > 0 => ("Changes".to_string(), tr("wait.title")),
            (false, true) => ("Tweaks".to_string(), tr("page.tweaks")),
            (true, false) if self.look.len() == 1 => (format!("Look: {}", tweaks.first().and_then(|id| ctx.tweak(id)).map_or("", |t| t.name.as_str())), tr("page.look")),
            (true, false) => ("Look".to_string(), tr("page.look")),
            _ => ("Changes".to_string(), tr("wait.title")),
        };
        let mut remove: Vec<String> = vec![];
        for a in self.remove.iter().filter_map(|id| ctx.cat.app(id)) {
            if ctx.installed.get(&a.id) == Some(&"flatpak") {
                remove.push(a.packages.flatpak.clone());
                continue;
            }
            for real in a.packages.pacman.iter().chain(&a.packages.aur).flat_map(|p| ctx.sys.satisfied_by(p)) {
                if !remove.contains(&real) {
                    remove.push(real);
                }
            }
        }
        for p in self.out.values().flat_map(|o| &o.1) {
            if !remove.contains(p) {
                remove.push(p.clone());
            }
        }
        // the others of a role stay, except those that were chosen to go
        let keep = if self.replace.is_empty() {
            vec![]
        } else {
            let all = andalus_core::roles::role_sets(&ctx.cat, &ctx.sys, &self.apps, &self.defaults);
            all.iter().flat_map(|s| &s.others).map(|o| o.id.clone()).filter(|id| !self.replace.contains(id)).collect()
        };
        let p = Profile { name, tweaks, apps: self.apps.iter().cloned().collect(), remove, replace_defaults: !self.replace.is_empty(), keep, defaults: self.defaults.clone(), ..Default::default() };
        (p, title.to_string())
    }
}

struct Shell {
    ground: Ground,
    sky: crate::sky::Sky,
    toast: adw::ToastOverlay,
    stack: gtk::Stack,
    /// turns from page to page
    leaf: Leaf,
    /// "Back" above a page that is opened from another one
    up: gtk::Button,
    /// under the search: the parts of the place that is open
    strip: gtk::Box,
    wrong: gtk::Button,
    bar: gtk::Box,
    /// the bar lies over the foot of the page, and only while something waits: nothing on the page
    /// moves when it comes and goes
    sill: gtk::Revealer,
    back: gtk::Button,
    next: gtk::Button,
    counter: gtk::Label,
    /// takes back what waits (the control center's pages)
    drop: gtk::Button,
    /// the setup's steps, its way out, and how much was answered
    steps: Option<crate::steps::Steps>,
    later: gtk::Button,
    answers: gtk::Label,
    /// the control center's places
    rail: Option<Rail>,
}

pub struct Studio {
    me: std::rc::Weak<Studio>,
    pub app: adw::Application,
    pub win: gtk::ApplicationWindow,
    /// what dialogs are presented on (frame.rs)
    pub host: gtk::Widget,
    pub args: Args,
    pub fake: Option<Fake>,
    pub settings: RefCell<Settings>,
    pub known: crate::tour::Known,
    pub ctx: RefCell<Option<Rc<Ctx>>>,
    waiters: RefCell<Vec<Waiter>>,
    fail_waiters: RefCell<Vec<FailWaiter>>,
    /// what waits in the other mode: the setup and the control center choose each for itself
    other: RefCell<Waiting>,
    /// the AUR packages are left out of the next run
    pub skip_aur: Cell<bool>,
    /// the full system update goes along with the next run: only when the person adds it
    pub update_too: Cell<bool>,
    pub mode: Cell<Mode>,
    pub page: RefCell<String>,
    busy: Cell<u32>,
    shell: RefCell<Option<Shell>>,
    on_next: RefCell<Option<Rc<dyn Fn()>>>,
    on_drop: RefCell<Option<Rc<dyn Fn()>>>,
    /// a page with an inside of its own: Esc leaves that first (true when it did)
    on_up: RefCell<Option<Rc<dyn Fn() -> bool>>>,
    /// where Back leads while that inside is open: the window's one Back says it, the page has none
    inside: RefCell<Option<&'static str>>,
    /// opens another part of the place without building the page anew (false: it cannot)
    on_part: RefCell<Option<OnPart>>,
    /// the open part, and the last one of each page that shows several
    pub(crate) part: Cell<Option<&'static crate::order::Part>>,
    parts: RefCell<std::collections::HashMap<String, &'static crate::order::Part>>,
    /// the strip's tabs, and whose they are
    tabs: RefCell<Option<(&'static crate::order::Place, Rc<crate::shelf::Head>)>>,
    /// the pages one came from by a link, the last one last (the rail and the strip begin anew)
    trail: RefCell<Vec<(String, Option<String>)>>,
    anew: Cell<bool>,
    /// what was chosen on the control center's pages and not reviewed yet
    pub waiting: RefCell<Waiting>,
    /// what works at once: under way, and who wants to know
    pub now: crate::now::Now,
    /// the raised bar is up
    raised: Cell<bool>,
    pub pending: RefCell<Option<Pending>>,
    /// the plan the Review page showed for `pending`
    pub plan: RefCell<Option<Plan>>,
    pub apply: RefCell<Option<Rc<ApplyView>>>,
    pub result: RefCell<Option<Summary>>,
    pub running: Cell<bool>,
    /// what got room at its end because the bar lies over it: the margin and the height it had
    room: RefCell<Vec<(glib::WeakRef<gtk::Widget>, i32, i32)>>,
    room_soon: Cell<bool>,
    watched: RefCell<Vec<(glib::WeakRef<gtk::ScrolledWindow>, glib::WeakRef<gtk::Widget>)>>,
    /// "Something wrong?" in the open page's heading; without one it stands at the end of the tabs
    head_wrong: RefCell<glib::WeakRef<gtk::Button>>,
    /// the window may close although something waits
    leaves: Cell<bool>,
    /// the control-center page to go back to from Review
    pub center_return: RefCell<String>,
    pub search: RefCell<Option<gtk::SearchEntry>>,
    serial: Cell<u32>,
    /// where on the page that opens next: a group, a tweak, a word to look for
    open_at: RefCell<Option<String>>,
    /// `open_at` was set for the opening that comes now
    at_set: Cell<bool>,
    pub ctx_error: RefCell<Option<String>>,
    /// state of the current page that its widgets only hold weakly (dropped on navigation);
    /// a page may keep several (the wizard's Apps page: its list and the Andalus card)
    kept: RefCell<Vec<Rc<dyn std::any::Any>>>,
    /// `--page done` with FAKE_APPLY: play the apply, then show Done
    pub auto_done: Cell<bool>,
    /// where a part's page was opened from (home or Performance)
    from: RefCell<String>,
    /// how many things wait for the user on the home page (the rail's number)
    needs: Cell<usize>,
    /// the PC's power modes
    pub power: Rc<crate::power::Power>,
    /// the window's new size is about to be followed, and when that last happened
    fitting: Cell<bool>,
    /// gives the search its width
    find_width: RefCell<Option<Box<dyn Fn()>>>,
    fitted: Cell<Option<std::time::Instant>>,
}

impl Studio {
    pub fn new(app: &adw::Application, args: Args) -> Rc<Studio> {
        let mut settings = Settings::load();
        // ANDALUS_CENTER_TOUR=<json>: these answers were given in the setup (screenshots, tests)
        if let Some(t) = std::env::var("ANDALUS_CENTER_TOUR").ok().and_then(|t| serde_json::from_str(&t).ok()) {
            settings.tour = t;
        }
        let lang = args.lang.clone().unwrap_or_else(|| effective_language(&settings.language).to_string());
        apply_language(&lang);
        let win = gtk::ApplicationWindow::builder()
            .application(app)
            .title(crate::i18n::own_name())
            .icon_name("andalus-center")
            .default_width(args.size.map_or(1180, |s| s.0))
            .default_height(args.size.map_or(800, |s| s.1))
            .width_request(860)
            .height_request(600)
            .build();
        crate::tab::listen(&win);
        let host = crate::frame::host(&win);
        crate::frame::each_dialog(&host, crate::widgets::ways_out);
        let mode = match args.page.as_deref() {
            Some(p) if is_center(p) => Mode::Center,
            Some(_) => Mode::Wizard,
            None if settings.setup_done => Mode::Center,
            None => Mode::Wizard,
        };
        let st = Rc::new_cyclic(|me| Studio {
            me: me.clone(),
            app: app.clone(),
            win,
            host,
            fake: crate::runner::fake_mode(),
            args,
            settings: RefCell::new(settings),
            known: Default::default(),
            ctx: RefCell::new(None),
            waiters: RefCell::new(vec![]),
            fail_waiters: RefCell::new(vec![]),
            other: RefCell::default(),
            skip_aur: Cell::new(false),
            update_too: Cell::new(false),
            mode: Cell::new(mode),
            page: RefCell::new(String::new()),
            busy: Cell::new(0),
            shell: RefCell::new(None),
            on_next: RefCell::new(None),
            on_drop: RefCell::new(None),
            on_up: RefCell::new(None),
            inside: RefCell::default(),
            on_part: RefCell::new(None),
            part: Cell::new(None),
            parts: RefCell::default(),
            tabs: RefCell::default(),
            trail: RefCell::default(),
            anew: Cell::new(false),
            waiting: RefCell::default(),
            now: Default::default(),
            raised: Cell::new(false),
            pending: RefCell::new(None),
            plan: RefCell::new(None),
            apply: RefCell::new(None),
            result: RefCell::new(None),
            running: Cell::new(false),
            room: RefCell::default(),
            room_soon: Cell::new(false),
            watched: RefCell::default(),
            head_wrong: RefCell::default(),
            leaves: Cell::new(false),
            center_return: RefCell::new("dashboard".into()),
            search: RefCell::new(None),
            serial: Cell::new(0),
            open_at: RefCell::new(None),
            at_set: Cell::new(false),
            ctx_error: RefCell::new(None),
            kept: RefCell::new(vec![]),
            auto_done: Cell::new(false),
            from: RefCell::new("perf".into()),
            needs: Cell::new(0),
            power: crate::power::Power::new(),
            fitting: Cell::new(false),
            find_width: RefCell::new(None),
            fitted: Cell::new(None),
        });
        st.install_actions();
        crate::pages::live::say_troubles(&st);
        let w = Rc::downgrade(&st);
        st.win.connect_close_request(move |_| {
            if let Some(st) = w.upgrade() {
                if st.running.get() && st.fake.is_none() {
                    st.toast(tr("toast.busy"));
                    return glib::Propagation::Stop;
                }
                // (what was chosen and not reviewed would be gone)
                if st.mode.get() == Mode::Center && !st.leaves.get() && st.waiting.borrow().len() > 0 {
                    st.ask_leave();
                    return glib::Propagation::Stop;
                }
                // running Troubleshoot tests stop their programs (a vkcube window, a recording)
                // instead of outliving the Center
                crate::pages::ttests::stop_open();
                if st.mode.get() == Mode::Center && !st.settings.borrow().last.is_empty() {
                    st.settings.borrow().save();
                }
            }
            glib::Propagation::Proceed
        });
        let w = st.me.clone();
        st.win.connect_realize(move |win| {
            let w = w.clone();
            if let Some(c) = win.frame_clock() {
                c.connect_after_paint(move |_| {
                    if let Some(st) = w.upgrade() {
                        st.grown_under_the_bar();
                    }
                });
            }
        });
        let w = Rc::downgrade(&st);
        st.win.connect_focus_widget_notify(move |_| {
            // (after the page has scrolled to it by itself)
            for ms in [30, 260] {
                let w = w.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || {
                    if let Some(st) = w.upgrade() {
                        st.not_under_the_bar();
                    }
                });
            }
        });
        // Esc goes up; a popover, a dialog or a search field that uses it itself comes first
        let esc = gtk::EventControllerKey::new();
        esc.set_propagation_phase(gtk::PropagationPhase::Bubble);
        let w = Rc::downgrade(&st);
        esc.connect_key_pressed(move |_, k, _, m| {
            if k == gtk::gdk::Key::Escape && m.is_empty() && w.upgrade().is_some_and(|st| st.go_up()) {
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        st.win.add_controller(esc);
        // (a search field keeps Esc for itself, also when there is nothing in it to clear)
        let esc = gtk::EventControllerKey::new();
        esc.set_propagation_phase(gtk::PropagationPhase::Capture);
        let w = Rc::downgrade(&st);
        esc.connect_key_pressed(move |_, k, _, m| {
            let Some(st) = w.upgrade().filter(|_| k == gtk::gdk::Key::Escape && m.is_empty()) else { return glib::Propagation::Proceed };
            let field = gtk::prelude::GtkWindowExt::focus(&st.win).and_then(|f| f.ancestor(gtk::SearchEntry::static_type())).and_downcast::<gtk::SearchEntry>();
            let free = field.is_some_and(|e| e.text().is_empty() && e.ancestor(adw::Dialog::static_type()).is_none() && e.ancestor(gtk::Popover::static_type()).is_none());
            if free && st.go_up() { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        st.win.add_controller(esc);
        st.load_ctx();
        let first = match st.args.page.clone() {
            Some(p) if p == "done" && st.fake.is_some() => {
                st.auto_done.set(true);
                "apply".into()
            }
            Some(p) => p,
            None if mode == Mode::Center => "dashboard".into(),
            None => st.first_step().into(),
        };
        st.rebuild_to(&first);
        st
    }

    // ---------------------------------------------------------------- background work

    /// Run a future on the UI thread's main loop, counted as "busy" (the screenshot hook waits
    /// until nothing is busy).
    pub fn spawn(self: &Rc<Self>, fut: impl Future<Output = ()> + 'static) {
        self.busy.set(self.busy.get() + 1);
        let st = self.clone();
        glib::spawn_future_local(async move {
            fut.await;
            st.busy.set(st.busy.get().saturating_sub(1));
        });
    }

    pub fn is_busy(&self) -> bool {
        self.busy.get() > 0
    }

    pub fn load_ctx(self: &Rc<Self>) {
        let st = self.clone();
        let early = engine::take_early();
        self.spawn(async move {
            let loaded = match early {
                Some(rx) => engine::bg(move || rx.recv().unwrap_or_else(|_| engine::load())).await,
                None => engine::bg(engine::load).await,
            };
            match loaded {
                Ok(ctx) => {
                    let ctx = Rc::new(ctx);
                    // the wizard's preflight checks, ready before its page is reached
                    if st.mode.get() == Mode::Wizard {
                        let c = ctx.clone();
                        st.spawn(async move {
                            c.preflight().await;
                        });
                    }
                    *st.ctx.borrow_mut() = Some(ctx.clone());
                    st.known.now.replace(None);
                    st.settle();
                    st.fail_waiters.borrow_mut().clear();
                    let ws: Vec<_> = st.waiters.borrow_mut().drain(..).collect();
                    for w in ws {
                        w(&st, &ctx);
                    }
                }
                Err(e) => {
                    // nobody waits forever: the waiters are dropped (an awaited `ctx_ready` gets
                    // None) and every page still loading shows the error with Retry
                    *st.ctx_error.borrow_mut() = Some(e.clone());
                    st.waiters.borrow_mut().clear();
                    let fs: Vec<_> = st.fail_waiters.borrow_mut().drain(..).collect();
                    for f in fs {
                        f(&st);
                    }
                }
            }
        });
    }

    /// Call `f` with the context now, or as soon as it is loaded; never when loading failed
    /// (`f` is dropped then).
    pub fn with_ctx(self: &Rc<Self>, f: impl FnOnce(&Rc<Studio>, &Rc<Ctx>) + 'static) {
        let c = self.ctx.borrow().clone();
        match c {
            Some(c) => f(self, &c),
            None if self.ctx_error.borrow().is_some() => {}
            None => self.waiters.borrow_mut().push(Box::new(f)),
        }
    }

    /// Fill `body` once the context is there (a spinner until then). When it cannot be loaded:
    /// the error and a Retry button, which loads it again and then fills `body`.
    pub fn fill_when_ready(self: &Rc<Self>, body: &gtk::Box, f: impl FnOnce(&Rc<Studio>, &Rc<Ctx>, &gtk::Box) + 'static) {
        let f: Fill = Rc::new(RefCell::new(Some(Box::new(f))));
        self.fill_or_fail(body, f);
    }

    fn fill_or_fail(self: &Rc<Self>, body: &gtk::Box, f: Fill) {
        if self.ctx.borrow().is_none() && self.ctx_error.borrow().is_some() {
            self.show_load_error(body, f);
            return;
        }
        let spin = crate::widgets::spinner_box(tr("common.looking"));
        body.append(&spin);
        let (b, s, f2) = (body.clone(), spin.clone(), f.clone());
        self.with_ctx(move |st, ctx| {
            b.remove(&s);
            st.forget_done(ctx);
            if let Some(f) = f2.borrow_mut().take() {
                f(st, ctx, &b);
            }
        });
        // already filled: no failure can come any more. (A waiter kept here would hold the page's
        // body, and with it every row, for the rest of the run: `fail_waiters` is only emptied
        // by a load.)
        if self.ctx.borrow().is_some() {
            return;
        }
        let b = body.clone();
        self.fail_waiters.borrow_mut().push(Box::new(move |st| {
            b.remove(&spin);
            st.show_load_error(&b, f);
        }));
    }

    /// The settings that were carried out meanwhile wait no longer, whichever page comes next.
    pub fn forget_done(&self, ctx: &Ctx) {
        let gone: Vec<String> = {
            let w = self.waiting.borrow();
            w.tweaks.iter().filter(|id| !crate::choices::possible(&w, ctx, id)).cloned().collect()
        };
        self.waiting.borrow_mut().tweaks.retain(|id| !gone.contains(id));
    }

    /// The context could not be loaded: what went wrong, and Retry.
    fn show_load_error(self: &Rc<Self>, body: &gtk::Box, f: Fill) {
        let why = self.ctx_error.borrow().clone().unwrap_or_default();
        let page = adw::StatusPage::builder()
            .icon_name("studio-status-attention-symbolic")
            .title(tr("err.load"))
            .description(glib::markup_escape_text(&format!("{}\n\n{}", crate::widgets::ltr(&why), tr("err.load_d"))))
            .build();
        page.add_css_class("compact");
        let retry = gtk::Button::with_label(tr("err.retry"));
        retry.add_css_class("pill");
        retry.add_css_class("suggested-action");
        retry.set_halign(gtk::Align::Center);
        page.set_child(Some(&retry));
        body.append(&page);
        let w = Rc::downgrade(self);
        let b = body.clone();
        retry.connect_clicked(move |_| {
            let Some(st) = w.upgrade() else { return };
            b.remove(&page);
            // one new load for every page that shows the error
            if st.ctx_error.borrow_mut().take().is_some() {
                st.load_ctx();
            }
            st.fill_or_fail(&b, f.clone());
        });
    }

    // ---------------------------------------------------------------- shells

    fn rebuild_to(self: &Rc<Self>, page: &str) {
        self.fit();
        let shell = self.build_shell();
        crate::frame::set_content(&self.host, &shell.sky);
        self.fit();
        *self.shell.borrow_mut() = Some(shell);
        glib::idle_add_local_once(crate::config::say);
        self.page.replace(String::new());
        self.go(page);
    }

    /// The window's size decides how large everything is and how the pages are arranged
    /// (theme.rs). True when something changed.
    fn fit(&self) -> bool {
        let (w, h) = if self.win.width() > 0 { (self.win.width(), self.win.height()) } else { self.win.default_size() };
        let u = theme::scale_for(w, h);
        let width = theme::Width::of(w, u);
        let short = theme::is_short(h, u);
        let changed = theme::set_scale(u) | theme::set_room(width, short);
        if let Some(r) = crate::frame::content(&self.host) {
            for c in theme::Width::ALL {
                if c == width { r.add_css_class(c.class()) } else { r.remove_css_class(c.class()) }
            }
            if short { r.add_css_class("short") } else { r.remove_css_class("short") }
        }
        if let Some(f) = self.find_width.borrow().as_ref() {
            f();
        }
        self.lay_up();
        self.lay_tabs();
        self.make_room();
        changed
    }

    /// The window got another size: follow it now, and while it is being dragged a few times a second.
    fn resized(self: &Rc<Self>) {
        if self.fitting.replace(true) {
            return;
        }
        let since = self.fitted.get().map_or(u128::MAX, |t| t.elapsed().as_millis());
        let wait = if since > 160 { 0 } else { 160 - since as u64 };
        let w = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(wait), move || {
            let Some(st) = w.upgrade() else { return };
            st.fitting.set(false);
            if st.fit() {
                st.fitted.set(Some(std::time::Instant::now()));
                if let Some(r) = crate::frame::content(&st.host) {
                    theme::again(&r);
                }
            }
        });
    }

    pub fn rebuild(self: &Rc<Self>) {
        let p = self.page.borrow().clone();
        self.rebuild_to(&p);
    }

    pub fn set_mode(self: &Rc<Self>, mode: Mode, page: &str) {
        if self.running.get() {
            self.toast(tr("toast.busy"));
            return;
        }
        if mode != self.mode.get() {
            // a new run of the wizard (or the control center after it) starts clean: no earlier
            // result locks the step list, no earlier plan or apply view is reused
            self.pending.replace(None);
            self.plan.replace(None);
            self.apply.replace(None);
            self.result.replace(None);
            self.waiting.swap(&self.other);
        }
        self.mode.set(mode);
        if mode == Mode::Wizard {
            // (this PC may be another since: what does each job now is read again)
            self.known.now.replace(None);
            self.settle();
        }
        self.rebuild_to(page);
    }

    pub fn set_language(self: &Rc<Self>, lang: &str) {
        if self.running.get() {
            self.toast(tr("toast.busy"));
            return;
        }
        {
            let mut s = self.settings.borrow_mut();
            s.language = lang.to_string();
            s.save();
        }
        apply_language(lang);
        if let Some(a) = self.win.lookup_action("lang").and_downcast::<gio::SimpleAction>() {
            a.set_state(&lang.to_variant());
        }
        self.set_accels();
        self.rebuild();
    }

    fn menu(&self) -> gtk::MenuButton {
        let m = gio::Menu::new();
        let lang = gio::Menu::new();
        lang.append(Some("English"), Some("win.lang::en"));
        lang.append(Some("العربية"), Some("win.lang::ar"));
        m.append_section(Some(tr("menu.language")), &lang);
        let look = gio::Menu::new();
        look.append(Some(tr("menu.light")), Some("win.appearance::light"));
        look.append(Some(tr("menu.dark")), Some("win.appearance::dark"));
        look.append(Some(tr("menu.ember")), Some("win.appearance::ember"));
        look.append(Some(tr("menu.peridot")), Some("win.appearance::peridot"));
        look.append(Some(tr("menu.system")), Some("win.appearance::system"));
        m.append_section(Some(tr("menu.appearance")), &look);
        let nav = gio::Menu::new();
        nav.append(Some(tr("menu.center")), Some("win.center"));
        m.append_section(None, &nav);
        let help = gio::Menu::new();
        help.append(Some(tr("menu.shortcuts")), Some("win.shortcuts"));
        help.append(Some(tr("menu.about")), Some("win.about"));
        m.append_section(None, &help);
        let b = gtk::MenuButton::builder().icon_name("studio-open-menu-symbolic").menu_model(&m).primary(true).tooltip_text(tr("menu.main")).build();
        b.update_property(&[gtk::accessible::Property::Label(tr("menu.main"))]);
        // (the keyboard stops at the button inside it)
        if let Some(i) = b.first_child() {
            i.update_property(&[gtk::accessible::Property::Label(tr("menu.main"))]);
        }
        b
    }

    /// The line over everything: the logo over the rail; the search lies in the middle. (The
    /// window's buttons are the system's, in its own title bar: see frame.rs.)
    fn top_bar(self: &Rc<Self>, wizard: bool) -> gtk::WindowHandle {
        let logo = crate::pages::welcome::logo(-1);
        logo.set_valign(gtk::Align::Center);
        logo.set_tooltip_text(Some(crate::i18n::own_name()));
        if crate::pages::machine::touch() {
            self.win.add_css_class("touch");
        }
        let c = gtk::CenterBox::new();
        // (not "top": an overlay gives that class to whatever lies at its top)
        c.add_css_class("topbar");
        c.set_start_widget(Some(&logo));
        if wizard {
            let m = self.menu();
            m.set_valign(gtk::Align::Center);
            m.set_size_request(32, 32);
            m.set_margin_end(12);
            c.set_end_widget(Some(&m));
        }
        gtk::WindowHandle::builder().child(&c).build()
    }

    /// The search, in the middle of the window whatever stands beside it.
    fn find_button(self: &Rc<Self>) -> gtk::Button {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        b.append(&crate::glyph::Glyph::new("find", 18));
        let l = gtk::Label::new(Some(tr("find.hint")));
        l.set_xalign(0.0);
        l.set_hexpand(true);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        b.append(&l);
        let k = gtk::Label::new(Some("Ctrl K"));
        k.add_css_class("find-key");
        b.append(&k);
        let f = gtk::Button::builder().child(&b).action_name("win.find").valign(gtk::Align::Start).halign(gtk::Align::Center).build();
        f.add_css_class("find-button");
        f.update_property(&[gtk::accessible::Property::Label(tr("find.hint"))]);
        let (w, find) = (Rc::downgrade(self), f.downgrade());
        *self.find_width.borrow_mut() = Some(Box::new(move || {
            if let (Some(st), Some(f)) = (w.upgrade(), find.upgrade()) {
                let win = if st.win.width() > 0 { st.win.width() } else { st.win.default_size().0 };
                f.set_size_request(theme::rem(34.0).min(win * 44 / 100), -1);
            }
        }));
        f
    }

    fn build_shell(self: &Rc<Self>) -> Shell {
        let wizard = self.mode.get() == Mode::Wizard;
        let root = gtk::Overlay::new();
        root.add_css_class("app-ground");
        let main = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let ground = Ground::new(&main);
        let w = Rc::downgrade(self);
        ground.on_size(move |_, _| {
            if let Some(st) = w.upgrade() {
                st.resized();
            }
        });
        root.set_child(Some(&ground));
        let top = self.top_bar(wizard);
        top.set_valign(gtk::Align::Start);
        root.add_overlay(&top);
        if !wizard {
            root.add_overlay(&self.find_button());
        }
        let (mut rail, mut steps) = (None, None);
        if wizard {
            let w = Rc::downgrade(self);
            let d = crate::steps::Steps::new(move |s| {
                if let Some(st) = w.upgrade().filter(|st| !st.running.get()) {
                    st.go(s);
                }
            });
            root.add_overlay(&d.row);
            steps = Some(d);
        } else {
            let w = Rc::downgrade(self);
            let r = Rail::new(move |page| {
                if let Some(st) = w.upgrade() {
                    // (pressed again: the place's first part, out of whatever is open in it)
                    st.go_place(page);
                }
            });
            r.set_badge("dashboard", self.needs.get());
            main.append(&r);
            rail = Some(r);
        }

        // content
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        let toast = adw::ToastOverlay::new();
        let leaf = Leaf::new(&stack);
        let over = gtk::Overlay::new();
        over.set_child(Some(&leaf));
        toast.set_child(Some(&over));
        toast.set_vexpand(true);
        let back = gtk::Button::with_label(tr("nav.back"));
        back.add_css_class("nav-button");
        back.set_tooltip_text(Some(tr("nav.back_tip")));
        let next = gtk::Button::with_label(tr("nav.continue"));
        next.add_css_class("nav-button");
        next.add_css_class("suggested-action");
        let counter = gtk::Label::new(None);
        counter.add_css_class("step-counter");
        counter.set_hexpand(true);
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        bar.add_css_class("actionbar-bottom");
        let drop = gtk::Button::with_label(tr("wait.drop"));
        drop.add_css_class("flat");
        drop.add_css_class("more-link");
        drop.set_visible(false);
        bar.append(&back);
        bar.append(&counter);
        bar.append(&drop);
        bar.append(&next);
        let w = Rc::downgrade(self);
        drop.connect_clicked(move |_| {
            let f = w.upgrade().and_then(|st| st.on_drop.borrow().clone());
            if let Some(f) = f {
                f();
            }
        });
        let w = Rc::downgrade(self);
        back.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.do_back();
            }
        });
        let w = Rc::downgrade(self);
        next.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.do_next();
            }
        });
        // the setup's own bar, always in the same place: Back, the way out, what was answered, Continue
        let later = gtk::Button::with_label(tr("tour.later"));
        later.add_css_class("later");
        later.set_tooltip_text(Some(tr("tour.later_tip")));
        let w = Rc::downgrade(self);
        later.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.later();
            }
        });
        let answers = crate::widgets::label("", &["tour-count"]);
        answers.set_wrap(false);
        answers.set_ellipsize(gtk::pango::EllipsizeMode::End);
        answers.set_xalign(1.0);
        let nav = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        if wizard {
            nav.add_css_class("tour-nav");
            for b in [&back, &next] {
                bar.remove(b);
            }
            // (as wide as there is room, whatever it says)
            answers.set_hexpand(true);
            nav.append(&back);
            nav.append(&answers);
            nav.append(&later);
            nav.append(&next);
        }
        let up = crate::widgets::up_button();
        up.set_action_name(Some("win.up"));
        up.add_css_class("up-top");
        up.set_valign(gtk::Align::Start);
        up.set_halign(gtk::Align::Start);
        if !wizard {
            root.add_overlay(&up);
        }
        let strip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        strip.add_css_class("strip");
        strip.set_visible(false);
        let wrong = self.wrong_button("more-link");
        wrong.add_css_class("flat");
        wrong.add_css_class("wrong");
        wrong.set_valign(gtk::Align::Start);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.set_hexpand(true);
        content.add_css_class("under-top");
        content.append(&strip);
        content.append(&toast);
        let sill = gtk::Revealer::builder().transition_type(gtk::RevealerTransitionType::SlideUp).transition_duration(140).valign(gtk::Align::End).build();
        sill.add_css_class("sill");
        sill.set_child(Some(&adw::Clamp::builder().maximum_size(theme::rem(64.0)).tightening_threshold(theme::rem(56.0)).child(&bar).build()));
        over.add_overlay(&sill);
        if wizard {
            content.append(&nav);
        }
        main.append(&content);
        let sky = crate::sky::Sky::new(&ground, &root);
        let w = sky.downgrade();
        theme::before_turn(move |look| {
            if let Some(sky) = w.upgrade() {
                sky.turn(look);
            }
        });
        Shell { ground, sky, toast, stack, leaf, up, strip, wrong, bar, sill, back, next, counter, drop, steps, later, answers, rail }
    }

    // ---------------------------------------------------------------- navigation

    pub fn go(self: &Rc<Self>, page: &str) {
        if page == "keyboard" {
            return self.go_at(page, self.open_at.take());
        }
        let refused = self.running.get() && page != "apply";
        // a place nobody took is not meant for this page
        if !self.at_set.take() || refused {
            self.open_at.take();
        }
        if refused {
            self.toast(tr("toast.busy"));
            return;
        }
        let wizard = self.mode.get() == Mode::Wizard;
        if !wizard {
            self.find_part(page);
        }
        let old = self.page.replace(page.to_string());
        if let Some(i) = STEPS.iter().position(|s| *s == page) {
            if wizard && i <= REVIEW && self.tour().step != page {
                let mut s = self.settings.borrow_mut();
                s.tour.step = page.to_string();
                s.save();
            }
        }
        // (written when the window closes, with whatever else is)
        if let Some(p) = self.part.get().filter(|_| !wizard && is_center(page)) {
            self.settings.borrow_mut().opened(p.id);
        }
        if !wizard && is_center(page) {
            self.center_return.replace(page.to_string());
        }
        if page.starts_with("part-") && matches!(old.as_str(), "dashboard" | "perf") {
            self.from.replace(old.clone());
        }
        *self.on_next.borrow_mut() = None;
        *self.on_drop.borrow_mut() = None;
        *self.on_up.borrow_mut() = None;
        self.inside.take();
        *self.on_part.borrow_mut() = None;
        *self.search.borrow_mut() = None;
        self.head_wrong.replace(Default::default());
        self.room.borrow_mut().clear();
        self.watched.borrow_mut().clear();
        self.kept.borrow_mut().clear();
        // the Troubleshoot tests stop with their page
        crate::pages::ttests::stop_open();
        {
            let sh = self.shell.borrow();
            let Some(sh) = sh.as_ref() else { return };
            if !old.is_empty() {
                sh.leaf.turn();
            }
            sh.next.set_label(tr("nav.continue"));
            sh.next.set_sensitive(true);
            sh.next.set_visible(wizard);
            sh.next.add_css_class("suggested-action");
            sh.next.remove_css_class("destructive-action");
            // Enter on a control that does nothing else moves on, like a classic installer; never
            // towards an apply: on Review the Apply button itself has to be pressed
            self.win.set_default_widget(if wizard && page != "review" { Some(&sh.next) } else { None });
            let i = STEPS.iter().position(|s| *s == page);
            sh.back.set_visible(wizard && i.is_some_and(|i| i > 0));
            // (the setup's buttons have a bar of their own, a page's own are in its room: this bar is
            // only there while something waits)
            let waits = !wizard && !matches!(page, "review" | "apply" | "done" | "dashboard") && self.waiting.borrow().len() > 0;
            if !waits {
                self.raised.set(false);
                sh.sill.set_reveal_child(false);
                sh.drop.set_visible(false);
                sh.counter.set_label("");
            }
            if !wizard && matches!(page, "review" | "apply" | "done") {
                sh.next.set_visible(true);
            }
            if let Some(d) = &sh.steps {
                d.show(page, self.running.get());
                sh.later.set_visible(i.is_some_and(|i| i <= REVIEW));
            }
            if let Some(r) = &sh.rail {
                // Review, Apply and Done belong to the place they were opened from
                let from = self.center_return.borrow();
                let page = if is_center(page) { page } else { &from };
                // (and to the part that was open there)
                let part = self.part.get().or_else(|| self.parts.borrow().get(page).copied()).and_then(|p| crate::order::by_id(p.id));
                r.select(part.map_or_else(|| rail::place_of(page), |(x, _)| x.id));
            }
            self.lay_strip(sh, page);
            sh.up.set_visible(!wizard && (matches!(page, "status" | "review") || (!self.trail.borrow().is_empty() && !page.starts_with("part-") && !matches!(page, "apply" | "done"))));
            // the light falls on the page's court, where it has one, else down the whole page
            match page {
                "dashboard" => sh.ground.set_light(0.78, Some(crate::pages::home::court)),
                "perf" => sh.ground.set_light(0.74, Some(crate::pages::perf::court)),
                "devices" => sh.ground.set_light(0.96, None),
                "history" => sh.ground.set_light(0.8, Some(crate::pages::history::court)),
                "review" | "apply" | "done" | "status" | "updates" | "safety" | "profiles" | "sensors" | "startup" | "space" | "report" if !wizard => sh.ground.set_light(0.8, Some(crate::pages::beside_court)),
                p if p.starts_with("part-") => sh.ground.set_light(0.96, Some(crate::pages::part::court)),
                _ => sh.ground.set_light(0.96, None),
            }
            if old != page {
                sh.sky.nod();
            }
        }
        self.lay_up();
        // whatever page it is: what was chosen and not reviewed is said, and leads to the review
        if !wizard && is_center(page) {
            self.waits(|| {});
            if self.waiting.borrow().len() > 0 {
                self.show_waiting();
            } else if std::env::var_os("ANDALUS_CENTER_WAIT").is_some() {
                self.with_ctx(|st, ctx| {
                    st.waiting_from_env(ctx);
                    st.show_waiting();
                    crate::now::ring(st);
                });
            }
        }
        self.count_answers();
        let w = crate::pages::build(self, page);
        let guard = self.shell.borrow();
        let Some(sh) = guard.as_ref() else { return };
        // (the page of a running apply is kept: out of where it was)
        match w.parent() {
            Some(p) if p.is::<gtk::Viewport>() => p.downcast_ref::<gtk::Viewport>().into_iter().for_each(|v| v.set_child(gtk::Widget::NONE)),
            Some(p) => p.downcast_ref::<gtk::Stack>().into_iter().for_each(|s| s.remove(&w)),
            None => {}
        }
        // how high a page would like to be is never the window's business: a page that asked for more
        // than the screen has made the desktop take the maximized window down
        let held = if w.is::<gtk::ScrolledWindow>() { w.clone() } else { gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&w).build().upcast() };
        let n = self.serial.get() + 1;
        self.serial.set(n);
        let name = format!("{page}-{n}");
        sh.stack.add_named(&held, Some(&name));
        // (a short fade by `leaf`, no slides: calm, nothing to follow with the eyes)
        sh.stack.set_visible_child_full(&name, gtk::StackTransitionType::None);
        let stack = sh.stack.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            let vis = stack.visible_child();
            let mut c = stack.first_child();
            let mut removed = false;
            while let Some(ch) = c {
                c = ch.next_sibling();
                if Some(&ch) != vis.as_ref() {
                    stack.remove(&ch);
                    removed = true;
                }
            }
            // the old page is freed now: hand its memory back
            if removed {
                crate::mem::trim();
            }
        });
        // drawing something for the first time makes the graphics driver prepare it, in a hundred
        // megabytes it is soon done with
        glib::timeout_add_local_once(std::time::Duration::from_secs(3), crate::mem::trim);
        drop(guard);
        // keyboard focus goes into the new page
        if self.args.screenshot.is_none() {
            crate::tab::step(w.upcast_ref(), gtk::DirectionType::TabForward);
        }
    }

    /// Open `page` at a place on it (see [`Studio::take_at`]).
    pub fn go_at(self: &Rc<Self>, page: &str, at: Option<String>) {
        let asked = at.clone();
        // the keyboard's settings have a page of their own (old links to them still arrive)
        let page = if page == "tweaks" && self.mode.get() == Mode::Center && at.as_deref().is_some_and(crate::pages::tweaks::is_input) { "keyboard" } else { page };
        let (page, at) = if self.mode.get() == Mode::Center { crate::order::lead(page, at) } else { (page.to_string(), at) };
        let page = page.as_str();
        // (it is a tab of Devices)
        let (page, at) = if page == "keyboard" { ("devices", Some(at.map_or("keyboard".into(), |a| format!("keyboard-{a}")))) } else { (page, at) };
        self.at_set.set(at.is_some());
        self.open_at.replace(at.clone());
        self.go(page);
        if self.mode.get() == Mode::Center {
            self.look_for(asked.into_iter().chain(at).collect());
        }
    }

    /// Most pages show themselves the row they were opened for. Where one does not (it knows the row
    /// by another name, or only its own part), it is looked for here once the page has been filled.
    fn look_for(self: &Rc<Self>, asked: Vec<String>) {
        if asked.is_empty() {
            return;
        }
        let mut ids: Vec<String> = vec![];
        for a in asked.iter().filter(|a| crate::order::by_id(a).is_none()) {
            ids.push(a.clone());
            // "mouse-speed" is the row "speed" of the part "mouse"
            ids.extend(a.split_once('-').map(|(_, r)| r.to_string()));
            if let Some(ctx) = self.ctx.borrow().as_ref() {
                // an option stands in its group's row, a section begins with its first group
                ids.extend(ctx.tweak(a).and_then(|t| t.choice.clone()));
                ids.extend(ctx.look.choices.iter().filter(|c| c.section == *a).map(|c| c.id.clone()));
            }
        }
        let named: Vec<&str> = crate::order::SHOWN_AS.iter().filter(|(id, _)| ids.iter().any(|x| x == id)).map(|(_, key)| tr(key)).collect();
        self.when_filled(move |st| ids.iter().any(|id| crate::kit::arrive_at(&st.win, id)) || named.iter().any(|n| crate::kit::arrive_named(&st.win, n)));
    }

    /// The same for a row or a group of the open page, by its name.
    pub fn look_for_row(self: &Rc<Self>, name: &'static str) {
        self.when_filled(move |st| crate::kit::arrive_named(&st.win, name));
    }

    fn when_filled(self: &Rc<Self>, show: impl Fn(&Rc<Self>) -> bool + 'static) {
        let (weak, page, part, turns) = (Rc::downgrade(self), self.page.borrow().clone(), self.part.get().map(|p| p.id), Cell::new(0));
        glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
            let Some(st) = weak.upgrade() else { return glib::ControlFlow::Break };
            let gone = *st.page.borrow() != page || st.part.get().map(|p| p.id) != part;
            if gone || crate::kit::has_arrived(&st.win) || show(&st) {
                return glib::ControlFlow::Break;
            }
            // (later than this the reader is somewhere else already)
            if turns.replace(turns.get() + 1) < 10 { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
        });
    }

    /// The place the page being built was opened at, once. ANDALUS_CENTER_OPEN stands in for it
    /// (screenshots, tests). To be asked for while the page is built, not from a later callback: by
    /// then the place may be meant for the next page.
    pub fn take_at(&self) -> Option<String> {
        self.open_at.take().or_else(|| std::env::var("ANDALUS_CENTER_OPEN").ok())
    }

    pub fn page_index(&self) -> Option<usize> {
        STEPS.iter().position(|s| *s == self.page.borrow().as_str())
    }

    pub fn do_next(self: &Rc<Self>) {
        let (vis, sens) = self.shell.borrow().as_ref().map(|s| (s.next.get_visible(), s.next.get_sensitive())).unwrap_or((false, false));
        if !vis || !sens || !self.has_nav() {
            return;
        }
        let f = self.on_next.borrow().clone();
        match f {
            Some(f) => f(),
            None => {
                if let Some(i) = self.page_index() {
                    if i + 1 < STEPS.len() {
                        self.go(STEPS[i + 1]);
                    }
                }
            }
        }
    }

    fn do_back(self: &Rc<Self>) {
        let vis = self.shell.borrow().as_ref().is_some_and(|s| s.back.get_visible() && s.back.get_sensitive());
        if !vis || !self.has_nav() {
            return;
        }
        if self.mode.get() == Mode::Center {
            let p = self.center_return.borrow().clone();
            self.go(&p);
        } else if let Some(i) = self.page_index() {
            if i > 0 {
                self.go(STEPS[i - 1]);
            }
        }
    }

    /// Are Back and Continue on this page (under the steps, in a room, or in the bar)?
    fn has_nav(&self) -> bool {
        self.mode.get() == Mode::Wizard || matches!(self.page.borrow().as_str(), "review" | "apply" | "done") || self.raised.get()
    }

    /// A page's own button for what `on_next` does (nothing in the setup: it stands under the
    /// steps there), with the label, the state and the place `set_next` gives it.
    pub fn next_button(self: &Rc<Self>) -> Option<gtk::Button> {
        self.like(|s| &s.next, "basket-go", |st| st.do_next())
    }

    /// The same for Back.
    pub fn back_button(self: &Rc<Self>) -> Option<gtk::Button> {
        self.like(|s| &s.back, "ledge", |st| st.do_back())
    }

    fn like(self: &Rc<Self>, of: fn(&Shell) -> &gtk::Button, class: &str, f: fn(&Rc<Studio>)) -> Option<gtk::Button> {
        if self.mode.get() == Mode::Wizard {
            return None;
        }
        let shell = self.shell.borrow();
        let master = of(shell.as_ref()?);
        let b = gtk::Button::new();
        b.add_css_class(class);
        b.add_css_class("room-end");
        for p in ["label", "sensitive", "visible"] {
            master.bind_property(p, &b, p).sync_create().build();
        }
        let w = Rc::downgrade(self);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                f(&st);
            }
        });
        Some(b)
    }

    /// Next button: label and style ("suggested" / "destructive").
    pub fn set_next(&self, label: &str, style: &str) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            sh.next.set_label(label);
            sh.next.set_visible(true);
            sh.next.remove_css_class("suggested-action");
            sh.next.remove_css_class("destructive-action");
            if !style.is_empty() {
                sh.next.add_css_class(&format!("{style}-action"));
            }
        }
    }

    pub fn next_sensitive(&self, on: bool) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            sh.next.set_sensitive(on);
        }
    }

    pub fn show_next(&self, on: bool) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            sh.next.set_visible(on);
        }
    }

    pub fn show_back(&self, on: bool) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            sh.back.set_visible(on);
        }
    }

    /// How many things wait for the user on the home page.
    pub fn set_needs(&self, n: usize) {
        self.needs.set(n);
        if let Some(r) = self.shell.borrow().as_ref().and_then(|s| s.rail.as_ref()) {
            r.set_badge("dashboard", n);
        }
    }

    /// From a page that was opened from another one back to that one. False when there is none.
    pub fn go_up(self: &Rc<Self>) -> bool {
        if self.mode.get() != Mode::Center {
            return false;
        }
        let inside = self.on_up.borrow().clone();
        if inside.is_some_and(|f| f()) {
            return true;
        }
        let page = self.page.borrow().clone();
        let back = if page == "review" || page.starts_with("part-") { None } else { self.trail.borrow_mut().pop() };
        if let Some((p, at)) = back {
            self.anew.set(true);
            let rest = self.trail.take();
            self.go_at(&p, at);
            self.trail.replace(rest);
            if let Some(sh) = self.shell.borrow().as_ref() {
                sh.up.set_visible(!self.trail.borrow().is_empty() || p == "status" || self.inside.borrow().is_some());
            }
            self.lay_up();
            return true;
        }
        let to = match page.as_str() {
            "review" if !self.running.get() => self.center_return.borrow().clone(),
            p if p.starts_with("part-") => self.from.borrow().clone(),
            "status" => "dashboard".into(),
            _ => return false,
        };
        // (one step back is no way to come from)
        self.anew.set(true);
        let rest = self.trail.take();
        self.go(&to);
        if !rest.is_empty() {
            self.trail.replace(rest);
            if let Some(sh) = self.shell.borrow().as_ref() {
                sh.up.set_visible(true);
            }
            self.lay_up();
        }
        true
    }

    /// The bar came or went: what scrolls under it gets room at its end, so that its last row can be
    /// seen and pressed. Nothing moves by it.
    fn make_room(&self) {
        for (w, margin, height) in self.room.take() {
            if let Some(w) = w.upgrade() {
                w.set_margin_bottom(margin);
                w.set_height_request(height);
            }
        }
        if self.raised.get() && !self.room_soon.replace(true) {
            // (where everything lies is known after the next picture)
            let st = self.me.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(20), move || {
                if let Some(st) = st.upgrade() {
                    st.room_soon.set(false);
                    st.give_room();
                }
            });
        }
    }

    /// How much of the page the bar covers (as high as it will be: it may still be rising), and where
    /// that begins.
    fn under_bar(&self, sh: &Shell) -> (i32, f64) {
        let bar = sh.sill.child().map_or(0, |c| c.measure(gtk::Orientation::Vertical, sh.toast.width()).1) + theme::rem(0.5);
        (bar, f64::from(sh.toast.height() - bar))
    }

    /// After a picture was laid out: has a page that ended above the bar grown under it? (It is filled
    /// later, or something in it was opened. GTK keeps what it measured: this costs nothing.)
    fn grown_under_the_bar(&self) {
        if !self.raised.get() || self.watched.borrow().is_empty() || self.room_soon.get() {
            return;
        }
        let shell = self.shell.borrow();
        let Some(sh) = shell.as_ref() else { return };
        let (_, top) = self.under_bar(sh);
        let under = self.watched.borrow().iter().filter_map(|(v, i)| v.upgrade().zip(i.upgrade())).any(|(v, inner)| {
            v.is_mapped() && v.compute_bounds(&sh.toast).is_some_and(|b| f64::from(b.y()) + f64::from(inner.measure(gtk::Orientation::Vertical, v.child().map_or(-1, |c| c.width())).0) > top)
        });
        drop(shell);
        if under {
            self.make_room();
        }
    }

    fn give_room(&self) {
        let shell = self.shell.borrow();
        let Some(sh) = shell.as_ref().filter(|_| self.raised.get() && self.room.borrow().is_empty()) else { return };
        let Some(page) = sh.stack.visible_child() else { return };
        // (as high as it will be: it may still be rising)
        let (bar, top) = self.under_bar(sh);
        self.watched.borrow_mut().clear();
        let mut all = vec![];
        scrollers(&page, &mut all);
        for v in all {
            let (Some(b), Some(c)) = (v.compute_bounds(&sh.toast), v.child()) else { continue };
            // (one that scrolls inside of another counts for itself; one above the bar needs nothing)
            if f64::from(b.y() + b.height()) <= top + 1.0 || !v.is_mapped() {
                continue;
            }
            let Some(inner) = c.downcast_ref::<gtk::Viewport>().map_or(Some(c.clone()), |p| p.child()) else { continue };
            let least = inner.measure(gtk::Orientation::Vertical, c.width()).0;
            // (what is there ends above the bar: the rest is only ground. A page that is still being
            // filled is looked at again when it has grown)
            if f64::from(b.y()) + f64::from(least) <= top {
                self.watched.borrow_mut().push((v.downgrade(), inner.downgrade()));
                continue;
            }
            self.room.borrow_mut().push((inner.downgrade(), inner.margin_bottom(), inner.height_request()));
            // (as high as it is, with its padding)
            inner.set_height_request((v.vadjustment().page_size() as i32).max(least) - inner.margin_bottom() - inner.margin_top());
            inner.set_margin_bottom(inner.margin_bottom() + bar);
        }
        drop(shell);
        self.not_under_the_bar();
    }

    /// What has the keyboard is not to lie under the bar.
    fn not_under_the_bar(&self) {
        let shell = self.shell.borrow();
        let Some(sh) = shell.as_ref().filter(|_| self.raised.get()) else { return };
        let Some(f) = gtk::prelude::GtkWindowExt::focus(&self.win).filter(|f| f.is_ancestor(&sh.stack)) else { return };
        let Some(b) = f.compute_bounds(&sh.toast) else { return };
        let over = f64::from(b.y() + b.height()) + 8.0 - f64::from(sh.toast.height() - sh.sill.height().max(sh.bar.height()));
        if over > 0.0 {
            if let Some(s) = f.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>() {
                let a = s.vadjustment();
                a.set_value(a.value() + over);
            }
        }
    }

    /// "Something wrong?": to Help, with what can go wrong with the open part.
    pub fn wrong_button(self: &Rc<Self>, class: &str) -> gtk::Button {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        b.append(&crate::glyph::Glyph::new("tool", 16));
        let l = gtk::Label::new(Some(tr("or.wrong")));
        l.add_css_class("wrong-word");
        b.append(&l);
        let wrong = gtk::Button::builder().child(&b).valign(gtk::Align::Center).visible(false).build();
        wrong.add_css_class(class);
        wrong.set_tooltip_text(Some(tr("or.wrong_d")));
        wrong.update_property(&[gtk::accessible::Property::Label(tr("or.wrong"))]);
        let w = Rc::downgrade(self);
        wrong.connect_clicked(move |_| {
            if let Some((st, p)) = w.upgrade().and_then(|st| st.part.get().map(|p| (st, p))) {
                st.go_at("troubleshoot", Some(crate::pages::help::of_part(p)));
            }
        });
        wrong
    }

    /// The open page's heading has the button: the tabs' own is not needed.
    pub fn wrong_in_head(&self, b: &gtk::Button) {
        self.head_wrong.replace(b.downgrade());
        self.lay_wrong();
    }

    fn lay_wrong(&self) {
        let shell = self.shell.borrow();
        let Some(sh) = shell.as_ref() else { return };
        let part = self.part.get().filter(|p| !p.fix.is_empty() && is_center(&self.page.borrow()));
        let head = self.head_wrong.borrow().upgrade();
        sh.wrong.set_visible(head.is_none() && part.is_some());
        if let Some(b) = head {
            b.set_visible(part.is_some());
        }
    }

    /// Where Back leads from here.
    fn back_to(&self) -> Option<&'static str> {
        if let Some(n) = *self.inside.borrow() {
            return Some(n);
        }
        let page = self.page.borrow().clone();
        let (p, at) = match page.as_str() {
            // (several places share a page: the part that was open there)
            "review" => {
                let p = self.center_return.borrow().clone();
                let at = self.part.get().or_else(|| self.parts.borrow().get(&p).copied()).map(|p| p.at.to_string());
                (p, at)
            }
            p if p.starts_with("part-") => (self.from.borrow().clone(), None),
            _ => self.trail.borrow().last().cloned().or_else(|| (page == "status").then(|| ("dashboard".into(), None)))?,
        };
        let ctx = self.ctx.borrow().clone();
        Some(match crate::order::find(&p, at.as_deref(), ctx.as_deref()) {
            // (its parts are questions)
            Some((place, _)) if place.id == "troubleshoot" => tr(place.name),
            Some((_, part)) => tr(part.name),
            None => page_title(&p),
        })
        .filter(|n| !n.is_empty())
    }

    /// The words of Back: where it leads, where there is room for them.
    fn lay_up(&self) {
        let shell = self.shell.borrow();
        let Some(sh) = shell.as_ref() else { return };
        let to = self.back_to().map(|n| crate::i18n::trf("fr.back_to", &[&n]));
        let word = to.clone().filter(|_| theme::width() != theme::Width::Small).unwrap_or_else(|| tr("nav.back").into());
        crate::widgets::up_word(&sh.up, &word, to.as_deref().unwrap_or(tr("nav.back")));
    }

    /// The tabs stand on one line: with their short names where the whole ones have no room.
    fn lay_tabs(&self) {
        let fit = |st: &Studio| {
            let shell = st.shell.borrow();
            let (Some(sh), Some((_, h))) = (shell.as_ref(), &*st.tabs.borrow()) else { return };
            let win = if st.win.width() > 0 { st.win.width() } else { st.win.default_size().0 };
            let button = if sh.wrong.get_visible() { sh.wrong.measure(gtk::Orientation::Horizontal, -1).1 } else { 0 };
            h.one_line(win - theme::rem(rail::WIDTH + 3.5) - button);
        };
        fit(self);
        // (once more when the new size of the letters is known)
        let me = self.me.clone();
        glib::idle_add_local_once(move || {
            if let Some(st) = me.upgrade() {
                fit(&st);
            }
        });
    }

    /// What waits in the setup, whichever mode is open.
    pub fn setup_slot(&self) -> &RefCell<Waiting> {
        if self.mode.get() == Mode::Wizard { &self.waiting } else { &self.other }
    }

    /// The setup's bar says how many answers change something.
    pub fn count_answers(&self) {
        if let Some(sh) = self.shell.borrow().as_ref().filter(|s| s.steps.is_some()) {
            let n = self.tour().len();
            let asks = STEPS.iter().position(|s| *s == *self.page.borrow()).is_some_and(|i| i > 0 && i <= REVIEW);
            sh.answers.set_label(&if !asks { String::new() } else if n == 0 { tr("tour.none").to_string() } else { crate::i18n::trn("tour.chosen", n, &[]) });
            if n > 0 { sh.answers.add_css_class("some") } else { sh.answers.remove_css_class("some") }
        }
    }

    /// The bottom bar shows what is pending and one button, and only while something is pending
    /// (`None` hides it). The button runs `on_next`.
    fn pending_bar(&self, text: Option<&str>, button: &str) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            self.raised.set(text.is_some());
            let there = sh.sill.reveals_child();
            sh.sill.set_reveal_child(text.is_some());
            // (what is said meanwhile stands above it)
            if text.is_some() { sh.toast.add_css_class("over-bar") } else { sh.toast.remove_css_class("over-bar") }
            if there != text.is_some() || self.room.borrow().is_empty() {
                self.make_room();
            }
            if text.is_none() {
                // (the words stay as they are while the bar goes)
                return;
            }
            sh.counter.set_label(text.unwrap_or(""));
            sh.back.set_visible(false);
            sh.next.set_label(button);
            sh.next.set_visible(true);
            sh.next.set_sensitive(true);
            sh.next.add_css_class("suggested-action");
        }
    }

    /// The raised bar while something is chosen and not reviewed: what waits (`None` hides the
    /// bar), "Discard" (runs `on_drop`) and "Review" (runs `on_next`).
    pub fn wait_bar(&self, what: Option<&str>) {
        // (in the setup everything waits, for its own step Review)
        if self.mode.get() == Mode::Wizard {
            return;
        }
        self.pending_bar(what, tr("wait.review"));
        if let Some(sh) = self.shell.borrow().as_ref() {
            sh.bar.add_css_class("waits");
            sh.counter.set_xalign(0.0);
            sh.drop.set_visible(true);
            sh.next.remove_css_class("suggested-action");
            if let Some(w) = what {
                sh.counter.set_markup(&format!("<b>{}</b>   {}", glib::markup_escape_text(w), glib::markup_escape_text(tr("wait.nothing_yet"))));
            }
        }
    }

    /// The raised bar, as long as something waits (whatever page it was chosen on).
    pub fn show_waiting(&self) {
        // (the home page has a row of its own for it)
        let n = if *self.page.borrow() == "dashboard" { 0 } else { self.waiting.borrow().len() };
        self.wait_bar((n > 0).then(|| crate::i18n::trn("wait.changes", n, &[])).as_deref());
    }

    /// (Checks: the sky of the window.)
    pub fn sky(&self) -> Option<crate::sky::Sky> {
        self.shell.borrow().as_ref().map(|s| s.sky.clone())
    }

    /// (Pictures and checks: as if the bar's button was pressed.)
    pub fn press_next(&self) {
        let b = self.shell.borrow().as_ref().map(|s| s.next.clone());
        if let Some(b) = b {
            b.emit_clicked();
        }
    }

    /// (Pictures: ANDALUS_CENTER_WAIT=<tweak, look and app ids> are chosen already.)
    pub fn waiting_from_env(&self, ctx: &Ctx) {
        let Ok(ids) = std::env::var("ANDALUS_CENTER_WAIT") else { return };
        let mut w = self.waiting.borrow_mut();
        for id in ids.split(',') {
            match (ctx.tweak(id), ctx.cat.app(id)) {
                (Some(t), _) => match &t.choice {
                    Some(g) => drop(w.look.insert(g.clone(), t.id.clone())),
                    None => drop(w.tweaks.insert(t.id.clone())),
                },
                (None, Some(a)) if ctx.installed.contains_key(&a.id) => drop(w.remove.insert(a.id.clone())),
                (None, Some(a)) => drop(w.apps.insert(a.id.clone())),
                _ => {}
            }
        }
    }

    /// Forget all that waits.
    pub fn drop_waiting(&self) {
        let f = self.on_drop.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }

    /// The bar's buttons, on the pages where one chooses: "Discard" forgets all that waits (then
    /// `again` shows the page anew), "Review" plans it.
    pub fn waits(self: &Rc<Self>, again: impl Fn() + 'static) {
        let w = Rc::downgrade(self);
        *self.on_drop.borrow_mut() = Some(Rc::new(move || {
            if let Some(st) = w.upgrade() {
                // (in the setup only the Apps page has the button, for its own)
                if st.mode.get() == Mode::Wizard { st.waiting.borrow_mut().drop_apps() } else { st.waiting.borrow_mut().drop() }
                again();
                // (the rows that waited follow by themselves)
                if st.mode.get() == Mode::Center {
                    crate::now::ring(&st);
                    st.show_waiting();
                }
            }
        }));
        if self.mode.get() == Mode::Wizard {
            return;
        }
        let w = Rc::downgrade(self);
        self.on_next(move || {
            if let Some(st) = w.upgrade() {
                st.review_waiting();
            }
        });
    }

    /// Plan everything that waits.
    pub fn review_waiting(self: &Rc<Self>) {
        let Some(ctx) = self.ctx.borrow().clone() else { return };
        // (only programs to take out: the one question that names all that goes)
        if self.waiting.borrow().only_out() {
            return crate::removal::ask_waiting(self);
        }
        let (p, title) = self.waiting.borrow().profile(&ctx);
        self.review(p, title);
    }

    /// The window is to close while something waits: it is not kept, so one question.
    fn ask_leave(self: &Rc<Self>) {
        let n = self.waiting.borrow().len();
        let d = adw::AlertDialog::new(Some(&crate::i18n::trn("wait.changes", n, &[])), Some(tr("wait.leave_d")));
        d.add_response("stay", tr("wait.stay"));
        d.add_response("leave", tr("wait.leave"));
        d.add_response("review", tr("wait.review"));
        d.set_response_appearance("review", adw::ResponseAppearance::Suggested);
        d.set_default_response(Some("review"));
        d.set_close_response("stay");
        let w = Rc::downgrade(self);
        d.connect_response(None, move |_, r| {
            let Some(st) = w.upgrade() else { return };
            match r {
                "review" => st.review_waiting(),
                "leave" => {
                    st.leaves.set(true);
                    st.win.close();
                }
                _ => {}
            }
        });
        d.present(Some(&self.host));
    }

    /// A page that shows several parts opens another one itself.
    pub fn on_part(&self, f: impl Fn(&str) -> bool + 'static) {
        *self.on_part.borrow_mut() = Some(Rc::new(f));
    }

    /// Did a link of another page lead here?
    pub fn came_by_link(&self) -> bool {
        !self.trail.borrow().is_empty()
    }

    /// A place from the rail: the front of its first part, wherever one was in it before. (The way
    /// back from a page a link led to still comes to where one was.)
    pub fn go_place(self: &Rc<Self>, id: &str) {
        self.anew.set(true);
        self.waiting.borrow_mut().apps_tab = None;
        crate::pages::help::at_front();
        match crate::order::place(id).and_then(|p| p.parts.first()) {
            Some(p) => self.go_part(p),
            None => self.go(id),
        }
    }

    /// A part from the strip.
    pub fn go_part(self: &Rc<Self>, p: &'static crate::order::Part) {
        let same = *self.page.borrow() == p.page;
        let inside = self.on_part.borrow().clone();
        if same && !self.running.get() && inside.is_some_and(|f| f(p.id)) {
            self.anew.set(false);
            self.trail.borrow_mut().clear();
            self.part.set(Some(p));
            self.settings.borrow_mut().opened(p.id);
            self.parts.borrow_mut().insert(p.page.into(), p);
            if let Some(sh) = self.shell.borrow().as_ref() {
                self.lay_strip(sh, p.page);
                sh.up.set_visible(false);
            }
            return;
        }
        self.anew.set(true);
        self.go_to(p);
    }

    /// Open a part, with the way back kept. The first of a page has no address: "where one was" on
    /// that page is not meant then.
    pub fn go_to(self: &Rc<Self>, p: &'static crate::order::Part) {
        if p.at.is_empty() {
            self.parts.borrow_mut().remove(p.page);
        }
        self.go_at(p.page, Some(p.at.to_string()).filter(|a| !a.is_empty()));
    }

    /// The page found out by itself which of its parts was meant (an option's name, before the data was
    /// read): its tab is lit.
    pub fn is_at(self: &Rc<Self>, p: &'static crate::order::Part) {
        self.part.set(Some(p));
        self.parts.borrow_mut().insert(p.page.into(), p);
        if let Some(sh) = self.shell.borrow().as_ref() {
            self.lay_strip(sh, p.page);
        }
    }

    /// How many choices wait in a part: a number on its tab.
    pub fn part_count(&self, id: &str, n: usize) {
        if let Some((place, head)) = self.tabs.borrow().as_ref() {
            if let Some(i) = place.parts.iter().position(|p| p.id == id) {
                head.count(i, n);
            }
        }
    }

    /// Which part `page` shows now; and the way back, when a link led there.
    fn find_part(&self, page: &str) {
        let shows_several = crate::order::all().filter(|(_, p)| p.page == page).count() > 1;
        if shows_several && self.open_at.borrow().is_none() && std::env::var_os("ANDALUS_CENTER_OPEN").is_none() {
            // (opened by its name alone: where one was)
            let last = self.parts.borrow().get(page).map(|p| p.at.to_string());
            self.open_at.replace(last);
        }
        let at = self.open_at.borrow().clone().or_else(|| std::env::var("ANDALUS_CENTER_OPEN").ok());
        let ctx = self.ctx.borrow().clone();
        let new = crate::order::find(page, at.as_deref(), ctx.as_deref()).map(|(_, p)| p);
        let old = self.part.replace(new);
        let from = self.page.borrow().clone();
        if self.anew.take() {
            self.trail.borrow_mut().clear();
        } else if from.is_empty() || matches!(from.as_str(), "review" | "apply" | "done") || (from == page && old.map(|p| p.id) == new.map(|p| p.id)) {
            // (the same page again: nothing to go back to)
        } else if !matches!(page, "review" | "apply" | "done" | "status") && !page.starts_with("part-") {
            let mut t = self.trail.borrow_mut();
            t.push((from, old.map(|p| p.at.to_string()).filter(|a| !a.is_empty())));
            // (nobody goes back further)
            if t.len() > 8 {
                t.remove(0);
            }
        }
        if let Some(p) = new {
            self.parts.borrow_mut().insert(page.into(), p);
        }
    }

    /// The tabs of the open place, the open part lit.
    fn lay_strip(self: &Rc<Self>, sh: &Shell, page: &str) {
        let place = match self.part.get() {
            _ if self.mode.get() == Mode::Wizard || matches!(page, "review" | "apply" | "done") => None,
            Some(p) => crate::order::by_id(p.id).map(|(x, _)| x),
            None => crate::order::place(rail::place_of(page)),
        }
        .filter(|p| !p.parts.is_empty());
        sh.strip.set_visible(place.is_some());
        let Some(place) = place else { return };
        let mut tabs = self.tabs.borrow_mut();
        let here = tabs.as_ref().is_some_and(|(p, h)| p.id == place.id && h.root.parent().as_ref() == Some(sh.strip.upcast_ref()));
        if !here {
            crate::widgets::clear(&sh.strip);
            let w = Rc::downgrade(self);
            let names: Vec<(String, Option<usize>)> = place.parts.iter().map(|p| (tr(p.name).to_string(), Some(0))).collect();
            let h = crate::shelf::Head::new(&names, move |i| {
                if let (Some(st), Some(p)) = (w.upgrade(), place.parts.get(i)) {
                    st.go_part(p);
                }
            });
            h.strip(place.parts.iter().map(|p| crate::order::short(p.name).to_string()).collect());
            h.root.set_hexpand(true);
            (0..names.len()).for_each(|i| h.count(i, 0));
            sh.strip.append(&h.root);
            sh.strip.append(&sh.wrong);
            *tabs = Some((place, h));
        }
        let part = self.part.get();
        if let Some((_, h)) = tabs.as_ref() {
            // (a page opened from the first part: that one)
            h.light(part.and_then(|x| place.parts.iter().position(|p| p.id == x.id)).unwrap_or(0));
        }
        drop(tabs);
        self.lay_wrong();
        self.lay_tabs();
    }

    /// The page shows something inside itself that Back leaves first, to `back` (see [`Studio::on_up`]);
    /// None: it is at its front again.
    pub fn inside(&self, back: Option<&'static str>) {
        self.inside.replace(back);
        if let Some(sh) = self.shell.borrow().as_ref() {
            sh.up.set_visible(back.is_some() || !self.trail.borrow().is_empty());
        }
        self.lay_up();
    }

    pub fn on_up(&self, f: impl Fn() -> bool + 'static) {
        *self.on_up.borrow_mut() = Some(Rc::new(f));
    }

    pub fn on_next(&self, f: impl Fn() + 'static) {
        *self.on_next.borrow_mut() = Some(Rc::new(f));
    }

    /// Keep page state alive until the next navigation (in addition to what the page keeps already).
    pub fn keep<T: 'static>(&self, v: Rc<T>) {
        self.kept.borrow_mut().push(v);
    }

    /// Take away what is said now and what waits: an "Undo" for something that is gone.
    pub fn hush(&self) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            sh.toast.dismiss_all();
        }
    }

    pub fn toast(&self, text: &str) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            // (a name with "&" or "<" is text, not markup)
            sh.toast.add_toast(adw::Toast::builder().title(text).use_markup(false).build());
        }
    }

    /// The same, in the place of what is said now: that is no longer so.
    pub fn toast_instead(&self, text: &str) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            sh.toast.dismiss_all();
        }
        self.toast(text);
    }

    /// [`Studio::toast`] with a button that does something about it.
    pub fn toast_with(self: &Rc<Self>, text: &str, button: &str, f: impl Fn(&Rc<Studio>) + 'static) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            let t = adw::Toast::builder().title(text).use_markup(false).button_label(button).timeout(8).build();
            let w = Rc::downgrade(self);
            t.connect_button_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    f(&st);
                }
            });
            // (the newest only: an older one's Undo would be for something already changed again)
            sh.toast.dismiss_all();
            sh.toast.add_toast(t);
        }
    }

    /// Review `profile` (control center): remembers where to come back to.
    pub fn review(self: &Rc<Self>, profile: Profile, title: String) {
        self.review_then(profile, title, None);
    }

    /// [`Studio::review`], and what comes after it: the button's text on the page that says it is
    /// done, and the page it opens ("Join a network", "wifi").
    pub fn review_then(self: &Rc<Self>, profile: Profile, title: String, next: Option<(String, String)>) {
        *self.pending.borrow_mut() = Some(Pending::Profile { profile, setup: false, title, next });
        *self.plan.borrow_mut() = None;
        self.apply.replace(None);
        self.result.replace(None);
        self.go("review");
    }

    // ---------------------------------------------------------------- actions & shortcuts

    fn install_actions(self: &Rc<Self>) {
        let add = |name: &str, f: Handler| {
            let a = gio::SimpleAction::new(name, None);
            let w = Rc::downgrade(self);
            a.connect_activate(move |_, _| {
                if let Some(st) = w.upgrade() {
                    f(&st);
                }
            });
            self.win.add_action(&a);
        };
        add("next", Box::new(|st| st.do_next()));
        add("back", Box::new(|st| st.do_back()));
        add(
            "search",
            Box::new(|st| {
                // (a page's own search, else the one for everything)
                let own = st.search.borrow().as_ref().filter(|s| s.is_mapped()).cloned();
                match own {
                    Some(s) => drop(s.grab_focus()),
                    None => crate::find::open(st),
                }
            }),
        );
        add(
            "up",
            Box::new(|st| {
                st.go_up();
            }),
        );
        add("find", Box::new(crate::find::open));
        add("settings", Box::new(|st| if st.mode.get() == Mode::Center { st.go("settings") }));
        add("setup", Box::new(|st| st.open_tour()));
        add("center", Box::new(|st| st.set_mode(Mode::Center, "dashboard")));
        add("shortcuts", Box::new(crate::pages::shortcuts_dialog));
        add("about", Box::new(crate::pages::about_dialog));
        add("close", Box::new(|st| st.win.close()));
        let lang = gio::SimpleAction::new_stateful("lang", Some(glib::VariantTy::STRING), &(if crate::i18n::is_arabic() { "ar" } else { "en" }).to_variant());
        let w = Rc::downgrade(self);
        lang.connect_activate(move |_, v| {
            if let (Some(st), Some(v)) = (w.upgrade(), v.and_then(|v| v.get::<String>())) {
                st.set_language(&v);
            }
        });
        self.win.add_action(&lang);
        let cur = appearance_name(&self.settings.borrow().appearance);
        let look = gio::SimpleAction::new_stateful("appearance", Some(glib::VariantTy::STRING), &cur.to_variant());
        let w = Rc::downgrade(self);
        look.connect_activate(move |a, v| {
            let (Some(st), Some(v)) = (w.upgrade(), v.and_then(|v| v.get::<String>())) else { return };
            a.set_state(&v.to_variant());
            apply_appearance(&v);
            let mut s = st.settings.borrow_mut();
            s.appearance = v;
            s.save();
        });
        self.win.add_action(&look);
        let goto = gio::SimpleAction::new("goto", Some(glib::VariantTy::INT32));
        let w = Rc::downgrade(self);
        goto.connect_activate(move |_, v| {
            let (Some(st), Some(i)) = (w.upgrade(), v.and_then(|v| v.get::<i32>())) else { return };
            if st.mode.get() == Mode::Center {
                if let Some(p) = usize::try_from(i).ok().and_then(|i| rail::places().nth(i)) {
                    st.go_place(p);
                }
            }
        });
        self.win.add_action(&goto);
        self.set_accels();
    }

    fn set_accels(&self) {
        let rtl = crate::i18n::is_arabic();
        let (fwd, bwd) = if rtl { ("<Alt>Left", "<Alt>Right") } else { ("<Alt>Right", "<Alt>Left") };
        self.app.set_accels_for_action("win.next", &[fwd, "<Ctrl>Page_Down"]);
        self.app.set_accels_for_action("win.back", &[bwd, "<Ctrl>Page_Up"]);
        self.app.set_accels_for_action("win.search", &["<Ctrl>f"]);
        self.app.set_accels_for_action("win.find", &["<Ctrl>k"]);
        self.app.set_accels_for_action("win.settings", &["<Ctrl>comma"]);
        self.app.set_accels_for_action("win.close", &["<Ctrl>w", "<Ctrl>q"]);
        self.app.set_accels_for_action("win.shortcuts", &["<Ctrl>question", "F1"]);
        for i in 0..rail::places().count().min(10) {
            self.app.set_accels_for_action(&format!("win.goto({i})"), &[&format!("<Ctrl>{}", (i + 1) % 10)]);
        }
    }
}

/// What scrolls in here; of those inside of each other the inner ones.
fn scrollers(w: &gtk::Widget, out: &mut Vec<gtk::ScrolledWindow>) {
    let had = out.len();
    let mut c = w.first_child();
    while let Some(x) = c {
        scrollers(&x, out);
        c = x.next_sibling();
    }
    if let Some(s) = w.downcast_ref::<gtk::ScrolledWindow>().filter(|s| out.len() == had && s.vscrollbar_policy() != gtk::PolicyType::Never && s.is_mapped()) {
        out.push(s.clone());
    }
}

/// The language the window opens in: the one picked in its menu or on the welcome page, else the
/// session's (Arabic only when the whole system is Arabic, English otherwise).
pub fn effective_language(saved: &str) -> &'static str {
    match saved {
        "ar" => "ar",
        "en" => "en",
        _ => andalus_core::l10n::session_lang().code(),
    }
}

pub fn apply_language(lang: &str) {
    let ar = lang == "ar";
    crate::i18n::set_arabic(ar);
    gtk::Widget::set_default_direction(if ar { gtk::TextDirection::Rtl } else { gtk::TextDirection::Ltr });
    crate::frame::follow_buttons();
}

/// GTK's "automatic" font rendering (GTK 4.16 and later) cuts the top pixel row off capitals and
/// Arabic marks with the GL and Vulkan renderers ("Tweaks", "Easy Anti-Cheat", "OBS Studio";
/// the Cairo renderer draws them whole). "manual" renders with the desktop's own hinting and
/// antialiasing settings, which draws the whole glyph. Only this process changes.
fn crisp_text(s: &gtk::Settings) {
    if std::env::var("ANDALUS_CENTER_FONT_RENDERING").as_deref() == Ok("automatic") {
        return;
    }
    if let Some(p) = s.find_property("gtk-font-rendering") {
        if let Some(v) = glib::EnumClass::with_type(p.value_type()).and_then(|c| c.to_value_by_nick("manual")) {
            s.set_property_from_value("gtk-font-rendering", &v);
        }
    }
}

/// "light", "dark", "ember", "peridot" or "system" (also when nothing was chosen yet).
pub fn appearance_name(v: &str) -> &'static str {
    match v {
        "dark" => "dark",
        "light" => "light",
        "ember" => "ember",
        "peridot" => "peridot",
        _ => "system",
    }
}

/// One of the four looks, or whatever the system prefers.
pub fn apply_appearance(v: &str) {
    theme::choose(match appearance_name(v) {
        "dark" => Some(theme::Look::Night),
        "light" => Some(theme::Look::Day),
        "ember" => Some(theme::Look::Ember),
        "peridot" => Some(theme::Look::Peridot),
        _ => None,
    });
}

/// The text that names a page.
pub fn page_key(p: &str) -> &'static str {
    match p {
        "welcome" => "page.welcome",
        "everyday" => "page.everyday",
        "uses" => "page.uses",
        "comfort" => "page.comfort",
        "look" => "page.look",
        "review" => "page.review",
        "apply" => "page.apply_step",
        "done" => "page.done",
        "dashboard" => "page.home",
        "center-apps" => "page.apps",
        "tweaks" => "page.tweaks",
        "center-look" => "page.look",
        "history" => "or.changed",
        "profiles" => "or.setups",
        "map" => "or.map",
        "eac" => "or.eac",
        "windows" => "page.windows",
        "phone" => "page.phone",
        "troubleshoot" => "or.symptom",
        "report" => "page.report",
        crate::kdepages::PLACE => "page.kde",
        "sensors" => "page.sensors",
        "startup" => "page.startup",
        "space" => "page.space",
        "perf" => "or.pc",
        "status" => "page.status",
        "updates" => "page.updates",
        "safety" => "page.safety",
        "games" => "page.games",
        "devices" => "page.devices",
        "settings" => "or.settings",
        _ => "",
    }
}

pub fn page_title(p: &str) -> &'static str {
    match page_key(p) {
        "" => "",
        k => tr(k),
    }
}

pub fn activate(app: &adw::Application, args: Args) {
    if let Some(w) = app.active_window() {
        w.present();
        return;
    }
    // Appearance (Settings, saved in studio.json): like the system unless chosen otherwise.
    // ANDALUS_CENTER_SCHEME=light|dark|ember|peridot|system overrides it for one run (screenshots, tests).
    let look = std::env::var("ANDALUS_CENTER_SCHEME").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| Settings::load().appearance);
    apply_appearance(&look);
    theme::start();
    // ANDALUS_CENTER_DECORATION_LAYOUT=<gtk-decoration-layout> stands in for the desktop's layout
    // for one run (tests)
    if let Some(s) = gtk::Settings::default() {
        crisp_text(&s);
        if let Some(l) = std::env::var("ANDALUS_CENTER_DECORATION_LAYOUT").ok().filter(|v| !v.is_empty()) {
            s.set_gtk_decoration_layout(Some(&l));
        }
        crate::frame::watch_buttons(&s);
    }
    let st = Studio::new(app, args);
    st.win.present();
    if let Some(path) = st.args.screenshot.clone() {
        crate::shot::when_idle(&st, path);
    }
    // keep the Studio alive as long as the application
    STUDIO.with(|s| *s.borrow_mut() = Some(st));
}

thread_local! {
    static STUDIO: RefCell<Option<Rc<Studio>>> = const { RefCell::new(None) };
}
