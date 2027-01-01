//! Turning a [`Plan`] into changes, and undoing them.
//!
//! - **Root part** → one [`Job`] for `andalus-helper`, started once through pkexec. Its order is:
//!   snapshot, `-Syu`, the pacman transaction, Flatpak, removals, root tweak actions. The helper
//!   skips the removals when an installation before them failed, so an app is never removed
//!   while what replaces it is missing.
//! - **User part** → done here as the user: web apps, AUR through paru (interactive, so its
//!   prompts and PKGBUILD review stay with the user), KDE keys, user units, files in `~`, default
//!   apps.
//! - **Late removals** → apps replaced by an AUR build or a web app are removed in a second root
//!   step ([`late_job`]) after those are set up, and only when the replacement is really there;
//!   otherwise they stay, with a note.
//!
//! Every change records the state before it and the state it left ([`crate::journal`]). Root changes
//! report the first through [`Event::Before`], after the helper has noted it itself. `undo` reads
//! both back, and leaves alone what was changed since.
use crate::catalog::Catalog;
use crate::job::{lan_cidr, Event, Job, RootOp, HELPER_PATH};
use crate::plan::Plan;
use crate::state;
use crate::tweaks::{Action, Tweak, UnitState};
use crate::{data, Result};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// One user-side step: action `index` of tweak `tweak`.
#[derive(Debug, Clone)]
pub struct UserStep {
    pub tweak: String,
    pub action: Action,
    /// the tweak's own session notifications (`notify` in the data), run by [`notify_after`]
    pub notify: Vec<String>,
}

/// A removal that waits for the app replacing it, which is set up after the root job (an AUR
/// build or a web app): done by [`late_job`] once that app is there, else kept.
#[derive(Debug, Clone, PartialEq)]
pub struct LateRemoval {
    pub package: String,
    /// the replacing app: catalog id and name
    pub app: String,
    pub name: String,
    /// it is installed when all of these packages are (an AUR build) ...
    pub packages: Vec<String>,
    /// ... or when this web app has a launcher
    pub url: Option<String>,
}

#[derive(Debug, Default)]
pub struct Work {
    pub run: String,
    pub job: Job,
    pub aur: Vec<String>,
    pub user: Vec<UserStep>,
    /// (id, name, url, icon)
    pub webapps: Vec<(String, String, String, Option<String>)>,
    /// removals that wait for an AUR build or a web app (a second root step, [`late_job`])
    pub late: Vec<LateRemoval>,
    /// things that could not be turned into ops (shown, not done)
    pub notes: Vec<crate::l10n::Text>,
    /// for each op of `job.ops`, the tweak it comes from (None: packages, snapshot, update)
    pub op_tweak: Vec<Option<String>>,
    /// what each tweak writes to, for the run's record ([`crate::part`])
    pub parts: std::collections::BTreeMap<String, crate::part::Part>,
}

pub fn new_run_id() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // two runs in one second (two look options picked quickly) stay two runs for Undo
    // (an undo too: most are in no journal, and a run with an undo's number could not be undone)
    let last = runs().first().into_iter().chain(undo_records().0.iter()).filter_map(|r| r.parse::<u64>().ok()).max().unwrap_or(0);
    now.max(last + 1).to_string()
}

fn resolve_from(from: &str, lan: &Option<String>) -> Option<String> {
    if from == "lan" { lan.clone() } else { Some(from.to_string()) }
}

/// Split a plan into the root job and the user steps.
pub fn prepare(plan: &Plan, all_tweaks: &[Tweak], cat: &Catalog) -> Work {
    let run = new_run_id();
    let mut w = Work { run: run.clone(), job: Job { run, ops: vec![] }, ..Default::default() };
    let lan = lan_cidr();
    let mut ops = vec![];
    if plan.update {
        ops.push(RootOp::Upgrade);
    }
    if !plan.pacman.is_empty() {
        ops.push(RootOp::Install { packages: plan.pacman.clone() });
    }
    if !plan.flatpak.is_empty() {
        ops.push(RootOp::Flatpak { apps: plan.flatpak.clone() });
    }
    // removals after every installation of the root job (the helper skips them when one failed);
    // what an AUR build or a web app replaces waits for it (a second root step after those)
    let (mut now, mut flat) = (vec![], vec![]);
    for r in &plan.remove {
        let by = r.replaced_by.as_deref().and_then(|id| plan.apps.iter().find(|a| a.id == id));
        match by {
            Some(a) if a.via == "aur" || a.via == "webapp" => {
                let app = cat.app(&a.id);
                let packages = match (a.via.as_str(), app) {
                    ("aur", Some(x)) if !x.packages.aur.is_empty() => x.packages.aur.clone(),
                    ("aur", _) => a.items.clone(),
                    _ => vec![],
                };
                let url = if a.via == "webapp" { app.and_then(|x| x.webapp.as_ref().map(|w| w.url.clone())).or_else(|| a.items.first().cloned()) } else { None };
                w.late.push(LateRemoval { package: r.package.clone(), app: a.id.clone(), name: a.name.clone(), packages, url });
            }
            _ if r.flatpak => flat.push(r.package.clone()),
            _ => now.push(r.package.clone()),
        }
    }
    if !now.is_empty() {
        ops.push(match &plan.along {
            Some(along) => RootOp::RemoveNamed { packages: now, along: along.clone() },
            None => RootOp::Remove { packages: now },
        });
    }
    if !flat.is_empty() {
        ops.push(RootOp::FlatpakRemove { apps: flat });
    }
    w.aur = plan.aur.clone();
    for (id, url) in &plan.webapps {
        let name = cat.app(id).map(|a| a.name.clone()).unwrap_or_else(|| id.clone());
        let icon = cat.app(id).map(|a| a.icon.clone()).filter(|i| !i.is_empty());
        w.webapps.push((id.clone(), name, url.clone(), icon));
    }
    // the login screen copies the desktop's look: this run's own picks count (they are set by the
    // user steps, after the root part)
    let login_keys = || {
        let acts: Vec<&Action> = plan.tweaks.iter().filter_map(|tc| all_tweaks.iter().find(|t| t.id == tc.id).map(|t| (t, tc))).flat_map(|(t, tc)| tc.actions.iter().filter_map(|&i| t.actions.get(i))).collect();
        let base = crate::login::user_keys();
        let (over, notes) = crate::login::overrides(&acts, &base);
        (crate::login::merge(base, &over), notes)
    };
    // the same task, key, file, service or firewall rule in two tweaks runs once, the first time
    let mut seen = std::collections::HashSet::new();
    let mut tagged: Vec<(RootOp, String)> = vec![];
    for tc in &plan.tweaks {
        let Some(t) = all_tweaks.iter().find(|t| t.id == tc.id) else {
            w.notes.push(t!("note_unknown_tweak", "{}: unknown tweak", &tc.id));
            continue;
        };
        for &i in &tc.actions {
            let Some(a) = t.actions.get(i) else {
                w.notes.push(t!("note_no_action", "{}: no action {}", &tc.id, i));
                continue;
            };
            if !seen.insert(a.dedup_key()) {
                continue;
            }
            if !a.needs_root() {
                w.user.push(UserStep { tweak: t.id.clone(), action: a.clone(), notify: t.notify.clone() });
                continue;
            }
            let before = ops.len();
            match a {
                Action::Service { unit, state, .. } => ops.push(RootOp::Service { unit: unit.clone(), state: *state }),
                Action::File { .. } => ops.push(RootOp::TweakFile { tweak: t.id.clone(), index: i }),
                Action::PowerProfile { profile } => ops.push(RootOp::PowerProfile { profile: profile.clone() }),
                Action::GroupAdd { group } => ops.push(RootOp::GroupAdd { group: group.clone() }),
                Action::UfwEnable => ops.push(RootOp::UfwEnable),
                Action::PrinterNames => ops.push(RootOp::PrinterNames),
                Action::Drivers => ops.push(RootOp::Drivers),
                Action::RemoveOrphans => {} // merged into the removals by the plan
                Action::UfwAllow { ports, proto, from, comment, .. } => match resolve_from(from, &lan) {
                    Some(f) => ops.push(RootOp::UfwAllow { ports: ports.clone(), proto: proto.clone(), from: f, comment: comment.clone() }),
                    None => w.notes.push(t!("note_no_lan", "{}: this PC is in no network now, so the firewall lets nobody in for it yet", crate::l10n::Arg::data("tweak", &t.id, "name", &t.id), ports)),
                },
                Action::Packages { .. } => {} // merged into the transactions by the plan
                Action::LoginScreen { theme, sync, reset } => {
                    let keys = if *sync {
                        let (k, notes) = login_keys();
                        w.notes.extend(notes.into_iter().map(|n| t!("note_login", "{}", n)));
                        k
                    } else {
                        vec![]
                    };
                    ops.push(RootOp::LoginScreen { theme: theme.clone(), sync: *sync, reset: *reset, keys });
                }
                Action::Plymouth { theme } => ops.push(RootOp::PlymouthTheme { theme: theme.clone() }),
                _ => {} // user actions
            }
            if ops.len() > before {
                if let Some(o) = ops.last() {
                    tagged.push((o.clone(), t.id.clone()));
                }
            }
        }
    }
    // the role defaults come last, after the desktop tasks (default-apps.sh sets its own choices)
    for d in &plan.defaults {
        if seen.insert(d.action.dedup_key()) {
            w.user.push(UserStep { tweak: "defaults".into(), action: d.action.clone(), notify: vec![] });
        }
    }
    // a root op that two different actions turn into (a file both tweaks name) is done once too
    let mut once = std::collections::HashSet::new();
    ops.retain(|o| once.insert(serde_json::to_string(o).unwrap_or_default()));
    // chwd installs driver packages that have to fit the kernel: that always starts with the full
    // system update
    if ops.contains(&RootOp::Drivers) && !ops.contains(&RootOp::Upgrade) {
        ops.insert(0, RootOp::Upgrade);
    }
    // a snapshot first, when anything changes the system
    if !ops.is_empty() {
        ops.insert(0, RootOp::Snapshot { description: snapshot_name(&plan.profile) });
    }
    w.op_tweak = ops.iter().map(|o| tagged.iter().find(|(x, _)| x == o).map(|(_, t)| t.clone())).collect();
    w.job.ops = ops;
    w.parts = crate::part::of_plan(plan, all_tweaks);
    w
}

