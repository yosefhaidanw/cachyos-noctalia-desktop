//! Applying a plan (or undoing a run) on a worker thread, reporting to the UI through a channel.
//!
//! The order is the CLI's (`andalus apply`): the root job through pkexec + andalus-helper, AUR
//! packages through paru in the user's terminal, web apps, then the user-side settings. A failed
//! item never stops the rest. With `ANDALUS_CENTER_FAKE_APPLY=1` the same steps are listed but a
//! simulated event stream is played instead (nothing is run; `=fail` makes one step fail).
use crate::pages::did::Names;
use andalus_core::apply::{self, Undo, Work};
use andalus_core::job::{Event, Job, RootOp};
use andalus_core::plan::Plan;
use andalus_core::profile::Profile;
use andalus_core::system::have;
use andalus_core::updates::{self, Due};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Running,
    Done,
    Skipped,
    Failed,
}

/// The phases the Apply page groups the steps into, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Phase {
    Snapshot,
    Update,
    Packages,
    Aur,
    /// web-app launchers: made after the AUR builds, so the strip shows them where they run
    Web,
    /// apps an AUR build or a web app replaces: removed once those are installed
    Replaced,
    Settings,
    Desktop,
}

pub const PHASES: &[Phase] = &[Phase::Snapshot, Phase::Update, Phase::Packages, Phase::Aur, Phase::Web, Phase::Replaced, Phase::Settings, Phase::Desktop];

#[derive(Debug, Clone)]
pub struct StepInfo {
    pub key: String,
    pub phase: Phase,
    /// what it does, in words
    pub title: String,
    /// the technical line (packages, unit, file)
    pub detail: String,
    /// a rough duration, seconds
    pub estimate: u32,
    /// the tweak it belongs to (settings steps), for its icon and for one row per tweak
    pub tweak: Option<String>,
    /// runs alongside the other steps (the wallpaper download)
    pub background: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Root(Event),
    RootError(String),
    /// the password was not given at the start: nothing at all was done, and nothing follows
    NotGiven,
    Step { key: String, state: StepState, detail: Option<String> },
    Log(String),
    /// waiting for the terminal that runs paru (the UI offers "Stop waiting")
    Waiting(bool),
    /// the run waits for a choice: try again (true) or skip (false), sent back on the run's reply
    /// channel (the AUR window was closed or failed, Brave is open…)
    Ask { title: String, body: String },
    /// what the run brought that is not in use yet
    Due(Due),
    Finished { failures: usize },
}

/// A tweak's name and whether it belongs to the desktop (its category), for the step titles.
pub type TweakNames = std::collections::HashMap<String, (String, bool)>;

pub enum Task {
    Apply { work: Box<Work>, plan: Box<Plan>, profile: Profile, setup: bool, names: TweakNames },
    Undo { run: String, undo: Undo, one: Option<String> },
}

/// `ANDALUS_CENTER_FAKE_APPLY`: `1` plays the steps, `fail` makes one fail, `slow` / `slow-fail`
/// take about real-world time per step (for looking at the page mid-run); with `aur` in the value
/// two AUR packages are added when the plan has none; `refuse`: the password is not given. Combine:
/// `slow-aur-fail`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fake {
    pub fail: bool,
    pub slow: bool,
    pub aur: bool,
    /// the password is not given
    pub refuse: bool,
}

pub fn fake_mode() -> Option<Fake> {
    let v = std::env::var("ANDALUS_CENTER_FAKE_APPLY").ok()?;
    match v.as_str() {
        "" | "0" => None,
        v => Some(Fake { fail: v.contains("fail"), slow: v.contains("slow"), aur: v.contains("aur"), refuse: v.contains("refuse") }),
    }
}

/// How much longer a build takes here than on an 8-thread PC (0.5 to 2).
fn build_scale() -> f32 {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()) as f32;
    (8.0 / n).clamp(0.5, 2.0)
}

