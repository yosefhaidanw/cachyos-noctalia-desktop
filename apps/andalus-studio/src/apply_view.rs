//! The Apply page: every step with its state, overall progress, an expandable log. The work runs
//! on a worker thread (runner.rs); its messages arrive here through an async channel, so the UI
//! never blocks.
use crate::i18n::{tr, trf};
use crate::runner::{self, Msg, Section, StepState, Task};
use crate::studio::{Mode, Pending, Studio, Summary};
use crate::widgets;
use adw::prelude::*;
use andalus_core::apply;
use andalus_core::job::Event;
use andalus_core::tweaks;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

struct StepRow {
    row: adw::ActionRow,
    icon: gtk::Stack,
    state: Cell<Option<StepState>>,
}

pub struct ApplyView {
    pub widget: gtk::Box,
    body: gtk::Box,
    rows: RefCell<HashMap<String, StepRow>>,
    total: Cell<usize>,
    progress: gtk::ProgressBar,
    headline: gtk::Label,
    current: gtk::Label,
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
}

fn icon_stack() -> gtk::Stack {
    let s = gtk::Stack::new();
    s.set_valign(gtk::Align::Center);
    s.set_size_request(24, 24);
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("dot");
    dot.set_halign(gtk::Align::Center);
    dot.set_valign(gtk::Align::Center);
    s.add_named(&dot, Some("pending"));
    let sp = adw::Spinner::new();
    s.add_named(&sp, Some("running"));
    let ok = gtk::Image::from_icon_name("object-select-symbolic");
    ok.add_css_class("level-ok");
    s.add_named(&ok, Some("done"));
    let sk = gtk::Image::from_icon_name("object-select-symbolic");
    sk.add_css_class("dim");
    s.add_named(&sk, Some("skipped"));
    let f = gtk::Image::from_icon_name("dialog-error-symbolic");
    f.add_css_class("level-fail");
    s.add_named(&f, Some("failed"));
    s.set_visible_child_name("pending");
    s
}

fn section_title(s: Section, undo: bool) -> &'static str {
    match s {
        Section::System if undo => tr("apply.sec_system_undo"),
        Section::System => tr("apply.sec_system"),
        Section::Aur => tr("apply.sec_aur"),
        Section::Web => tr("apply.sec_web"),
        Section::User => tr("apply.sec_user"),
    }
}

fn section_desc(s: Section) -> &'static str {
    match s {
        Section::System => tr("apply.sec_system_desc"),
        Section::Aur => tr("apply.sec_aur_desc"),
        Section::Web => "",
        Section::User => tr("apply.sec_user_desc"),
    }
}