/// Is the app a [`LateRemoval`] waits for installed now (its AUR packages, or its web app)?
pub fn replacement_installed(l: &LateRemoval) -> bool {
    let pkgs = l.packages.iter().all(|p| crate::job::valid_package(p) && crate::system::output("pacman", &["-Qq", p], 10).is_some_and(|o| o.trim() == p.as_str()));
    let web = l.url.as_deref().is_none_or(crate::plan::webapp_installed);
    (!l.packages.is_empty() || l.url.is_some()) && pkgs && web
}

/// The second root step: the late removals whose replacement `installed` says is there now (a
/// snapshot first when the run had no root job of its own). The others stay, each with a note.
pub fn late_job(w: &Work, installed: impl Fn(&LateRemoval) -> bool) -> (Option<Job>, Vec<crate::l10n::Text>) {
    let mut ready: Vec<String> = vec![];
    let mut notes = vec![];
    for l in &w.late {
        if installed(l) {
            if !ready.contains(&l.package) {
                ready.push(l.package.clone());
            }
        } else {
            notes.push(t!("kept_not_installed", "{} stays installed: {} was not installed", l.package.as_str(), crate::l10n::Arg::data("app", &l.app, "name", &l.name)));
        }
    }
    if ready.is_empty() {
        return (None, notes);
    }
    let mut ops = vec![];
    if w.job.ops.is_empty() {
        ops.push(RootOp::Snapshot { description: "andalus: before removing replaced apps".into() });
    }
    ops.push(RootOp::Remove { packages: ready });
    (Some(Job { run: w.run.clone(), ops }), notes)
}

pub use crate::journal::{read as read_journal, Entry};
use crate::journal::{self, Standing};

/// How the helper is started: the installed copy through pkexec.
pub fn helper_available() -> bool {
    !journal::no_root() && Path::new(HELPER_PATH).exists() && Path::new("/usr/bin/pkexec").exists()
}

/// The password was not given: the helper did not run, and nothing was done.
pub const NOT_GIVEN: &str = "authentication was cancelled or refused";

/// Run the root job through pkexec; `on` gets every event. Journal entries are written here.
pub fn run_root(job: &Job, mut on: impl FnMut(&Event)) -> Result<(usize, usize)> {
    if job.ops.is_empty() {
        return Ok((0, 0));
    }
    if !helper_available() {
        return Err(format!("{HELPER_PATH} is not installed (install the andalus-center package)"));
    }
    let mut child = Command::new("/usr/bin/pkexec")
        .arg(HELPER_PATH)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("pkexec: {e}"))?;
    {
        let mut si = child.stdin.take().ok_or("no stdin")?;
        si.write_all(serde_json::to_string(job).map_err(|e| e.to_string())?.as_bytes()).map_err(|e| e.to_string())?;
    }
    let (mut ok, mut failed) = (0, 0);
    let mut finished = false;
    for line in BufReader::new(child.stdout.take().ok_or("no stdout")?).lines().map_while(std::result::Result::ok) {
        let Ok(ev) = serde_json::from_str::<Event>(&line) else { continue };
        // the helper has noted it already ([`journal::ROOT_DIR`]): a failure here loses nothing
        if let Some(e) = journal::entry_of(job, &ev) {
            let _ = journal::add(&e);
        }
        if let Event::Finished { ok: o, failed: f, .. } = &ev {
            (ok, failed, finished) = (*o, *f, true);
        }
        on(&ev);
    }
    journal::touched();
    let st = child.wait().map_err(|e| e.to_string())?;
    if !finished {
        return Err(match st.code() {
            Some(126) | Some(127) => NOT_GIVEN.into(),
            Some(3) => "the helper refused the job (see the message above)".into(),
            _ => format!("the helper stopped early ({st})"),
        });
    }
    Ok((ok, failed))
}

fn kargs(file: &str, groups: &[String], key: &str) -> Vec<String> {
    let mut a = vec!["--file".to_string(), file.to_string()];
    for g in groups {
        a.push("--group".into());
        a.push(g.clone());
    }
    a.push("--key".into());
    a.push(key.to_string());
    a
}

fn status_ok(prog: &str, args: &[String]) -> Result<()> {
    let st = Command::new(prog).args(args).stdin(Stdio::null()).status().map_err(|e| format!("{prog}: {e}"))?;
    if st.success() { Ok(()) } else { Err(format!("{prog} {} failed", args.join(" "))) }
}

/// `xdg-mime default <desktop> <mime>` in ~/.config/mimeapps.list (see [`crate::tweaks::xdg_mime_default`]).
fn set_default_app(desktop: &str, mime: &str) -> Result<()> {
    let st = crate::tweaks::xdg_mime_default(desktop, mime).stdin(Stdio::null()).status().map_err(|e| format!("xdg-mime: {e}"))?;
    if st.success() { Ok(()) } else { Err(format!("xdg-mime default {desktop} {mime} failed")) }
}

fn mimeapps() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| data::home().join(".config")).join("mimeapps.list")
}

/// The person's own list names an app for this type.
fn own_default(mime: &str) -> bool {
    std::fs::read_to_string(mimeapps()).is_ok_and(|t| crate::roles::mimeapps_unset(&t, mime).lines().count() < t.lines().count())
}

/// The values from before a run, read once before its first user step ([`capture_before`]).
static PRE_RUN: std::sync::Mutex<Option<(String, PreRun)>> = std::sync::Mutex::new(None);

/// (journal kind, journal key) → the value before the run
type PreRun = std::collections::HashMap<(String, String), Option<String>>;

/// Read the settings a run's user steps will change before any of them runs, so that the journal
/// holds the values from before the run even when an earlier step changes them first: the task of
/// "colours from the wallpaper" starts KDE Material You Colors, which at once writes its own colour
/// scheme (and Konsole colours, …) while the run goes on. Call it before the first
/// [`run_user_step`] of `run`.
pub fn capture_before(run: &str, steps: &[UserStep]) {
    use crate::settings as st;
    let mut m = std::collections::HashMap::new();
    for s in steps {
        match &s.action {
            Action::Kconfig { file, group, key, .. } | Action::KconfigUnset { file, group, key } => {
                let groups = group.list();
                let jkey = journal::kconfig_key(file, &groups, key);
                m.entry((INHERITED.to_string(), jkey.clone())).or_insert_with(|| st::kinherited(file, &groups, key).then(String::new));
                m.entry(("kconfig".to_string(), jkey)).or_insert_with(|| crate::settings::kread_groups(file, &groups, key));
            }
            Action::Gsettings { schema, key, .. } => {
                m.entry(("gsettings".to_string(), format!("{schema}|{key}"))).or_insert_with(|| st::gsettings_get(schema, key));
            }
            Action::Keyfile { path, section, key, .. } => {
                if let Some(text) = st::user_path(path).and_then(|t| std::fs::read_to_string(t).ok()) {
                    m.entry(("keyfile".to_string(), format!("{path}|{section}|{key}"))).or_insert_with(|| st::keyfile_get(&text, section, key));
                }
            }
            Action::Theme { kind, .. } => {
                if let Some((f, g, k, _)) = st::theme_kind(kind) {
                    m.entry((INHERITED.to_string(), kind.clone())).or_insert_with(|| st::kinherited(f, &[g.to_string()], k).then(String::new));
                    m.entry(("theme".to_string(), kind.clone())).or_insert_with(|| theme_before(kind, st::kread_opt(f, g, k)));
                }
            }
            _ => {}
        }
    }
    if let Ok(mut p) = PRE_RUN.lock() {
        *p = Some((run.to_string(), m));
    }
}

/// Let the tasks of a run that can go back remember the desktop as it is now (`--record`), before
/// anything of the run happens: the packages, the look and the other tasks change it too. Call it
/// before the root part. A task that cannot keep a record says so itself when it runs.
pub fn record_before(run: &str, steps: &[UserStep]) {
    let mut seen = std::collections::HashSet::new();
    for s in steps {
        if let Action::Task { script } = &s.action {
            if seen.insert(script.clone()) && crate::tweaks::task_can_undo(script) && crate::tweaks::task_records(script) {
                let _ = task_command(run, script).arg("--record").stdout(Stdio::null()).stderr(Stdio::null()).status();
            }
        }
    }
}

/// A task's command, with what it needs to know from the engine.
fn task_command(run: &str, script: &str) -> Command {
    let mut c = Command::new("bash");
    let (undos, undone) = undo_records();
    // (a run in effect that has no record of the task is one of an older Andalus: the state from
    // before it is not what is there now)
    let first = !in_effect_elsewhere(&read_journal(), &undos, &undone, run, script) && !crate::tweaks::task_marker(script).exists();
    c.arg(data::dir().join("tasks").join(script)).env("ANDALUS_FILES", data::files_root()).env("ANDALUS_DATA", data::dir()).env("ANDALUS_TASK_FIRST", if first { "1" } else { "0" }).stdin(Stdio::null());
    c
}

/// What the undone tasks had to say (what stays, and where a copy is), for [`notify_after_undo`].
static SAID: std::sync::Mutex<Vec<crate::l10n::Text>> = std::sync::Mutex::new(vec![]);