/// A rough build time for an AUR package, seconds (low, high): repackaged binaries, themes, fonts,
/// QML applets and Python packages take seconds; a few well-known source builds take minutes
/// (scaled by the CPU's threads).
pub fn aur_estimate(pkg: &str) -> (u32, u32) {
    const HEAVY: &[(&str, u32, u32)] = &[
        ("pcsx2", 900, 2400),
        ("cemu", 600, 1500),
        ("azahar", 600, 1500),
        ("aseprite", 600, 1200),
        ("klassy", 240, 600),
        ("parabolic", 300, 900),
        ("ludusavi", 300, 900),
        ("ttf-ms-win11-auto", 300, 900),
        ("vesktop", 180, 480),
        ("rclone-browser", 120, 300),
        ("bottles", 60, 240),
        ("gpu-screen-recorder-gtk", 60, 180),
    ];
    const PREBUILT: &[&str] = &[
        "google-chrome", "spotify", "zoom", "wps-office", "jetbrains-toolbox", "masterpdfeditor", "plex-desktop",
        "bitwig-studio", "game-devices-udev", "ttf-amiri", "papirus-folders", "zapzap", "quickemu", "kde-material-you-colors",
    ];
    // packaged files, no compiler: themes, icons, cursors, fonts, QML applets, Python
    const QUICK_PREFIX: &[&str] = &["plasma6-applets-", "plasma6-wallpapers-", "plasma6-themes-", "python-", "ttf-", "otf-", "kvantum-theme-"];
    const QUICK_SUFFIX: &[&str] = &["-icon-theme", "-icon-theme-git", "-icons", "-icons-git", "-cursor-theme", "-cursors", "-gtk-theme", "-theme", "-theme-git", "-fonts"];
    let scale = |(lo, hi): (u32, u32)| ((lo as f32 * build_scale()) as u32, (hi as f32 * build_scale()) as u32);
    if let Some((_, lo, hi)) = HEAVY.iter().find(|(n, _, _)| *n == pkg) {
        return scale((*lo, *hi));
    }
    if pkg.ends_with("-bin") || pkg.ends_with("-appimage") || PREBUILT.contains(&pkg) {
        return (20, 90);
    }
    if QUICK_PREFIX.iter().any(|p| pkg.starts_with(p)) || QUICK_SUFFIX.iter().any(|x| pkg.ends_with(x)) {
        return (15, 60);
    }
    scale((90, 420))
}

/// The whole AUR step (low, high), seconds, with time for the questions in the terminal.
pub fn aur_total(pkgs: &[String]) -> (u32, u32) {
    pkgs.iter().map(|p| aur_estimate(p)).fold((45, 120), |(a, b), (l, h)| (a + l, b + h))
}

/// User tasks that only download files nothing else reads (the wallpapers): started right after
/// the root job and run alongside the AUR window and the other settings.
pub const BACKGROUND_TASKS: &[&str] = &["wallpapers.sh"];

fn background_task(s: &apply::UserStep) -> bool {
    matches!(&s.action, andalus_core::tweaks::Action::Task { script } if BACKGROUND_TASKS.contains(&script.as_str()))
}

fn root_step(i: usize, op: &RootOp, all: &[RootOp], told: &Names, names: &TweakNames, owner: Option<&String>) -> StepInfo {
    use crate::i18n::tr;
    let tweak = match op {
        RootOp::TweakFile { tweak, .. } => Some(tweak.clone()),
        _ => owner.cloned(),
    };
    let (phase, title, detail, estimate): (Phase, String, String, u32) = match op {
        // words for the steps everyone sees; the commands are in the log and the plan as text
        RootOp::Snapshot { .. } => (Phase::Snapshot, tr("ap.t_snapshot").into(), tr("p6.d_snapshot").into(), 8),
        RootOp::Upgrade => (Phase::Update, tr("ap.t_upgrade").into(), tr("p6.d_upgrade").into(), 150),
        RootOp::Install { packages } => (Phase::Packages, crate::i18n::trn("ap.t_install", packages.len(), &[]), crate::widgets::ltr(&packages.join(" ")), 20 + 4 * packages.len() as u32),
        RootOp::Remove { packages } => (Phase::Packages, crate::i18n::trn("ap.t_remove", packages.len(), &[]), crate::widgets::ltr(&packages.join(" ")), 8 + packages.len() as u32),
        RootOp::Flatpak { apps } => (Phase::Packages, crate::i18n::trn("ap.t_flatpak", apps.len(), &[]), crate::widgets::ltr(&apps.join(" ")), 30 + 45 * apps.len() as u32),
        RootOp::RemoveNamed { packages, along } => {
            let all: Vec<&str> = packages.iter().chain(along).map(String::as_str).collect();
            (Phase::Packages, crate::i18n::trn("ap.t_remove", all.len(), &[]), crate::widgets::ltr(&all.join(" ")), 8 + all.len() as u32)
        }
        RootOp::FlatpakRemove { apps } => (Phase::Packages, crate::i18n::trn("ap.t_flatpak_out", apps.len(), &[]), crate::widgets::ltr(&apps.join(" ")), 4 + 2 * apps.len() as u32),
        RootOp::Drivers => (Phase::Packages, tr("ap.t_drivers").into(), tr("p6.d_drivers").into(), 60),
        RootOp::TweakFile { tweak, .. } => {
            let (name, desktop) = names.get(tweak).cloned().unwrap_or_else(|| (tweak.clone(), false));
            (if desktop { Phase::Desktop } else { Phase::Settings }, name, told.op(op, all), 1)
        }
        // a service, power profile, firewall rule… of a setting: shown under the setting's name
        _ => match tweak.as_ref().and_then(|t| names.get(t)) {
            Some((name, desktop)) => (if *desktop { Phase::Desktop } else { Phase::Settings }, name.clone(), told.op(op, all), 3),
            None => (Phase::Settings, told.op(op, all), String::new(), 3),
        },
    };
    StepInfo { key: format!("root:{i}"), phase, title, detail, estimate, tweak, background: false }
}

impl Task {
    pub fn job(&self) -> &Job {
        match self {
            Task::Apply { work, .. } => &work.job,
            Task::Undo { undo, .. } => &undo.job,
        }
    }

