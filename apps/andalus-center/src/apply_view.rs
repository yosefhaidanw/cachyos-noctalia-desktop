//! The Apply page. On top, always in view: where the run is (step n of m, percent, the phase
//! strip, elapsed time and a rough time left). Below: the steps grouped by phase (snapshot, system
//! update, packages, AUR, settings, desktop), each with its state and how long it took, the guide
//! for the paru terminal, and the log. The work runs on a worker thread (runner.rs); its messages
//! arrive through an async channel, so the UI never blocks.
use crate::court::Basin;
use crate::i18n::{tr, trf};
use crate::changes::{self, Mark};
use crate::runner::{self, Msg, Phase, StepInfo, StepState, Task, TweakNames, PHASES};
use crate::studio::{Mode, Pending, Studio, Summary};
use crate::widgets;
use adw::prelude::*;
use andalus_core::apply;
use andalus_core::job::Event;
use andalus_core::tweaks::{self, Tweak};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A tweak's name for the step list (one place, so a translated name can be used here too).
/// A setting's name on Apply and Done. A look part names its group too, as Review does
/// ("Title bars: Normal"): the option's name alone ("Normal", "Darkly") is ambiguous next to the
/// other parts of the same look.
pub fn tweak_title(t: &Tweak, look: &andalus_core::look::Look) -> String {
    let lang = crate::i18n::lang();
    let opt = t.name_in(lang);
    let Some(part) = t.choice.as_deref().and_then(|c| look.choice(c)).map(|c| c.name_in(lang).to_string()).filter(|p| !p.is_empty()) else {
        return opt.to_string();
    };
    // a Latin option name inside an Arabic line keeps its own direction
    let opt = if crate::i18n::is_arabic() && !opt.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) { format!("\u{2068}{opt}\u{2069}") } else { opt.to_string() };
    format!("{part}: {opt}")
}

/// One row of the step list: a single step, or every step of one setting (a tweak's changes
/// are one row, not one row per file or key).
struct StepRow {
    title: String,
    phase: Phase,
    /// the technical line shown when it is done (a single step's detail)
    detail: String,
    tweak: Option<String>,
    keys: Vec<String>,
    row: adw::ActionRow,
    icon: gtk::Stack,
    time: gtk::Label,
    started: Cell<Option<Instant>>,
    /// why it failed (the first failed step's message)
    reason: RefCell<Option<String>>,
}

/// An app's card on the Apply page and the step keys that install (or remove) it.
struct ItemUi {
    id: Option<String>,
    name: String,
    keys: Vec<String>,
    card: changes::Card,
    remove: bool,
}

/// Where a group of steps stands: running if one runs, else failed / done once all ended.
fn combined(states: &[Option<StepState>], fin: bool) -> Option<StepState> {
    if states.contains(&Some(StepState::Running)) {
        return Some(StepState::Running);
    }
    let ended = states.iter().filter(|s| s.is_some()).count();
    if ended == 0 {
        return None;
    }
    if ended < states.len() && !fin {
        return Some(StepState::Running);
    }
    if states.contains(&Some(StepState::Failed)) {
        Some(StepState::Failed)
    } else if states.iter().flatten().all(|s| *s == StepState::Skipped) {
        Some(StepState::Skipped)
    } else {
        Some(StepState::Done)
    }
}

struct PhaseUi {
    phase: Phase,
    group: adw::PreferencesGroup,
    keys: Vec<String>,
    status: gtk::Label,
    chip: gtk::Box,
    chip_icon: gtk::Stack,
}

pub struct ApplyView {
    pub widget: gtk::Box,
    /// the page title ("Applying" → "Finished") and its sentence (hidden while it runs)
    page_title: gtk::Label,
    page_sub: gtk::Label,
    body: gtk::Box,
    steps_sc: gtk::ScrolledWindow,
    rows: RefCell<Vec<StepRow>>,
    /// step key -> its row
    by_key: RefCell<HashMap<String, usize>>,
    info: RefCell<HashMap<String, StepInfo>>,
    /// the reviewed plan, to ask for the same again; and that the password was not given for it
    plan: RefCell<Option<andalus_core::plan::Plan>>,
    not_given: Cell<bool>,
    kstate: RefCell<HashMap<String, StepState>>,
    kstart: RefCell<HashMap<String, Instant>>,
    items: RefCell<Vec<ItemUi>>,
    /// (app id, name) of the apps in the plan that no step installs this time (AUR turned off)
    not_run: RefCell<Vec<(String, String)>>,
    ctx: RefCell<Option<Rc<crate::engine::Ctx>>>,
    order: RefCell<Vec<String>>,
    phases: RefCell<Vec<PhaseUi>>,
    total: Cell<usize>,
    state_icon: gtk::Stack,
    headline: gtk::Label,
    percent: gtk::Label,
    basin: Basin,
    /// the water on its way to the new level
    rise: adw::TimedAnimation,
    current: gtk::Label,
    /// the parts of the run in the room, each with its state
    strip: gtk::Box,
    time: gtk::Label,
    attention: gtk::Box,
    aur_guide: RefCell<Option<adw::ExpanderRow>>,
    log: gtk::TextBuffer,
    logview: gtk::TextView,
    skip: gtk::Button,
    /// the run's question (try again / skip) and where the answer goes
    ask_box: gtk::Box,
    ask_title: gtk::Label,
    ask_body: gtk::Label,
    ask_tx: Rc<RefCell<Option<async_channel::Sender<bool>>>>,
    asking: Rc<Cell<bool>>,
    /// how long each finished step took, seconds (the estimates of the rest follow the pace)
    kdur: RefCell<HashMap<String, u64>>,
    counts: Cell<(usize, usize, usize)>,
    pub finished: Cell<bool>,
    cancel: Arc<AtomicBool>,
    undo: bool,
    setup: bool,
    run: RefCell<String>,
    due: RefCell<andalus_core::updates::Due>,
    /// what the run had to say before it began (it is said again when it is over)
    notes: RefCell<Vec<String>>,
    /// somebody looks at the log, or a button of the pointer is down: the page stays
    reading: Rc<Cell<bool>>,
    held: Rc<Cell<bool>>,
    started: Cell<Option<Instant>>,
    waiting: Cell<bool>,
    ticker: RefCell<Option<glib::SourceId>>,
}

/// How long the full basin stands (it rises for 0.6 s of it).
const AFTER: Duration = Duration::from_millis(1600);

/// pending (a dot) · running (a spinner) · done · skipped · failed, at `size` px.
fn icon_stack(size: i32) -> gtk::Stack {
    let s = gtk::Stack::new();
    s.set_valign(gtk::Align::Center);
    s.set_halign(gtk::Align::Center);
    s.set_size_request(size, size);
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("dot");
    dot.set_halign(gtk::Align::Center);
    dot.set_valign(gtk::Align::Center);
    s.add_named(&dot, Some("pending"));
    let sp = adw::Spinner::new();
    sp.set_size_request(size.min(16), size.min(16));
    s.add_named(&sp, Some("running"));
    let ok = gtk::Image::from_icon_name("studio-status-ok-symbolic");
    ok.add_css_class("level-ok");
    s.add_named(&ok, Some("done"));
    let sk = gtk::Image::from_icon_name("studio-status-ok-symbolic");
    sk.add_css_class("dimmed");
    s.add_named(&sk, Some("skipped"));
    let f = gtk::Image::from_icon_name("studio-status-problem-symbolic");
    f.add_css_class("level-fail");
    s.add_named(&f, Some("failed"));
    s.set_visible_child_name("pending");
    s
}