/// A line `@andalus <key>\t<args>` of a task's `--undo` (`tell` in lib/common.sh).
fn task_said(line: &str) -> Option<crate::l10n::Text> {
    let f: Vec<&str> = line.strip_prefix("@andalus ")?.split('\t').collect();
    let a = |i: usize| f.get(i).copied().unwrap_or("").to_string();
    Some(match f[0] {
        "undo_changed" => t!("undo_changed", "{} was changed since, so it stays as it is now", a(1)),
        "undo_kept_copy" => t!("undo_kept_copy", "{} is as before again; the version of now is kept in {}", a(1), a(2)),
        "undo_next_login" => t!("undo_next_login", "{} ends when you log out", a(1)),
        "undo_no_record" => t!("undo_no_record", "{}: an older Andalus set this up and kept no record, so its files stay (what it replaced is in ~/Backups)", task_name(&a(1))),
        "undo_panel_copy" => t!("undo_panel_copy", "Plasma's panel is back from the copy in {}", a(1)),
        "undo_panel_standard" => t!("undo_panel_standard", "KDE's standard panel is back: an older Andalus removed yours and there is no record of it"),
        "undo_panel_own" => t!("undo_panel_own", "Plasma has a panel you made since: it stays, and the earlier one was not added beside it"),
        "undo_shortcuts_standard" => t!("undo_shortcuts_standard", "the shortcuts have KDE's standard keys: an older Andalus set them and kept no record of yours"),
        _ => return None,
    })
}

/// "noctalia" or "noctalia.sh" as people know it (data/tasks/tasks.toml).
fn task_name(script: &str) -> crate::l10n::Arg {
    let id = script.strip_suffix(".sh").unwrap_or(script);
    match crate::tweaks::task_info(id) {
        Some(t) => crate::l10n::Arg::data("task", id, "name", &t.name),
        None => crate::l10n::Arg::from(id.to_string()),
    }
}

/// In [`PRE_RUN`], beside the values: Some = the value was the system's ([`journal::note_inherited`]).
const INHERITED: &str = "inherited";

fn inherited(run: &str, jkey: &str, file: &str, groups: &[String], key: &str) -> bool {
    pre_run(run, INHERITED, jkey, crate::settings::kinherited(file, groups, key).then(String::new)).is_some()
}

/// Journal `e`; `system`: its value from before was the system's, not the person's own.
fn note(e: Entry, system: bool) -> Result<()> {
    if system && e.before.is_some() {
        journal::note_inherited(&e)?;
    }
    journal::add(&e)
}

/// What to journal as "before": the value read by [`capture_before`] for this run, else `live`.
fn pre_run(run: &str, kind: &str, key: &str, live: Option<String>) -> Option<String> {
    let p = PRE_RUN.lock().ok();
    match p.as_ref().and_then(|p| p.as_ref()).filter(|(r, _)| r == run).and_then(|(_, m)| m.get(&(kind.to_string(), key.to_string()))) {
        Some(v) => v.clone(),
        None => live,
    }
}

/// A theme's journal value: a cursor records its size too ("name|size"), undo puts both back.
pub(crate) fn theme_before(kind: &str, old: Option<String>) -> Option<String> {
    if kind == "cursor" { old.map(|n| format!("{n}|{}", crate::settings::cursor_size_now().unwrap_or(24))) } else { old }
}

/// Apply one user-side action, journalling what it replaces and what it left.
pub fn run_user_step(run: &str, s: &UserStep) -> Result<()> {
    journal::touched();
    let r = match stand_in(run, s) {
        Some(instead) => instead,
        None => user_step(run, s),
    };
    journal::note_written(run, &journal::touched());
    r
}

/// The look options of a run that have a part missing: (run, option) → already dealt with.
static INSTEAD: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(vec![]);

/// A look option whose program or theme is not on this PC (its AUR build failed or was stopped) is
/// not written: the names of themes that are not there leave a half changed, ugly desktop. The
/// first option that can stand in for it is applied, once, and the step's error says so; the
/// other steps of the option have nothing to do. None: nothing is missing.
fn stand_in(run: &str, s: &UserStep) -> Option<Result<()>> {
    let done = |l: &Vec<(String, String)>| l.iter().any(|(r, t)| r == run && *t == s.tweak);
    if INSTEAD.lock().is_ok_and(|l| done(&l)) {
        return Some(Ok(()));
    }
    // (options without parts are most of them: known without reading the data again)
    let all = if s.tweak.starts_with("look-") { crate::tweaks::load().ok()? } else { return None };
    let t = all.iter().find(|t| t.id == s.tweak)?;
    let part = t.missing_part()?.to_string();
    if let Ok(mut l) = INSTEAD.lock() {
        l.push((run.to_string(), s.tweak.clone()));
    }
    let lang = crate::l10n::session_lang();
    let what = part.split_once(':').map_or(part.as_str(), |p| p.1).to_string();
    let name = crate::l10n::Arg::data("tweak", &t.id, "name", &t.name);
    let Some(fb) = t.fallback.iter().filter_map(|id| all.iter().find(|x| x.id == *id)).find(|x| x.missing_part().is_none()) else {
        return Some(Err(t!("part_missing", "{}: {} is not installed, so this part of the look stays as it was", name, what).render(lang)));
    };
    let mut errors = vec![];
    for a in fb.actions.iter().filter(|a| !a.needs_root()) {
        if let Err(e) = user_step(run, &UserStep { tweak: fb.id.clone(), action: a.clone(), notify: vec![] }) {
            errors.push(e);
        }
    }
    let mut say = t!("part_instead", "{}: {} is not installed, so {} was used instead", name, what, crate::l10n::Arg::data("tweak", &fb.id, "name", &fb.name)).render(lang);
    if !errors.is_empty() {
        say = format!("{say} ({})", errors.join("; "));
    }
    Some(Err(say))
}

/// This step was left out: a part of its option is missing (its first step said so).
pub fn left_out(run: &str, s: &UserStep) -> bool {
    INSTEAD.lock().is_ok_and(|l| l.iter().any(|(r, t)| r == run && *t == s.tweak))
}

/// After the last user step of a run ([`notify_after`] included): what the run left, now that the
/// session has settled. Undo compares with it.
pub fn settle(run: &str) {
    journal::settle(run);
}