    pub fn run_id(&self) -> String {
        match self {
            Task::Apply { work, .. } => work.run.clone(),
            Task::Undo { undo, .. } => undo.job.run.clone(),
        }
    }

    /// Every step, in the order it runs, in sentences.
    pub fn steps(&self, told: &Names) -> Vec<StepInfo> {
        let empty = TweakNames::new();
        let names = match self {
            Task::Apply { names, .. } => names,
            Task::Undo { .. } => &empty,
        };
        let owners: &[Option<String>] = match self {
            Task::Apply { work, .. } => &work.op_tweak,
            Task::Undo { .. } => &[],
        };
        let mut v: Vec<StepInfo> = self.job().ops.iter().enumerate().map(|(i, o)| root_step(i, o, &self.job().ops, told, names, owners.get(i).and_then(Option::as_ref))).collect();
        match self {
            Task::Apply { work, .. } => {
                if !work.aur.is_empty() {
                    let (lo, hi) = aur_total(&work.aur);
                    v.push(StepInfo {
                        key: "aur".into(),
                        phase: Phase::Aur,
                        title: crate::i18n::trn("ap.t_aur", work.aur.len(), &[]),
                        detail: crate::widgets::ltr(&work.aur.join(" ")),
                        estimate: (lo + hi) / 2,
                        tweak: None,
                        background: false,
                    });
                }
                for (id, name, url, _) in &work.webapps {
                    v.push(StepInfo { key: format!("web:{id}"), phase: Phase::Web, title: name.clone(), detail: crate::widgets::ltr(url), estimate: 2, tweak: None, background: false });
                }
                if !work.late.is_empty() {
                    let pk: Vec<&str> = work.late.iter().map(|l| l.package.as_str()).collect();
                    v.push(StepInfo { key: "late".into(), phase: Phase::Replaced, title: crate::i18n::trn("ap.t_remove", pk.len(), &[]), detail: crate::widgets::ltr(&pk.join(" ")), estimate: 10, tweak: None, background: false });
                }
                for (i, s) in work.user.iter().enumerate() {
                    let (name, desktop) = names.get(&s.tweak).cloned().unwrap_or_else(|| (s.tweak.clone(), false));
                    // about 1.7 GB of wallpapers
                    let estimate = if background_task(s) {
                        600
                    } else if matches!(s.action, andalus_core::tweaks::Action::Task { .. }) {
                        20
                    } else {
                        1
                    };
                    v.push(StepInfo {
                        key: format!("user:{i}"),
                        phase: if desktop { Phase::Desktop } else { Phase::Settings },
                        title: name,
                        detail: told.action(&s.action),
                        estimate,
                        tweak: Some(s.tweak.clone()),
                        background: background_task(s),
                    });
                }
            }
            Task::Undo { undo, .. } => {
                for (i, e) in undo.user.iter().enumerate() {
                    v.push(StepInfo { key: format!("user:{i}"), phase: Phase::Settings, title: told.back(e), detail: String::new(), estimate: 1, tweak: None, background: false });
                }
            }
        }
        v
    }
}

type Tx = async_channel::Sender<Msg>;
/// the answers to `Msg::Ask`: true = try again
pub type Answers = async_channel::Receiver<bool>;

/// Ask the person (the run waits): try again or skip. A closed window answers "skip".
fn ask(tx: &Tx, answers: &Answers, title: String, body: String) -> bool {
    send(tx, Msg::Ask { title, body });
    answers.recv_blocking().unwrap_or(false)
}

fn send(tx: &Tx, m: Msg) {
    let _ = tx.send_blocking(m);
}

fn step(tx: &Tx, key: &str, state: StepState, detail: Option<String>) {
    send(tx, Msg::Step { key: key.into(), state, detail });
}