pub fn phase_title(p: Phase) -> &'static str {
    match p {
        Phase::Snapshot => tr("ap.ph_snapshot"),
        Phase::Update => tr("ap.ph_update"),
        Phase::Packages => tr("ap.ph_packages"),
        Phase::Aur => tr("ap.ph_aur"),
        Phase::Web => tr("ap.ph_web"),
        Phase::Replaced => tr("ap.ph_replaced"),
        Phase::Settings => tr("ap.ph_settings"),
        Phase::Desktop => tr("ap.ph_desktop"),
    }
}

fn phase_desc(p: Phase, undo: bool) -> &'static str {
    match p {
        _ if undo => "",
        Phase::Snapshot => tr("ap.phd_snapshot"),
        Phase::Update => tr("ap.phd_update"),
        Phase::Packages => tr("ap.phd_packages"),
        Phase::Aur => tr("ap.phd_aur"),
        Phase::Web => tr("ap.phd_web"),
        Phase::Replaced => tr("ap.phd_replaced"),
        Phase::Settings => tr("ap.phd_settings"),
        Phase::Desktop => tr("ap.phd_desktop"),
    }
}

/// 75 → "1:15"; 3725 → "1:02:05"
fn clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// paru's own prompts, quoted as they appear in the terminal
const PROMPT_YN: &str = "[Y/n]";
const PROMPT_PW: &str = "[sudo] password";
const PROMPT_NUM: &str = "Enter a number (default=1)";

/// 252 → "4 min 12 s"
pub fn duration_words(secs: u64) -> String {
    match secs {
        0..=59 => trf("ap.dur_s", &[&secs]),
        60..=3599 => trf("ap.dur_ms", &[&(secs / 60), &(secs % 60)]),
        _ => trf("ap.dur_hm", &[&(secs / 3600), &(secs / 60 % 60)]),
    }
}

/// What a beginner meets in the paru terminal, as rows with the key to press; with the time it
/// usually takes. Shown before and while the AUR step runs (and on Review).
pub fn aur_guide(pkgs: &[String], expanded: bool) -> adw::ExpanderRow {
    let (lo, hi) = runner::aur_total(pkgs);
    let slow: Vec<&str> = pkgs.iter().filter(|p| runner::aur_estimate(p).1 >= 600).map(|p| p.as_str()).collect();
    let mut sub = trf("ap.aur_time", &[&lo.div_ceil(60), &hi.div_ceil(60)]);
    if !slow.is_empty() {
        sub.push(' ');
        sub.push_str(&trf("ap.aur_slow", &[&widgets::ltr(&slow.join(", "))]));
    }
    let e = adw::ExpanderRow::builder().title(tr("ap.aur_guide")).subtitle(&sub).subtitle_lines(3).expanded(expanded).build();
    e.add_prefix(&widgets::sym("studio-utilities-terminal-symbolic"));
    let keys = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    for (key, title, desc) in [
        (tr("ap.key_enter"), trf("ap.aur_yn_t", &[&widgets::ltr(PROMPT_YN)]), tr("ap.aur_yn")),
        ("q", tr("ap.aur_files").to_string(), tr("ap.aur_files_d")),
        (tr("ap.key_password"), trf("ap.aur_pw_t", &[&widgets::ltr(PROMPT_PW)]), tr("ap.aur_pw")),
        (tr("ap.key_enter"), trf("ap.aur_num_t", &[&widgets::ltr(PROMPT_NUM)]), tr("ap.aur_num")),
    ] {
        let r = widgets::action_row(&title, desc);
        let k = gtk::Label::new(Some(key));
        k.add_css_class("keycap");
        k.set_valign(gtk::Align::Center);
        keys.add_widget(&k);
        r.add_prefix(&k);
        e.add_row(&r);
    }
    let end = widgets::action_row(tr("ap.aur_end"), tr("ap.aur_end_d"));
    end.add_prefix(&widgets::sym("studio-object-select-symbolic"));
    e.add_row(&end);
    e
}

/// The Apply page (kept alive while it runs, so leaving and coming back shows the same view).
pub fn page(st: &Rc<Studio>) -> gtk::Widget {
    let existing = st.apply.borrow().clone();
    if let Some(v) = existing {
        if v.not_given.get() {
            return crate::pages::done::not_given(st, v.undo, v.plan.borrow().clone());
        }
        v.update_nav(st);
        return v.widget.clone().upcast();
    }
    let pending = st.pending.borrow().clone();
    // test hook: with ANDALUS_CENTER_FAKE_APPLY the wizard's current choices can be played back
    // directly (`--page apply` / `--page done`); a real apply only ever comes from Review
    let synth = pending.is_none() && st.fake.is_some() && st.mode.get() == Mode::Wizard;
    if pending.is_none() && !synth {
        let s = adw::StatusPage::builder().icon_name("studio-status-info-symbolic").title(tr("apply.nothing")).description(tr("apply.nothing_desc")).build();
        st.show_next(false);
        return s.upcast();
    }
    let undo = matches!(pending, Some(Pending::Undo { .. }));
    let setup = synth || matches!(pending, Some(Pending::Profile { setup: true, .. }));
    let view = Rc::new(ApplyView::new(st, undo, setup));
    st.apply.replace(Some(view.clone()));
    st.result.replace(None);
    st.running.set(true);
    view.update_nav(st);
    let skip_aur = st.skip_aur.get();
    let fake = st.fake;
    let st2 = st.clone();
    let v2 = view.clone();
    st.spawn(async move {
        let task = match pending {
            Some(Pending::Undo { run, one: None }) => crate::engine::bg(move || Task::Undo { undo: apply::plan_undo(&run), run, one: None }).await,
            // (looked at again: something may have changed since the question)
            Some(Pending::Undo { run, one: Some(id) }) => {
                let made = crate::engine::bg(move || match andalus_core::part::plan_undo(&run, &id) {
                    Ok(undo) => Ok(Task::Undo { undo, run, one: Some(id) }),
                    Err(r) => Err(crate::pages::did::why(&r, &crate::pages::did::Names::read())),
                });
                match made.await {
                    Ok(t) => t,
                    Err(why) => {
                        v2.fail_early(&st2, &why);
                        return;
                    }
                }
            }
            other => {
                let Some(ctx) = st2.ctx_ready().await else {
                    let why = st2.ctx_error.borrow().clone().unwrap_or_default();
                    v2.fail_early(&st2, &format!("{}: {}", tr("err.load"), crate::widgets::ltr(&why)));
                    return;
                };
                let (profile, setup) = match other {
                    Some(Pending::Profile { profile, setup, .. }) => (profile, setup),
                    _ => {
                        let p = crate::choices::profile(&st2.waiting.borrow(), &ctx);
                        *st2.pending.borrow_mut() = Some(Pending::Profile { profile: p.clone(), setup: true, title: tr("rev.setup").into(), next: None });
                        (p, true)
                    }
                };
                let reviewed = st2.plan.borrow_mut().take();
                let plan = match reviewed {
                    Some(p) => p,
                    // only the simulation may play a plan nobody reviewed (`--page apply`)
                    None if st2.fake.is_none() => {
                        v2.fail_early(&st2, tr("apply.not_reviewed"));
                        return;
                    }
                    None => match crate::engine::plan(&ctx, profile.clone()).await {
                        Ok(p) => p,
                        Err(e) => {
                            v2.fail_early(&st2, &e);
                            return;
                        }
                    },
                };
                v2.plan.replace(Some(plan.clone()));
                let (tw, cat, look) = (ctx.tweaks.clone(), ctx.cat.clone(), ctx.look.clone());
                crate::engine::bg(move || {
                    let mut plan = plan;
                    if skip_aur {
                        plan.aur.clear();
                    } else if fake.is_some_and(|f| f.aur) && plan.aur.is_empty() {
                        // the simulation can show the AUR step on a PC that has every AUR app
                        plan.aur = vec!["klassy".into(), "vesktop".into()];
                    }
                    let all = tweaks::with_apps((*tw).clone(), &cat);
                    let work = apply::prepare(&plan, &all, &cat);
                    let mut names: TweakNames = all.iter().map(|t| (t.id.clone(), (tweak_title(t, &look), t.category == "desktop"))).collect();
                    // plan.defaults run as user steps of the pseudo-tweak "defaults" (apply::prepare)
                    names.insert("defaults".into(), (crate::i18n::tr("roles.title").to_string(), false));
                    Task::Apply { work: Box::new(work), plan: Box::new(plan), profile, setup, names }
                })
                .await
            }
        };
        // (the names in its sentences are read from files)
        let (task, steps) = crate::engine::bg(move || {
            let steps = task.steps(&crate::pages::did::Names::read());
            (task, steps)
        })
        .await;
        v2.start(&st2, task, steps);
    });
    view.widget.clone().upcast()
}