fn user_step(run: &str, s: &UserStep) -> Result<()> {
    if let Some(action) = s.action.by_colours(None) {
        return user_step(run, &UserStep { action, ..s.clone() });
    }
    match &s.action {
        Action::Kconfig { file, group, key, value } => {
            let groups = group.list();
            let a = kargs(file, &groups, key);
            let ar: Vec<&str> = a.iter().map(String::as_str).collect();
            // kreadconfig6 prints "" for unset keys; tell them apart with a default sentinel
            let mut probe = ar.clone();
            probe.extend(["--default", "\u{1}unset"]);
            let before = crate::kconfig::kreadconfig6(&probe).map(|v| v.trim_end_matches('\n').to_string());
            let before = match before {
                Some(v) if v == "\u{1}unset" => None,
                other => other,
            };
            if before.as_deref().is_some_and(|b| crate::tweaks::stays(file, key, value, b.trim())) {
                return Ok(());
            }
            let jkey = journal::kconfig_key(file, &groups, key);
            let before = pre_run(run, "kconfig", &jkey, before);
            let system = inherited(run, &jkey, file, &groups, key);
            note(Entry::new(run, "kconfig", jkey, before), system)?;
            let mut w = a.clone();
            w.extend(crate::settings::kvalue(value));
            status_ok("kwriteconfig6", &w)
        }
        Action::KeyboardLayout { add } => {
            let (list, variants, _) = crate::settings::keyboard_now();
            let (list, variants) = crate::settings::layouts_with(&list, &variants, add).unwrap_or((list, variants));
            for (key, value) in [("LayoutList", list), ("VariantList", variants), ("Use", "true".to_string())] {
                if crate::settings::kread_opt("kxkbrc", "Layout", key).unwrap_or_default() != value {
                    let k = Action::Kconfig { file: "kxkbrc".into(), group: crate::tweaks::OneOrMany::One("Layout".into()), key: key.into(), value };
                    user_step(run, &UserStep { tweak: s.tweak.clone(), action: k, notify: vec![] })?;
                }
            }
            Ok(())
        }
        Action::Service { unit, state, user: true } => {
            let now = crate::tweaks::UnitNow::read(unit, true).ok_or("systemctl --user does not answer")?;
            journal::add(&Entry { active: Some(now.running()), ..Entry::new(run, "user_service", unit.clone(), Some(now.enabled.clone())) })?;
            if now.active == "failed" {
                let _ = status_ok("systemctl", &["--user".into(), "reset-failed".into(), unit.clone()]);
            }
            let verb = match state {
                UnitState::Enabled => "enable",
                UnitState::Disabled => "disable",
                UnitState::Masked => "mask",
            };
            status_ok("systemctl", &["--user".into(), verb.into(), "--now".into(), unit.clone()])
        }
        Action::File { path, source, .. } => {
            let bytes = std::fs::read(crate::tweaks::source_path(source)).map_err(|e| format!("{source}: {e}"))?;
            write_user_file(run, path, &bytes)
        }
        Action::DefaultApp { desktop, mime } => {
            let before = crate::tweaks::xdg_mime_query(mime).filter(|v| !v.is_empty());
            note(Entry::new(run, "default_app", mime.clone(), before), !own_default(mime))?;
            set_default_app(desktop, mime)
        }
        Action::RoleDefault { role, app, desktop, packages, flatpak } => {
            let files = crate::roles::app_desktops(role, desktop, packages, flatpak);
            if files.is_empty() {
                return Err(format!("{app}: no .desktop file found for the {} role (is it installed?)", role.name.to_lowercase()));
            }
            let mut errors = vec![];
            let map = crate::roles::mime_map(role, &files);
            // each type once, journalled with the default it had (undo puts it back, or unsets it)
            for (m, d) in &map {
                let before = crate::tweaks::xdg_mime_query(m).filter(|v| !v.is_empty());
                // (named in no list it only came first: another program that is installed later, or
                // one that asks in another way, may answer differently. So it is written down.)
                let own = own_default(m);
                if own && before.as_deref() == Some(d.as_str()) {
                    continue;
                }
                note(Entry::new(run, "default_app", m.clone(), before), !own)?;
                if let Err(e) = set_default_app(d, m) {
                    errors.push(e);
                }
            }
            let main = crate::roles::main_file(role, &files);
            let keys: Vec<(&str, String)> = match role.kde.as_str() {
                "browser" => vec![("BrowserApplication", main.id.clone())],
                "terminal" => vec![("TerminalApplication", main.terminal_command()), ("TerminalService", main.id.clone())],
                _ => vec![],
            };
            for (key, value) in keys {
                let k = Action::Kconfig { file: "kdeglobals".into(), group: crate::tweaks::OneOrMany::One("General".into()), key: key.into(), value };
                if let Err(e) = user_step(run, &UserStep { tweak: s.tweak.clone(), action: k, notify: vec![] }) {
                    errors.push(e);
                }
            }
            // KDE caches the associations
            if !map.is_empty() {
                let _ = Command::new("kbuildsycoca6").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
            }
            if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
        }
        Action::Task { script } => {
            if !crate::tweaks::valid_task(script) {
                return Err(format!("invalid task name {script:?}"));
            }
            let p = data::dir().join("tasks").join(script);
            let body = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            journal::add(&Entry::new(run, "task", script.clone(), None))?;
            // stdout goes through as before; stderr is passed on line by line and its last lines
            // kept for the error ("failed (exit status: 1)" alone says nothing)
            let mut child = task_command(run, script)
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("bash: {e}"))?;
            let mut last: std::collections::VecDeque<String> = std::collections::VecDeque::new();
            if let Some(err) = child.stderr.take() {
                use std::io::BufRead;
                for l in std::io::BufReader::new(err).lines().map_while(std::result::Result::ok) {
                    crate::say::err(format_args!("{l}\n"));
                    if !l.trim().is_empty() {
                        if last.len() == 4 {
                            last.pop_front();
                        }
                        last.push_back(l.trim().to_string());
                    }
                }
            }
            let st = child.wait().map_err(|e| format!("bash: {e}"))?;
            let tail = Vec::from(last).join(" · ");
            if st.code() == Some(BUSY_CODE) {
                return Err(format!("{BUSY}{tail}"));
            }
            if !st.success() {
                return Err(if tail.is_empty() { format!("{script} failed ({st})") } else { format!("{script} failed ({st}): {tail}") });
            }
            let m = crate::tweaks::task_marker(script);
            if let Some(d) = m.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            std::fs::write(&m, crate::tweaks::task_hash(&body)).map_err(|e| e.to_string())
        }
        Action::KconfigUnset { file, group, key } => {
            let groups = group.list();
            let live = crate::settings::kread_groups(file, &groups, key);
            if live.is_none() {
                return Ok(());
            }
            let jkey = journal::kconfig_key(file, &groups, key);
            let before = pre_run(run, "kconfig", &jkey, live);
            journal::add(&Entry::new(run, "kconfig", jkey, before))?;
            let mut a = kargs(file, &groups, key);
            a.push("--delete".into());
            status_ok("kwriteconfig6", &a)
        }
        Action::Gsettings { schema, key, value } => {
            let jkey = format!("{schema}|{key}");
            let before = pre_run(run, "gsettings", &jkey, crate::settings::gsettings_get(schema, key));
            journal::add(&Entry::new(run, "gsettings", jkey, before))?;
            crate::settings::gsettings_set(schema, key, value)
        }
        Action::Keyfile { path, section, key, value, sep, create } => {
            let target = crate::settings::user_path(path).ok_or_else(|| format!("refusing path {path}"))?;
            let text = match std::fs::read_to_string(&target) {
                Ok(t) => t,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && !create => return Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    // a new file: undo removes it again
                    journal::add(&Entry::new(run, "user_file", path.clone(), None))?;
                    if let Some(d) = target.parent() {
                        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                    }
                    String::new()
                }
                Err(e) => return Err(format!("{}: {e}", target.display())),
            };
            let jkey = format!("{path}|{section}|{key}");
            let before = pre_run(run, "keyfile", &jkey, crate::settings::keyfile_get(&text, section, key));
            journal::add(&Entry::new(run, "keyfile", jkey, before))?;
            write_atomic(&target, crate::settings::keyfile_set(&text, section, key, Some(value), sep).as_bytes())
        }
        Action::Template { path, source, vars } => {
            let body = crate::settings::render_source(source, vars)?;
            write_user_file(run, path, body.as_bytes())
        }
        Action::RemoveFile { path } => {
            let target = crate::settings::user_path(path).ok_or_else(|| format!("refusing path {path}"))?;
            remove_as(run, &target, path)
        }
        Action::Shell { set, value } => {
            // whole copies of the files Studio rewrites: Undo puts back the very same bytes as long
            // as nothing else changed them, else only the setting
            let files: &[&str] = match set.as_str() {
                "mode" => &[],
                "bar" => &[crate::shell::CONFIG],
                _ => &[crate::shell::CONFIG, crate::shell::SETTINGS],
            };
            for f in files {
                let target = data::expand(f);
                let there = target.exists();
                if there {
                    back_up(&target, &backup_path(run, f))?;
                }
                journal::add(&Entry::new(run, "user_file", *f, there.then(|| run.to_string())))?;
            }
            journal::add(&Entry::new(run, "shell", set.clone(), crate::shell::written(set)))?;
            crate::shell::set(set, Some(value))
        }
        Action::Font { role, family, size } => {
            use crate::settings as st;
            let (keys, gkey, def_family, def_size) = st::font_role(role).ok_or_else(|| format!("unknown font role {role}"))?;
            // its package could not be installed: the name alone would give any other font, and
            // terminals one that is not fixed-width
            if !family.is_empty() && crate::system::output("fc-list", &[&format!(":family={}", family.replace('-', "\\-")), "family"], 15).is_some_and(|o| o.trim().is_empty()) {
                return Err(t!("part_missing", "{}: {} is not installed, so this part of the look stays as it was", s.action.text(), family.as_str()).render(crate::l10n::session_lang()));
            }
            let mut errors = vec![];
            if crate::system::have("kreadconfig6") {
                for k in keys {
                    let before = st::kread_opt("kdeglobals", k.group, k.key);
                    let now = before.as_deref().and_then(st::qt_font);
                    if st::font_ok(now.clone(), family, *size, k.offset) {
                        continue;
                    }
                    let (f, sz) = st::font_target(now, family, *size, def_family, def_size, k.offset);
                    let system = st::kinherited("kdeglobals", &[k.group.to_string()], k.key);
                    note(Entry::new(run, "kconfig", format!("kdeglobals|{}|{}", k.group, k.key), before), system)?;
                    if let Err(e) = st::kwrite("kdeglobals", k.group, k.key, Some(&st::qt_font_string(&f, sz, k.weight))) {
                        errors.push(e);
                    }
                }
            }
            let schema = "org.gnome.desktop.interface";
            if crate::system::have("gsettings") && st::gsettings_has(schema, gkey) {
                let before = st::gsettings_get(schema, gkey);
                let now = before.as_deref().and_then(st::gtk_font);
                if !st::font_ok(now.clone(), family, *size, 0) {
                    let (f, sz) = st::font_target(now, family, *size, def_family, def_size, 0);
                    journal::add(&Entry::new(run, "gsettings", format!("{schema}|{gkey}"), before))?;
                    if let Err(e) = st::gsettings_set(schema, gkey, &st::gtk_font_string(&f, sz)) {
                        errors.push(e);
                    }
                }
            }
            if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
        }
        Action::Theme { kind, name, size } => {
            use crate::settings as st;
            let (f, g, k, _) = st::theme_kind(kind).ok_or_else(|| format!("unknown theme kind {kind}"))?;
            let old = st::kread_opt(f, g, k);
            let before = pre_run(run, "theme", kind, theme_before(kind, old.clone()));
            let system = inherited(run, kind, f, &[g.to_string()], k);
            note(Entry::new(run, "theme", kind.clone(), before), system)?;
            let name = if name.is_empty() { old.unwrap_or_else(|| "breeze_cursors".into()) } else { name.clone() };
            st::apply_theme(kind, Some(&name), (*size > 0).then_some(*size))
        }
        other => Err(format!("not a user action: {}", other.describe())),
    }
}

/// Write a file in one move, so that a crash leaves the old one or the new one and never half of
/// it. Its permissions stay; a symbolic link (dotfiles kept elsewhere) stays one.
pub(crate) fn write_atomic(target: &Path, body: &[u8]) -> Result<()> {
    let real = std::fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let name = real.file_name().ok_or("not a file")?.to_string_lossy().to_string();
    let tmp = real.with_file_name(format!(".{name}.andalus-{}", std::process::id()));
    let put = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(body)?;
        if let Ok(m) = std::fs::metadata(&real) {
            f.set_permissions(m.permissions())?;
        }
        f.sync_all()?;
        std::fs::rename(&tmp, &real)
    };
    put().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        err(&real, e)
    })
}

/// Where run `run` keeps the copy of the user file `key` ("~/.config/x") from before it.
pub fn backup_path(run: &str, key: &str) -> PathBuf {
    // never an absolute rest: joining one would name the file itself
    state::dir().join("backups").join(run).join(key.trim_start_matches("~/").trim_start_matches('/'))
}

/// Copy `from` to `to`, whole or not at all; a copy that is there already stays (the first one of
/// a run is the original).
fn back_up(from: &Path, to: &Path) -> Result<()> {
    if to.exists() {
        return Ok(());
    }
    let part = to.with_file_name(format!(".{}.part", to.file_name().unwrap_or_default().to_string_lossy()));
    let copy = || -> std::io::Result<()> {
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::copy(from, &part)?;
        std::fs::rename(&part, to)
    };
    copy().map_err(|e| format!("not changed, because {} could not be saved first: {e}", from.display()))
}