/// Run the task on the current (worker) thread.
pub fn run(task: Task, tx: Tx, answers: Answers, cancel: Arc<AtomicBool>, fake: Option<Fake>) {
    if let Some(f) = fake {
        return simulate(&task, &tx, &answers, &cancel, f);
    }
    let mut failures = 0;
    if let Err(e) = andalus_core::state::migrate() {
        send(&tx, Msg::Log(format!("  ✗ {e}")));
        return send(&tx, Msg::Finished { failures: 1 });
    }
    // (nothing that works at once in between: both note what they find before them)
    let _one = andalus_core::now::alone();
    // what is there now, before anything of this run happens
    if let Task::Apply { work, .. } = &task {
        apply::record_before(&work.run, &work.user);
    }
    let before = updates::Before::now(&updates::Env::here());
    let job = task.job().clone();
    if !job.ops.is_empty() {
        send(&tx, Msg::Log(format!("pkexec {} ({} steps)", andalus_core::job::HELPER_PATH, job.ops.len())));
        match apply::run_root(&job, |e| send(&tx, Msg::Root(e.clone()))) {
            Ok((_, f)) => failures += f,
            // (who says no here means all of it: the person's own part is not done behind it)
            Err(e) if e == apply::NOT_GIVEN => {
                send(&tx, Msg::Log(format!("✗ {e}")));
                return send(&tx, Msg::NotGiven);
            }
            Err(e) => {
                send(&tx, Msg::RootError(e));
                failures += 1;
            }
        }
    }
    match task {
        Task::Apply { work, plan, profile, setup, .. } => {
            // the wallpaper download runs alongside everything that follows
            let bg: Vec<(usize, std::thread::JoinHandle<Result<(), String>>)> = work
                .user
                .iter()
                .enumerate()
                .filter(|(_, s)| background_task(s))
                .map(|(i, s)| {
                    step(&tx, &format!("user:{i}"), StepState::Running, None);
                    send(&tx, Msg::Log(format!("$ {} (in the background)", s.action.describe())));
                    let (run, s) = (work.run.clone(), s.clone());
                    (i, std::thread::spawn(move || apply::run_user_step(&run, &s)))
                })
                .collect();
            if !work.aur.is_empty() {
                use crate::i18n::{tr, trf};
                step(&tx, "aur", StepState::Running, None);
                // a terminal that did not open is not tried again: the next one in the list is
                let mut broken: Vec<&str> = vec![];
                loop {
                    send(&tx, Msg::Waiting(true));
                    let r = paru_in_terminal(&work.aur, &work.run, &broken, &cancel, &|l| send(&tx, Msg::Log(l)));
                    send(&tx, Msg::Waiting(false));
                    let why = match r {
                        AurEnd::Ok => {
                            step(&tx, "aur", StepState::Done, None);
                            break;
                        }
                        AurEnd::Stopped | AurEnd::Error(_) => {
                            failures += 1;
                            let e = if let AurEnd::Error(e) = r { e } else { tr("ap.aur_stopped").to_string() };
                            step(&tx, "aur", StepState::Failed, Some(e));
                            break;
                        }
                        AurEnd::Closed => tr("ap.aur_closed").to_string(),
                        AurEnd::NotOpened(term) => {
                            broken.push(term);
                            tr("ap.aur_not_opened").to_string()
                        }
                        AurEnd::Failed(code) => trf("ap.aur_failed", &[&code]),
                    };
                    send(&tx, Msg::Log(format!("  ✗ {why}")));
                    if !ask(&tx, &answers, tr("ap.aur_ask").into(), why) {
                        failures += 1;
                        step(&tx, "aur", StepState::Failed, Some(tr("ap.aur_skipped").into()));
                        break;
                    }
                    send(&tx, Msg::Log("  ↻ again".into()));
                }
            }
            for (id, name, url, icon) in &work.webapps {
                let key = format!("web:{id}");
                step(&tx, &key, StepState::Running, None);
                // the Brave policy of this run (brave-debloat) installs it as Brave's own app
                if andalus_core::plan::webapp_by_policy(url) {
                    send(&tx, Msg::Log(format!("web app {name}: Brave installs it (policy)")));
                    step(&tx, &key, StepState::Skipped, Some(crate::i18n::tr("ap.web_by_brave").into()));
                    continue;
                }
                match apply::install_webapp(&work.run, id, name, url, icon.as_deref()) {
                    Ok(p) => {
                        send(&tx, Msg::Log(format!("web app {name}: {}", p.display())));
                        step(&tx, &key, StepState::Done, None);
                    }
                    Err(e) => {
                        failures += 1;
                        step(&tx, &key, StepState::Failed, Some(e));
                    }
                }
            }
            if !work.late.is_empty() {
                failures += late_removals(&work, &tx);
            }
            apply::capture_before(&work.run, &work.user);
            for (i, s) in work.user.iter().enumerate() {
                if bg.iter().any(|(j, _)| *j == i) {
                    continue;
                }
                let key = format!("user:{i}");
                step(&tx, &key, StepState::Running, None);
                send(&tx, Msg::Log(format!("$ {}", s.action.describe())));
                loop {
                    match apply::run_user_step(&work.run, s) {
                        Ok(()) => step(&tx, &key, StepState::Done, None),
                        // a task that needs an app closed first (Brave): ask, then try again
                        Err(e) if e.starts_with(apply::BUSY) => {
                            let msg = e[apply::BUSY.len()..].trim().to_string();
                            send(&tx, Msg::Log(format!("  ! {msg}")));
                            let body = busy_text(s, &msg);
                            if ask(&tx, &answers, crate::i18n::tr("ap.busy_ask").into(), body) {
                                continue;
                            }
                            failures += 1;
                            step(&tx, &key, StepState::Failed, Some(msg));
                        }
                        Err(e) => {
                            failures += 1;
                            send(&tx, Msg::Log(format!("  ✗ {e}")));
                            step(&tx, &key, StepState::Failed, Some(e));
                        }
                    }
                    break;
                }
            }
            // the running session picks up the new look (KWin, fonts, styles) without a new login
            for e in apply::notify_after(&work.run, &work.user, &work.op_tweak) {
                send(&tx, Msg::Log(format!("  · {e}")));
            }
            // before the downloads in the background end (minutes): what the person changes meanwhile
            // is theirs, not the run's
            apply::settle(&work.run);
            for (i, h) in bg {
                let key = format!("user:{i}");
                match h.join().unwrap_or_else(|_| Err("the task stopped unexpectedly".into())) {
                    Ok(()) => step(&tx, &key, StepState::Done, None),
                    Err(e) => {
                        failures += 1;
                        send(&tx, Msg::Log(format!("  ✗ {e}")));
                        step(&tx, &key, StepState::Failed, Some(e));
                    }
                }
            }
            let _ = andalus_core::state::record_run("apply", &serde_json::json!({ "run": work.run, "plan": plan, "failures": failures, "by": "andalus-center", "parts": work.parts }));
            crate::config::remember_profile(&profile, setup);
        }
        Task::Undo { run, undo, one } => {
            for (i, e) in undo.user.iter().enumerate() {
                let key = format!("user:{i}");
                // (the page has the sentence; what exactly it is stands in the log)
                send(&tx, Msg::Log(format!("$ undo {} {}", e.kind, e.key)));
                step(&tx, &key, StepState::Running, None);
                match apply::undo_user(&run, e) {
                    Ok(()) => step(&tx, &key, StepState::Done, None),
                    Err(er) => {
                        failures += 1;
                        step(&tx, &key, StepState::Failed, Some(er));
                    }
                }
            }
            for e in apply::notify_after_undo(&undo.user) {
                send(&tx, Msg::Log(format!("  · {e}")));
            }
            match one {
                Some(id) => andalus_core::part::record_undo(&run, &id, &undo.job.run, failures),
                None => apply::record_undo(&run, &undo.job.run, failures),
            }
        }
    }
    // (pacman's own log says what came: a removal or a small app asks for nothing)
    send(&tx, Msg::Due(updates::due_from(&updates::Env::here(), &before)));
    send(&tx, Msg::Finished { failures });
}

