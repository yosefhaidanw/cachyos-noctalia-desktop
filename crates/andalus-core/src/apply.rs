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
//! Every change records the state before it in `~/.local/state/andalus/journal.jsonl`. Root changes
//! report it through [`Event::Before`]. `undo` reads the journal back.
use crate::catalog::Catalog;
use crate::job::{lan_cidr, Event, Job, RootOp, HELPER_PATH};
use crate::plan::Plan;
use crate::state;
use crate::tweaks::{Action, Tweak, UnitState};
use crate::{data, Result};
use serde::{Deserialize, Serialize};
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
}

pub fn new_run_id() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // two runs in one second (two look options picked quickly) stay two runs for Undo
    let last = runs().first().and_then(|r| r.parse::<u64>().ok()).unwrap_or(0);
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
    if !plan.pacman.is_empty() || !plan.aur.is_empty() {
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
    let mut now = vec![];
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
            _ => now.push(r.package.clone()),
        }
    }
    if !now.is_empty() {
        ops.push(RootOp::Remove { packages: now });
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
                Action::Drivers => ops.push(RootOp::Drivers),
                Action::RemoveOrphans => {} // merged into the removals by the plan
                Action::UfwAllow { ports, proto, from, comment, .. } => match resolve_from(from, &lan) {
                    Some(f) => ops.push(RootOp::UfwAllow { ports: ports.clone(), proto: proto.clone(), from: f, comment: comment.clone() }),
                    None => w.notes.push(t!("note_no_lan", "{}: no local network found for the firewall rule {}", crate::l10n::Arg::data("tweak", &t.id, "name", &t.id), ports)),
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
    // chwd installs driver packages: never from a stale package database (a partial upgrade), so a
    // drivers-only run starts with the full system update too
    if ops.contains(&RootOp::Drivers) && !ops.contains(&RootOp::Upgrade) {
        ops.insert(0, RootOp::Upgrade);
    }
    // a snapshot first, when anything changes the system
    if !ops.is_empty() {
        ops.insert(0, RootOp::Snapshot { description: format!("andalus: before {}", plan.profile.chars().take(60).collect::<String>()) });
    }
    w.op_tweak = ops.iter().map(|o| tagged.iter().find(|(x, _)| x == o).map(|(_, t)| t.clone())).collect();
    w.job.ops = ops;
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

/// Journal line (`~/.local/state/andalus/journal.jsonl`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub run: String,
    pub time: u64,
    /// service | user_service | file | user_file | power_profile | ufw | ufw_state | kconfig |
    /// default_app | group | packages | removed | drivers | task | gsettings | keyfile | theme |
    /// plymouth
    pub kind: String,
    pub key: String,
    /// the state before (None = did not exist / unset)
    pub before: Option<String>,
}

fn journal(e: &Entry) {
    let d = state::dir();
    let _ = std::fs::create_dir_all(&d);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("journal.jsonl")) {
        // one write (O_APPEND keeps it whole): a background task writes alongside the main steps
        let _ = f.write_all(format!("{}\n", serde_json::to_string(e).unwrap_or_default()).as_bytes());
    }
}

fn now() -> u64 {
    new_run_id().parse().unwrap_or(0)
}