/// Take out a file of the person's, kept first and journalled under `key`.
fn remove_as(run: &str, target: &Path, key: &str) -> Result<()> {
    if !target.exists() {
        return Ok(());
    }
    back_up(target, &backup_path(run, key))?;
    journal::add(&Entry::new(run, "user_file", key, Some(run.to_string())))?;
    std::fs::remove_file(target).map_err(|e| format!("{}: {e}", target.display()))
}

/// [`Action::RemoveFile`] for one file by its whole path.
pub(crate) fn remove_user_file(run: &str, target: &Path) -> Result<()> {
    remove_as(run, target, &target.display().to_string())
}

/// A whole user file (`~/…`), backed up first (once per run) and journalled as `user_file`.
fn write_user_file(run: &str, path: &str, bytes: &[u8]) -> Result<()> {
    let target = data::expand(path);
    let existed = target.exists();
    if existed {
        back_up(&target, &backup_path(run, path))?;
    }
    journal::add(&Entry::new(run, "user_file", path, existed.then(|| run.to_string())))?;
    if let Some(d) = target.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    write_atomic(&target, bytes)
}

/// The session notifications the user steps of a run imply (their keys and files, plus the
/// tweaks' own `notify`), for [`notify_after`].
pub fn notify_kinds(steps: &[UserStep]) -> std::collections::BTreeSet<String> {
    use crate::settings as st;
    let mut k = std::collections::BTreeSet::new();
    for s in steps {
        k.extend(s.notify.iter().cloned());
        if let Action::Kconfig { file, group, key, .. } | Action::KconfigUnset { file, group, key } = &s.action {
            k.extend(st::notify_for_kconfig(file, &journal::group_text(&group.list()), key));
        }
        let v: Vec<&str> = match &s.action {
            Action::Template { path, .. } | Action::File { path, .. } | Action::Keyfile { path, .. } => st::notify_for_path(path),
            Action::Font { .. } => vec!["font-changed", "kwin"],
            _ => vec![],
        };
        k.extend(v.into_iter().map(str::to_string));
    }
    // klassy-icons.sh generated the icon themes after the keys were set. Once more at the end would
    // empty their folders again, with the Andalus icons the step after it put there.
    if steps.iter().any(|s| matches!(&s.action, Action::Task { script, .. } if script.starts_with("klassy-icons"))) {
        k.remove("klassy");
    }
    k
}

/// Tell the running session about the changes of these steps, once per kind (KWin reconfigure,
/// font cache, Klassy icons, …). Call it after every user step of a run; the failures (a missing
/// tool or session is not one). `root`: the settings the run's root part changed
/// ([`Work::op_tweak`]): the login screen is a part of the look too.
pub fn notify_after(run: &str, steps: &[UserStep], root: &[Option<String>]) -> Vec<String> {
    let mut said = crate::settings::notify_all(&notify_kinds(steps));
    once_more(run, steps);
    said.extend(look_check(run, steps, root));
    said
}

/// KDE keeps GTK's settings.ini itself and writes the whole file again, from what it read earlier,
/// when the colours, fonts or icons change: a line this run wrote in that moment is gone (seen in the
/// VM: the GTK 4 theme stayed dark). What a look step set and is not there now is set once more.
fn once_more(run: &str, steps: &[UserStep]) {
    let mut sys = None;
    for s in steps.iter().filter(|s| s.tweak.starts_with("look-") && matches!(s.action, Action::Keyfile { .. }) && !left_out(run, s)) {
        let sys = sys.get_or_insert_with(crate::system::System::default);
        if matches!(s.action.check(sys), crate::tweaks::Check::Needed(_)) {
            let _ = user_step(run, s);
        }
    }
}

/// What [`look_check`] found in this program's last run: the run, how many options it looked at,
/// and the ones that are not in effect.
type Checked = (String, usize, Vec<crate::look::Unmet>);
static CHECKED: std::sync::Mutex<Option<Checked>> = std::sync::Mutex::new(None);

/// How the look options of a run turned out when they were looked at again (None: the run had none,
/// or it was another program's).
pub fn look_checked(run: &str) -> Option<(usize, Vec<crate::look::Unmet>)> {
    CHECKED.lock().ok()?.as_ref().filter(|c| c.0 == run).map(|c| (c.1, c.2.clone()))
}

/// Look at every look option of a run again, as the desktop has it now: what did not take effect,
/// and why. The Look page shows the same ([`crate::look::last_set`]). What a stand-in replaced has
/// been said by its step.
fn look_check(run: &str, steps: &[UserStep], root: &[Option<String>]) -> Vec<String> {
    let mut ids: Vec<String> = vec![];
    for t in steps.iter().map(|s| &s.tweak).chain(root.iter().flatten()).filter(|t| t.starts_with("look-")) {
        if !ids.contains(t) {
            ids.push(t.clone());
        }
    }
    if ids.is_empty() {
        return vec![];
    }
    let (Ok(look), Ok(tweaks)) = (crate::look::load(), crate::tweaks::load()) else { return vec![] };
    crate::look::note_set(run, &ids);
    let told: Vec<String> = INSTEAD.lock().map(|l| l.iter().filter(|(r, _)| r == run).map(|(_, t)| t.clone()).collect()).unwrap_or_default();
    let lang = crate::l10n::session_lang();
    let bad = look.unmet(&ids, &tweaks, &crate::system::System::probe());
    if let Ok(mut c) = CHECKED.lock() {
        *c = Some((run.to_string(), ids.len(), bad.clone()));
    }
    let mut v: Vec<String> = bad.into_iter().filter(|u| !told.contains(&u.id)).map(|u| t!("look_unmet", "not in effect: {}: {}", u.name, u.why).render(lang)).collect();
    if v.is_empty() && told.is_empty() {
        v.push(t!("look_all_met", "every part of the look is in effect ({})", ids.len()).render(lang));
    }
    v
}

fn no_klassy_icons() -> bool {
    let data = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".local/share")));
    data.is_some_and(|d| ["klassy", "klassy-dark"].iter().all(|t| !d.join("icons").join(t).exists()))
}

/// The same after an undo, from the journal entries it put back.
pub fn notify_after_undo(entries: &[Entry]) -> Vec<String> {
    use crate::settings as st;
    let mut k = std::collections::BTreeSet::new();
    for e in entries {
        let v: Vec<&str> = match e.kind.as_str() {
            "kconfig" => {
                let f: Vec<&str> = e.key.splitn(3, '|').collect();
                if f.len() == 3 {
                    k.extend(st::notify_for_kconfig(f[0], f[1], f[2]));
                    if f[0] == "kdeglobals" && f[2].to_lowercase().contains("font") || f[2] == "fixed" {
                        k.insert("font-changed".to_string());
                    }
                }
                vec![]
            }
            "user_file" | "keyfile" => st::notify_for_path(e.key.split('|').next().unwrap_or("")),
            // the colours from before were not the wallpaper's: KDE Material You Colors (started by
            // the run) would put its own scheme back over them
            "theme" if e.key == "colors" && !e.before.as_deref().is_some_and(|b| b.starts_with("MaterialYou")) => vec!["material-you-stop"],
            // (and they were: choosing fixed colours had stopped it)
            "theme" if e.key == "colors" => vec!["material-you-start"],
            _ => vec![],
        };
        k.extend(v.into_iter().map(str::to_string));
    }
    // (klassy-icons.sh took the icon themes away that it had made: they are not made once more)
    if entries.iter().any(|e| e.kind == "task" && e.key.starts_with("klassy-icons")) && no_klassy_icons() {
        k.remove("klassy");
    }
    let mut said = st::notify_all(&k);
    let lang = crate::l10n::session_lang();
    said.extend(SAID.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default().iter().map(|t| t.render(lang)));
    said
}

/// A Brave web-app launcher in ~/.local/share/applications.
/// A task's exit code for "an app must be closed first" (EX_TEMPFAIL): the caller may ask and retry.
pub const BUSY_CODE: i32 = 75;
/// The start of `run_user_step`'s error for such a task; the task's message follows.
pub const BUSY: &str = "busy: ";

/// The window class Brave gives `--app=<url>` windows (`brave-<host>__<path>-Default`), so the
/// taskbar ties the window to its launcher; None for URLs with a path.
fn brave_app_class(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    path.is_empty().then(|| format!("brave-{host}__-Default"))
}

pub fn install_webapp(run: &str, id: &str, name: &str, url: &str, icon: Option<&str>) -> Result<PathBuf> {
    if !url.starts_with("https://") || url.contains(char::is_whitespace) || url.contains(['"', '\'', '`', '$', '\\', '%']) {
        return Err(format!("refusing web app URL {url:?}"));
    }
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') || name.chars().any(char::is_control) {
        return Err(format!("refusing web app id/name {id:?}"));
    }
    let p = data::home().join(format!(".local/share/applications/andalus-webapp-{id}.desktop"));
    // the app's own icon (the generic web-browser one is Edge's logo in some icon themes)
    let icon = icon.filter(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))).unwrap_or("web-browser");
    let class = brave_app_class(url).unwrap_or_else(|| format!("andalus-webapp-{id}"));
    let body = format!("[Desktop Entry]\nType=Application\nName={name}\nComment=Web app ({url})\nExec=brave --app={url}\nIcon={icon}\nCategories=Network;\nStartupWMClass={class}\n");
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    journal::add(&Entry::new(run, "user_file", p.display().to_string(), None))?;
    write_atomic(&p, body.as_bytes())?;
    journal::note_written(run, &journal::touched());
    Ok(p)
}

/// The runs that have journal entries, newest first.
pub fn runs() -> Vec<String> {
    let mut v: Vec<String> = read_journal().into_iter().map(|e| e.run).collect();
    v.sort();
    v.dedup();
    v.reverse();
    v
}