impl ApplyView {
    fn new(st: &Rc<Studio>, undo: bool, setup: bool) -> ApplyView {
        let (title, sub) = if undo { (tr("apply.title_undo"), tr("apply.sub_undo")) } else { (tr("apply.title"), tr("apply.sub")) };
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        if st.fake.is_some() {
            widget.append(&widgets::banner(tr("apply.simulated")));
        }
        let page = crate::court::Areas::new(crate::court::GAP, crate::pages::beside);
        page.add_css_class("pg");
        page.set_vexpand(true);
        // the court: what is being done, and the water that rises with it; the steps scroll below
        let court = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let head = crate::pages::title(title, sub);
        let page_title = head.first_child().and_downcast::<gtk::Label>().unwrap_or_default();
        let page_sub = head.last_child().and_downcast::<gtk::Label>().unwrap_or_default();
        court.append(&head);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line.add_css_class("rising");
        let basin = Basin::new(title);
        line.append(&basin);
        let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
        words.set_hexpand(true);
        words.set_valign(gtk::Align::Center);
        let percent = widgets::label("", &["rising-n", "numeric"]);
        words.append(&percent);
        let now = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let state_icon = gtk::Stack::new();
        state_icon.add_css_class("rising-sign");
        state_icon.set_valign(gtk::Align::Center);
        state_icon.add_named(&adw::Spinner::new(), Some("running"));
        for (name, icon, class) in [("ok", "studio-status-ok-symbolic", "level-ok"), ("warn", "studio-status-attention-symbolic", "level-warn")] {
            let i = gtk::Image::from_icon_name(icon);
            i.add_css_class(class);
            state_icon.add_named(&i, Some(name));
        }
        now.append(&state_icon);
        let headline = widgets::label(tr("apply.preparing"), &["need-title"]);
        headline.set_hexpand(true);
        now.append(&headline);
        words.append(&now);
        let current = widgets::label("", &["need-sub"]);
        current.set_ellipsize(gtk::pango::EllipsizeMode::End);
        current.set_wrap(false);
        current.set_single_line_mode(true);
        words.append(&current);
        line.append(&words);
        court.append(&line);
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.add_css_class("court-list");
        body.set_valign(gtk::Align::Start);
        let steps_sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&body).build();
        court.append(&steps_sc);
        page.put("c", &court);

        // the room: how far each part is, the time, and what the run asks
        let r = crate::pages::home::room();
        r.set_valign(gtk::Align::Start);
        r.append(&crate::pages::home::heading(tr("ap.parts")));
        let strip = gtk::Box::new(gtk::Orientation::Vertical, 0);
        r.append(&strip);
        let time = widgets::label("", &["know-d", "numeric", "run-time"]);
        r.append(&time);
        let skip = gtk::Button::with_label(tr("apply.stop_waiting"));
        skip.add_css_class("ledge");
        skip.set_visible(false);
        skip.set_tooltip_text(Some(tr("apply.stop_waiting_tip")));
        r.append(&skip);
        let ask_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        ask_box.add_css_class("hot-box");
        ask_box.set_visible(false);
        let ask_title = widgets::label("", &["need-title"]);
        let ask_body = widgets::label("", &["know-d"]);
        ask_body.set_margin_bottom(6);
        ask_box.append(&ask_title);
        ask_box.append(&ask_body);
        let ask_skip = gtk::Button::with_label(tr("ap.ask_skip"));
        ask_skip.add_css_class("ledge");
        ask_skip.set_margin_top(6);
        let ask_retry = gtk::Button::with_label(tr("ap.ask_retry"));
        ask_retry.add_css_class("basket-go");
        ask_box.append(&ask_retry);
        ask_box.append(&ask_skip);
        r.append(&ask_box);
        let ask_tx: Rc<RefCell<Option<async_channel::Sender<bool>>>> = Rc::new(RefCell::new(None));
        let asking = Rc::new(Cell::new(false));
        for (b, again) in [(&ask_retry, true), (&ask_skip, false)] {
            let (tx, bx, asking) = (ask_tx.clone(), ask_box.clone(), asking.clone());
            b.connect_clicked(move |_| {
                if let Some(t) = tx.borrow().as_ref() {
                    let _ = t.send_blocking(again);
                }
                asking.set(false);
                bx.set_visible(false);
            });
        }
        let attention = gtk::Box::new(gtk::Orientation::Vertical, 0);
        attention.set_visible(false);
        r.append(&attention);
        for b in [st.back_button(), st.next_button()].into_iter().flatten() {
            r.append(&b);
        }
        page.put("r", &r);
        widget.append(&page);
        let b2 = basin.downgrade();
        let rise = adw::TimedAnimation::builder()
            .widget(&basin)
            .duration(600)
            .easing(adw::Easing::EaseOutCubic)
            .target(&adw::CallbackAnimationTarget::new(move |v| {
                if let Some(b) = b2.upgrade() {
                    b.set(Some(v));
                }
            }))
            .build();
        basin.set(Some(0.0));
        basin.filling(true);

