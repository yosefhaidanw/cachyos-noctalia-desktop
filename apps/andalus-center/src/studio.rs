//! The window, its two shells (setup wizard with a step list, control center with a sidebar),
//! navigation, shared state and keyboard shortcuts.
use crate::apply_view::ApplyView;
use crate::choices::Choices;
use crate::config::Settings;
use crate::engine::{self, Ctx};
use crate::i18n::{tr, trf};
use crate::runner::Fake;
use crate::Args;
use adw::prelude::*;
use andalus_core::plan::Plan;
use andalus_core::profile::Profile;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;

pub const APP_ID: &str = "org.andalus.Center";

type Waiter = Box<dyn FnOnce(&Rc<Studio>, &Rc<Ctx>)>;
/// Called instead when the context could not be loaded.
type FailWaiter = Box<dyn FnOnce(&Rc<Studio>)>;
/// What `fill_when_ready` fills a page with, kept for Retry.
type Fill = Rc<RefCell<Option<Box<dyn FnOnce(&Rc<Studio>, &Rc<Ctx>, &gtk::Box)>>>>;
type Handler = Box<dyn Fn(&Rc<Studio>)>;

/// The wizard, in order (docs/10 §5).
pub const STEPS: &[&str] = &["welcome", "preflight", "drivers", "gaming", "apps", "system", "look", "desktop", "review", "apply", "done"];
/// The Review step: the step list moves freely up to it, never past it.
pub const REVIEW: usize = 8;
/// The control center's sidebar.
pub const CENTER: &[(&str, &str)] = &[
    ("dashboard", "studio-user-home-symbolic"),
    ("center-apps", "studio-view-grid-symbolic"),
    ("tweaks", "studio-preferences-system-symbolic"),
    ("center-look", "studio-preferences-desktop-appearance-symbolic"),
    ("history", "studio-document-open-recent-symbolic"),
    ("profiles", "studio-profile-symbolic"),
    ("eac", "studio-input-gaming-symbolic"),
    ("launch", "studio-utilities-terminal-symbolic"),
    ("troubleshoot", "studio-troubleshoot-symbolic"),
    ("sensors", "studio-temperature-symbolic"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Wizard,
    Center,
}

/// What the Review / Apply pages work on.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)] // one value at a time; a profile is the common case
pub enum Pending {
    /// a profile; `setup` = the full wizard profile (it replaces the remembered one)
    Profile { profile: Profile, setup: bool, title: String },
    Undo { run: String },
}

/// The result of the last apply, for the Done page.
#[derive(Debug, Clone)]
pub struct Summary {
    pub run: String,
    pub done: usize,
    pub skipped: usize,
    pub failed: usize,
    pub packages_changed: bool,
    pub simulated: bool,
    pub undo: bool,
    /// seconds the run took
    pub took: u64,
    /// item by item: apps, removals, settings, failures and the log (Done page)
    pub report: Option<Rc<crate::changes::Report>>,
}

struct Shell {
    root: adw::OverlaySplitView,
    toast: adw::ToastOverlay,
    stack: gtk::Stack,
    title: adw::WindowTitle,
    bar: gtk::Box,
    back: gtk::Button,
    next: gtk::Button,
    counter: gtk::Label,
    rows: Vec<(String, gtk::ListBoxRow)>,
    list: gtk::ListBox,
}

pub struct Studio {
    pub app: adw::Application,
    pub win: adw::ApplicationWindow,
    pub args: Args,
    pub fake: Option<Fake>,
    pub settings: RefCell<Settings>,
    pub ctx: RefCell<Option<Rc<Ctx>>>,
    waiters: RefCell<Vec<Waiter>>,
    fail_waiters: RefCell<Vec<FailWaiter>>,
    pub ch: RefCell<Choices>,
    pub mode: Cell<Mode>,
    pub page: RefCell<String>,
    busy: Cell<u32>,
    pub max_step: Cell<usize>,
    shell: RefCell<Option<Shell>>,
    on_next: RefCell<Option<Rc<dyn Fn()>>>,
    pub pending: RefCell<Option<Pending>>,
    /// the plan the Review page showed for `pending`
    pub plan: RefCell<Option<Plan>>,
    pub apply: RefCell<Option<Rc<ApplyView>>>,
    pub result: RefCell<Option<Summary>>,
    pub running: Cell<bool>,
    /// the control-center page to go back to from Review
    pub center_return: RefCell<String>,
    pub search: RefCell<Option<gtk::SearchEntry>>,
    serial: Cell<u32>,
    pub ctx_error: RefCell<Option<String>>,
    /// state of the current page that its widgets only hold weakly (dropped on navigation);
    /// a page may keep several (the wizard's Apps page: its list and the Andalus card)
    kept: RefCell<Vec<Rc<dyn std::any::Any>>>,
    /// `--page done` with FAKE_APPLY: play the apply, then show Done
    pub auto_done: Cell<bool>,
    /// the current shell's watch on the window-button layout (a rebuilt shell replaces it)
    brand_watch: RefCell<Option<glib::SignalHandlerId>>,
}

impl Studio {
    pub fn new(app: &adw::Application, args: Args) -> Rc<Studio> {
        let settings = Settings::load();
        let lang = args.lang.clone().unwrap_or_else(|| effective_language(&settings.language).to_string());
        apply_language(&lang);
        let win = adw::ApplicationWindow::builder()
            .application(app)
            .title(tr("app.name"))
            .icon_name("andalus-center")
            .default_width(args.size.map_or(1180, |s| s.0))
            .default_height(args.size.map_or(800, |s| s.1))
            .width_request(860)
            .height_request(600)
            .build();
        let mode = match args.page.as_deref() {
            Some(p) if CENTER.iter().any(|(c, _)| *c == p) => Mode::Center,
            Some(_) => Mode::Wizard,
            None if settings.setup_done => Mode::Center,
            None => Mode::Wizard,
        };
        let st = Rc::new(Studio {
            app: app.clone(),
            win,
            fake: crate::runner::fake_mode(),
            args,
            settings: RefCell::new(settings),
            ctx: RefCell::new(None),
            waiters: RefCell::new(vec![]),
            fail_waiters: RefCell::new(vec![]),
            ch: RefCell::new(Choices::default()),
            mode: Cell::new(mode),
            page: RefCell::new(String::new()),
            busy: Cell::new(0),
            max_step: Cell::new(0),
            shell: RefCell::new(None),
            on_next: RefCell::new(None),
            pending: RefCell::new(None),
            plan: RefCell::new(None),
            apply: RefCell::new(None),
            result: RefCell::new(None),
            running: Cell::new(false),
            center_return: RefCell::new("dashboard".into()),
            search: RefCell::new(None),
            serial: Cell::new(0),
            ctx_error: RefCell::new(None),
            kept: RefCell::new(vec![]),
            auto_done: Cell::new(false),
            brand_watch: RefCell::new(None),
        });
        st.install_actions();
        let w = Rc::downgrade(&st);
        st.win.connect_close_request(move |_| {
            if let Some(st) = w.upgrade() {
                if st.running.get() && st.fake.is_none() {
                    st.toast(tr("toast.busy"));
                    return glib::Propagation::Stop;
                }
                // running Troubleshoot tests stop their programs (a vkcube window, a recording)
                // instead of outliving the Center
                crate::pages::ttests::stop_open();
            }
            glib::Propagation::Proceed
        });
        st.load_ctx();
        let first = match st.args.page.clone() {
            Some(p) if p == "done" && st.fake.is_some() => {
                st.auto_done.set(true);
                "apply".into()
            }
            Some(p) => p,
            None if mode == Mode::Center => "dashboard".into(),
            None => "welcome".into(),
        };
        if let Some(i) = STEPS.iter().position(|s| *s == first) {
            st.max_step.set(i.min(REVIEW));
        }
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
                    st.ch.borrow_mut().init_from(&ctx, &st.args.presets);
                    *st.ctx.borrow_mut() = Some(ctx.clone());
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
        let shell = self.build_shell();
        self.win.set_content(Some(&shell.root));
        *self.shell.borrow_mut() = Some(shell);
        self.page.replace(String::new());
        self.go(page);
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
            self.max_step.set(0);
        }
        self.mode.set(mode);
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
        look.append(Some(tr("menu.system")), Some("win.appearance::system"));
        m.append_section(Some(tr("menu.appearance")), &look);
        let nav = gio::Menu::new();
        if self.mode.get() == Mode::Center {
            nav.append(Some(tr("menu.setup")), Some("win.setup"));
        } else {
            nav.append(Some(tr("menu.center")), Some("win.center"));
        }
        m.append_section(None, &nav);
        let help = gio::Menu::new();
        help.append(Some(tr("menu.shortcuts")), Some("win.shortcuts"));
        help.append(Some(tr("menu.about")), Some("win.about"));
        m.append_section(None, &help);
        let b = gtk::MenuButton::builder().icon_name("studio-open-menu-symbolic").menu_model(&m).primary(true).tooltip_text(tr("menu.main")).build();
        b.update_property(&[gtk::accessible::Property::Label(tr("menu.main"))]);
        b
    }

    fn build_shell(self: &Rc<Self>) -> Shell {
        let wizard = self.mode.get() == Mode::Wizard;
        // sidebar
        let brand = adw::WindowTitle::new(tr("app.name"), if wizard { tr("shell.setup") } else { tr("shell.center") });
        let side_head = adw::HeaderBar::builder().title_widget(&brand).build();
        // The window buttons always sit on the right (`pin_window_buttons`). In Arabic the sidebar is
        // on the right too, so they share the sidebar's header bar and take about half of it: the
        // centred name would be cut ("مركز أند…"), so it moves under the header bar, aligned to the
        // reading start.
        let brand_below = gtk::Box::new(gtk::Orientation::Vertical, 0);
        brand_below.add_css_class("brand-below");
        brand_below.set_margin_start(18);
        brand_below.set_margin_end(18);
        brand_below.set_margin_bottom(6);
        brand_below.append(&crate::widgets::label(tr("app.name"), &["brand-name"]));
        brand_below.append(&crate::widgets::label(if wizard { tr("shell.setup") } else { tr("shell.center") }, &["brand-sub"]));
        let place_brand = {
            let (side_head, brand, brand_below) = (side_head.clone(), brand.clone(), brand_below.clone());
            move |settings: &gtk::Settings| {
                let below = buttons_on_start(settings.gtk_decoration_layout().as_deref().unwrap_or(""));
                brand_below.set_visible(below);
                if below {
                    side_head.set_title_widget(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
                } else {
                    side_head.set_title_widget(Some(&brand));
                }
            }
        };
        if let Some(settings) = gtk::Settings::default() {
            place_brand(&settings);
            // the old shell's handler would keep that whole shell alive
            let id = settings.connect_gtk_decoration_layout_notify(move |s| place_brand(s));
            if let Some(old) = self.brand_watch.replace(Some(id)) {
                settings.disconnect(old);
            }
        }
        let list = gtk::ListBox::new();
        list.add_css_class("navigation-sidebar");
        list.set_selection_mode(if wizard { gtk::SelectionMode::None } else { gtk::SelectionMode::Single });
        let mut rows = vec![];
        if wizard {
            for (i, s) in STEPS.iter().enumerate() {
                let r = gtk::ListBoxRow::new();
                let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                b.add_css_class("step-row");
                // the step's number, or a check once it is done
                let n = gtk::Stack::new();
                n.add_css_class("step-num");
                n.set_valign(gtk::Align::Center);
                n.set_halign(gtk::Align::Center);
                n.add_named(&gtk::Label::new(Some(&(i + 1).to_string())), Some("num"));
                let ck = gtk::Image::from_icon_name("studio-object-select-symbolic");
                ck.set_pixel_size(12);
                n.add_named(&ck, Some("check"));
                b.append(&n);
                let l = gtk::Label::new(Some(page_title(s)));
                l.add_css_class("step-label");
                l.set_xalign(0.0);
                b.append(&l);
                r.set_child(Some(&b));
                r.update_property(&[gtk::accessible::Property::Label(&trf("shell.step_n", &[&(i + 1), &page_title(s)]))]);
                list.append(&r);
                rows.push((s.to_string(), r));
            }
        } else {
            for (p, icon) in CENTER {
                let r = gtk::ListBoxRow::new();
                let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                b.set_margin_top(4);
                b.set_margin_bottom(4);
                b.set_margin_start(4);
                b.append(&crate::widgets::sym(icon));
                let l = gtk::Label::new(Some(page_title(p)));
                l.set_xalign(0.0);
                b.append(&l);
                r.set_child(Some(&b));
                list.append(&r);
                rows.push((p.to_string(), r));
            }
        }
        let w = Rc::downgrade(self);
        list.connect_row_activated(move |_, row| {
            let Some(st) = w.upgrade() else { return };
            let page = st.shell.borrow().as_ref().and_then(|sh| sh.rows.iter().find(|(_, r)| r == row).map(|(p, _)| p.clone()));
            if let Some(p) = page {
                if st.mode.get() == Mode::Wizard {
                    let i = STEPS.iter().position(|s| *s == p).unwrap_or(0);
                    // free movement up to Review; Apply and Done only through the buttons
                    if i <= st.max_step.get() && i <= REVIEW && !st.running.get() && st.result.borrow().is_none() {
                        st.go(&p);
                    }
                } else if *st.page.borrow() != p {
                    st.go(&p);
                }
            }
        });
        let side_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&list).vexpand(true).build();
        let side_foot = gtk::Box::new(gtk::Orientation::Vertical, 2);
        side_foot.set_margin_start(12);
        side_foot.set_margin_end(12);
        side_foot.set_margin_bottom(10);
        side_foot.set_margin_top(8);
        side_foot.append(&foot_help());
        let side = adw::ToolbarView::new();
        side.add_top_bar(&side_head);
        let side_body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        side_body.append(&brand_below);
        side_body.append(&side_scroll);
        side.set_content(Some(&side_body));
        side.add_bottom_bar(&side_foot);
        side.add_css_class("studio-sidebar");

        // content
        let title = adw::WindowTitle::new("", "");
        let head = adw::HeaderBar::builder().title_widget(&title).build();
        head.pack_end(&self.menu());
        let stack = gtk::Stack::new();
        stack.set_transition_duration(150);
        stack.set_vexpand(true);
        let toast = adw::ToastOverlay::new();
        toast.set_child(Some(&stack));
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
        bar.append(&back);
        bar.append(&counter);
        bar.append(&next);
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
        let content = adw::ToolbarView::new();
        content.add_top_bar(&head);
        content.set_content(Some(&toast));
        content.add_bottom_bar(&bar);
        content.set_bottom_bar_style(adw::ToolbarStyle::Flat);

        let split = adw::OverlaySplitView::builder()
            .sidebar(&side)
            .content(&content)
            .min_sidebar_width(230.0)
            .max_sidebar_width(270.0)
            .sidebar_width_fraction(0.22)
            .build();
        Shell { root: split, toast, stack, title, bar, back, next, counter, rows, list }
    }

    // ---------------------------------------------------------------- navigation

    pub fn go(self: &Rc<Self>, page: &str) {
        if self.running.get() && page != "apply" {
            self.toast(tr("toast.busy"));
            return;
        }
        let old = self.page.replace(page.to_string());
        let wizard = self.mode.get() == Mode::Wizard;
        if let Some(i) = STEPS.iter().position(|s| *s == page) {
            if wizard && i > self.max_step.get() {
                self.max_step.set(i);
            }
        }
        if !wizard && CENTER.iter().any(|(c, _)| *c == page) {
            self.center_return.replace(page.to_string());
        }
        *self.on_next.borrow_mut() = None;
        *self.search.borrow_mut() = None;
        self.kept.borrow_mut().clear();
        // the Troubleshoot tests stop with their page
        crate::pages::ttests::stop_open();
        {
            let sh = self.shell.borrow();
            let Some(sh) = sh.as_ref() else { return };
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
            sh.bar.set_visible(wizard || matches!(page, "review" | "apply" | "done"));
            sh.title.set_title(page_title(page));
            if wizard {
                let n = i.map(|i| i + 1).unwrap_or(1);
                let t = trf("shell.step_of", &[&n, &STEPS.len()]);
                sh.counter.set_label(&t);
                sh.title.set_subtitle("");
            } else {
                sh.counter.set_label("");
                sh.title.set_subtitle("");
                if page == "review" || page == "apply" || page == "done" {
                    sh.back.set_visible(page == "review");
                    sh.next.set_visible(true);
                }
            }
            // sidebar state
            // pages outside the step list belong to a step (the anti-cheat guide, Game launch options to Gaming)
            let step_page = if matches!(page, "eac" | "launch") { "gaming" } else { page };
            for (p, r) in &sh.rows {
                if wizard {
                    let child = r.child();
                    if let Some(b) = child {
                        let idx = STEPS.iter().position(|s| s == p).unwrap_or(0);
                        let cur = STEPS.iter().position(|s| *s == step_page).unwrap_or(0);
                        for c in ["current", "done", "locked"] {
                            b.remove_css_class(c);
                        }
                        let done = idx != cur && (idx < cur || idx <= self.max_step.get());
                        if idx == cur {
                            b.add_css_class("current");
                        } else if done {
                            b.add_css_class("done");
                        } else {
                            b.add_css_class("locked");
                        }
                        if let Some(n) = b.first_child().and_downcast::<gtk::Stack>() {
                            n.set_visible_child_name(if done { "check" } else { "num" });
                        }
                        // only the steps a click can open react to the pointer (the rule of
                        // connect_row_activated: up to Review, not from Apply / Done or after them)
                        let open = idx != cur
                            && idx <= self.max_step.get()
                            && idx <= REVIEW
                            && !matches!(page, "apply" | "done")
                            && !self.running.get()
                            && self.result.borrow().is_none();
                        r.set_activatable(open);
                    }
                } else if p == page {
                    sh.list.select_row(Some(r));
                }
            }
            if !wizard && !CENTER.iter().any(|(c, _)| *c == page) {
                sh.list.unselect_all();
            }
        }
        let w = crate::pages::build(self, page);
        let guard = self.shell.borrow();
        let Some(sh) = guard.as_ref() else { return };
        if let Some(parent) = w.parent() {
            match parent.downcast::<gtk::Stack>() {
                Ok(s) => s.remove(&w),
                Err(p) => {
                    if let Ok(b) = p.downcast::<gtk::Box>() {
                        b.remove(&w);
                    }
                }
            }
        }
        let n = self.serial.get() + 1;
        self.serial.set(n);
        let name = format!("{page}-{n}");
        sh.stack.add_named(&w, Some(&name));
        // the header bar's title only once the page's own heading has scrolled away (it said
        // everything twice); pages without a heading keep it
        sh.title.remove_css_class("title-away");
        if let Some(sc) = w.downcast_ref::<gtk::ScrolledWindow>() {
            if crate::widgets::find_class(sc, "page-title", 6).is_some() {
                sh.title.add_css_class("title-away");
                let t = sh.title.clone();
                sc.vadjustment().connect_value_changed(move |a| {
                    if a.value() > 48.0 {
                        t.remove_css_class("title-away");
                    } else {
                        t.add_css_class("title-away");
                    }
                });
            }
        }
        // a short crossfade, no slides (calm; nothing to follow with the eyes)
        let tr_kind = if old.is_empty() { gtk::StackTransitionType::None } else { gtk::StackTransitionType::Crossfade };
        sh.stack.set_visible_child_full(&name, tr_kind);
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
        drop(guard);
        // keyboard focus goes into the new page
        if self.args.screenshot.is_none() {
            w.child_focus(gtk::DirectionType::TabForward);
        }
    }

    pub fn page_index(&self) -> Option<usize> {
        STEPS.iter().position(|s| *s == self.page.borrow().as_str())
    }

    fn do_next(self: &Rc<Self>) {
        let (vis, sens) = self.shell.borrow().as_ref().map(|s| (s.next.is_visible(), s.next.is_sensitive())).unwrap_or((false, false));
        if !vis || !sens || !self.bar_visible() {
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
        let vis = self.shell.borrow().as_ref().map(|s| s.back.is_visible() && s.back.is_sensitive()).unwrap_or(false);
        if !vis || !self.bar_visible() {
            return;
        }
        if self.mode.get() == Mode::Center {
            let p = self.center_return.borrow().clone();
            self.go(&p);
        } else if matches!(self.page.borrow().as_str(), "eac" | "launch") {
            // the anti-cheat guide and Game launch options are opened from Gaming
            self.go("gaming");
        } else if let Some(i) = self.page_index() {
            if i > 0 {
                self.go(STEPS[i - 1]);
            }
        }
    }

    fn bar_visible(&self) -> bool {
        self.shell.borrow().as_ref().is_some_and(|s| s.bar.is_visible())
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

    /// The header bar's title, for a page whose state changes it (Apply → Finished).
    pub fn set_page_title(&self, t: &str) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            sh.title.set_title(t);
        }
    }

    /// A control center page's pending changes (Apps): the bottom bar shows what is pending and
    /// one button, and only while something is pending (`None` hides it). The button runs
    /// `on_next`.
    pub fn pending_bar(&self, text: Option<&str>, button: &str) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            sh.bar.set_visible(text.is_some());
            sh.counter.set_label(text.unwrap_or(""));
            sh.back.set_visible(false);
            sh.next.set_label(button);
            sh.next.set_visible(true);
            sh.next.set_sensitive(true);
            sh.next.add_css_class("suggested-action");
        }
    }

    pub fn on_next(&self, f: impl Fn() + 'static) {
        *self.on_next.borrow_mut() = Some(Rc::new(f));
    }

    /// Keep page state alive until the next navigation (in addition to what the page keeps already).
    pub fn keep<T: 'static>(&self, v: Rc<T>) {
        self.kept.borrow_mut().push(v);
    }

    pub fn toast(&self, text: &str) {
        if let Some(sh) = self.shell.borrow().as_ref() {
            sh.toast.add_toast(adw::Toast::new(text));
        }
    }

    /// Review `profile` (control center): remembers where to come back to.
    pub fn review(self: &Rc<Self>, profile: Profile, title: String) {
        *self.pending.borrow_mut() = Some(Pending::Profile { profile, setup: false, title });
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
                if let Some(s) = st.search.borrow().as_ref() {
                    s.grab_focus();
                }
            }),
        );
        add("setup", Box::new(|st| st.set_mode(Mode::Wizard, "welcome")));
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
                if let Some((p, _)) = CENTER.get(i as usize) {
                    st.go(p);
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
        self.app.set_accels_for_action("win.close", &["<Ctrl>w", "<Ctrl>q"]);
        self.app.set_accels_for_action("win.shortcuts", &["<Ctrl>question", "F1"]);
        for i in 0..CENTER.len() {
            self.app.set_accels_for_action(&format!("win.goto({i})"), &[&format!("<Ctrl>{}", (i + 1) % 10)]);
        }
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
    pin_window_buttons();
}

