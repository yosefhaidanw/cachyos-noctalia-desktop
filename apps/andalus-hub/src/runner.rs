//! Applying a plan (or undoing a run) on a worker thread, reporting to the UI through a channel.
//!
//! The order is the CLI's (`andalus apply`): the root job through pkexec + andalus-helper, AUR
//! packages through paru in the user's terminal, web apps, then the user-side settings. A failed
//! item never stops the rest. With `ANDALUS_STUDIO_FAKE_APPLY=1` the same steps are listed but a
//! simulated event stream is played instead (nothing is run; `=fail` makes one step fail).
use andalus_core::apply::{self, Undo, Work};
use andalus_core::job::{Event, Job};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    System,
    Aur,
    Web,
    User,
}

#[derive(Debug, Clone)]
pub struct StepInfo {
    pub key: String,
    pub section: Section,
    pub label: String,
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

pub enum Task {
    Apply { work: Box<Work>, plan: Box<Plan>, profile: Profile, setup: bool },
    Undo { run: String, undo: Undo },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fake {
    Ok,
    Fail,
}

pub fn fake_mode() -> Option<Fake> {
    match std::env::var("ANDALUS_STUDIO_FAKE_APPLY").ok()?.as_str() {
        "" | "0" => None,
        "fail" => Some(Fake::Fail),
        _ => Some(Fake::Ok),
    }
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
        let mut v: Vec<StepInfo> = self
            .job()
            .ops
            .iter()
            .enumerate()
            .map(|(i, o)| StepInfo { key: format!("root:{i}"), section: Section::System, label: crate::i18n::tx(&o.text()) })
            .collect();
        match self {
            Task::Apply { work, .. } => {
                if !work.aur.is_empty() {
                    v.push(StepInfo { key: "aur".into(), section: Section::Aur, label: crate::widgets::ltr(&format!("paru -S --needed {}", work.aur.join(" "))) });
                }
                for (id, name, url) in &work.webapps {
                    v.push(StepInfo { key: format!("web:{id}"), section: Section::Web, label: crate::widgets::ltr(&format!("{name} ({url})")) });
                }
                for (i, s) in work.user.iter().enumerate() {
                    v.push(StepInfo { key: format!("user:{i}"), section: Section::User, label: crate::i18n::tx(&s.action.text()) });
                }
            }
            Task::Undo { undo, .. } => {
                for (i, e) in undo.user.iter().enumerate() {
                    let to = e.before.clone().unwrap_or_else(|| "–".into());
                    v.push(StepInfo { key: format!("user:{i}"), section: Section::User, label: format!("{} · {} → {}", crate::pages::center::kind_name(&e.kind), crate::widgets::ltr(&e.key), crate::widgets::ltr(&to)) });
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
        Task::Apply { work, plan, profile, setup } => {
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
            let _ = andalus_core::state::record_run("apply", &serde_json::json!({ "run": work.run, "plan": plan, "failures": failures, "by": "andalus-hub" }));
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
        }
    }
    send(&tx, Msg::Finished { failures });
}

fn nap(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// The simulated event stream (FAKE_APPLY): the same steps, nothing executed.
fn simulate(task: &Task, tx: &Tx, cancel: &AtomicBool, fake: Fake) {
    let job = task.job();
    let total = job.ops.len();
    let fail_at = if fake == Fake::Fail && total > 2 { Some(total / 2) } else { None };
    let mut failures = 0;
    send(tx, Msg::Log(format!("[simulated] pkexec {} — nothing is executed", andalus_core::job::HELPER_PATH)));
    let (mut ok, mut skipped) = (0, 0);
    for (i, op) in job.ops.iter().enumerate() {
        send(tx, Msg::Root(Event::Start { index: i, total, what: op.describe() }));
        nap(350);
        send(tx, Msg::Root(Event::Log { index: i, line: format!("[simulated] {}", op.describe()) }));
        nap(450);
        let snapshot = matches!(op, andalus_core::job::RootOp::Snapshot { .. });
        if Some(i) == fail_at {
            failures += 1;
            send(tx, Msg::Root(Event::Done { index: i, ok: false, skipped: false, error: Some("simulated failure: the remaining steps continue".into()) }));
        } else if snapshot && i == 0 && total > 3 {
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
    for s in task.steps().into_iter().filter(|s| s.section != Section::System) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        step(tx, &s.key, StepState::Running, None);
        if s.section == Section::Aur {
            send(tx, Msg::Waiting(true));
            send(tx, Msg::Log(format!("[simulated] a terminal would open: {}", s.label)));
            nap(1500);
            send(tx, Msg::Waiting(false));
        } else {
            send(tx, Msg::Log(format!("[simulated] {}", s.label)));
            nap(300);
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

/// The script run inside the terminal: `$1` = status file, the rest = packages.
const PARU_SCRIPT: &str = r#"st="$1"; shift
printf '\033[1mAndalus Hub\033[0m: installing from the AUR: %s\n\n' "$*"
paru -S --needed "$@"; s=$?
echo "$s" > "$st"
echo
if [ "$s" -eq 0 ]; then echo "Done. This window closes in a few seconds."; sleep 4
else echo "paru exited with code $s. Press Enter to close this window."; read -r _; fi
"#;

pub fn terminal() -> Option<&'static str> {
    TERMINALS.iter().map(|(t, _)| *t).find(|t| have(t))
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
    log(format!("$ {term} … paru -S --needed {}", pkgs.join(" ")));
    let mut child = Command::new(term)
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
        if let Ok(t) = std::fs::read_to_string(&status) {
            if !exited {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            let code: i32 = t.trim().parse().unwrap_or(-1);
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
