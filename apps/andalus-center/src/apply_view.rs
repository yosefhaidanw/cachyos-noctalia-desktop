//! The Apply page. On top, always in view: where the run is (step n of m, percent, the phase
//! strip, elapsed time and a rough time left). Below: the steps grouped by phase (snapshot, system
//! update, packages, AUR, settings, desktop), each with its state and how long it took, the guide
//! for the paru terminal, and the log. The work runs on a worker thread (runner.rs); its messages
//! arrive through an async channel, so the UI never blocks.
use crate::i18n::{tr, trf};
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
pub fn tweak_title(t: &Tweak) -> String {
    t.name_in(crate::i18n::lang())
}

struct StepRow {
    info: StepInfo,
    row: adw::ActionRow,
    icon: gtk::Stack,
    time: gtk::Label,
    state: Cell<Option<StepState>>,
    started: Cell<Option<Instant>>,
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
    body: gtk::Box,
    steps_sc: gtk::ScrolledWindow,
    rows: RefCell<HashMap<String, StepRow>>,
    order: RefCell<Vec<String>>,
    phases: RefCell<Vec<PhaseUi>>,
    total: Cell<usize>,
    state_icon: gtk::Stack,
    headline: gtk::Label,
    percent: gtk::Label,
    progress: gtk::ProgressBar,
    current: gtk::Label,
    strip: adw::WrapBox,
    time: gtk::Label,
    attention: gtk::Box,
    aur_guide: RefCell<Option<adw::ExpanderRow>>,
    log: gtk::TextBuffer,
    logview: gtk::TextView,
    skip: gtk::Button,
    counts: Cell<(usize, usize, usize)>,
    pub finished: Cell<bool>,
    cancel: Arc<AtomicBool>,
    undo: bool,
    setup: bool,
    run: RefCell<String>,
    packages_changed: Cell<bool>,
    started: Cell<Option<Instant>>,
    waiting: Cell<bool>,
    ticker: RefCell<Option<glib::SourceId>>,
}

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
    let ok = gtk::Image::from_icon_name("studio-object-select-symbolic");
    ok.add_css_class("level-ok");
    s.add_named(&ok, Some("done"));
    let sk = gtk::Image::from_icon_name("studio-object-select-symbolic");
    sk.add_css_class("dimmed");
    s.add_named(&sk, Some("skipped"));
    let f = gtk::Image::from_icon_name("studio-dialog-error-symbolic");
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
        v.update_nav(st);
        return v.widget.clone().upcast();
    }
    let pending = st.pending.borrow().clone();
    // test hook: with ANDALUS_CENTER_FAKE_APPLY the wizard's current choices can be played back
    // directly (`--page apply` / `--page done`); a real apply only ever comes from Review
    let synth = pending.is_none() && st.fake.is_some() && st.mode.get() == Mode::Wizard;
    if pending.is_none() && !synth {
        let s = adw::StatusPage::builder().icon_name("studio-dialog-information-symbolic").title(tr("apply.nothing")).description(tr("apply.nothing_desc")).build();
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
    let skip_aur = st.ch.borrow().skip_aur;
    let fake = st.fake;
    let st2 = st.clone();
    let v2 = view.clone();
    st.spawn(async move {
        let task = match pending {
            Some(Pending::Undo { run }) => crate::engine::bg(move || Task::Undo { undo: apply::plan_undo(&run), run }).await,
            other => {
                let Some(ctx) = st2.ctx_ready().await else {
                    let why = st2.ctx_error.borrow().clone().unwrap_or_default();
                    v2.fail_early(&st2, &format!("{}: {}", tr("err.load"), crate::widgets::ltr(&why)));
                    return;
                };
                let (profile, setup) = match other {
                    Some(Pending::Profile { profile, setup, .. }) => (profile, setup),
                    _ => {
                        let p = st2.ch.borrow().profile(&ctx);
                        *st2.pending.borrow_mut() = Some(Pending::Profile { profile: p.clone(), setup: true, title: tr("rev.setup").into() });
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
                let (tw, cat) = (ctx.tweaks.clone(), ctx.cat.clone());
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
                    let mut names: TweakNames = all.iter().map(|t| (t.id.clone(), (tweak_title(t), t.category == "desktop"))).collect();
                    // plan.defaults run as user steps of the pseudo-tweak "defaults" (apply::prepare)
                    names.insert("defaults".into(), (crate::i18n::tr("roles.title").to_string(), false));
                    Task::Apply { work: Box::new(work), plan: Box::new(plan), profile, setup, names }
                })
                .await
            }
        };
        v2.start(&st2, task);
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
        // the overview stays in view; the steps scroll below it
        let top = gtk::Box::new(gtk::Orientation::Vertical, 16);
        top.set_margin_top(24);
        top.set_margin_bottom(14);
        top.set_margin_start(24);
        top.set_margin_end(24);
        let txt = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let t = widgets::label(title, &["page-title"]);
        t.set_accessible_role(gtk::AccessibleRole::Heading);
        txt.append(&t);
        txt.append(&widgets::label(sub, &["page-sub"]));
        top.append(&txt);

        let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
        card.add_css_class("card");
        card.add_css_class("inset");
        card.add_css_class("apply-overview");
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let state_icon = gtk::Stack::new();
        state_icon.set_size_request(28, 28);
        state_icon.set_valign(gtk::Align::Center);
        let sp = adw::Spinner::new();
        sp.set_size_request(22, 22);
        state_icon.add_named(&sp, Some("running"));
        for (name, icon, class) in [("ok", "studio-object-select-symbolic", "level-ok"), ("warn", "studio-dialog-warning-symbolic", "level-warn")] {
            let i = gtk::Image::from_icon_name(icon);
            i.set_pixel_size(24);
            i.add_css_class(class);
            state_icon.add_named(&i, Some(name));
        }
        line.append(&state_icon);
        let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
        words.set_hexpand(true);
        let headline = widgets::label(tr("apply.preparing"), &["apply-headline"]);
        words.append(&headline);
        let current = widgets::label("", &["callout-text"]);
        current.set_ellipsize(gtk::pango::EllipsizeMode::End);
        current.set_wrap(false);
        current.set_single_line_mode(true);
        words.append(&current);
        line.append(&words);
        let percent = gtk::Label::new(None);
        percent.add_css_class("apply-percent");
        percent.set_valign(gtk::Align::Center);
        line.append(&percent);
        card.append(&line);
        let progress = gtk::ProgressBar::new();
        progress.set_show_text(false);
        card.append(&progress);
        let strip = adw::WrapBox::new();
        strip.set_child_spacing(18);
        strip.set_line_spacing(6);
        card.append(&strip);
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        foot.add_css_class("apply-foot");
        let time = widgets::label("", &["callout-text", "numeric"]);
        time.set_hexpand(true);
        time.set_valign(gtk::Align::Center);
        foot.append(&time);
        let skip = gtk::Button::with_label(tr("apply.stop_waiting"));
        skip.set_visible(false);
        skip.set_valign(gtk::Align::Center);
        skip.set_tooltip_text(Some(tr("apply.stop_waiting_tip")));
        foot.append(&skip);
        card.append(&foot);
        let attention = gtk::Box::new(gtk::Orientation::Vertical, 6);
        attention.set_visible(false);
        card.append(&attention);
        top.append(&card);
        let topc = adw::Clamp::builder().maximum_size(widgets::PAGE_WIDTH).tightening_threshold(640).child(&top).build();
        widget.append(&topc);

        let body = gtk::Box::new(gtk::Orientation::Vertical, 24);
        body.set_margin_top(12);
        body.set_margin_bottom(40);
        body.set_margin_start(24);
        body.set_margin_end(24);
        let steps_sc = widgets::clamp(&body, widgets::PAGE_WIDTH);
        steps_sc.add_css_class("apply-steps");
        widget.append(&steps_sc);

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
            body,
            steps_sc,
            rows: RefCell::new(HashMap::new()),
            order: RefCell::new(vec![]),
            phases: RefCell::new(vec![]),
            total: Cell::new(0),
            state_icon,
            headline,
            percent,
            progress,
            current,
            strip,
            time,
            attention,
            aur_guide: RefCell::new(None),
            log,
            logview,
            skip,
            counts: Cell::new((0, 0, 0)),
            finished: Cell::new(false),
            cancel,
            undo,
            setup,
            run: RefCell::new(String::new()),
            packages_changed: Cell::new(false),
            started: Cell::new(None),
            waiting: Cell::new(false),
            ticker: RefCell::new(None),
        }
    }

    /// The bottom bar for this page: no Back while it runs; Continue once finished.
    pub fn update_nav(&self, st: &Rc<Studio>) {
        // Back only when nothing ran (the plan could not be prepared); Continue once finished
        let early = self.finished.get() && st.result.borrow().is_none();
        st.show_back(early);
        st.set_next(tr("nav.continue"), "suggested");
        st.next_sensitive(self.finished.get() && !early);
        st.on_next({
            let w = Rc::downgrade(st);
            move || {
                if let Some(st) = w.upgrade() {
                    st.go("done");
                }
            }
        });
    }

    fn fail_early(&self, st: &Rc<Studio>, msg: &str) {
        self.headline.set_label(msg);
        self.state_icon.set_visible_child_name("warn");
        self.finished.set(true);
        st.running.set(false);
        if *st.page.borrow() == "apply" {
            self.update_nav(st);
        }
    }

    fn start(self: &Rc<Self>, st: &Rc<Studio>, task: Task) {
        *self.run.borrow_mut() = task.run_id();
        self.packages_changed.set(task.changes_packages());
        let steps = task.steps();
        if let Task::Apply { work, .. } = &task {
            for n in &work.notes {
                self.body.append(&widgets::notice(crate::engine::Level::Warn, "", &crate::i18n::tx(n)));
            }
        }
        if steps.is_empty() {
            self.headline.set_label(tr("apply.empty"));
        }
        let aur: Vec<String> = match &task {
            Task::Apply { work, .. } => work.aur.clone(),
            Task::Undo { .. } => vec![],
        };
        // one group per phase, in the phase order; steps keep their run order inside
        let mut phases = vec![];
        let mut rows = self.rows.borrow_mut();
        for ph in PHASES {
            let mine: Vec<&StepInfo> = steps.iter().filter(|s| s.phase == *ph).collect();
            if mine.is_empty() {
                continue;
            }
            let g = widgets::group(phase_title(*ph), phase_desc(*ph, self.undo));
            let status = widgets::label("", &["phase-status", "numeric"]);
            status.set_wrap(false);
            status.set_valign(gtk::Align::End);
            g.set_header_suffix(Some(&status));
            for s in &mine {
                let row = widgets::action_row(&s.title, &s.detail);
                row.set_title_lines(2);
                row.set_subtitle_lines(2);
                let icon = icon_stack(24);
                row.add_prefix(&icon);
                let time = widgets::label("", &["step-time", "numeric"]);
                time.set_valign(gtk::Align::Center);
                time.set_wrap(false);
                row.add_suffix(&time);
                g.add(&row);
                rows.insert(s.key.clone(), StepRow { info: (*s).clone(), row, icon, time, state: Cell::new(None), started: Cell::new(None) });
            }
            if *ph == Phase::Aur && !aur.is_empty() {
                let guide = aur_guide(&aur, true);
                g.add(&guide);
                self.aur_guide.replace(Some(guide));
            }
            self.body.append(&g);
            // the strip: the phase's name with its state
            let chip = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            chip.add_css_class("phase-chip");
            let chip_icon = icon_stack(16);
            chip.append(&chip_icon);
            chip.append(&gtk::Label::new(Some(phase_title(*ph))));
            self.strip.append(&chip);
            phases.push(PhaseUi { phase: *ph, group: g.clone(), keys: mine.iter().map(|s| s.key.clone()).collect(), status, chip, chip_icon });
        }
        *self.order.borrow_mut() = steps.iter().map(|s| s.key.clone()).collect();
        drop(rows);
        self.phases.replace(phases);
        self.total.set(steps.len());
        let exp = gtk::Expander::new(Some(tr("apply.show_log")));
        let sc = gtk::ScrolledWindow::builder().child(&self.logview).min_content_height(220).max_content_height(320).build();
        let frame = gtk::Frame::new(None);
        frame.add_css_class("log-frame");
        frame.set_child(Some(&sc));
        frame.set_margin_top(8);
        exp.set_child(Some(&frame));
        self.body.append(&exp);
        self.headline.set_label(if self.undo { tr("apply.running_undo") } else { tr("apply.running") });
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
        let cancel = self.cancel.clone();
        let fake = st.fake;
        std::thread::spawn(move || runner::run(task, tx, cancel, fake));
        let me = self.clone();
        let st2 = st.clone();
        st.spawn(async move {
            while let Ok(m) = rx.recv().await {
                let end = matches!(m, Msg::Finished { .. });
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
        {
            let rows = self.rows.borrow();
            let Some(r) = rows.get(key) else { return };
            let prev = r.state.replace(Some(state));
            r.icon.set_visible_child_name(match state {
                StepState::Running => "running",
                StepState::Done => "done",
                StepState::Skipped => "skipped",
                StepState::Failed => "failed",
            });
            r.row.remove_css_class("failed");
            r.row.remove_css_class("running");
            match state {
                StepState::Running => {
                    r.started.set(Some(Instant::now()));
                    r.row.add_css_class("running");
                    r.row.set_subtitle(tr("apply.in_progress"));
                    if r.info.phase == Phase::Aur {
                        r.row.set_subtitle(&trf("ap.aur_open", &[&r.info.detail]));
                        if let Some(g) = self.aur_guide.borrow().as_ref() {
                            g.set_expanded(true);
                        }
                        // the guide is what matters now: its group to the top of the list
                        if let Some(p) = self.phases.borrow().iter().find(|p| p.phase == Phase::Aur) {
                            self.reveal(p.group.upcast_ref(), true);
                        }
                    } else {
                        self.reveal(r.row.upcast_ref(), false);
                    }
                }
                StepState::Done => r.row.set_subtitle(detail.as_deref().unwrap_or(&r.info.detail)),
                StepState::Skipped => r.row.set_subtitle(detail.as_deref().filter(|d| !d.is_empty()).unwrap_or(tr("apply.already"))),
                StepState::Failed => {
                    r.row.add_css_class("failed");
                    r.row.set_subtitle(&detail.clone().unwrap_or_else(|| tr("apply.failed").into()));
                }
            }
            if state != StepState::Running {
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
                    self.append_log(&format!("  ✗ {}: {}", r.info.title, detail.unwrap_or_default()));
                }
            }
        }
        self.refresh();
    }

    /// Overview, phase strip and group headers from the step states.
    fn refresh(&self) {
        let rows = self.rows.borrow();
        let total = self.total.get().max(1);
        let (d, s, f) = self.counts.get();
        let finished = d + s + f;
        let fin = self.finished.get();
        if !fin {
            let frac = finished as f64 / total as f64;
            self.progress.set_fraction(frac);
            self.percent.set_label(&widgets::ltr(&format!("{} %", (frac * 100.0).round() as u32)));
            let running = self.order.borrow().iter().find_map(|k| rows.get(k).filter(|r| r.state.get() == Some(StepState::Running)).map(|r| r.info.title.clone()));
            let n = (finished + 1).min(total);
            let now = match (&running, self.waiting.get()) {
                (_, true) => tr("apply.waiting_terminal").to_string(),
                (Some(t), _) => t.clone(),
                (None, _) if self.started.get().is_some() => tr("apply.in_progress").to_string(),
                (None, _) => String::new(),
            };
            self.current.set_label(&if now.is_empty() { String::new() } else { trf("ap.now", &[&n, &total, &now]) });
        }
        for p in self.phases.borrow().iter() {
            let states: Vec<Option<StepState>> = p.keys.iter().map(|k| rows.get(k).and_then(|r| r.state.get())).collect();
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
        drop(rows);
        self.tick();
    }

    /// Seconds still to go, roughly: the estimates of the steps not finished (the running one
    /// less the time it has had already, but never below a few seconds).
    fn remaining(&self) -> u64 {
        let rows = self.rows.borrow();
        rows.values()
            .map(|r| match r.state.get() {
                None => r.info.estimate as u64,
                Some(StepState::Running) => {
                    let est = r.info.estimate as u64;
                    let had = r.started.get().map_or(0, |t| t.elapsed().as_secs());
                    est.saturating_sub(had).max(est / 6).max(5)
                }
                _ => 0,
            })
            .sum()
    }

    fn tick(&self) {
        let Some(t0) = self.started.get() else { return };
        if self.finished.get() {
            return;
        }
        let el = clock(t0.elapsed().as_secs());
        let left = self.remaining();
        let rest = if self.waiting.get() {
            tr("ap.left_you").to_string()
        } else if left < 60 {
            tr("ap.left_soon").to_string()
        } else {
            trf("ap.left_min", &[&left.div_ceil(60)])
        };
        self.time.set_label(&trf("ap.time", &[&el, &rest]));
        // the running row shows how long it has been at it
        for r in self.rows.borrow().values() {
            if r.state.get() == Some(StepState::Running) {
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
                if let Some(r) = self.rows.borrow().get(&format!("root:{index}")) {
                    if r.state.get() == Some(StepState::Running) {
                        r.row.set_subtitle(&line);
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
                let keys: Vec<String> = self.rows.borrow().keys().filter(|k| k.starts_with("root:")).cloned().collect();
                for k in keys {
                    let fin = self.rows.borrow().get(&k).and_then(|r| r.state.get()).is_some_and(|s| s != StepState::Running);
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
            Msg::Finished { failures } => self.finish(st, failures),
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
        self.progress.set_fraction(1.0);
        self.percent.set_label(&widgets::ltr(&format!("{} %", 100)));
        self.skip.set_visible(false);
        self.waiting.set(false);
        self.state_icon.set_visible_child_name(if failed == 0 { "ok" } else { "warn" });
        self.headline.set_label(&if failed == 0 { tr("apply.finished_ok").to_string() } else { crate::i18n::trn("apply.finished_fail", failed, &[]) });
        self.current.set_label(&trf("apply.counts", &[&done, &skipped, &failed]));
        self.time.set_label(&trf("ap.took", &[&clock(took)]));
        // the failed steps, named, right under the overview
        let mut failed_steps = vec![];
        for k in self.order.borrow().iter() {
            if let Some(r) = self.rows.borrow().get(k) {
                if r.state.get() == Some(StepState::Failed) {
                    failed_steps.push((r.info.title.clone(), r.row.subtitle().map(|s| s.to_string()).unwrap_or_default()));
                }
            }
        }
        if !failed_steps.is_empty() {
            widgets::clear(&self.attention);
            self.attention.append(&widgets::label(tr("ap.attention"), &["callout-title"]));
            for (t, why) in &failed_steps {
                let l = widgets::label(&format!("{t} — {why}"), &["callout-text", "failed-line"]);
                self.attention.append(&l);
            }
            self.attention.append(&widgets::label(tr("ap.attention_d"), &["callout-text"]));
            self.attention.set_visible(true);
        }
        self.refresh();
        st.running.set(false);
        let simulated = st.fake.is_some();
        st.result.replace(Some(Summary {
            run: self.run.borrow().clone(),
            done,
            skipped,
            failed,
            packages_changed: self.packages_changed.get(),
            simulated,
            undo: self.undo,
            took,
            failed_steps,
        }));
        if *st.page.borrow() == "apply" {
            st.next_sensitive(true);
        }
        if st.auto_done.replace(false) {
            let w = Rc::downgrade(st);
            glib::timeout_add_local_once(Duration::from_millis(500), move || {
                if let Some(st) = w.upgrade() {
                    st.go("done");
                }
            });
        }
        if !simulated {
            if self.setup && st.mode.get() == Mode::Wizard {
                let mut s = st.settings.borrow_mut();
                s.setup_done = true;
                s.save();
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
                *st.ctx.borrow_mut() = Some(Rc::new(ctx));
            }
        });
    }
}
