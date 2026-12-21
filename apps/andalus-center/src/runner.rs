//! Applying a plan (or undoing a run) on a worker thread, reporting to the UI through a channel.
//!
//! The order is the CLI's (`andalus apply`): the root job through pkexec + andalus-helper, AUR
//! packages through paru in the user's terminal, web apps, then the user-side settings. A failed
//! item never stops the rest. With `ANDALUS_CENTER_FAKE_APPLY=1` the same steps are listed but a
//! simulated event stream is played instead (nothing is run; `=fail` makes one step fail).
use andalus_core::apply::{self, Undo, Work};
use andalus_core::job::{Event, Job, RootOp};
use andalus_core::plan::Plan;
use andalus_core::profile::Profile;
use andalus_core::system::have;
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
}

#[derive(Debug, Clone)]
pub enum Msg {
    Root(Event),
    RootError(String),
    Step { key: String, state: StepState, detail: Option<String> },
    Log(String),
    /// waiting for the terminal that runs paru (the UI offers "Stop waiting")
    Waiting(bool),
    Finished { failures: usize },
}

/// A tweak's name and whether it belongs to the desktop (its category), for the step titles.
pub type TweakNames = std::collections::HashMap<String, (String, bool)>;

pub enum Task {
    Apply { work: Box<Work>, plan: Box<Plan>, profile: Profile, setup: bool, names: TweakNames },
    Undo { run: String, undo: Undo },
}

/// `ANDALUS_CENTER_FAKE_APPLY`: `1` plays the steps, `fail` makes one fail, `slow` / `slow-fail`
/// take about real-world time per step (for looking at the page mid-run); with `aur` in the value
/// two AUR packages are added when the plan has none. Combine: `slow-aur-fail`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fake {
    pub fail: bool,
    pub slow: bool,
    pub aur: bool,
}

pub fn fake_mode() -> Option<Fake> {
    let v = std::env::var("ANDALUS_CENTER_FAKE_APPLY").ok()?;
    match v.as_str() {
        "" | "0" => None,
        v => Some(Fake { fail: v.contains("fail"), slow: v.contains("slow"), aur: v.contains("aur") }),
    }
}

/// A rough build time for an AUR package, seconds (low, high): repackaged binaries are quick,
/// a few well-known source builds take minutes.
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
        "bitwig-studio", "game-devices-udev", "ttf-amiri", "papirus-folders", "zapzap", "quickemu",
    ];
    if let Some((_, lo, hi)) = HEAVY.iter().find(|(n, _, _)| *n == pkg) {
        return (*lo, *hi);
    }
    if pkg.ends_with("-bin") || pkg.ends_with("-appimage") || PREBUILT.contains(&pkg) {
        return (20, 90);
    }
    (120, 600)
}

/// The whole AUR step (low, high), seconds, with time for the questions in the terminal.
pub fn aur_total(pkgs: &[String]) -> (u32, u32) {
    pkgs.iter().map(|p| aur_estimate(p)).fold((60, 120), |(a, b), (l, h)| (a + l, b + h))
}