/// What to tell the person when a task needs an app closed (the task's own line is English).
fn busy_text(s: &apply::UserStep, msg: &str) -> String {
    match &s.action {
        andalus_core::tweaks::Action::Task { script } if script == "brave-user.sh" => crate::i18n::tr("ap.close_brave").into(),
        _ => crate::i18n::trf("ap.busy_other", &[&msg]),
    }
}

/// The second root step: what the AUR builds and web apps replace, once they are installed
/// (`apply::late_job`). Returns the number of failures.
fn late_removals(work: &Work, tx: &Tx) -> usize {
    step(tx, "late", StepState::Running, None);
    let (job, notes) = apply::late_job(work, apply::replacement_installed);
    let kept: Vec<String> = notes.iter().map(crate::i18n::tx).collect();
    for n in &kept {
        send(tx, Msg::Log(format!("  · {n}")));
    }
    let Some(job) = job else {
        // nothing to remove: every replacement is missing, so every app stays
        step(tx, "late", StepState::Skipped, Some(kept.join("\n")));
        return 0;
    };
    send(tx, Msg::Log(format!("pkexec {} ({} steps)", andalus_core::job::HELPER_PATH, job.ops.len())));
    let mut error = None;
    let r = apply::run_root(&job, |e| match e {
        Event::Log { line, .. } => send(tx, Msg::Log(format!("      {line}"))),
        Event::Done { ok: false, error: e, .. } => error = Some(e.clone().unwrap_or_default()),
        _ => {}
    });
    match (r, error) {
        (Ok((_, 0)), None) => {
            let mut d = crate::widgets::ltr(&job.ops.iter().filter_map(|o| if let RootOp::Remove { packages } = o { Some(packages.join(" ")) } else { None }).collect::<Vec<_>>().join(" "));
            for k in &kept {
                d.push('\n');
                d.push_str(k);
            }
            step(tx, "late", StepState::Done, Some(d));
            0
        }
        (Ok(_), e) | (Err(_), e @ Some(_)) => {
            step(tx, "late", StepState::Failed, e.or(Some(String::new())));
            1
        }
        (Err(e), None) => {
            step(tx, "late", StepState::Failed, Some(e));
            1
        }
    }
}