/// What undoing `run` means: a root job and user steps (in reverse order of the changes).
pub struct Undo {
    pub job: Job,
    pub user: Vec<Entry>,
    pub not_undone: Vec<crate::l10n::Text>,
    /// those of [`Undo::not_undone`] that were changed since (`undo_changed`): to name them
    pub changed: Vec<Entry>,
}

/// A run's journal entries, one per changed thing: the first holds the state from before the run
/// (a second change of the same key in that run would only put back the run's own first change).
pub(crate) fn run_entries(journal: Vec<Entry>, run: &str) -> Vec<Entry> {
    let mut once = std::collections::HashSet::new();
    journal.into_iter().filter(|e| e.run == run && once.insert((e.kind.clone(), e.key.clone()))).collect()
}

/// Note that `undo_run` undid `run` (`runs/*-undo.json`): the root steps of an undo are journalled
/// under their own run id, and a page that offers "Undo" for the newest change of a setting must
/// neither offer to undo an undo nor a run already undone ([`undo_records`]).
pub fn record_undo(run: &str, undo_run: &str, failures: usize) {
    let _ = state::record_run("undo", &serde_json::json!({ "run": undo_run, "undo_of": run, "failures": failures }));
}

/// (the run ids of undos, the runs they undid without a failure) from `runs/*-undo.json`.
pub fn undo_records() -> (std::collections::BTreeSet<String>, std::collections::BTreeSet<String>) {
    let (mut undos, mut undone) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    let Ok(rd) = std::fs::read_dir(state::dir().join("runs")) else { return (undos, undone) };
    for e in rd.flatten() {
        if !e.file_name().to_string_lossy().ends_with("-undo.json") {
            continue;
        }
        let Some(v) = std::fs::read(e.path()).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
        if let Some(r) = v.get("run").and_then(|r| r.as_str()) {
            undos.insert(r.to_string());
        }
        // a failed (or cancelled) undo leaves the run in effect
        let ok = v.get("failures").and_then(|f| f.as_u64()) == Some(0);
        if let (Some(r), true) = (v.get("undo_of").and_then(|r| r.as_str()), ok) {
            undone.insert(r.to_string());
        }
    }
    (undos, undone)
}

/// A changed thing in a few words, for the undo notes.
fn thing(e: &Entry) -> String {
    match e.kind.as_str() {
        "power_profile" => "power profile".into(),
        "plymouth" => "boot splash".into(),
        crate::hosts::KIND => crate::hosts::FILE.into(),
        // "set|names"
        "screens" => e.key.split('|').nth(1).unwrap_or(&e.key).to_string(),
        crate::startup::FILE | crate::startup::UNIT => crate::startup::short_name(&e.key).to_string(),
        // "file|group|key": the key says most
        "kconfig" | "keyfile" | "gsettings" => {
            let f: Vec<&str> = e.key.split('|').collect();
            format!("{} ({})", f.last().unwrap_or(&""), f.first().unwrap_or(&""))
        }
        _ => e.key.clone(),
    }
}

/// Another run that was not undone ran this task as well.
fn in_effect_elsewhere(journal: &[Entry], undos: &std::collections::BTreeSet<String>, undone: &std::collections::BTreeSet<String>, run: &str, task: &str) -> bool {
    journal.iter().any(|e| e.kind == "task" && e.key == task && e.run != run && !undos.contains(&e.run) && !undone.contains(&e.run))
}

/// The tasks that make the Andalus desktop: the ones of the setting "andalus-desktop".
fn desktop_tasks() -> Vec<String> {
    let all = crate::tweaks::load().unwrap_or_default();
    let t = all.iter().find(|t| t.id == "andalus-desktop");
    t.into_iter().flat_map(|t| &t.actions).filter_map(|a| if let Action::Task { script } = a { Some(script.clone()) } else { None }).collect()
}

/// The runs in effect that set up the Andalus desktop or a part of it, the newest first: undone in
/// this order, the desktop from before the first of them is back.
pub fn desktop_runs() -> Vec<String> {
    let (undos, undone) = undo_records();
    let tasks = desktop_tasks();
    let mut v: Vec<String> = read_journal().into_iter().filter(|e| e.kind == "task" && tasks.contains(&e.key) && !undos.contains(&e.run) && !undone.contains(&e.run)).map(|e| e.run).collect();
    v.sort();
    v.dedup();
    v.reverse();
    v
}

/// The desktop's tasks that ran here without a history, as steps for [`undo_user`], the last first.
pub fn desktop_by_hand() -> Vec<Entry> {
    let here = |t: &String| crate::tweaks::task_can_undo(t) && (crate::tweaks::task_marker(t).exists() || state::dir().join("undo").join(t.trim_end_matches(".sh")).join("record.json").exists());
    desktop_tasks().into_iter().filter(here).rev().map(|t| Entry::new("by-hand", "task", t, None)).collect()
}

/// The packages these runs installed and that are still here.
pub fn packages_of(runs: &[String]) -> Vec<String> {
    let s = crate::system::System::probe();
    let mut v: Vec<String> = read_journal().iter().filter(|e| e.kind == "packages" && runs.contains(&e.run)).flat_map(|e| e.key.split_whitespace().map(str::to_string).collect::<Vec<_>>()).filter(|p| s.packages.contains_key(p)).collect();
    v.sort();
    v.dedup();
    v
}

pub fn plan_undo(run: &str) -> Undo {
    // (what was taken back alone is not this run's any more)
    let gone = crate::part::undone_places(run);
    let entries = run_entries(read_journal(), run).into_iter().filter(|e| !gone.contains(&crate::part::place_of(e))).collect();
    plan_undo_of(run, entries)
}

/// [`plan_undo`] of these entries of `run`.
pub(crate) fn plan_undo_of(run: &str, entries: Vec<Entry>) -> Undo {
    let journal = read_journal();
    let (undos, undone) = undo_records();
    let mut ops = vec![];
    let mut user = vec![];
    let mut not = vec![];
    let mut changed = vec![];
    let left = journal::left(run);
    for e in entries.iter().rev() {
        match journal::standing(e, &left) {
            // as before the run already (undone by hand, or by an undo that stopped half-way)
            Standing::Back => continue,
            // the person's own later choice, or a later run's: undoing this run must not take it away
            Standing::Changed => {
                not.push(match (e.kind.as_str(), &e.before) {
                    ("user_file", Some(_)) => t!("undo_changed_file", "{} was changed since, so it stays as it is now (the copy from before: {})", &e.key, backup_path(run, &e.key).display().to_string()),
                    _ => {
                        changed.push(e.clone());
                        t!("undo_changed", "{} was changed since, so it stays as it is now", thing(e))
                    }
                });
                continue;
            }
            Standing::Ours | Standing::Unknown => {}
        }
        let way = journal::origins(e, &journal, &undos, &undone);
        let e = &way[way.len() - 1];
        match e.kind.as_str() {
            "service" => ops.push(RootOp::RestoreService { unit: e.key.clone(), before: e.before.clone().unwrap_or_default(), active: e.active }),
            // (the helper compares each step with what that run wrote)
            "file" => ops.extend(way.iter().map(|e| RootOp::RestoreFile { run: e.run.clone(), path: e.key.clone(), existed: e.before.is_some() })),
            "power_profile" => {
                if let Some(p) = e.before.as_ref().filter(|p| !p.is_empty()) {
                    ops.push(RootOp::PowerProfile { profile: p.clone() });
                }
            }
            "ufw" => {
                let f: Vec<&str> = e.key.split('|').collect();
                if f.len() == 3 {
                    ops.push(RootOp::UfwDelete { ports: f[0].into(), proto: f[1].into(), from: f[2].into() });
                }
            }
            "packages" => not.push(t!("undo_packages", "installed packages stay (remove them with pacman if wanted): {}", &e.key)),
            "removed" => not.push(t!("undo_removed", "removed packages are not reinstalled automatically: sudo pacman -S {}", &e.key)),
            "removed_flatpak" => not.push(t!("undo_removed_flatpak", "removed Flatpak apps are not brought back automatically (what they kept is still there): flatpak install flathub {}", &e.key)),
            "drivers" => {
                let p = if e.key.is_empty() { "<profile>".to_string() } else { e.key.replace(' ', ", ") };
                not.push(t!("undo_drivers", "driver profiles stay installed ({}); remove one with: sudo chwd -r <profile>", p))
            }
            // the firewall was off before this run: switch it off again
            "ufw_state" => {
                if e.before.as_deref() == Some("disabled") {
                    ops.push(RootOp::UfwDisable);
                }
            }
            // (the helper takes out our two words, not the whole line)
            crate::hosts::KIND => ops.push(RootOp::PrinterNamesBack),
            "group" => not.push(t!("undo_group", "group membership stays: {}", &e.key)),
            // the boot splash theme from before (the boot image is rebuilt again)
            "plymouth" => {
                if let Some(t) = e.before.as_ref().filter(|t| !t.is_empty()) {
                    ops.push(RootOp::PlymouthTheme { theme: t.clone() });
                }
            }
            // a task that can put its changes back (`TASK_CAN_UNDO=1`, `--undo`) is undone like a
            // user setting; the others keep their backups
            // Its "before" is the one from before the first run that ran it: while another run in
            // effect ran it too, that run's look needs it, and the last one undone puts it back.
            "task" if crate::tweaks::task_can_undo(&e.key) => {
                if in_effect_elsewhere(&journal, &undos, &undone, run, &e.key) {
                    not.push(t!("undo_task_shared", "desktop task {}: another change in effect uses it too, so it goes back when that one is undone", task_name(&e.key)));
                } else {
                    user.push(e.clone());
                }
            }
            "task" => not.push(match crate::tweaks::task_info(e.key.strip_suffix(".sh").unwrap_or(&e.key)) {
                Some(t) if !t.no_undo.is_empty() => t!("undo_task_why", "{}: {}", task_name(&e.key), crate::l10n::Arg::data("task", &t.id, "no_undo", &t.no_undo)),
                _ => t!("undo_task", "desktop task {} is not undone automatically (what it replaced is kept in ~/Backups)", &e.key),
            }),
            _ => user.push(e.clone()),
        }
    }
    let new_run = new_run_id();
    if !ops.is_empty() {
        ops.insert(0, RootOp::Snapshot { description: format!("andalus: before undo of {run}") });
    }
    Undo { job: Job { run: new_run, ops }, user, not_undone: not, changed }
}