fn root_step(i: usize, op: &RootOp, names: &TweakNames, owner: Option<&String>) -> StepInfo {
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
        RootOp::Drivers => (Phase::Packages, tr("ap.t_drivers").into(), tr("p6.d_drivers").into(), 60),
        RootOp::TweakFile { tweak, .. } => {
            let (name, desktop) = names.get(tweak).cloned().unwrap_or_else(|| (tweak.clone(), false));
            (if desktop { Phase::Desktop } else { Phase::Settings }, name, crate::i18n::tx(&op.text()), 1)
        }
        // a service, power profile, firewall rule… of a setting: shown under the setting's name
        _ => match tweak.as_ref().and_then(|t| names.get(t)) {
            Some((name, desktop)) => (if *desktop { Phase::Desktop } else { Phase::Settings }, name.clone(), crate::i18n::tx(&op.text()), 3),
            None => (Phase::Settings, crate::i18n::tx(&op.text()), String::new(), 3),
        },
    };
    StepInfo { key: format!("root:{i}"), phase, title, detail, estimate, tweak }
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

    /// Every step, in the order it runs.
    pub fn steps(&self) -> Vec<StepInfo> {
        let empty = TweakNames::new();
        let names = match self {
            Task::Apply { names, .. } => names,
            Task::Undo { .. } => &empty,
        };
        let owners: &[Option<String>] = match self {
            Task::Apply { work, .. } => &work.op_tweak,
            Task::Undo { .. } => &[],
        };
        let mut v: Vec<StepInfo> = self.job().ops.iter().enumerate().map(|(i, o)| root_step(i, o, names, owners.get(i).and_then(Option::as_ref))).collect();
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
                    });
                }
                for (id, name, url) in &work.webapps {
                    v.push(StepInfo { key: format!("web:{id}"), phase: Phase::Web, title: name.clone(), detail: crate::widgets::ltr(url), estimate: 2, tweak: None });
                }
                if !work.late.is_empty() {
                    let pk: Vec<&str> = work.late.iter().map(|l| l.package.as_str()).collect();
                    v.push(StepInfo { key: "late".into(), phase: Phase::Replaced, title: crate::i18n::trn("ap.t_remove", pk.len(), &[]), detail: crate::widgets::ltr(&pk.join(" ")), estimate: 10, tweak: None });
                }
                for (i, s) in work.user.iter().enumerate() {
                    let (name, desktop) = names.get(&s.tweak).cloned().unwrap_or_else(|| (s.tweak.clone(), false));
                    let estimate = if matches!(s.action, andalus_core::tweaks::Action::Task { .. }) { 20 } else { 1 };
                    v.push(StepInfo {
                        key: format!("user:{i}"),
                        phase: if desktop { Phase::Desktop } else { Phase::Settings },
                        title: name,
                        detail: crate::i18n::tx(&s.action.text()),
                        estimate,
                        tweak: Some(s.tweak.clone()),
                    });
                }
            }
            Task::Undo { undo, .. } => {
                for (i, e) in undo.user.iter().enumerate() {
                    let to = crate::pages::center::undo_to(&e.kind, e.before.as_deref());
                    let title = crate::widgets::ltr(&crate::pages::center::key_text(&e.kind, &e.key));
                    v.push(StepInfo { key: format!("user:{i}"), phase: Phase::Settings, title, detail: format!("{} {} {to}", crate::pages::center::kind_name(&e.kind), if crate::i18n::is_arabic() { "←" } else { "→" }), estimate: 1, tweak: None });
                }
            }
        }
        v
    }

    /// Packages were installed or removed (a reboot is a good idea afterwards).
    pub fn changes_packages(&self) -> bool {
        match self {
            Task::Apply { plan, .. } => !plan.pacman.is_empty() || !plan.remove.is_empty() || !plan.aur.is_empty() || !plan.flatpak.is_empty(),
            Task::Undo { .. } => false,
        }
    }
}

type Tx = async_channel::Sender<Msg>;

fn send(tx: &Tx, m: Msg) {
    let _ = tx.send_blocking(m);
}

fn step(tx: &Tx, key: &str, state: StepState, detail: Option<String>) {
    send(tx, Msg::Step { key: key.into(), state, detail });
}