        let log = gtk::TextBuffer::new(None);
        let logview = gtk::TextView::builder().buffer(&log).editable(false).monospace(true).wrap_mode(gtk::WrapMode::WordChar).cursor_visible(false).build();
        logview.add_css_class("log-view");
        logview.set_top_margin(10);
        logview.set_bottom_margin(10);
        logview.set_left_margin(12);
        logview.set_right_margin(12);
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        skip.connect_clicked(move |b| {
            c.store(true, Ordering::Relaxed);
            b.set_sensitive(false);
        });
        ApplyView {
            widget,
            page_title,
            page_sub,
            body,
            steps_sc,
            rows: RefCell::new(vec![]),
            by_key: RefCell::new(HashMap::new()),
            info: RefCell::new(HashMap::new()),
            kstate: RefCell::new(HashMap::new()),
            kstart: RefCell::new(HashMap::new()),
            items: RefCell::new(vec![]),
            not_run: RefCell::new(vec![]),
            ctx: RefCell::new(st.ctx.borrow().clone()),
            order: RefCell::new(vec![]),
            phases: RefCell::new(vec![]),
            total: Cell::new(0),
            state_icon,
            headline,
            percent,
            basin,
            rise,
            current,
            strip,
            time,
            attention,
            aur_guide: RefCell::new(None),
            log,
            logview,
            skip,
            ask_box,
            ask_title,
            ask_body,
            ask_tx,
            asking,
            kdur: RefCell::new(HashMap::new()),
            counts: Cell::new((0, 0, 0)),
            finished: Cell::new(false),
            plan: RefCell::default(),
            not_given: Cell::new(false),
            cancel,
            undo,
            setup,
            run: RefCell::new(String::new()),
            due: RefCell::default(),
            notes: RefCell::default(),
            reading: Rc::default(),
            held: Rc::default(),
            started: Cell::new(None),
            waiting: Cell::new(false),
            ticker: RefCell::new(None),
        }
    }

    /// The buttons of this page: no Back while it runs; Continue once finished.
    pub fn update_nav(&self, st: &Rc<Studio>) {
        // Back only when nothing ran (the plan could not be prepared); Continue once finished
        let early = self.finished.get() && st.result.borrow().is_none();
        st.show_back(early);
        st.set_next(tr("nav.continue"), "suggested");
        st.next_sensitive(self.finished.get() && !early);
        st.show_next(self.finished.get() && !early);
        st.on_next({
            let w = Rc::downgrade(st);
            move || {
                if let Some(st) = w.upgrade() {
                    st.go("done");
                }
            }
        });
    }

    /// The water rises (or, for a new count, settles) to `to`, 0..1.
    fn level(&self, to: f64) {
        let from = self.basin.full().unwrap_or(0.0);
        if (from - to).abs() < 0.001 {
            return;
        }
        if !self.basin.is_mapped() {
            self.rise.pause();
            self.basin.set(Some(to));
            return;
        }
        self.rise.set_value_from(from);
        self.rise.set_value_to(to);
        self.rise.play();
    }

    fn fail_early(&self, st: &Rc<Studio>, msg: &str) {
        self.headline.set_label(msg);
        self.state_icon.set_visible_child_name("warn");
        self.finished.set(true);
        self.basin.filling(false);
        st.running.set(false);
        if *st.page.borrow() == "apply" {
            self.update_nav(st);
        }
    }

    fn start(self: &Rc<Self>, st: &Rc<Studio>, task: Task, steps: Vec<StepInfo>) {
        *self.run.borrow_mut() = task.run_id();
        if let Task::Apply { work, .. } = &task {
            for n in &work.notes {
                let n = crate::i18n::tx(n);
                self.body.append(&widgets::notice(crate::engine::Level::Warn, "", &n));
                self.notes.borrow_mut().push(n);
            }
        }
        if steps.is_empty() {
            self.headline.set_label(tr("apply.empty"));
        }
        let aur: Vec<String> = match &task {
            Task::Apply { work, .. } => work.aur.clone(),
            Task::Undo { .. } => vec![],
        };
        if self.ctx.borrow().is_none() {
            *self.ctx.borrow_mut() = st.ctx.borrow().clone();
        }
        // the apps first, as cards with their icons: what most people look for
        if let (Task::Apply { plan, work, .. }, Some(ctx)) = (&task, self.ctx.borrow().clone()) {
            self.app_cards(&ctx, plan, work, &steps);
        }
        // one group per phase, in the phase order; steps keep their run order inside; the steps
        // of one setting share a row
        let mut phases = vec![];
        let cols = &self.body;
        let mut rows = self.rows.borrow_mut();
        let mut by_key = self.by_key.borrow_mut();
        let ctx = self.ctx.borrow().clone();
        for ph in PHASES {
            let mine: Vec<&StepInfo> = steps.iter().filter(|s| s.phase == *ph).collect();
            if mine.is_empty() {
                continue;
            }
            let g = widgets::group(phase_title(*ph), phase_desc(*ph, self.undo));
            g.add_css_class("run-part");
            let status = widgets::label("", &["card-word", "numeric"]);
            status.set_wrap(false);
            let merge = matches!(ph, Phase::Settings | Phase::Desktop);
            let first = rows.len();
            for s in &mine {
                if merge {
                    let same = (first..rows.len()).find(|&i| rows[i].title == s.title && rows[i].tweak == s.tweak);
                    if let Some(i) = same {
                        rows[i].keys.push(s.key.clone());
                        by_key.insert(s.key.clone(), i);
                        continue;
                    }
                }
                // a setting says what it does; a package step lists its packages
                let caption = match (&s.tweak, &ctx) {
                    (Some(t), Some(c)) => changes::tweak_caption(c, t),
                    _ => String::new(),
                };
                // a package step: how many, the names in the tooltip (the apps have their cards
                // with icons above); never a wrapped line of package names
                let detail = widgets::plain(&s.detail);
                let names: Vec<&str> = detail.trim_matches(|c: char| c.is_control()).split_whitespace().collect();
                let pkg_step = matches!(s.phase, Phase::Packages | Phase::Replaced) && s.tweak.is_none() && !names.is_empty() && names.iter().all(|p| andalus_core::job::valid_package(p) || p.contains('.'));
                let sub = if !caption.is_empty() {
                    caption.clone()
                } else if pkg_step {
                    crate::i18n::trn("p6.n_packages", names.len(), &[])
                } else {
                    s.detail.clone()
                };
                let row = widgets::action_row(&s.title, &sub);
                if pkg_step {
                    row.set_tooltip_text(Some(&detail));
                }
                row.set_title_lines(2);
                row.set_subtitle_lines(2);
                let icon = icon_stack(24);
                row.add_prefix(&icon);
                let time = widgets::label("", &["step-time", "numeric"]);
                time.set_valign(gtk::Align::Center);
                time.set_wrap(false);
                row.add_suffix(&time);
                g.add(&row);
                by_key.insert(s.key.clone(), rows.len());
                rows.push(StepRow {
                    title: s.title.clone(),
                    phase: s.phase,
                    detail: sub.clone(),
                    tweak: s.tweak.clone(),
                    keys: vec![s.key.clone()],
                    row,
                    icon,
                    time,
                    started: Cell::new(None),
                    reason: RefCell::new(None),
                });
            }
            if *ph == Phase::Aur && !aur.is_empty() {
                let guide = aur_guide(&aur, true);
                g.add(&guide);
                self.aur_guide.replace(Some(guide));
            }
            cols.append(&g);
            // in the room: the part's name with its state
            let chip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            chip.add_css_class("phase-chip");
            let chip_icon = icon_stack(16);
            chip.append(&chip_icon);
            let name = widgets::label(phase_title(*ph), &["phase-name"]);
            name.set_hexpand(true);
            chip.append(&name);
            chip.append(&status);
            self.strip.append(&chip);
            phases.push(PhaseUi { phase: *ph, group: g.clone(), keys: mine.iter().map(|s| s.key.clone()).collect(), status, chip, chip_icon });
        }
        *self.info.borrow_mut() = steps.iter().map(|s| (s.key.clone(), s.clone())).collect();
        *self.order.borrow_mut() = steps.iter().map(|s| s.key.clone()).collect();
        drop(rows);
        drop(by_key);
        self.phases.replace(phases);
        self.total.set(steps.len());
        let exp = gtk::Expander::new(Some(tr("a6.show_details")));
        let sc = gtk::ScrolledWindow::builder().child(&self.logview).min_content_height(220).max_content_height(320).build();
        let frame = gtk::Frame::new(None);
        frame.add_css_class("log-frame");
        frame.set_child(Some(&sc));
        frame.set_margin_top(8);
        exp.set_child(Some(&frame));
        let w = Rc::downgrade(self);
        exp.connect_expanded_notify(move |e| {
            if let Some(v) = w.upgrade().filter(|_| e.is_expanded()) {
                v.reading.set(true);
            }
        });
        self.body.append(&exp);
        let (press, held) = (gtk::EventControllerLegacy::new(), self.held.clone());
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        press.connect_event(move |_, e| {
            use gtk::gdk::EventType::{ButtonPress, ButtonRelease, TouchBegin, TouchCancel, TouchEnd};
            match e.event_type() {
                ButtonPress | TouchBegin => held.set(true),
                ButtonRelease | TouchEnd | TouchCancel => held.set(false),
                _ => {}
            }
            glib::Propagation::Proceed
        });
        st.win.add_controller(press.clone());
        // (the window outlives this page)
        let win = st.win.downgrade();
        self.widget.connect_unrealize(move |_| {
            if let Some(w) = win.upgrade().filter(|_| press.widget().is_some()) {
                w.remove_controller(&press);
            }
        });
        self.headline.set_label(if self.undo { tr("apply.running_undo") } else { tr("apply.running") });
        // while it runs the overview is all that matters: more room for the steps at 700 px
        self.page_sub.set_visible(false);
        self.started.set(Some(Instant::now()));
        self.refresh();
        // the clock: once a second while it runs (not counted as busy)
        let w: Weak<ApplyView> = Rc::downgrade(self);
        let id = glib::timeout_add_seconds_local(1, move || match w.upgrade() {
            Some(v) if !v.finished.get() => {
                v.tick();
                glib::ControlFlow::Continue
            }
            Some(v) => {
                v.ticker.replace(None);
                glib::ControlFlow::Break
            }
            None => glib::ControlFlow::Break,
        });
        self.ticker.replace(Some(id));
        let (tx, rx) = async_channel::unbounded::<Msg>();
        let (atx, arx) = async_channel::unbounded::<bool>();
        self.ask_tx.replace(Some(atx));
        let cancel = self.cancel.clone();
        let fake = st.fake;
        std::thread::spawn(move || runner::run(task, tx, arx, cancel, fake));
        let me = self.clone();
        let st2 = st.clone();
        st.spawn(async move {
            while let Ok(m) = rx.recv().await {
                let end = matches!(m, Msg::Finished { .. } | Msg::NotGiven);
                me.handle(&st2, m);
                if end {
                    break;
                }
            }
            if !me.finished.get() {
                // the worker stopped without a final message
                me.handle(&st2, Msg::Finished { failures: 1 });
            }
        });
    }

    /// What the run did, item by item.
    fn report(&self) -> changes::Report {
        let ks = self.kstate.borrow();
        let mark = |keys: &[String]| match combined(&keys.iter().map(|k| ks.get(k).copied()).collect::<Vec<_>>(), true) {
            None => Mark::Waiting,
            Some(StepState::Running) => Mark::Working,
            Some(StepState::Done) => Mark::Done,
            Some(StepState::Skipped) => Mark::Same,
            Some(StepState::Failed) => Mark::Failed,
        };
        let mut r = changes::Report::default();
        for it in self.items.borrow().iter() {
            let m = mark(&it.keys);
            if it.remove {
                r.removed.push((it.id.clone(), it.name.clone(), m));
            } else if m == Mark::Waiting {
                r.apps_not_run.push((it.id.clone().unwrap_or_default(), it.name.clone()));
            } else {
                r.apps.push((it.id.clone().unwrap_or_default(), it.name.clone(), m));
            }
        }
        r.apps_not_run.extend(self.not_run.borrow().iter().cloned());
        for row in self.rows.borrow().iter() {
            let m = mark(&row.keys);
            let why = row.reason.borrow().clone().unwrap_or_default();
            if matches!(row.phase, Phase::Settings | Phase::Desktop) {
                r.settings.push((row.tweak.clone(), row.title.clone(), m, why.clone()));
            }
            if m == Mark::Failed {
                // a package step's apps have their own cards; the row names the step
                r.failed.push((row.title.clone(), why, row.tweak.clone()));
            }
        }
        r.notes = self.notes.borrow().clone();
        r.log = self.log.text(&self.log.start_iter(), &self.log.end_iter(), false).to_string();
        r
    }

    /// The apps this run installs and removes, as cards whose mark follows the steps that do it.
    fn app_cards(&self, ctx: &crate::engine::Ctx, plan: &andalus_core::plan::Plan, work: &andalus_core::apply::Work, steps: &[StepInfo]) {
        use andalus_core::job::RootOp;
        let has = |k: &str| steps.iter().any(|s| s.key == k);
        let (mut inst, mut rem): (HashMap<&str, String>, HashMap<&str, String>) = (HashMap::new(), HashMap::new());
        for (i, op) in work.job.ops.iter().enumerate() {
            match op {
                RootOp::Install { packages } => packages.iter().for_each(|p| {
                    inst.entry(p.as_str()).or_insert(format!("root:{i}"));
                }),
                RootOp::Flatpak { apps } => apps.iter().for_each(|p| {
                    inst.entry(p.as_str()).or_insert(format!("root:{i}"));
                }),
                RootOp::Remove { packages: gone } | RootOp::RemoveNamed { packages: gone, .. } | RootOp::FlatpakRemove { apps: gone } => gone.iter().for_each(|p| {
                    rem.entry(p.as_str()).or_insert(format!("root:{i}"));
                }),
                _ => {}
            }
        }
        if has("aur") {
            work.aur.iter().for_each(|p| {
                inst.entry(p.as_str()).or_insert_with(|| "aur".into());
            });
        }
        if has("late") {
            work.late.iter().for_each(|l| {
                rem.entry(l.package.as_str()).or_insert_with(|| "late".into());
            });
        }
        let mut items = self.items.borrow_mut();
        let mut not_run = vec![];
        let add = changes::grid();
        for a in &plan.apps {
            let mut keys: Vec<String> = a.items.iter().filter_map(|p| inst.get(p.as_str()).cloned()).collect();
            if a.via == "webapp" && has(&format!("web:{}", a.id)) {
                keys.push(format!("web:{}", a.id));
            }
            keys.dedup();
            let name = ctx.cat.app(&a.id).map(crate::i18n::app_name).unwrap_or_else(|| a.name.clone());
            if keys.is_empty() {
                not_run.push((a.id.clone(), name));
                continue;
            }
            let card = changes::Card::new(changes::app_icon(ctx, Some(&a.id), &name, 32), &name, tr("a6.st_wait"), Mark::Waiting);
            add.put(&card.child);
            items.push(ItemUi { id: Some(a.id.clone()), name, keys, card, remove: false });
        }
        let gone = changes::removed(ctx, plan);
        let rm = changes::grid();
        for r in gone {
            let mut keys: Vec<String> = r.packages.iter().filter_map(|p| rem.get(p.as_str()).cloned()).collect();
            keys.dedup();
            if keys.is_empty() {
                continue;
            }
            let card = changes::Card::new(changes::app_icon(ctx, r.app.as_deref(), &r.name, 32), &r.name, tr("a6.st_rm_wait"), Mark::Remove);
            rm.put(&card.child);
            items.push(ItemUi { id: r.app.clone(), name: r.name, keys, card, remove: true });
        }
        let n_add = items.iter().filter(|i| !i.remove).count();
        let n_rm = items.len() - n_add;
        if n_add > 0 {
            self.body.append(&changes::section(tr("a6.ap_apps"), n_add, "", &add));
        }
        if n_rm > 0 {
            self.body.append(&changes::section(tr("a6.ap_removing"), n_rm, "", &rm));
        }
        self.not_run.replace(not_run);
    }

    /// The cards of the items that `key` belongs to follow its state.
    fn update_items(&self, key: &str) {
        let ks = self.kstate.borrow();
        let fin = self.finished.get();
        for it in self.items.borrow().iter().filter(|i| i.keys.iter().any(|k| k == key)) {
            let states: Vec<Option<StepState>> = it.keys.iter().map(|k| ks.get(k).copied()).collect();
            let (mark, word) = match (combined(&states, fin), it.remove) {
                (None, false) => (Mark::Waiting, tr("a6.st_wait")),
                (None, true) => (Mark::Remove, tr("a6.st_rm_wait")),
                (Some(StepState::Running), false) => (Mark::Working, tr("a6.st_installing")),
                (Some(StepState::Running), true) => (Mark::Working, tr("a6.st_removing")),
                (Some(StepState::Done), false) => (Mark::Done, tr("a6.st_installed")),
                (Some(StepState::Done), true) => (Mark::Remove, tr("a6.st_removed")),
                (Some(StepState::Skipped), false) => (Mark::Same, tr("a6.st_had")),
                (Some(StepState::Skipped), true) => (Mark::Remove, tr("a6.st_removed")),
                (Some(StepState::Failed), false) => (Mark::Failed, tr("a6.st_not_installed")),
                (Some(StepState::Failed), true) => (Mark::Failed, tr("a6.st_not_removed")),
            };
            it.card.set_mark(mark);
            it.card.set_caption(word);
        }
    }

    /// Scroll the step list so `w` is in view (`top`: to the top of the list), once laid out.
    fn reveal(&self, w: &gtk::Widget, top: bool) {
        let (sc, body, w) = (self.steps_sc.clone(), self.body.clone(), w.clone());
        glib::idle_add_local_once(move || {
            let Some(p) = w.compute_point(&body, &gtk::graphene::Point::new(0.0, 0.0)) else { return };
            let adj = sc.vadjustment();
            let (y, h) = (p.y() as f64, w.height() as f64);
            let (v, page) = (adj.value(), adj.page_size());
            if top || y < v || y + h > v + page {
                let target = if top { y - 8.0 } else { y + h - page + 24.0 };
                adj.set_value(target.clamp(0.0, (adj.upper() - page).max(0.0)));
            }
        });
    }

    fn append_log(&self, line: &str) {
        let mut end = self.log.end_iter();
        self.log.insert(&mut end, line);
        self.log.insert(&mut end, "\n");
        // only follow the end when the log is open (scrolling a hidden view costs layout work)
        if self.logview.is_mapped() {
            let mark = self.log.create_mark(None, &self.log.end_iter(), false);
            self.logview.scroll_mark_onscreen(&mark);
            self.log.delete_mark(&mark);
        }
    }

    fn set_state(&self, key: &str, state: StepState, detail: Option<String>) {
        let Some(info) = self.info.borrow().get(key).cloned() else { return };
        let prev = self.kstate.borrow_mut().insert(key.to_string(), state);
        if state == StepState::Running {
            self.kstart.borrow_mut().insert(key.to_string(), Instant::now());
        } else if prev == Some(StepState::Running) {
            if let Some(t) = self.kstart.borrow().get(key) {
                self.kdur.borrow_mut().insert(key.to_string(), t.elapsed().as_secs());
            }
        }
        {
            let rows = self.rows.borrow();
            let Some(r) = self.by_key.borrow().get(key).and_then(|&i| rows.get(i)) else { return };
            let ks = self.kstate.borrow();
            let states: Vec<Option<StepState>> = r.keys.iter().map(|k| ks.get(k).copied()).collect();
            drop(ks);
            let many = r.keys.len() > 1;
            let row_state = combined(&states, self.finished.get());
            r.icon.set_visible_child_name(match row_state {
                None => "pending",
                Some(StepState::Running) => "running",
                Some(StepState::Done) => "done",
                Some(StepState::Skipped) => "skipped",
                Some(StepState::Failed) => "failed",
            });
            r.row.remove_css_class("failed");
            r.row.remove_css_class("running");
            if state == StepState::Failed && r.reason.borrow().is_none() {
                r.reason.replace(Some(detail.clone().unwrap_or_else(|| tr("apply.failed").into())));
            }
            match row_state {
                Some(StepState::Running) => {
                    if r.started.get().is_none() {
                        r.started.set(Some(Instant::now()));
                    }
                    r.row.add_css_class("running");
                    if state == StepState::Running {
                        // one plain line: what is being done now (a setting's own change)
                        r.row.set_subtitle(if many { &info.detail } else { tr("apply.in_progress") });
                    }
                    if r.phase == Phase::Aur && state == StepState::Running {
                        r.row.set_subtitle(&trf("ap.aur_open", &[&info.detail]));
                        if let Some(g) = self.aur_guide.borrow().as_ref() {
                            g.set_expanded(true);
                        }
                        // the guide is what matters now: its group to the top of the list
                        if let Some(p) = self.phases.borrow().iter().find(|p| p.phase == Phase::Aur) {
                            self.reveal(p.group.upcast_ref(), true);
                        }
                    } else if state == StepState::Running {
                        // installing apps: their cards stay in view, not the package row
                        let card = self.items.borrow().iter().find(|i| i.keys.iter().any(|k| k == key)).map(|i| i.card.child.clone().upcast::<gtk::Widget>());
                        self.reveal(&card.unwrap_or_else(|| r.row.clone().upcast()), false);
                    }
                }
                Some(StepState::Done) => r.row.set_subtitle(if many { &r.detail } else { detail.as_deref().unwrap_or(&r.detail) }),
                Some(StepState::Skipped) => r.row.set_subtitle(detail.as_deref().filter(|d| !d.is_empty() && !many).unwrap_or(tr("apply.already"))),
                Some(StepState::Failed) => {
                    r.row.add_css_class("failed");
                    let why = r.reason.borrow().clone().unwrap_or_default();
                    r.row.set_subtitle(&changes::short_reason(&why));
                    r.row.set_tooltip_text(Some(&why));
                }
                None => {}
            }
            if matches!(row_state, Some(StepState::Done | StepState::Skipped | StepState::Failed)) {
                if let Some(t0) = r.started.get() {
                    r.time.set_label(&clock((t0.elapsed().as_millis() as u64).div_ceil(1000)));
                }
            }
            let was_final = matches!(prev, Some(StepState::Done | StepState::Skipped | StepState::Failed));
            if state != StepState::Running && !was_final {
                let (mut d, mut s, mut f) = self.counts.get();
                match state {
                    StepState::Done => d += 1,
                    StepState::Skipped => s += 1,
                    _ => f += 1,
                }
                self.counts.set((d, s, f));
                if state == StepState::Failed {
                    self.append_log(&format!("  ✗ {}: {}", info.title, detail.unwrap_or_default()));
                }
            }
        }
        self.update_items(key);
        self.refresh();
    }

    /// Overview, phase strip and group headers from the step states.
    fn refresh(&self) {
        let ks = self.kstate.borrow();
        let info = self.info.borrow();
        let total = self.total.get().max(1);
        let (d, s, f) = self.counts.get();
        let finished = d + s + f;
        let fin = self.finished.get();
        if !fin {
            let frac = finished as f64 / total as f64;
            self.level(frac);
            self.percent.set_label(&crate::pages::machine::percent(frac * 100.0));
            // "now" is the step in line, not the download running alongside (unless it is all that is left)
            let order = self.order.borrow();
            let run_of = |bg: bool| order.iter().filter(|k| ks.get(*k) == Some(&StepState::Running)).filter_map(|k| info.get(k)).find(|i| i.background == bg);
            let running = run_of(false).or_else(|| run_of(true)).map(|i| i.title.clone());
            let n = (finished + 1).min(total);
            let now = match (&running, self.waiting.get()) {
                (_, true) => tr("apply.waiting_terminal").to_string(),
                (Some(t), _) => t.clone(),
                (None, _) if self.started.get().is_some() => tr("apply.in_progress").to_string(),
                (None, _) => String::new(),
            };
            // one counter on this page: the tasks ("Step n of 11" is the wizard's, in the footer)
            self.current.set_label(&if now.is_empty() { String::new() } else { trf("ap.now", &[&now, &n, &total]) });
        }
        for p in self.phases.borrow().iter() {
            let states: Vec<Option<StepState>> = p.keys.iter().map(|k| ks.get(k).copied()).collect();
            let done = states.iter().filter(|s| matches!(s, Some(StepState::Done | StepState::Skipped))).count();
            let failed = states.iter().filter(|s| **s == Some(StepState::Failed)).count();
            let running = states.contains(&Some(StepState::Running));
            let all = states.len();
            let (icon, word, class) = if done + failed == all && failed > 0 {
                ("failed", trf("ap.n_failed", &[&failed]), "phase-failed")
            } else if done == all {
                ("done", tr("ap.st_done").to_string(), "phase-done")
            } else if running && p.phase == Phase::Aur && self.waiting.get() {
                ("running", tr("ap.st_you").to_string(), "phase-active")
            } else if running && all == 1 {
                ("running", tr("ap.st_now").to_string(), "phase-active")
            } else if running || done + failed > 0 {
                ("running", trf("ap.n_of", &[&(done + failed), &all]), "phase-active")
            } else {
                ("pending", if fin { tr("ap.st_not_run").to_string() } else { tr("ap.st_waiting").to_string() }, "phase-pending")
            };
            p.chip_icon.set_visible_child_name(if icon == "running" && !running { "pending" } else { icon });
            for c in ["phase-failed", "phase-done", "phase-active", "phase-pending"] {
                p.chip.remove_css_class(c);
            }
            p.chip.add_css_class(class);
            p.status.set_label(&word);
            for c in ["level-ok", "level-fail"] {
                p.status.remove_css_class(c);
            }
            if class == "phase-failed" {
                p.status.add_css_class("level-fail");
            }
        }
        drop(ks);
        drop(info);
        self.tick();
    }

    /// Seconds still to go, roughly: the estimates of the steps not finished (the running one
    /// less the time it has had already, but never below a few seconds).
    /// The estimates follow the pace of the finished steps: a fast connection makes the rest
    /// shorter too (the AUR window is left out: it waits for the person).
    fn remaining(&self) -> u64 {
        let (ks, start) = (self.kstate.borrow(), self.kstart.borrow());
        let info = self.info.borrow();
        let (mut est, mut took) = (0u64, 0u64);
        for (k, d) in self.kdur.borrow().iter() {
            if let Some(i) = info.get(k).filter(|i| i.estimate >= 20 && i.phase != Phase::Aur && !i.background) {
                est += i.estimate as u64;
                took += d;
            }
        }
        let pace = if est >= 60 { (took as f64 / est as f64).clamp(0.3, 1.5) } else { 1.0 };
        let scaled = |i: &StepInfo| if i.phase == Phase::Aur { i.estimate as u64 } else { (i.estimate as f64 * pace) as u64 };
        // a background step runs alongside the rest: whichever ends later counts
        let left = |i: &StepInfo| match ks.get(&i.key) {
                None => scaled(i),
                Some(StepState::Running) => {
                    let est = scaled(i);
                    let had = start.get(&i.key).map_or(0, |t| t.elapsed().as_secs());
                    est.saturating_sub(had).max(est / 6).max(5)
                }
                _ => 0,
            };
        let main: u64 = info.values().filter(|i| !i.background).map(left).sum();
        let bg = info.values().filter(|i| i.background).map(left).max().unwrap_or(0);
        main.max(bg)
    }

    fn tick(&self) {
        let Some(t0) = self.started.get() else { return };
        if self.finished.get() {
            return;
        }
        let el = clock(t0.elapsed().as_secs());
        let left = self.remaining();
        let rest = if self.asking.get() {
            tr("ap.left_ask").to_string()
        } else if self.waiting.get() {
            tr("ap.left_you").to_string()
        } else if left < 60 {
            tr("ap.left_soon").to_string()
        } else {
            trf("ap.left_min", &[&left.div_ceil(60)])
        };
        self.time.set_label(&trf("ap.time", &[&el, &rest]));
        // the running row shows how long it has been at it
        let ks = self.kstate.borrow();
        for r in self.rows.borrow().iter() {
            if r.keys.iter().any(|k| ks.get(k) == Some(&StepState::Running)) {
                if let Some(s) = r.started.get() {
                    r.time.set_label(&clock(s.elapsed().as_secs()));
                }
            }
        }
    }

    fn handle(&self, st: &Rc<Studio>, m: Msg) {
        match m {
            Msg::Root(Event::Start { index, total, what }) => {
                self.append_log(&format!("[{}/{}] {what}", index + 1, total));
                self.set_state(&format!("root:{index}"), StepState::Running, None);
            }
            Msg::Root(Event::Log { index, line }) => {
                self.append_log(&format!("      {line}"));
                let key = format!("root:{index}");
                let running = self.kstate.borrow().get(&key) == Some(&StepState::Running);
                let rows = self.rows.borrow();
                if let Some(r) = self.by_key.borrow().get(&key).and_then(|&i| rows.get(i)) {
                    if running && r.keys.len() == 1 {
                        // the tool's line in words when it is a known one; the raw text stays in
                        // the log
                        if let Some(t) = friendly_line(&line) {
                            r.row.set_subtitle(&t);
                        }
                    }
                }
            }
            Msg::Root(Event::Done { index, ok, skipped, error }) => {
                let s = if !ok {
                    StepState::Failed
                } else if skipped {
                    StepState::Skipped
                } else {
                    StepState::Done
                };
                self.set_state(&format!("root:{index}"), s, error);
            }
            Msg::Root(Event::Finished { ok, failed, skipped }) => {
                self.append_log(&trf("apply.log_system", &[&ok, &skipped, &failed]));
            }
            Msg::Root(Event::Before { .. }) => {}
            Msg::RootError(e) => {
                self.append_log(&format!("✗ {e}"));
                let keys: Vec<String> = self.info.borrow().keys().filter(|k| k.starts_with("root:")).cloned().collect();
                for k in keys {
                    let fin = self.kstate.borrow().get(&k).is_some_and(|s| *s != StepState::Running);
                    if !fin {
                        self.set_state(&k, StepState::Failed, Some(e.clone()));
                    }
                }
            }
            Msg::Step { key, state, detail } => self.set_state(&key, state, detail),
            Msg::Log(l) => self.append_log(&l),
            Msg::Waiting(on) => {
                self.waiting.set(on);
                self.skip.set_visible(on);
                self.skip.set_sensitive(true);
                self.refresh();
            }
            Msg::Ask { title, body } => {
                self.append_log(&format!("? {title}"));
                self.ask_title.set_label(&title);
                self.ask_body.set_label(&body);
                self.asking.set(true);
                self.ask_box.set_visible(true);
                self.tick();
                if let Some(w) = self.widget.root().and_downcast::<gtk::Window>() {
                    w.present();
                }
            }
            Msg::Due(d) => {
                self.due.replace(d);
            }
            Msg::NotGiven => self.refused(st),
            Msg::Finished { failures } => self.finish(st, failures),
        }
    }

    /// All went well: on to what it came to, once the basin has been seen full. Not under a press,
    /// and not away from the log or from another page.
    fn go_on(&self, st: &Rc<Studio>) {
        let (w, page) = (Rc::downgrade(st), self.widget.downgrade());
        let (held, reading) = (self.held.clone(), self.reading.clone());
        glib::timeout_add_local(AFTER, move || {
            let (Some(st), Some(_)) = (w.upgrade(), page.upgrade().filter(|p| p.is_mapped())) else { return glib::ControlFlow::Break };
            if reading.get() || *st.page.borrow() != "apply" {
                return glib::ControlFlow::Break;
            }
            if held.get() {
                return glib::ControlFlow::Continue;
            }
            st.go("done");
            glib::ControlFlow::Break
        });
    }

    /// The password was not given: nothing happened, so nothing is finished. The choices stay, and
    /// the page says so.
    fn refused(&self, st: &Rc<Studio>) {
        self.finished.set(true);
        self.not_given.set(true);
        self.basin.filling(false);
        st.auto_done.set(false);
        st.running.set(false);
        if *st.page.borrow() == "apply" {
            st.go("apply");
        }
    }

    fn finish(&self, st: &Rc<Studio>, failures: usize) {
        if self.finished.replace(true) {
            return;
        }
        if let Some(id) = self.ticker.take() {
            id.remove();
        }
        let (done, skipped, failed) = self.counts.get();
        let failed = failed.max(failures);
        let took = self.started.get().map_or(0, |t| t.elapsed().as_secs());
        self.level(1.0);
        // the last of it still rises with its bubbles, then the water lies still
        let b = self.basin.downgrade();
        glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || {
            if let Some(b) = b.upgrade() {
                b.filling(false);
            }
        });
        self.percent.set_label(&crate::pages::machine::percent(100.0));
        // the title says it is over
        self.page_title.set_label(&if failed == 0 { tr("p6.finished").to_string() } else { crate::i18n::trn("p6.finished_n", failed, &[]) });
        self.skip.set_visible(false);
        self.waiting.set(false);
        self.state_icon.set_visible_child_name(if failed == 0 { "ok" } else { "warn" });
        self.headline.set_label(&if failed == 0 { tr("apply.finished_ok").to_string() } else { crate::i18n::trn("apply.finished_fail", failed, &[]) });
        self.current.set_label(&trf("apply.counts", &[&done, &skipped, &failed]));
        self.time.set_label(&trf("ap.took", &[&clock(took)]));
        // what each row and card ended as, for the overview and the Done page
        let report = self.report();
        let failed_steps: Vec<(String, String)> = report.failed.iter().map(|(t, why, _)| (t.clone(), changes::short_reason(why))).collect();
        let keys: Vec<String> = self.order.borrow().clone();
        for k in &keys {
            self.update_items(k);
        }
        if !failed_steps.is_empty() {
            widgets::clear(&self.attention);
            self.attention.append(&widgets::label(tr("ap.attention"), &["need-title"]));
            for (t, why) in &failed_steps {
                let l = widgets::label(&format!("{t} — {why}"), &["know-d", "failed-line"]);
                self.attention.append(&l);
            }
            self.attention.append(&widgets::label(tr(if done > 0 { "ap.attention_d" } else { "ap.attention_none" }), &["know-d"]));
            self.attention.set_visible(true);
        }
        self.refresh();
        st.running.set(false);
        let simulated = st.fake.is_some();
        // (added to this run, not to every one after it)
        let update_added = st.update_too.replace(false);
        st.result.replace(Some(Summary {
            run: self.run.borrow().clone(),
            done,
            skipped,
            failed,
            due: self.due.take(),
            simulated,
            undo: self.undo,
            updated: self.plan.borrow().as_ref().is_some_and(|p| p.updates()),
            update_added,
            took,
            report: Some(Rc::new(report)),
        }));
        if *st.page.borrow() == "apply" {
            self.update_nav(st);
        }
        if failed == 0 {
            self.go_on(st);
        }
        if st.auto_done.replace(false) {
            let w = Rc::downgrade(st);
            glib::timeout_add_local_once(Duration::from_millis(500), move || {
                if let Some(st) = w.upgrade() {
                    st.go("done");
                }
            });
        }
        // (what is done waits no longer: said now, not when the PC has been read anew)
        if let (0, false, Some(ctx), Some(p)) = (failed, simulated, &*self.ctx.borrow(), &*self.plan.borrow()) {
            let ids: Vec<String> = p.tweaks.iter().map(|t| t.id.clone()).collect();
            crate::now::waits_no_more(st, ctx, &ids);
        }
        if !simulated {
            if self.setup && st.mode.get() == Mode::Wizard {
                // (what failed is tried again from what waits: the answers stay until all is done)
                st.setup_over(failed == 0);
            }
            // the machine changed: look at it again
            st.load_ctx_refresh();
        }
    }
}