/// Undo one user-side journal entry.
pub fn undo_user(run: &str, e: &Entry) -> Result<()> {
    let inherited = matches!(e.kind.as_str(), "kconfig" | "theme" | "default_app") && journal::was_inherited(&e.run, e);
    match e.kind.as_str() {
        "kconfig" => {
            let f: Vec<&str> = e.key.splitn(3, '|').collect();
            if f.len() != 3 {
                return Err("bad journal entry".into());
            }
            let groups = journal::groups_of(f[1]);
            if inherited {
                return crate::settings::kforget(f[0], &groups, f[2]);
            }
            let mut a = kargs(f[0], &groups, f[2]);
            match &e.before {
                Some(v) => a.extend(crate::settings::kvalue(v)),
                None => a.push("--delete".into()),
            }
            status_ok("kwriteconfig6", &a)
        }
        "user_service" => {
            let now = crate::tweaks::UnitNow::read(&e.key, true).ok_or("systemctl --user does not answer")?;
            for verb in journal::restore_unit(e.before.as_deref().unwrap_or(""), e.active, &now) {
                status_ok("systemctl", &["--user".into(), verb.into(), e.key.clone()])?;
            }
            Ok(())
        }
        "user_file" => {
            let target = data::expand(&e.key);
            // what is there now is kept aside too: an old run does not know who wrote it
            if target.exists() {
                back_up(&target, &backup_path(&format!("before-undo-{run}-{}", new_run_id()), &e.key))?;
            }
            match &e.before {
                Some(r) => {
                    let bk = backup_path(r, &e.key);
                    let bytes = std::fs::read(&bk).map_err(|er| format!("{}: {er}", bk.display()))?;
                    let gone = !target.exists();
                    if let Some(d) = target.parent() {
                        std::fs::create_dir_all(d).map_err(|er| er.to_string())?;
                    }
                    write_atomic(&target, &bytes)?;
                    if let (true, Ok(m)) = (gone, std::fs::metadata(&bk)) {
                        let _ = std::fs::set_permissions(&target, m.permissions());
                    }
                    Ok(())
                }
                None => std::fs::remove_file(&target).or_else(|er| if er.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(er) }).map_err(|er| er.to_string()),
            }
        }
        "default_app" => match e.before.as_ref().filter(|_| !inherited) {
            Some(d) => set_default_app(d, &e.key),
            // there was none: take ours out of ~/.config/mimeapps.list again
            None => {
                let f = mimeapps();
                match std::fs::read_to_string(&f) {
                    Ok(t) => write_atomic(&f, crate::roles::mimeapps_unset(&t, &e.key).as_bytes()),
                    Err(_) => Ok(()),
                }
            }
        },
        "gsettings" => {
            let (schema, key) = e.key.split_once('|').ok_or("bad journal entry")?;
            match &e.before {
                Some(v) => crate::settings::gsettings_set(schema, key, v),
                None => status_ok("gsettings", &["reset".into(), schema.into(), key.into()]),
            }
        }
        "keyfile" => {
            let f: Vec<&str> = e.key.splitn(3, '|').collect();
            if f.len() != 3 {
                return Err("bad journal entry".into());
            }
            let target = crate::settings::user_path(f[0]).ok_or("bad journal entry")?;
            let text = match std::fs::read_to_string(&target) {
                Ok(t) => t,
                // the file is gone (an undo of its creation came first): nothing to put back
                Err(_) => return Ok(()),
            };
            write_atomic(&target, crate::settings::keyfile_set(&text, f[1], f[2], e.before.as_deref(), " = ").as_bytes())
        }
        "theme" => {
            let kind = e.key.as_str();
            let size = |b: &str| b.split_once('|').and_then(|x| x.1.parse::<u32>().ok()).unwrap_or(24);
            match e.before.as_deref() {
                Some(b) if kind == "cursor" => crate::settings::apply_theme(kind, Some(b.split_once('|').map_or(b, |x| x.0)), Some(size(b)))?,
                b => crate::settings::apply_theme(kind, b, None)?,
            }
            // (the tool told the session; the name itself is the system's to say)
            if let (true, Some((f, g, k, _)), Some(b)) = (inherited, crate::settings::theme_kind(kind), e.before.as_deref()) {
                let groups = [g.to_string()];
                crate::settings::kforget(f, &groups, k)?;
                if kind == "cursor" {
                    crate::settings::kforget(f, &groups, "cursorSize")?;
                    if crate::settings::cursor_size_now() != Some(size(b)) {
                        crate::settings::kwrite(f, g, "cursorSize", Some(&size(b).to_string()))?;
                    }
                }
            }
            Ok(())
        }
        // (the task that set the taskbar up may have put its files back already)
        "shell" if crate::shell::is_at(&e.key, e.before.as_deref()) => Ok(()),
        "shell" => crate::shell::set(&e.key, e.before.as_deref()),
        "screens" => crate::screenguard::undo(e),
        crate::langkeys::KIND => crate::langkeys::undo(e),
        crate::startup::FILE | crate::startup::UNIT => crate::startup::undo(run, e),
        "task" => {
            if !crate::tweaks::valid_task(&e.key) {
                return Err("bad journal entry".into());
            }
            let mut child = task_command(run, &e.key).arg("--undo").stdout(Stdio::piped()).spawn().map_err(|er| format!("bash: {er}"))?;
            if let Some(out) = child.stdout.take() {
                use std::io::BufRead;
                // (a program the task starts may keep the pipe: read line by line, never to a buffer's end)
                for l in std::io::BufReader::new(out).lines().map_while(std::result::Result::ok) {
                    match task_said(&l) {
                        Some(t) => {
                            if let Ok(mut s) = SAID.lock() {
                                s.push(t);
                            }
                        }
                        None => crate::say::out(format_args!("{l}\n")),
                    }
                }
            }
            let st = child.wait().map_err(|er| format!("bash: {er}"))?;
            if !st.success() {
                return Err(format!("{} --undo failed ({st})", e.key));
            }
            // the next apply runs the task again
            let _ = std::fs::remove_file(crate::tweaks::task_marker(&e.key));
            Ok(())
        }
        k => {
            Err(format!("cannot undo '{k}' here"))
        }
    }
}