/// Run the task on the current (worker) thread.
pub fn run(task: Task, tx: Tx, cancel: Arc<AtomicBool>, fake: Option<Fake>) {
    if let Some(f) = fake {
        return simulate(&task, &tx, &cancel, f);
    }
    let mut failures = 0;
    let job = task.job().clone();
    if !job.ops.is_empty() {
        send(&tx, Msg::Log(format!("pkexec {} ({} steps)", andalus_core::job::HELPER_PATH, job.ops.len())));
        match apply::run_root(&job, |e| send(&tx, Msg::Root(e.clone()))) {
            Ok((_, f)) => failures += f,
            Err(e) => {
                send(&tx, Msg::RootError(e));
                failures += 1;
            }
        }
    }
    match task {
        Task::Apply { work, plan, profile, setup, .. } => {
            if !work.aur.is_empty() {
                step(&tx, "aur", StepState::Running, None);
                send(&tx, Msg::Waiting(true));
                let r = paru_in_terminal(&work.aur, &work.run, &cancel, &|l| send(&tx, Msg::Log(l)));
                send(&tx, Msg::Waiting(false));
                match r {
                    Ok(()) => step(&tx, "aur", StepState::Done, None),
                    Err(e) => {
                        failures += 1;
                        step(&tx, "aur", StepState::Failed, Some(e));
                    }
                }
            }
            for (id, name, url) in &work.webapps {
                let key = format!("web:{id}");
                step(&tx, &key, StepState::Running, None);
                match apply::install_webapp(&work.run, id, name, url) {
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
                let key = format!("user:{i}");
                step(&tx, &key, StepState::Running, None);
                send(&tx, Msg::Log(format!("$ {}", s.action.describe())));
                match apply::run_user_step(&work.run, s) {
                    Ok(()) => step(&tx, &key, StepState::Done, None),
                    Err(e) => {
                        failures += 1;
                        send(&tx, Msg::Log(format!("  ✗ {e}")));
                        step(&tx, &key, StepState::Failed, Some(e));
                    }
                }
            }
            // the running session picks up the new look (KWin, fonts, styles) without a new login
            for e in apply::notify_after(&work.user) {
                send(&tx, Msg::Log(format!("  · {e}")));
            }
            let _ = andalus_core::state::record_run("apply", &serde_json::json!({ "run": work.run, "plan": plan, "failures": failures, "by": "andalus-center" }));
            crate::config::remember_profile(&profile, setup);
        }
        Task::Undo { run, undo } => {
            for (i, e) in undo.user.iter().enumerate() {
                let key = format!("user:{i}");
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
            apply::record_undo(&run, &undo.job.run, failures);
        }
    }
    send(&tx, Msg::Finished { failures });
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
fn simulate(task: &Task, tx: &Tx, cancel: &AtomicBool, fake: Fake) {
    let job = task.job();
    let steps = task.steps();
    let total = job.ops.len();
    let fail_at = if fake.fail && total > 2 { Some(total / 2) } else { None };
    // milliseconds for a step: quick by default, about a twelfth of the estimate when slow
    let dur = |s: &StepInfo| if fake.slow { (s.estimate as u64 * 1000 / 12).clamp(900, 15000) } else { 800 };
    let mut failures = 0;
    send(tx, Msg::Log(format!("[simulated] pkexec {} — nothing is executed", andalus_core::job::HELPER_PATH)));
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
            send(tx, Msg::Root(Event::Done { index: i, ok: false, skipped: false, error: Some("simulated failure: the remaining steps continue".into()) }));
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
        } else {
            send(tx, Msg::Log(format!("[simulated] {}", s.detail)));
            nap(if fake.slow { dur(s) } else { 300 });
        }
        step(tx, &s.key, StepState::Done, None);
    }
    send(tx, Msg::Finished { failures });
}

/// Terminal emulators in order of preference, with the arguments that come before the command.
const TERMINALS: &[(&str, &[&str])] = &[
    ("xdg-terminal-exec", &[]),
    ("ghostty", &["-e"]),
    ("konsole", &["-e"]),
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
const PARU_SCRIPT: &str = r#"st="$1"; shift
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
    let mut child = Command::new(term).args(*pre).args(["bash", "-c", script]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("{term}: {e}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// paru in the user's terminal (sudo prompts and PKGBUILD review stay with the user); waits for it.
pub fn paru_in_terminal(pkgs: &[String], run: &str, cancel: &AtomicBool, log: &dyn Fn(String)) -> Result<(), String> {
    if let Some(bad) = pkgs.iter().find(|p| !andalus_core::job::valid_package(p)) {
        return Err(format!("invalid package name {bad:?}"));
    }
    if !have("paru") {
        return Err("paru is not installed".into());
    }
    let Some((term, pre)) = TERMINALS.iter().find(|(t, _)| have(t)) else {
        return Err(format!("no terminal emulator found: run `paru -S --needed {}` yourself", pkgs.join(" ")));
    };
    let dir = andalus_core::state::dir().join("tmp");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let status = dir.join(format!("paru-{run}.status"));
    let _ = std::fs::remove_file(&status);
    log(format!("$ {term} … paru -S --needed --noprovides --sudoloop {}", pkgs.join(" ")));
    let (lo, hi) = aur_total(pkgs);
    let mut child = Command::new(term)
        .env("ANDALUS_AUR_TIME", format!("This usually takes {} to {} minutes.", lo.div_ceil(60), hi.div_ceil(60)))
        .args(*pre)
        .args(["bash", "-c", PARU_SCRIPT, "andalus-aur"])
        .arg(&status)
        .args(pkgs)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{term}: {e}"))?;
    let mut exited = false;
    loop {
        if let Some(code) = std::fs::read_to_string(&status).ok().and_then(|t| status_code(&t)) {
            if !exited {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            return if code == 0 { Ok(()) } else { Err(format!("paru exited with code {code}")) };
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("stopped waiting for the terminal".into());
        }
        if !exited {
            if let Ok(Some(st)) = child.try_wait() {
                exited = true;
                // a terminal that hands the window to a running instance exits at once: keep
                // waiting for the status file; a failing one never ran the script
                if !st.success() {
                    nap(800);
                    if !status.exists() {
                        return Err(format!("{term} exited ({st}) before paru finished"));
                    }
                }
            }
        }
        nap(300);
    }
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
        let ok = std::process::Command::new("bash").args(["-n", "-c", PARU_SCRIPT]).status().map(|s| s.success()).unwrap_or(true);
        assert!(ok, "bash -n");
    }
}