fn nap(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// The simulated event stream (FAKE_APPLY): the same steps, nothing executed. `slow` takes a
/// fraction of each step's estimate, so the page can be looked at while it runs.
fn simulate(task: &Task, tx: &Tx, answers: &Answers, cancel: &AtomicBool, fake: Fake) {
    let job = task.job();
    let steps = task.steps(&Names::read());
    let total = job.ops.len();
    let fail_at = if fake.fail && total > 1 { Some(total / 2) } else { None };
    // milliseconds for a step: quick by default, about a twelfth of the estimate when slow
    let dur = |s: &StepInfo| if fake.slow { (s.estimate as u64 * 1000 / 12).clamp(900, 15000) } else { 800 };
    let mut failures = 0;
    send(tx, Msg::Log(format!("[simulated] pkexec {} — nothing is executed", andalus_core::job::HELPER_PATH)));
    if fake.refuse && total > 0 {
        nap(600);
        return send(tx, Msg::NotGiven);
    }
    let (mut ok, mut skipped) = (0, 0);
    for (i, op) in job.ops.iter().enumerate() {
        let info = &steps[i];
        send(tx, Msg::Root(Event::Start { index: i, total, what: op.describe() }));
        let ms = dur(info);
        // a few progress lines, like the real helper's output
        let lines: Vec<String> = match op {
            RootOp::Install { packages } => packages.iter().map(|p| format!("installing {p}…")).collect(),
            RootOp::Upgrade => vec!["synchronizing package databases…".into(), "checking for updates…".into(), "upgrading 23 packages…".into()],
            _ => vec![format!("[simulated] {}", op.describe())],
        };
        for l in &lines {
            send(tx, Msg::Root(Event::Log { index: i, line: l.clone() }));
            nap(ms / lines.len().max(1) as u64);
        }
        let snapshot = matches!(op, RootOp::Snapshot { .. });
        if Some(i) == fail_at {
            failures += 1;
            send(tx, Msg::Root(Event::Done { index: i, ok: false, skipped: false, error: Some(if std::env::var("ANDALUS_CENTER_FAKE_NEED").is_ok_and(|v| v == "gone") { "The requested URL returned error: 404" } else { "simulated failure: the remaining steps continue" }.into()) }));
        } else if snapshot && i == 0 && total > 3 && !fake.slow {
            skipped += 1;
            send(tx, Msg::Root(Event::Done { index: i, ok: true, skipped: true, error: None }));
        } else {
            ok += 1;
            send(tx, Msg::Root(Event::Done { index: i, ok: true, skipped: false, error: None }));
        }
    }
    if total > 0 {
        send(tx, Msg::Root(Event::Finished { ok, failed: failures, skipped }));
    }
    for s in steps.iter().filter(|s| !s.key.starts_with("root:")) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        step(tx, &s.key, StepState::Running, None);
        if s.phase == Phase::Aur {
            send(tx, Msg::Waiting(true));
            send(tx, Msg::Log(format!("[simulated] a terminal would open: paru -S --needed {}", s.detail)));
            let end = std::time::Instant::now() + Duration::from_millis(if fake.slow { 14000 } else { 1500 });
            while std::time::Instant::now() < end && !cancel.load(Ordering::Relaxed) {
                nap(100);
            }
            send(tx, Msg::Waiting(false));
            // `fail`: the window "was closed" once, to show the question
            if fake.fail && !ask(tx, answers, crate::i18n::tr("ap.aur_ask").into(), crate::i18n::tr("ap.aur_closed").into()) {
                failures += 1;
                step(tx, &s.key, StepState::Failed, Some(crate::i18n::tr("ap.aur_skipped").into()));
                continue;
            }
        } else {
            send(tx, Msg::Log(format!("[simulated] {}", s.detail)));
            nap(if fake.slow { dur(s) } else { 300 });
        }
        step(tx, &s.key, StepState::Done, None);
    }
    // (ANDALUS_CENTER_FAKE_DUE=restart|out: as if the update had brought that)
    let named = |v: &[&str]| v.iter().map(|n| n.to_string()).collect();
    match std::env::var("ANDALUS_CENTER_FAKE_DUE").as_deref() {
        Ok("restart") => send(tx, Msg::Due(Due { restart: named(&["linux-cachyos", "systemd"]), sign_out: vec![] })),
        Ok("out") => send(tx, Msg::Due(Due { restart: vec![], sign_out: named(&["kwin", "mesa"]) })),
        _ => {}
    }
    send(tx, Msg::Finished { failures });
}

/// Terminal emulators in order of preference, with the arguments that come before the command.
/// Konsole first: it comes with Plasma, so it is there and tested before this run installs
/// anything (Ghostty may be minutes old). Ghostty without the user's config: a config error (a
/// theme file that only Noctalia writes later) would open its error dialog over paru.
const TERMINALS: &[(&str, &[&str])] = &[
    ("konsole", &["-e"]),
    ("ghostty", &["--config-default-files=false", "-e"]),
    ("xdg-terminal-exec", &[]),
    ("kgx", &["--"]),
    ("alacritty", &["-e"]),
    ("kitty", &[]),
    ("foot", &[]),
];