/// What the snapshot before a run is called. The helper takes 120 bytes without control characters
/// and refuses the whole job otherwise: a profile's name from a file is cut to that, and an Arabic
/// letter is two bytes.
fn snapshot_name(profile: &str) -> String {
    let mut s = String::from("andalus: before ");
    for c in profile.chars().filter(|c| !c.is_control()).take(60) {
        if s.len() + c.len_utf8() > 120 {
            break;
        }
        s.push(c);
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn journal_uses_values_from_before_the_run() {
        let mut m = std::collections::HashMap::new();
        m.insert(("kconfig".to_string(), "kdeglobals|General|ColorScheme".to_string()), None);
        m.insert(("theme".to_string(), "colors".to_string()), Some("BreezeLight".to_string()));
        *super::PRE_RUN.lock().unwrap() = Some(("r1".into(), m));
        // KDE Material You Colors changed them during the run: the journal keeps the old values
        assert_eq!(super::pre_run("r1", "kconfig", "kdeglobals|General|ColorScheme", Some("MaterialYouDark".into())), None);
        assert_eq!(super::pre_run("r1", "theme", "colors", Some("MaterialYouDark".into())).as_deref(), Some("BreezeLight"));
        // not captured, or another run: what is read now
        assert_eq!(super::pre_run("r1", "gsettings", "x|y", Some("a".into())).as_deref(), Some("a"));
        assert_eq!(super::pre_run("r2", "theme", "colors", Some("b".into())).as_deref(), Some("b"));
        *super::PRE_RUN.lock().unwrap() = None;
    }

    use super::*;
    use crate::plan::{Removal, TweakChange};

    fn tw() -> Vec<Tweak> {
        toml::from_str::<std::collections::BTreeMap<String, Vec<Tweak>>>(
            r#"
[[tweak]]
id = "k"
name = "K"
description = "d"
category = "input"
[[tweak.action]]
type = "packages"
install = ["keyd"]
[[tweak.action]]
type = "file"
path = "/etc/keyd/default.conf"
source = "system/etc/keyd/default.conf"
[[tweak.action]]
type = "service"
unit = "keyd.service"
state = "enabled"
[[tweak.action]]
type = "kconfig"
file = "kdeglobals"
group = "KDE"
key = "widgetStyle"
value = "Darkly"
"#,
        )
        .unwrap()
        .remove("tweak")
        .unwrap()
    }

    #[test]
    fn job_order_and_split() {
        let plan = Plan {
            profile: "p".into(),
            pacman: vec!["keyd".into(), "vlc".into()],
            remove: vec![Removal { package: "dolphin".into(), reason: "r".into(), replaced_by: None, flatpak: false }],
            flatpak: vec!["com.usebottles.bottles".into()],
            tweaks: vec![TweakChange { id: "k".into(), name: "K".into(), root: true, risk: vec![], steps: vec![], actions: vec![1, 2, 3] }],
            update: true,
            ..Default::default()
        };
        let cat = Catalog::parse("").unwrap();
        // the update is a choice: without it the same run has all but that
        let without = prepare(&Plan { update: false, ..plan.clone() }, &tw(), &cat);
        assert!(!without.job.ops.contains(&RootOp::Upgrade) && without.job.ops.iter().any(|o| matches!(o, RootOp::Install { .. })));
        assert!(without.job.validate(&tw()).is_ok(), "{:?}", without.job.validate(&tw()));
        let w = prepare(&plan, &tw(), &cat);
        let kinds: Vec<String> = w.job.ops.iter().map(|o| serde_json::to_value(o).unwrap()["op"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, ["snapshot", "upgrade", "install", "flatpak", "remove", "tweak_file", "service"], "removals after every installation");
        assert_eq!(w.user.len(), 1, "the KDE key is done as the user");
        assert!(w.job.validate(&tw()).is_ok(), "{:?}", w.job.validate(&tw()));
        // every op says which setting it belongs to: the service is shown under "K", not as raw text
        let owners: Vec<Option<&str>> = w.op_tweak.iter().map(Option::as_deref).collect();
        assert_eq!(owners, [None, None, None, None, None, Some("k"), Some("k")]);
    }

    fn change(id: &str, via: &str, items: &[&str]) -> crate::plan::AppChange {
        crate::plan::AppChange { id: id.into(), name: id.to_uppercase(), via: via.into(), items: items.iter().map(|s| s.to_string()).collect(), needed_by: None }
    }

    fn removal(pkg: &str, by: Option<&str>) -> Removal {
        Removal { package: pkg.into(), reason: "r".into(), replaced_by: by.map(str::to_string), flatpak: false }
    }

    #[test]
    fn removals_wait_for_aur_and_webapp_replacements() {
        let plan = Plan {
            profile: "p".into(),
            pacman: vec!["thunar".into()],
            aur: vec!["ghostty-git".into()],
            apps: vec![change("thunar", "repo", &["thunar"]), change("ghostty", "aur", &["ghostty-git"]), change("chat", "webapp", &["https://chat.example.org"])],
            remove: vec![removal("dolphin", Some("thunar")), removal("konsole", Some("ghostty")), removal("kate", None), removal("old-chat", Some("chat")), removal("ark", Some("not-in-this-run"))],
            ..Default::default()
        };
        // (asked about with what goes along: exactly that is what the helper gets)
        let one = Plan { remove: vec![removal("vlc", None)], along: Some(vec!["vlc-plugins".into()]), ..Default::default() };
        assert_eq!(prepare(&one, &[], &Catalog::parse("").unwrap()).job.ops.last(), Some(&RootOp::RemoveNamed { packages: vec!["vlc".into()], along: vec!["vlc-plugins".into()] }));
        let w = prepare(&plan, &[], &Catalog::parse("").unwrap());
        let removed: Vec<&RootOp> = w.job.ops.iter().filter(|o| matches!(o, RootOp::Remove { .. })).collect();
        assert_eq!(removed, [&RootOp::Remove { packages: vec!["dolphin".into(), "kate".into(), "ark".into()] }], "repo replacements, plain removals and already installed apps in the root job");
        assert_eq!(w.late.iter().map(|l| l.package.as_str()).collect::<Vec<_>>(), ["konsole", "old-chat"]);
        assert_eq!(w.late[0].packages, ["ghostty-git"]);
        assert_eq!(w.late[1].url.as_deref(), Some("https://chat.example.org"));
        // nothing installed: nothing removed, a note for each
        let (job, notes) = late_job(&w, |_| false);
        assert!(job.is_none());
        assert_eq!(notes.len(), 2);
        assert!(notes[0].to_string().contains("konsole") && notes[0].to_string().contains("GHOSTTY"), "{}", notes[0]);
        // only Ghostty made it: only Konsole goes, in the same run (journal and undo)
        let (job, notes) = late_job(&w, |l| l.app == "ghostty");
        let job = job.unwrap();
        assert_eq!(job.run, w.run);
        assert_eq!(job.ops, [RootOp::Remove { packages: vec!["konsole".into()] }]);
        assert!(job.validate(&[]).is_ok());
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn a_late_removal_alone_gets_its_snapshot() {
        let plan = Plan { profile: "p".into(), apps: vec![change("chat", "webapp", &["https://chat.example.org"])], remove: vec![removal("old-chat", Some("chat"))], ..Default::default() };
        let w = prepare(&plan, &[], &Catalog::parse("").unwrap());
        assert!(w.job.ops.is_empty());
        let (job, _) = late_job(&w, |_| true);
        let kinds: Vec<String> = job.unwrap().ops.iter().map(|o| serde_json::to_value(o).unwrap()["op"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, ["snapshot", "remove"]);
    }

    #[test]
    fn same_action_in_two_tweaks_runs_once() {
        let mut tws = tw();
        let mut b = tws[0].clone();
        b.id = "b".into();
        tws.push(b);
        let both = |id: &str| TweakChange { id: id.into(), name: id.into(), root: true, risk: vec![], steps: vec![], actions: vec![1, 2, 3] };
        let plan = Plan { profile: "p".into(), tweaks: vec![both("k"), both("b")], ..Default::default() };
        let w = prepare(&plan, &tws, &Catalog::parse("").unwrap());
        let kinds: Vec<String> = w.job.ops.iter().map(|o| serde_json::to_value(o).unwrap()["op"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, ["snapshot", "tweak_file", "service"], "the file and the service once");
        assert_eq!(w.user.len(), 1, "the KDE key once");
        assert_eq!(w.user[0].tweak, "k", "in the first position");
    }

    #[test]
    fn undo_lists_each_change_once() {
        let e = |run: &str, kind: &str, key: &str, before: &str| Entry { run: run.into(), time: 0, kind: kind.into(), key: key.into(), before: Some(before.into()), active: None };
        let j = vec![e("1", "kconfig", "kdeglobals|KDE|widgetStyle", "Breeze"), e("1", "task", "noctalia.sh", ""), e("2", "kconfig", "x", "y"), e("1", "kconfig", "kdeglobals|KDE|widgetStyle", "Darkly"), e("1", "task", "noctalia.sh", "")];
        let v = run_entries(j, "1");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].before.as_deref(), Some("Breeze"), "the value from before the run");
    }

    #[test]
    fn a_task_two_runs_share_is_undone_with_the_last_of_them() {
        let e = |run: &str| Entry { run: run.into(), time: 0, kind: "task".into(), key: "gtk-theme.sh".into(), before: None, active: None };
        let j = [e("1"), e("2")];
        let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<std::collections::BTreeSet<_>>();
        assert!(in_effect_elsewhere(&j, &set(&[]), &set(&[]), "2", "gtk-theme.sh"));
        assert!(!in_effect_elsewhere(&j, &set(&["3"]), &set(&["2"]), "1", "gtk-theme.sh"));
        assert!(!in_effect_elsewhere(&j, &set(&[]), &set(&[]), "1", "other.sh"));
    }

    #[test]
    fn drivers_only_run_starts_with_the_update() {
        let tws: Vec<Tweak> = toml::from_str::<std::collections::BTreeMap<String, Vec<Tweak>>>("[[tweak]]\nid = \"drivers\"\nname = \"D\"\ndescription = \"d\"\ncategory = \"drivers\"\n[[tweak.action]]\ntype = \"drivers\"\n").unwrap().remove("tweak").unwrap();
        let plan = Plan { profile: "p".into(), tweaks: vec![TweakChange { id: "drivers".into(), name: "D".into(), root: true, risk: vec![], steps: vec![], actions: vec![0] }], ..Default::default() };
        let w = prepare(&plan, &tws, &Catalog::parse("").unwrap());
        let kinds: Vec<String> = w.job.ops.iter().map(|o| serde_json::to_value(o).unwrap()["op"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, ["snapshot", "upgrade", "drivers"]);
        assert!(w.job.validate(&tws).is_ok(), "{:?}", w.job.validate(&tws));
    }

    #[test]
    fn the_login_screen_gets_this_runs_own_pointer_and_font() {
        let all = crate::tweaks::load().unwrap();
        let ch = |id: &str| {
            let t = all.iter().find(|t| t.id == id).unwrap();
            TweakChange { id: id.into(), name: id.into(), root: false, risk: vec![], steps: vec![], actions: (0..t.actions.len()).collect() }
        };
        let plan = Plan { profile: "p".into(), tweaks: vec![ch("look-cursor-whitesur"), ch("look-cursor-size-48"), ch("look-font-fira"), ch("look-login-match"), ch("look-boot-spinner")], ..Default::default() };
        let w = prepare(&plan, &all, &Catalog::parse("").unwrap());
        let Some(RootOp::LoginScreen { theme, sync, reset, keys }) = w.job.ops.iter().find(|o| matches!(o, RootOp::LoginScreen { .. })) else { panic!("{:?}", w.job.ops) };
        assert_eq!((theme.as_str(), *sync, *reset), ("breeze", true, false));
        let get = |f: &str, g: &str, k: &str| keys.iter().find(|x| x.file == f && x.group == g && x.key == k).map(|x| x.value.clone());
        assert_eq!(get("kcminputrc", "Mouse", "cursorTheme").as_deref(), Some("WhiteSur-cursors"));
        assert_eq!(get("kcminputrc", "Mouse", "cursorSize").as_deref(), Some("48"));
        assert!(get("kdeglobals", "General", "font").is_some_and(|f| f.starts_with("Fira Sans,")), "{:?}", get("kdeglobals", "General", "font"));
        assert!(w.job.ops.contains(&RootOp::PlymouthTheme { theme: "spinner".into() }));
        assert!(w.job.validate(&all).is_ok(), "{:?}", w.job.validate(&all));
        assert_eq!(w.job.ops[0], RootOp::Snapshot { description: "andalus: before p".into() }, "a snapshot first");
    }

    #[test]
    fn empty_plan_empty_job() {
        let w = prepare(&Plan::default(), &[], &Catalog::parse("").unwrap());
        assert!(w.job.ops.is_empty() && w.user.is_empty());
    }
}