/// Keep the window buttons on the right whatever the desktop's `gtk-decoration-layout` or the
/// language: GTK puts the part before ':' at the reading start, which is the right in Arabic, so
/// the layout is mirrored there. Only this process's GTK settings change, never the desktop's.
pub fn pin_window_buttons() {
    if let Some(s) = gtk::Settings::default() {
        let cur = s.gtk_decoration_layout().map(|g| g.to_string()).unwrap_or_default();
        let want = right_layout(&cur, gtk::Widget::default_direction() == gtk::TextDirection::Rtl);
        if cur != want {
            s.set_gtk_decoration_layout(Some(&want));
        }
    }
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

/// `layout`'s window buttons (minimise, maximise, close: the ones it has, all three if it has no
/// close button), always in that order on the right of the title bar. `rtl`: the window is right
/// to left, where GTK puts the part before ':' on the right.
fn right_layout(layout: &str, rtl: bool) -> String {
    let has = |b: &str| layout.split([':', ',']).any(|x| x.trim() == b);
    let mut buttons: Vec<&str> = if has("close") { ["minimize", "maximize", "close"].into_iter().filter(|b| has(b)).collect() } else { vec!["minimize", "maximize", "close"] };
    if rtl {
        buttons.reverse();
        format!("{}:", buttons.join(","))
    } else {
        format!(":{}", buttons.join(","))
    }
}

/// "light" (also for anything unknown), "dark" or "system".
pub fn appearance_name(v: &str) -> &'static str {
    match v {
        "dark" => "dark",
        "system" => "system",
        _ => "light",
    }
}