/// The Apply page (kept alive while it runs, so leaving and coming back shows the same view).
pub fn page(st: &Rc<Studio>) -> gtk::Widget {
    let existing = st.apply.borrow().clone();
    if let Some(v) = existing {
        v.update_nav(st);
        return v.widget.clone().upcast();
    }
    let pending = st.pending.borrow().clone();
    // test hook: with ANDALUS_STUDIO_FAKE_APPLY the wizard's current choices can be played back
    // directly (`--page apply` / `--page done`); a real apply only ever comes from Review
    let synth = pending.is_none() && st.fake.is_some() && st.mode.get() == Mode::Wizard;
    if pending.is_none() && !synth {
        let s = adw::StatusPage::builder().icon_name("dialog-information-symbolic").title(tr("apply.nothing")).description(tr("apply.nothing_desc")).build();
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
    let st2 = st.clone();
    let v2 = view.clone();
    st.spawn(async move {
        let task = match pending {
            Some(Pending::Undo { run }) => crate::engine::bg(move || Task::Undo { undo: apply::plan_undo(&run), run }).await,
            other => {
                let ctx = st2.ctx_ready().await;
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
                    }
                    let all = tweaks::with_apps((*tw).clone(), &cat);
                    let work = apply::prepare(&plan, &all, &cat);
                    Task::Apply { work: Box::new(work), plan: Box::new(plan), profile, setup }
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
        let (sc, body) = widgets::page("system-run-symbolic", title, sub);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&sc);
        if st.fake.is_some() {
            let b = widgets::badge(tr("apply.simulated"), "warn");
            b.set_halign(gtk::Align::Start);
            body.append(&b);
        }
        let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
        card.add_css_class("tile");
        let headline = widgets::label(tr("apply.preparing"), &["tile-title"]);
        card.append(&headline);
        let progress = gtk::ProgressBar::new();
        progress.set_show_text(false);
        card.append(&progress);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let current = widgets::label("", &["tile-text"]);
        current.set_hexpand(true);
        current.set_ellipsize(gtk::pango::EllipsizeMode::End);
        current.set_wrap(false);
        line.append(&current);
        let skip = gtk::Button::with_label(tr("apply.stop_waiting"));
        skip.add_css_class("pill");
        skip.set_visible(false);
        skip.set_tooltip_text(Some(tr("apply.stop_waiting_tip")));
        line.append(&skip);
        card.append(&line);
        body.append(&card);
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
            rows: RefCell::new(HashMap::new()),
            total: Cell::new(0),
            progress,
            headline,
            current,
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
                let r = widgets::label(&format!("⚠ {n}"), &["tile-text"]);
                self.body.append(&r);
            }
        }
        if steps.is_empty() {
            self.headline.set_label(tr("apply.empty"));
        }
        let mut sections: Vec<(Section, adw::PreferencesGroup)> = vec![];
        let mut rows = self.rows.borrow_mut();
        for s in &steps {
            let g = match sections.iter().find(|(k, _)| *k == s.section) {
                Some((_, g)) => g.clone(),
                None => {
                    let g = widgets::group(section_title(s.section, self.undo), section_desc(s.section));
                    self.body.append(&g);
                    sections.push((s.section, g.clone()));
                    g
                }
            };
            let row = widgets::action_row(&s.label, "");
            row.set_title_lines(2);
            let icon = icon_stack();
            row.add_prefix(&icon);
            g.add(&row);
            rows.insert(s.key.clone(), StepRow { row, icon, state: Cell::new(None) });
        }
        drop(rows);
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

    fn append_log(&self, line: &str) {
        let mut end = self.log.end_iter();
        self.log.insert(&mut end, line);
        self.log.insert(&mut end, "\n");
        let mark = self.log.create_mark(None, &self.log.end_iter(), false);
        self.logview.scroll_mark_onscreen(&mark);
        self.log.delete_mark(&mark);
    }

    fn set_state(&self, key: &str, state: StepState, detail: Option<String>) {
        let rows = self.rows.borrow();
        let Some(r) = rows.get(key) else { return };
        let prev = r.state.replace(Some(state));
        r.icon.set_visible_child_name(match state {
            StepState::Running => "running",
            StepState::Done => "done",
            StepState::Skipped => "skipped",
            StepState::Failed => "failed",
        });
        match state {
            StepState::Running => {
                r.row.set_subtitle(tr("apply.in_progress"));
                self.current.set_label(&r.row.title());
            }
            StepState::Done => r.row.set_subtitle(""),
            StepState::Skipped => r.row.set_subtitle(tr("apply.already")),
            StepState::Failed => r.row.set_subtitle(&detail.clone().unwrap_or_else(|| tr("apply.failed").into())),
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
            let total = self.total.get().max(1);
            self.progress.set_fraction((d + s + f) as f64 / total as f64);
            if state == StepState::Failed {
                self.append_log(&format!("  ✗ {}: {}", r.row.title(), detail.unwrap_or_default()));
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
                self.skip.set_visible(on);
                self.skip.set_sensitive(true);
                if on {
                    self.current.set_label(tr("apply.waiting_terminal"));
                }
            }
            Msg::Finished { failures } => self.finish(st, failures),
        }
    }

    fn finish(&self, st: &Rc<Studio>, failures: usize) {
        if self.finished.replace(true) {
            return;
        }
        let (done, skipped, failed) = self.counts.get();
        let failed = failed.max(failures);
        self.progress.set_fraction(1.0);
        self.skip.set_visible(false);
        self.headline.set_label(&if failed == 0 { tr("apply.finished_ok").to_string() } else { trf("apply.finished_fail", &[&failed]) });
        self.current.set_label(&trf("apply.counts", &[&done, &skipped, &failed]));
        st.running.set(false);
        let simulated = st.fake.is_some();
        st.result.replace(Some(Summary { run: self.run.borrow().clone(), done, skipped, failed, packages_changed: self.packages_changed.get(), simulated, undo: self.undo }));
        if *st.page.borrow() == "apply" {
            st.next_sensitive(true);
        }
        if st.auto_done.replace(false) {
            let w = Rc::downgrade(st);
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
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
    /// The context, once loaded.
    pub async fn ctx_ready(self: &Rc<Self>) -> Rc<crate::engine::Ctx> {
        let (tx, rx) = async_channel::bounded(1);
        self.with_ctx(move |_, c| {
            let _ = tx.try_send(c.clone());
        });
        rx.recv().await.expect("the context loads")
    }

    /// Reload the context after a change (the old one stays usable until the new one is there).
    pub fn load_ctx_refresh(self: &Rc<Self>) {
        let st = self.clone();
        self.spawn(async move {
            if let Ok(ctx) = crate::engine::bg(crate::engine::load).await {
                *st.ctx.borrow_mut() = Some(Rc::new(ctx));
            }
        });
    }
}