pub fn read_journal() -> Vec<Entry> {
    std::fs::read_to_string(state::dir().join("journal.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// How the helper is started: the installed copy through pkexec.
pub fn helper_available() -> bool {
    Path::new(HELPER_PATH).exists() && Path::new("/usr/bin/pkexec").exists()
}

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
        match &ev {
            Event::Before { index, kind, key, value } => {
                let _ = index;
                journal(&Entry { run: job.run.clone(), time: now(), kind: kind.clone(), key: key.clone(), before: value.clone() });
            }
            Event::Done { index, ok: true, skipped: false, .. } => {
                // firewall rules and groups have no "before" from the helper: record what was added
                match &job.ops[*index] {
                    RootOp::UfwAllow { ports, proto, from, .. } => {
                        journal(&Entry { run: job.run.clone(), time: now(), kind: "ufw".into(), key: format!("{ports}|{proto}|{from}"), before: None })
                    }
                    RootOp::Install { packages } => {
                        journal(&Entry { run: job.run.clone(), time: now(), kind: "packages".into(), key: packages.join(" "), before: None })
                    }
                    RootOp::GroupAdd { group } => journal(&Entry { run: job.run.clone(), time: now(), kind: "group".into(), key: group.clone(), before: None }),
                    // removals cannot be undone by Andalus: recorded so History and Undo can say what to reinstall
                    RootOp::Remove { packages } => {
                        journal(&Entry { run: job.run.clone(), time: now(), kind: "removed".into(), key: packages.join(" "), before: None })
                    }
                    // the driver profiles installed now (chwd's own record; read as the user)
                    RootOp::Drivers => {
                        let p = crate::tweaks::chwd_installed().unwrap_or_default();
                        journal(&Entry { run: job.run.clone(), time: now(), kind: "drivers".into(), key: p.join(" "), before: None })
                    }
                    _ => {}
                }
            }
            Event::Finished { ok: o, failed: f, .. } => {
                ok = *o;
                failed = *f;
                finished = true;
            }
            _ => {}
        }
        on(&ev);
    }
    let st = child.wait().map_err(|e| e.to_string())?;
    if !finished {
        return Err(match st.code() {
            Some(126) | Some(127) => "authentication was cancelled or refused".into(),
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
                m.entry(("kconfig".to_string(), format!("{file}|{}|{key}", groups.join("/")))).or_insert_with(|| settings_kread(file, &groups, key));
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

/// What to journal as "before": the value read by [`capture_before`] for this run, else `live`.
fn pre_run(run: &str, kind: &str, key: &str, live: Option<String>) -> Option<String> {
    let p = PRE_RUN.lock().ok();
    match p.as_ref().and_then(|p| p.as_ref()).filter(|(r, _)| r == run).and_then(|(_, m)| m.get(&(kind.to_string(), key.to_string()))) {
        Some(v) => v.clone(),
        None => live,
    }
}

/// A theme's journal value: a cursor records its size too ("name|size"), undo puts both back.
fn theme_before(kind: &str, old: Option<String>) -> Option<String> {
    if kind == "cursor" { old.map(|n| format!("{n}|{}", crate::settings::cursor_size_now().unwrap_or(24))) } else { old }
}

/// Apply one user-side action, journalling what it replaces.
pub fn run_user_step(run: &str, s: &UserStep) -> Result<()> {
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
            let jkey = format!("{file}|{}|{key}", groups.join("/"));
            let before = pre_run(run, "kconfig", &jkey, before);
            journal(&Entry { run: run.into(), time: now(), kind: "kconfig".into(), key: jkey, before });
            let mut w = a.clone();
            w.push(value.clone());
            status_ok("kwriteconfig6", &w)
        }
        Action::Service { unit, state, user: true } => {
            let before = Command::new("systemctl").args(["--user", "is-enabled", unit]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
            journal(&Entry { run: run.into(), time: now(), kind: "user_service".into(), key: unit.clone(), before: Some(before) });
            let verb = match state {
                UnitState::Enabled => "enable",
                UnitState::Disabled => "disable",
                UnitState::Masked => "mask",
            };
            status_ok("systemctl", &["--user".into(), verb.into(), "--now".into(), unit.clone()])
        }
        Action::File { path, source, .. } => {
            let target = data::expand(path);
            let bytes = std::fs::read(crate::tweaks::source_path(source)).map_err(|e| format!("{source}: {e}"))?;
            let existed = target.exists();
            let bk = state::dir().join("backups").join(run).join(path.trim_start_matches("~/"));
            // a second write in the same run keeps the first backup: that one is the original
            if existed && !bk.exists() {
                if let Some(d) = bk.parent() {
                    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                }
                std::fs::copy(&target, &bk).map_err(|e| e.to_string())?;
            }
            journal(&Entry { run: run.into(), time: now(), kind: "user_file".into(), key: path.clone(), before: existed.then(|| run.to_string()) });
            if let Some(d) = target.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            std::fs::write(&target, bytes).map_err(|e| format!("{}: {e}", target.display()))
        }
        Action::DefaultApp { desktop, mime } => {
            let before = crate::tweaks::xdg_mime_query(mime).filter(|v| !v.is_empty());
            journal(&Entry { run: run.into(), time: now(), kind: "default_app".into(), key: mime.clone(), before });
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
                if before.as_deref() == Some(d.as_str()) {
                    continue;
                }
                journal(&Entry { run: run.into(), time: now(), kind: "default_app".into(), key: m.clone(), before });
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
                if let Err(e) = run_user_step(run, &UserStep { tweak: s.tweak.clone(), action: k, notify: vec![] }) {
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
            journal(&Entry { run: run.into(), time: now(), kind: "task".into(), key: script.clone(), before: None });
            // stdout goes through as before; stderr is passed on line by line and its last lines
            // kept for the error ("failed (exit status: 1)" alone says nothing)
            let mut child = Command::new("bash")
                .arg(&p)
                .env("ANDALUS_FILES", data::files_root())
                .env("ANDALUS_DATA", data::dir())
                .stdin(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("bash: {e}"))?;
            let mut last: std::collections::VecDeque<String> = std::collections::VecDeque::new();
            if let Some(err) = child.stderr.take() {
                use std::io::BufRead;
                for l in std::io::BufReader::new(err).lines().map_while(std::result::Result::ok) {
                    eprintln!("{l}");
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
            let live = settings_kread(file, &groups, key);
            if live.is_none() {
                return Ok(());
            }
            let jkey = format!("{file}|{}|{key}", groups.join("/"));
            let before = pre_run(run, "kconfig", &jkey, live);
            journal(&Entry { run: run.into(), time: now(), kind: "kconfig".into(), key: jkey, before });
            let mut a = kargs(file, &groups, key);
            a.push("--delete".into());
            status_ok("kwriteconfig6", &a)
        }
        Action::Gsettings { schema, key, value } => {
            let jkey = format!("{schema}|{key}");
            let before = pre_run(run, "gsettings", &jkey, crate::settings::gsettings_get(schema, key));
            journal(&Entry { run: run.into(), time: now(), kind: "gsettings".into(), key: jkey, before });
            crate::settings::gsettings_set(schema, key, value)
        }
        Action::Keyfile { path, section, key, value, sep, create } => {
            let target = crate::settings::user_path(path).ok_or_else(|| format!("refusing path {path}"))?;
            let text = match std::fs::read_to_string(&target) {
                Ok(t) => t,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && !create => return Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    // a new file: undo removes it again
                    journal(&Entry { run: run.into(), time: now(), kind: "user_file".into(), key: path.clone(), before: None });
                    if let Some(d) = target.parent() {
                        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                    }
                    String::new()
                }
                Err(e) => return Err(format!("{}: {e}", target.display())),
            };
            let jkey = format!("{path}|{section}|{key}");
            let before = pre_run(run, "keyfile", &jkey, crate::settings::keyfile_get(&text, section, key));
            journal(&Entry { run: run.into(), time: now(), kind: "keyfile".into(), key: jkey, before });
            write_atomic(&target, &crate::settings::keyfile_set(&text, section, key, Some(value), sep))
        }
        Action::Template { path, source, vars } => {
            let body = crate::settings::render_source(source, vars)?;
            write_user_file(run, path, body.as_bytes())
        }
        Action::RemoveFile { path } => {
            let target = crate::settings::user_path(path).ok_or_else(|| format!("refusing path {path}"))?;
            if !target.exists() {
                return Ok(());
            }
            let bk = state::dir().join("backups").join(run).join(path.trim_start_matches("~/"));
            if !bk.exists() {
                if let Some(d) = bk.parent() {
                    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                }
                std::fs::copy(&target, &bk).map_err(|e| e.to_string())?;
            }
            journal(&Entry { run: run.into(), time: now(), kind: "user_file".into(), key: path.clone(), before: Some(run.to_string()) });
            std::fs::remove_file(&target).map_err(|e| format!("{}: {e}", target.display()))
        }
        Action::Font { role, family, size } => {
            use crate::settings as st;
            let (keys, gkey, def_family, def_size) = st::font_role(role).ok_or_else(|| format!("unknown font role {role}"))?;
            let mut errors = vec![];
            if crate::system::have("kreadconfig6") {
                for k in keys {
                    let before = st::kread_opt("kdeglobals", k.group, k.key);
                    let now = before.as_deref().and_then(st::qt_font);
                    if st::font_ok(now.clone(), family, *size, k.offset) {
                        continue;
                    }
                    let (f, sz) = st::font_target(now, family, *size, def_family, def_size, k.offset);
                    journal(&Entry { run: run.into(), time: now_ts(), kind: "kconfig".into(), key: format!("kdeglobals|{}|{}", k.group, k.key), before });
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
                    journal(&Entry { run: run.into(), time: now_ts(), kind: "gsettings".into(), key: format!("{schema}|{gkey}"), before });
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
            journal(&Entry { run: run.into(), time: now(), kind: "theme".into(), key: kind.clone(), before });
            let name = if name.is_empty() { old.unwrap_or_else(|| "breeze_cursors".into()) } else { name.clone() };
            st::apply_theme(kind, Some(&name), (*size > 0).then_some(*size))
        }
        other => Err(format!("not a user action: {}", other.describe())),
    }
}

fn now_ts() -> u64 {
    now()
}

/// kreadconfig6 of a key in nested groups (None: unset).
fn settings_kread(file: &str, groups: &[String], key: &str) -> Option<String> {
    let mut a = kargs(file, groups, key);
    a.extend(["--default".into(), "\u{1}unset".into()]);
    let ar: Vec<&str> = a.iter().map(String::as_str).collect();
    crate::kconfig::kreadconfig6(&ar).map(|v| v.trim_end_matches('\n').to_string()).filter(|v| v != "\u{1}unset")
}

fn write_atomic(target: &Path, body: &str) -> Result<()> {
    let tmp = target.with_extension("andalus-new");
    std::fs::write(&tmp, body).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, target).map_err(|e| format!("{}: {e}", target.display()))
}

/// A whole user file (`~/…`), backed up first (once per run) and journalled as `user_file`.
fn write_user_file(run: &str, path: &str, bytes: &[u8]) -> Result<()> {
    let target = data::expand(path);
    let existed = target.exists();
    let bk = state::dir().join("backups").join(run).join(path.trim_start_matches("~/"));
    // a second write in the same run keeps the first backup: that one is the original
    if existed && !bk.exists() {
        if let Some(d) = bk.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::copy(&target, &bk).map_err(|e| e.to_string())?;
    }
    journal(&Entry { run: run.into(), time: now(), kind: "user_file".into(), key: path.to_string(), before: existed.then(|| run.to_string()) });
    if let Some(d) = target.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&target, bytes).map_err(|e| format!("{}: {e}", target.display()))
}

/// The session notifications the user steps of a run imply (their keys and files, plus the
/// tweaks' own `notify`), for [`notify_after`].
pub fn notify_kinds(steps: &[UserStep]) -> std::collections::BTreeSet<String> {
    use crate::settings as st;
    let mut k = std::collections::BTreeSet::new();
    for s in steps {
        k.extend(s.notify.iter().cloned());
        if let Action::Kconfig { file, group, key, .. } | Action::KconfigUnset { file, group, key } = &s.action {
            k.extend(st::notify_for_kconfig(file, &group.list().join("/"), key));
        }
        let v: Vec<&str> = match &s.action {
            Action::Template { path, .. } | Action::File { path, .. } | Action::Keyfile { path, .. } => st::notify_for_path(path),
            Action::Font { .. } => vec!["font-changed", "kwin"],
            _ => vec![],
        };
        k.extend(v.into_iter().map(str::to_string));
    }
    k
}

/// Tell the running session about the changes of these steps, once per kind (KWin reconfigure,
/// font cache, Klassy icons, …). Call it after every user step of a run; the failures (a missing
/// tool or session is not one).
pub fn notify_after(steps: &[UserStep]) -> Vec<String> {
    crate::settings::notify_all(&notify_kinds(steps))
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
            "theme" if e.key == "colors" && e.before.as_deref() != Some("MaterialYouDark") => vec!["material-you-stop"],
            _ => vec![],
        };
        k.extend(v.into_iter().map(str::to_string));
    }
    st::notify_all(&k)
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
    std::fs::write(&p, body).map_err(|e| e.to_string())?;
    journal(&Entry { run: run.into(), time: now(), kind: "user_file".into(), key: p.display().to_string(), before: None });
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
}

/// A run's journal entries, one per changed thing: the first holds the state from before the run
/// (a second change of the same key in that run would only put back the run's own first change).
fn run_entries(journal: Vec<Entry>, run: &str) -> Vec<Entry> {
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

pub fn plan_undo(run: &str) -> Undo {
    let entries = run_entries(read_journal(), run);
    let mut ops = vec![];
    let mut user = vec![];
    let mut not = vec![];
    for e in entries.iter().rev() {
        match e.kind.as_str() {
            "service" => {
                let b = e.before.clone().unwrap_or_default();
                let state = if b.starts_with("masked") {
                    UnitState::Masked
                } else if matches!(b.as_str(), "enabled" | "static" | "alias") {
                    UnitState::Enabled
                } else {
                    UnitState::Disabled
                };
                ops.push(RootOp::Service { unit: e.key.clone(), state });
            }
            "file" => ops.push(RootOp::RestoreFile { run: run.into(), path: e.key.clone(), existed: e.before.is_some() }),
            "power_profile" => {
                if let Some(p) = &e.before {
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
            "group" => not.push(t!("undo_group", "group membership stays: {}", &e.key)),
            // the boot splash theme from before (the boot image is rebuilt again)
            "plymouth" => {
                if let Some(t) = &e.before {
                    ops.push(RootOp::PlymouthTheme { theme: t.clone() });
                }
            }
            // a task that can put its changes back (`TASK_CAN_UNDO=1`, `--undo`) is undone like a
            // user setting; the others keep their backups
            "task" if crate::tweaks::task_can_undo(&e.key) => user.push(e.clone()),
            "task" => not.push(t!("undo_task", "desktop task {} is not undone automatically (its own backups are in ~/.local/state)", &e.key)),
            _ => user.push(e.clone()),
        }
    }
    let new_run = new_run_id();
    if !ops.is_empty() {
        ops.insert(0, RootOp::Snapshot { description: format!("andalus: before undo of {run}") });
    }
    Undo { job: Job { run: new_run, ops }, user, not_undone: not }
}

/// Undo one user-side journal entry.
pub fn undo_user(run: &str, e: &Entry) -> Result<()> {
    match e.kind.as_str() {
        "kconfig" => {
            let f: Vec<&str> = e.key.splitn(3, '|').collect();
            if f.len() != 3 {
                return Err("bad journal entry".into());
            }
            let groups: Vec<String> = f[1].split('/').map(str::to_string).collect();
            let mut a = kargs(f[0], &groups, f[2]);
            match &e.before {
                Some(v) => a.push(v.clone()),
                None => a.push("--delete".into()),
            }
            status_ok("kwriteconfig6", &a)
        }
        "user_service" => {
            let b = e.before.clone().unwrap_or_default();
            let verb = if b.starts_with("masked") { "mask" } else if b == "enabled" { "enable" } else { "disable" };
            status_ok("systemctl", &["--user".into(), verb.into(), "--now".into(), e.key.clone()])
        }
        "user_file" => {
            let target = data::expand(&e.key);
            match &e.before {
                Some(r) => {
                    let bk = state::dir().join("backups").join(r).join(e.key.trim_start_matches("~/"));
                    std::fs::copy(&bk, &target).map(|_| ()).map_err(|er| format!("{}: {er}", bk.display()))
                }
                None => std::fs::remove_file(&target).or_else(|er| if er.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(er) }).map_err(|er| er.to_string()),
            }
        }
        "default_app" => match &e.before {
            Some(d) => set_default_app(d, &e.key),
            // there was none: take ours out of ~/.config/mimeapps.list again
            None => {
                let cfg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| data::home().join(".config"));
                let f = cfg.join("mimeapps.list");
                match std::fs::read_to_string(&f) {
                    Ok(t) => std::fs::write(&f, crate::roles::mimeapps_unset(&t, &e.key)).map_err(|er| format!("{}: {er}", f.display())),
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
            write_atomic(&target, &crate::settings::keyfile_set(&text, f[1], f[2], e.before.as_deref(), " = "))
        }
        "theme" => {
            let kind = e.key.as_str();
            match e.before.as_deref() {
                Some(b) if kind == "cursor" => {
                    let (n, sz) = b.split_once('|').unwrap_or((b, "24"));
                    crate::settings::apply_theme(kind, Some(n), sz.parse().ok())
                }
                Some(b) => crate::settings::apply_theme(kind, Some(b), None),
                None => crate::settings::apply_theme(kind, None, None),
            }
        }
        "task" => {
            if !crate::tweaks::valid_task(&e.key) {
                return Err("bad journal entry".into());
            }
            let p = data::dir().join("tasks").join(&e.key);
            let st = Command::new("bash")
                .arg(&p)
                .arg("--undo")
                .env("ANDALUS_FILES", data::files_root())
                .env("ANDALUS_DATA", data::dir())
                .stdin(Stdio::null())
                .status()
                .map_err(|er| format!("bash: {er}"))?;
            if !st.success() {
                return Err(format!("{} --undo failed ({st})", e.key));
            }
            // the next apply runs the task again
            let _ = std::fs::remove_file(crate::tweaks::task_marker(&e.key));
            Ok(())
        }
        k => {
            let _ = run;
            Err(format!("cannot undo '{k}' here"))
        }
    }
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
            remove: vec![Removal { package: "dolphin".into(), reason: "r".into(), replaced_by: None }],
            flatpak: vec!["com.usebottles.bottles".into()],
            tweaks: vec![TweakChange { id: "k".into(), name: "K".into(), root: true, risk: vec![], steps: vec![], actions: vec![1, 2, 3] }],
            ..Default::default()
        };
        let cat = Catalog::parse("").unwrap();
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
        Removal { package: pkg.into(), reason: "r".into(), replaced_by: by.map(str::to_string) }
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
        let e = |run: &str, kind: &str, key: &str, before: &str| Entry { run: run.into(), time: 0, kind: kind.into(), key: key.into(), before: Some(before.into()) };
        let j = vec![e("1", "kconfig", "kdeglobals|KDE|widgetStyle", "Breeze"), e("1", "task", "noctalia.sh", ""), e("2", "kconfig", "x", "y"), e("1", "kconfig", "kdeglobals|KDE|widgetStyle", "Darkly"), e("1", "task", "noctalia.sh", "")];
        let v = run_entries(j, "1");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].before.as_deref(), Some("Breeze"), "the value from before the run");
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
