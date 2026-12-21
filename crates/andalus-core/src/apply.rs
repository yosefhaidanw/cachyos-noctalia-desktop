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
use crate::system::output;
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
    pub webapps: Vec<(String, String, String)>,
    /// removals that wait for an AUR build or a web app (a second root step, [`late_job`])
    pub late: Vec<LateRemoval>,
    /// things that could not be turned into ops (shown, not done)
    pub notes: Vec<crate::l10n::Text>,
}

pub fn new_run_id() -> String {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).to_string()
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
        w.webapps.push((id.clone(), name, url.clone()));
    }
    // the same task, key, file, service or firewall rule in two tweaks runs once, the first time
    let mut seen = std::collections::HashSet::new();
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
                w.user.push(UserStep { tweak: t.id.clone(), action: a.clone() });
                continue;
            }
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
                Action::Kconfig { .. } | Action::DefaultApp { .. } | Action::RoleDefault { .. } | Action::Task { .. } => {}
            }
        }
    }
    // the role defaults come last, after the desktop tasks (default-apps.sh sets its own choices)
    for d in &plan.defaults {
        if seen.insert(d.action.dedup_key()) {
            w.user.push(UserStep { tweak: "defaults".into(), action: d.action.clone() });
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
    /// default_app | group | packages | removed | drivers | task
    pub kind: String,
    pub key: String,
    /// the state before (None = did not exist / unset)
    pub before: Option<String>,
}

fn journal(e: &Entry) {
    let d = state::dir();
    let _ = std::fs::create_dir_all(&d);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("journal.jsonl")) {
        let _ = writeln!(f, "{}", serde_json::to_string(e).unwrap_or_default());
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
            let before = output("kreadconfig6", &probe, 5).map(|v| v.trim_end_matches('\n').to_string());
            let before = match before {
                Some(v) if v == "\u{1}unset" => None,
                other => other,
            };
            journal(&Entry { run: run.into(), time: now(), kind: "kconfig".into(), key: format!("{file}|{}|{key}", groups.join("/")), before });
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
                if let Err(e) = run_user_step(run, &UserStep { tweak: s.tweak.clone(), action: k }) {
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
            let st = Command::new("bash")
                .arg(&p)
                .env("ANDALUS_FILES", data::files_root())
                .env("ANDALUS_DATA", data::dir())
                .stdin(Stdio::null())
                .status()
                .map_err(|e| format!("bash: {e}"))?;
            if !st.success() {
                return Err(format!("{script} failed ({st})"));
            }
            let m = crate::tweaks::task_marker(script);
            if let Some(d) = m.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            std::fs::write(&m, crate::tweaks::task_hash(&body)).map_err(|e| e.to_string())
        }
        other => Err(format!("not a user action: {}", other.describe())),
    }
}

/// A Brave web-app launcher in ~/.local/share/applications.
pub fn install_webapp(run: &str, id: &str, name: &str, url: &str) -> Result<PathBuf> {
    if !url.starts_with("https://") || url.contains(char::is_whitespace) || url.contains(['"', '\'', '`', '$', '\\', '%']) {
        return Err(format!("refusing web app URL {url:?}"));
    }
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') || name.chars().any(char::is_control) {
        return Err(format!("refusing web app id/name {id:?}"));
    }
    let p = data::home().join(format!(".local/share/applications/andalus-webapp-{id}.desktop"));
    let body = format!(
        "[Desktop Entry]\nType=Application\nName={name}\nComment=Web app ({url})\nExec=brave --app={url}\nIcon=web-browser\nCategories=Network;\nStartupWMClass=andalus-webapp-{id}\n"
    );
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
        k => {
            let _ = run;
            Err(format!("cannot undo '{k}' here"))
        }
    }
}

#[cfg(test)]
mod tests {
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
    fn empty_plan_empty_job() {
        let w = prepare(&Plan::default(), &[], &Catalog::parse("").unwrap());
        assert!(w.job.ops.is_empty() && w.user.is_empty());
    }
}