impl Studio {
    /// The context, once loaded; None when it could not be loaded.
    pub async fn ctx_ready(self: &Rc<Self>) -> Option<Rc<crate::engine::Ctx>> {
        let (tx, rx) = async_channel::bounded(1);
        self.with_ctx(move |_, c| {
            let _ = tx.try_send(c.clone());
        });
        rx.recv().await.ok()
    }

    /// Reload the context after a change (the old one stays usable until the new one is there).
    pub fn load_ctx_refresh(self: &Rc<Self>) {
        let st = self.clone();
        self.spawn(async move {
            if let Ok(ctx) = crate::engine::bg(crate::engine::load).await {
                widgets::forget_app_icons();
                // (what came or went waits no longer: the home page counts it)
                st.waiting.borrow_mut().carried_out(&ctx);
                st.forget_done(&ctx);
                // (on these pages the bar's button is the page's own)
                if !["review", "apply", "done"].contains(&st.page.borrow().as_str()) {
                    st.show_waiting();
                }
                *st.ctx.borrow_mut() = Some(Rc::new(ctx));
            }
        });
    }
}

/// A pacman/snapper/flatpak progress line in words, for a running step's subtitle (None: not a
/// known one; the log keeps every raw line).
fn friendly_line(line: &str) -> Option<String> {
    let l = line.trim().trim_start_matches(":: ").trim_start_matches("==> ").to_lowercase();
    let pkg = |prefix: &str| line.split_whitespace().nth(prefix.split_whitespace().count()).map(|p| crate::widgets::ltr(p.trim_end_matches("...").trim_end_matches('…')));
    let key = if l.starts_with("synchronizing package databases") || l.starts_with("synchronising package databases") {
        "p6.l_sync"
    } else if l.starts_with("starting full system upgrade") {
        "p6.l_upgrade"
    } else if l.starts_with("resolving dependencies") || l.starts_with("looking for conflicting packages") {
        "p6.l_resolve"
    } else if l.starts_with("retrieving packages") || l.starts_with("downloading") {
        "p6.l_download"
    } else if l.starts_with("checking keys") || l.starts_with("checking package integrity") || l.starts_with("loading package files") || l.starts_with("checking for file conflicts") || l.starts_with("checking available disk space") {
        "p6.l_check"
    } else if l.starts_with("running post-transaction hooks") || l.starts_with("running pre-transaction hooks") {
        "p6.l_hooks"
    } else if l.starts_with("installing ") || l.starts_with("upgrading ") || l.starts_with("reinstalling ") {
        return pkg("installing").map(|p| crate::i18n::trf("p6.l_installing", &[&p]));
    } else if l.starts_with("removing ") {
        return pkg("removing").map(|p| crate::i18n::trf("p6.l_removing", &[&p]));
    } else if l.contains("snapshot") {
        "p6.l_snapshot"
    } else {
        return None;
    };
    Some(crate::i18n::tr(key).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use StepState::*;

    /// Done listed the look parts by their option name alone: "Darkly" twice (application and
    /// Plasma style), "Normal" twice (title bar, pointer size). They carry their group now, as on
    /// Review.
    #[test]
    fn look_parts_name_their_group() {
        let (Ok(look), Ok(tw)) = (andalus_core::look::load(), andalus_core::tweaks::load()) else { return };
        let title = |id: &str| tw.iter().find(|t| t.id == id).map(|t| tweak_title(t, &look));
        let (Some(a), Some(b)) = (title("look-style-darkly"), title("look-plasma-darkly")) else { return };
        assert_ne!(a, b);
        assert!(a.ends_with(": Darkly") && b.ends_with(": Darkly"), "{a} / {b}");
        // a setting outside the look keeps its own name
        assert_eq!(title("ntsync").as_deref(), tw.iter().find(|t| t.id == "ntsync").map(|t| t.name.as_str()));
    }

    #[test]
    fn combined_state() {
        assert_eq!(combined(&[None, None], false), None);
        assert_eq!(combined(&[Some(Done), None], false), Some(Running));
        assert_eq!(combined(&[Some(Done), Some(Running)], false), Some(Running));
        assert_eq!(combined(&[Some(Done), Some(Failed)], false), Some(Failed));
        assert_eq!(combined(&[Some(Skipped), Some(Skipped)], false), Some(Skipped));
        assert_eq!(combined(&[Some(Skipped), Some(Done)], false), Some(Done));
        // a stopped run: what ran decides
        assert_eq!(combined(&[Some(Done), None], true), Some(Done));
    }
}