/// Light by default (the app's own neutral palette); dark, or whatever the system prefers.
pub fn apply_appearance(v: &str) {
    adw::StyleManager::default().set_color_scheme(match appearance_name(v) {
        "dark" => adw::ColorScheme::ForceDark,
        "system" => adw::ColorScheme::Default,
        _ => adw::ColorScheme::ForceLight,
    });
}

pub fn page_title(p: &str) -> &'static str {
    match p {
        "welcome" => tr("page.welcome"),
        "preflight" => tr("page.preflight"),
        "drivers" => tr("page.drivers"),
        "gaming" => tr("page.gaming"),
        "apps" => tr("page.apps"),
        "system" => tr("page.system"),
        "look" => tr("page.look"),
        "desktop" => tr("page.desktop"),
        "review" => tr("page.review"),
        "apply" => tr("page.apply"),
        "done" => tr("page.done"),
        "dashboard" => tr("page.dashboard"),
        "center-apps" => tr("page.apps"),
        "tweaks" => tr("page.tweaks"),
        "center-look" => tr("page.center_look"),
        "history" => tr("page.history"),
        "profiles" => tr("page.profiles"),
        "eac" => tr("page.eac"),
        "troubleshoot" => tr("page.troubleshoot"),
        "launch" => tr("page.launch"),
        "sensors" => tr("page.sensors"),
        _ => "",
    }
}