/// The script run inside the terminal: `$1` = status file, the rest = packages. It starts with a
/// short guide for people who have never used paru (the window's prompts are paru's own, in
/// English). `--noprovides`: Andalus Center names exact packages, so paru does not ask which provider to
/// use; `--sudoloop`: the password is asked once, early, not again after a long build. Review of
/// the build files stays on (a safety feature): less shows a line saying how to leave it.
///
/// A window that opens after Andalus Center gave up on it (`.wait` is gone) does nothing: another
/// terminal may already run paru.
const PARU_SCRIPT: &str = r#"st="$1"; shift
[ -e "$st.wait" ] || exit 0
echo $$ > "$st.pid.tmp" && mv -f "$st.pid.tmp" "$st.pid"
B=$'\033[1m'; D=$'\033[2m'; R=$'\033[0m'
printf '%sAndalus Center%s - installing from the AUR: %s\n' "$B" "$R" "$*"
printf '%s%s%s\n\n' "$D" "$ANDALUS_AUR_TIME" "$R"
printf '%sWhat to do in this window%s\n' "$B" "$R"
printf '  1. A question ending in [Y/n]: press Enter. The capital letter is the default.\n'
printf '  2. The build files (PKGBUILD) open in a viewer: read them if you like, then press q.\n'
printf '  3. "[sudo] password": type your password and press Enter.\n'
printf '     Nothing appears while you type - that is normal.\n'
printf '  4. "Enter a number (default=1)": press Enter.\n'
printf '%sThe window closes by itself when everything is installed.%s\n\n' "$D" "$R"
export PARU_PAGER=less
export LESS='-R -F -X -Ps Build files - press q to close this viewer and continue$'
paru -S --needed --noprovides --sudoloop "$@"; s=$?
echo "$s" > "$st.tmp" && mv -f "$st.tmp" "$st"
echo
if [ "$s" -eq 0 ]; then echo "Done. This window closes in a few seconds."; sleep 4
else echo "paru exited with code $s. Press Enter to close this window."; read -r _; fi
"#;

/// paru's exit code from the status file; None = not written completely yet (the script writes a
/// temporary file and renames it, but an empty or partial read is still "not ready", never a failure).
fn status_code(t: &str) -> Option<i32> {
    let t = t.trim();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse().ok()
}

pub fn terminal() -> Option<&'static str> {
    TERMINALS.iter().map(|(t, _)| *t).find(|t| have(t))
}