/// Whether a `gtk-decoration-layout` puts any window button before the title (at the reading
/// start: the right in Arabic, where `right_layout` puts them there).
fn buttons_on_start(layout: &str) -> bool {
    let start = layout.split(':').next().unwrap_or("");
    start.split(',').any(|b| matches!(b.trim(), "close" | "minimize" | "maximize"))
}

pub fn activate(app: &adw::Application, args: Args) {
    if let Some(w) = app.active_window() {
        w.present();
        return;
    }
    // Appearance (main menu, saved in studio.json): light unless chosen otherwise.
    // ANDALUS_CENTER_SCHEME=light|dark|system overrides it for one run (screenshots, tests).
    let look = std::env::var("ANDALUS_CENTER_SCHEME").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| Settings::load().appearance);
    apply_appearance(&look);
    // ANDALUS_CENTER_DECORATION_LAYOUT=<gtk-decoration-layout> stands in for the desktop's layout
    // for one run (tests: the buttons stay on the right even with "close,minimize,maximize:")
    if let Some(s) = gtk::Settings::default() {
        crisp_text(&s);
        if let Some(l) = std::env::var("ANDALUS_CENTER_DECORATION_LAYOUT").ok().filter(|v| !v.is_empty()) {
            s.set_gtk_decoration_layout(Some(&l));
        }
        // the desktop may change it later (another look, a GNOME setting): pin it again
        s.connect_gtk_decoration_layout_notify(|_| pin_window_buttons());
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

/// The sidebar's footer: a small "?" that tells, on hover (tooltip) or click (popover), that
/// Andalus works with the distribution's own tools. Start-aligned, so it sits in the reading
/// corner in both directions.
fn foot_help() -> gtk::MenuButton {
    let text = tr("shell.foot");
    let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    pop_box.add_css_class("foot-help-pop");
    let h = crate::widgets::label(tr("p6.foot_head"), &["heading"]);
    h.set_xalign(0.0);
    pop_box.append(&h);
    let l = crate::widgets::label(text, &["dim"]);
    l.set_wrap(true);
    l.set_max_width_chars(32);
    l.set_xalign(0.0);
    pop_box.append(&l);
    let pop = gtk::Popover::builder().child(&pop_box).position(gtk::PositionType::Top).build();
    let b = gtk::MenuButton::builder().icon_name("studio-help-circle-symbolic").popover(&pop).halign(gtk::Align::Start).build();
    b.add_css_class("flat");
    b.add_css_class("circular");
    b.add_css_class("foot-help");
    // the tooltip names what the button opens; the popover says it
    b.set_tooltip_text(Some(tr("p6.foot_tip")));
    b.update_property(&[gtk::accessible::Property::Label(tr("p6.foot_tip")), gtk::accessible::Property::Description(text)]);
    b
}

#[cfg(test)]
mod tests {
    use super::{buttons_on_start, right_layout};

    #[test]
    fn window_buttons_stay_on_the_right() {
        for l in ["icon:minimize,maximize,close", "close,minimize,maximize:", "", "close,maximize,minimize:icon", ":minimize,maximize,close"] {
            assert_eq!(right_layout(l, false), ":minimize,maximize,close", "{l}");
            assert_eq!(right_layout(l, true), "close,maximize,minimize:", "{l}");
            assert!(!buttons_on_start(&right_layout(l, false)));
            // Arabic: before ':' is the right, the sidebar's side (its name moves below)
            assert!(buttons_on_start(&right_layout(l, true)));
        }
        assert_eq!(right_layout("appmenu:close", false), ":close");
        assert_eq!(right_layout("close:appmenu", true), "close:");
        assert_eq!(right_layout("icon:", false), ":minimize,maximize,close");
        // idempotent: pinning again after a language change only mirrors it
        assert_eq!(right_layout(&right_layout("appmenu:close", true), false), ":close");
    }

    #[test]
    fn decoration_layout_sides() {
        assert!(buttons_on_start("close,minimize,maximize:"));
        assert!(buttons_on_start("close:appmenu"));
        assert!(buttons_on_start("close,minimize"));
        assert!(!buttons_on_start("appmenu:minimize,maximize,close"));
        assert!(!buttons_on_start(":close"));
        assert!(!buttons_on_start("icon:close"));
        assert!(!buttons_on_start(""));
    }
}