/// Open the user's terminal running `bash -c script` and return at once (the Dashboard's
/// "Update system": the password prompt and pacman's questions stay with the user).
pub fn open_in_terminal(script: &str) -> Result<(), String> {
    let Some((term, pre)) = TERMINALS.iter().find(|(t, _)| have(t)) else {
        return Err("no terminal emulator found".into());
    };
    let mut child = Command::new(term).current_dir(andalus_core::data::home()).args(*pre).args(["bash", "-c", script]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("{term}: {e}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// How the AUR window ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AurEnd {
    Ok,
    /// paru exited with this code
    Failed(i32),
    /// the window was closed before paru finished
    Closed,
    /// this terminal never ran the script
    NotOpened(&'static str),
    /// "Stop waiting"
    Stopped,
    /// nothing to wait for (no paru, no terminal, a bad name)
    Error(String),
}

/// So long a terminal may take until it runs the script, on a slow PC too.
const OPENS: Duration = Duration::from_secs(25);

fn alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

/// paru in the user's terminal (sudo prompts and PKGBUILD review stay with the user); waits for it.
/// The script writes its shell's pid first and paru's exit code last: a pid that is gone without
/// an exit code is a closed window, whichever terminal it was (some hand the window to a running
/// instance and exit at once, so the terminal's own process says nothing).
pub fn paru_in_terminal(pkgs: &[String], run: &str, broken: &[&str], cancel: &AtomicBool, log: &dyn Fn(String)) -> AurEnd {
    if cancel.load(Ordering::Relaxed) {
        return AurEnd::Stopped;
    }
    if let Some(bad) = pkgs.iter().find(|p| !andalus_core::job::valid_package(p)) {
        return AurEnd::Error(format!("invalid package name {bad:?}"));
    }
    if !have("paru") {
        return AurEnd::Error("paru is not installed".into());
    }
    let Some((term, pre)) = TERMINALS.iter().find(|(t, _)| have(t) && !broken.contains(t)) else {
        return AurEnd::Error(format!("no terminal emulator found: run `paru -S --needed {}` yourself", pkgs.join(" ")));
    };
    let dir = andalus_core::state::dir().join("tmp");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return AurEnd::Error(e.to_string());
    }
    let status = dir.join(format!("paru-{run}.status"));
    let pidf = dir.join(format!("paru-{run}.status.pid"));
    let _ = std::fs::remove_file(&status);
    let _ = std::fs::remove_file(&pidf);
    let wait = dir.join(format!("paru-{run}.status.wait"));
    if let Err(e) = std::fs::write(&wait, "") {
        return AurEnd::Error(e.to_string());
    }
    log(format!("$ {term} … paru -S --needed --noprovides --sudoloop {}", pkgs.join(" ")));
    let (lo, hi) = aur_total(pkgs);
    let spawned = Command::new(term)
        .current_dir(andalus_core::data::home())
        .env("ANDALUS_AUR_TIME", format!("This usually takes {} to {} minutes.", lo.div_ceil(60), hi.div_ceil(60)))
        .args(*pre)
        .args(["bash", "-c", PARU_SCRIPT, "andalus-aur"])
        .arg(&status)
        .args(pkgs)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&wait);
            return AurEnd::Error(format!("{term}: {e}"));
        }
    };
    let t0 = std::time::Instant::now();
    let mut exited = false;
    let code = || std::fs::read_to_string(&status).ok().and_then(|t| status_code(&t));
    let end = loop {
        if let Some(c) = code() {
            break if c == 0 { AurEnd::Ok } else { AurEnd::Failed(c) };
        }
        if cancel.load(Ordering::Relaxed) {
            break AurEnd::Stopped;
        }
        if !exited {
            if let Ok(Some(_)) = child.try_wait() {
                exited = true;
            }
        }
        match std::fs::read_to_string(&pidf).ok().and_then(|t| t.trim().parse::<u32>().ok()) {
            Some(pid) if !alive(pid) => {
                // the exit code is written just before the shell ends: look once more
                nap(500);
                break match code() {
                    Some(0) => AurEnd::Ok,
                    Some(c) => AurEnd::Failed(c),
                    None => AurEnd::Closed,
                };
            }
            Some(_) => {}
            // no script yet: a terminal that failed, or one that never showed a window
            None if (exited && t0.elapsed() > Duration::from_secs(5)) || t0.elapsed() > OPENS => {
                let _ = std::fs::remove_file(&wait);
                if !exited {
                    // our own window, with an error in it instead of the script
                    let _ = child.kill();
                }
                break AurEnd::NotOpened(term);
            }
            None => {}
        }
        nap(300);
    };
    if !exited {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    let _ = std::fs::remove_file(&pidf);
    let _ = std::fs::remove_file(&wait);
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_status_file_is_not_a_failure() {
        assert_eq!(status_code(""), None, "read before paru's exit code was written");
        assert_eq!(status_code("\n"), None);
        assert_eq!(status_code("1"), Some(1));
        assert_eq!(status_code("0\n"), Some(0));
        assert_eq!(status_code("130\n"), Some(130));
        assert_eq!(status_code("garbage"), None);
    }

    #[test]
    fn the_paru_script_writes_its_status_atomically() {
        assert!(PARU_SCRIPT.contains(r#"> "$st.tmp" && mv -f "$st.tmp" "$st""#));
        assert!(PARU_SCRIPT.starts_with("st=\"$1\"; shift\n[ -e \"$st.wait\" ] || exit 0\necho $$ > \"$st.pid.tmp\""), "the pid comes first");
        let ok = std::process::Command::new("bash").args(["-n", "-c", PARU_SCRIPT]).status().map(|s| s.success()).unwrap_or(true);
        assert!(ok, "bash -n");
    }

    #[test]
    fn themes_applets_and_python_are_quick_builds() {
        for p in ["plasma6-applets-panel-colorizer", "win11-icon-theme-git", "python-materialyoucolor", "darkly-bin", "kde-material-you-colors", "bibata-cursor-theme"] {
            assert!(aur_estimate(p).1 <= 90, "{p}");
        }
        assert!(aur_estimate("klassy").0 >= 120);
    }

    /// The AUR wait with stand-in programs (a "terminal" that hands the window over and exits at
    /// once, like some real ones, and a "paru"): finished, failed, and a window closed mid-way.
    /// It changes PATH and XDG_STATE_HOME for the whole test process: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn the_aur_wait_tells_a_closed_window_from_a_finished_one() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = andalus_core::scratch::Scratch::new("aur");
        let bin = tmp.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let put = |name: &str, body: &str| {
            let p = bin.join(name);
            std::fs::write(&p, body).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        put("konsole", "#!/bin/sh\n[ \"$1\" = -e ] && shift\n\"$@\" </dev/null >/dev/null 2>&1 &\nexit 0\n");
        put("paru", "#!/bin/sh\ncase \"$(cat \"$FAKE_PARU\")\" in ok) exit 0;; fail) exit 3;; *) echo $$ > \"$FAKE_PARU.pid\"; exec sleep 30;; esac\n");
        let mode = tmp.join("mode");
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        std::env::set_var("XDG_STATE_HOME", tmp.join("state"));
        std::env::set_var("FAKE_PARU", &mode);
        let cancel = AtomicBool::new(false);
        let pkgs = vec!["some-pkg".to_string()];
        std::fs::write(&mode, "ok").unwrap();
        assert_eq!(paru_in_terminal(&pkgs, "t1", &[], &cancel, &|_| {}), AurEnd::Ok);
        std::fs::write(&mode, "fail").unwrap();
        assert_eq!(paru_in_terminal(&pkgs, "t2", &[], &cancel, &|_| {}), AurEnd::Failed(3));
        std::fs::write(&mode, "hang").unwrap();
        let pidf = tmp.join("state/andalus/tmp/paru-t3.status.pid");
        let closer = std::thread::spawn(move || {
            for _ in 0..50 {
                if let Some(pid) = std::fs::read_to_string(&pidf).ok().and_then(|t| t.trim().parse::<i32>().ok()) {
                    std::thread::sleep(Duration::from_millis(300));
                    // what closing the window does: the shell gets SIGHUP
                    let _ = Command::new("kill").args(["-HUP", &pid.to_string()]).status();
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        assert_eq!(paru_in_terminal(&pkgs, "t3", &[], &cancel, &|_| {}), AurEnd::Closed);
        closer.join().unwrap();
        if let Ok(pid) = std::fs::read_to_string(tmp.join("mode.pid")) {
            let _ = Command::new("kill").arg(pid.trim()).status();
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
