//! Profile + catalog + tweaks + probed system → the changes that would be needed (a dry run).
//!
//! The plan is what the review page shows and what the root helper will execute (phase 3), in
//! this order: the full system update where it was chosen or is needed (`pacman -Syu`, never `-Sy`
//! alone; [`crate::instep`]), one pacman transaction, one
//! paru transaction, one flatpak transaction, web apps, removals, tweaks, post-install steps.
use crate::catalog::{App, Catalog, Source};
use crate::l10n::{Arg, Text};
use crate::profile::Profile;
use crate::system::System;
use crate::tweaks::{Action, Check, Tweak};
use crate::{data, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

#[derive(Debug, Clone, Serialize)]
pub struct AppChange {
    pub id: String,
    pub name: String,
    /// "repo" | "aur" | "flatpak" | "webapp"
    pub via: String,
    pub items: Vec<String>,
    /// the tweak that needs it, when the profile did not pick it ("needed by <tweak name>")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needed_by: Option<Text>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Removal {
    pub package: String,
    /// keys: `replaced_by` (arg 0 = the app's name), `in_profile`, `orphan`, `by_tweak`
    pub reason: Text,
    /// the catalog app that replaces it (a role's default, or an app whose `replaces` names it):
    /// the package is only removed once that app is installed (see [`crate::apply::prepare`])
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<String>,
    /// `package` is the id of a system-wide Flatpak
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flatpak: bool,
}

/// An app that becomes the default for its role (a user-side step, no root).
#[derive(Debug, Clone, Serialize)]
pub struct DefaultChange {
    /// role id (roles.toml)
    pub role: String,
    /// catalog app id and name
    pub app: String,
    pub name: String,
    /// other installed apps of the role that stay installed (kept, or needed by another package)
    pub kept: Vec<Text>,
    pub action: Action,
    /// what the check found
    pub detail: Text,
}

/// An installed app of a chosen role that stays (no longer the default).
#[derive(Debug, Clone, Serialize)]
pub struct Kept {
    pub role: String,
    pub name: Text,
    /// kept (the profile keeps it) | needed by <packages> | a Flatpak | a web app
    pub reason: Text,
}

#[derive(Debug, Clone, Serialize)]
pub struct TweakChange {
    pub id: String,
    pub name: String,
    pub root: bool,
    pub risk: Vec<String>,
    pub steps: Vec<Text>,
    /// indices of the tweak's actions that need applying (package actions are merged into the
    /// pacman / remove transactions instead)
    pub actions: Vec<usize>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Plan {
    pub profile: String,
    pub apps_selected: usize,
    pub apps_present: usize,
    pub apps: Vec<AppChange>,
    pub pacman: Vec<String>,
    pub aur: Vec<String>,
    pub flatpak: Vec<String>,
    pub webapps: Vec<(String, String)>,
    pub remove: Vec<Removal>,
    /// somebody was asked about exactly these removals and what goes along with them: the helper
    /// refuses when it would be more ([`RootOp::RemoveNamed`](crate::job::RootOp))
    #[serde(skip_serializing_if = "Option::is_none")]
    pub along: Option<Vec<String>>,
    /// apps that become the default for their role
    pub defaults: Vec<DefaultChange>,
    /// installed apps of a chosen role that stay installed
    pub kept: Vec<Kept>,
    pub tweaks: Vec<TweakChange>,
    pub tweaks_ok: Vec<String>,
    /// (tweak id, why it does not apply here); serialized as "id (why)"
    #[serde(serialize_with = "id_why")]
    pub tweaks_skipped: Vec<(String, Text)>,
    /// selected tweaks whose every change is already done by an earlier selected tweak:
    /// (tweak id, name of the tweak that does it)
    pub tweaks_covered: Vec<(String, Text)>,
    pub unknown: Vec<(String, Text)>,
    pub warnings: Vec<Text>,
    /// optional improvements (not part of the plan): e.g. an AUR build the repos now ship
    pub suggestions: Vec<Text>,
    /// a driver profile (chwd) is part of the plan
    pub drivers: bool,
    /// the full system update goes first: the person's own choice, or needed this time
    /// ([`crate::instep`])
    pub update: bool,
}

fn id_why<S: serde::Serializer>(v: &[(String, Text)], s: S) -> std::result::Result<S::Ok, S::Error> {
    s.collect_seq(v.iter().map(|(id, why)| format!("{id} ({why})")))
}

/// An app's name as an engine-text argument (brands stay; descriptive names are translated).
fn app_arg(a: &App) -> Arg {
    Arg::data("app", &a.id, "name", &a.name)
}

/// A tweak's name as an engine-text argument (translated where the data is).
pub fn tweak_name(t: &Tweak) -> Text {
    match t.id.strip_prefix("app:") {
        Some(app) => t!("app_setup", "{}: setup", Arg::data("app", app, "name", t.name.trim_end_matches(": setup"))),
        None => t!("name", "{}", Arg::data("tweak", &t.id, "name", &t.name)),
    }
}

impl Plan {
    /// Nothing to change (checks that could not be made are listed separately).
    pub fn is_empty(&self) -> bool {
        self.pacman.is_empty()
            && self.aur.is_empty()
            && self.flatpak.is_empty()
            && self.webapps.is_empty()
            && self.remove.is_empty()
            && self.defaults.is_empty()
            && self.tweaks.is_empty()
    }

    /// chwd installs driver packages, so a plan with drivers starts with the full update as well.
    pub fn has_drivers(&self) -> bool {
        self.drivers
    }

    /// The run starts with the full system update.
    pub fn updates(&self) -> bool {
        self.update || self.has_drivers()
    }

    /// The helper runs: the update, packages, removals, root settings.
    pub fn needs_root(&self) -> bool {
        self.updates() || !self.pacman.is_empty() || !self.remove.is_empty() || self.tweaks.iter().any(|t| t.root)
    }

    /// paru asks for the password again (sudo, in its own terminal) to install the AUR builds.
    pub fn paru_asks_password(&self) -> bool {
        !self.aur.is_empty()
    }
}

/// Is a web app (Brave PWA) set up: a launcher or a Brave policy mentions its URL host.
pub fn webapp_installed(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or(url);
    let dirs = [data::home().join(".local/share/applications"), "/etc/brave/policies/managed".into()];
    dirs.iter().any(|d| {
        std::fs::read_dir(d)
            .map(|rd| rd.flatten().any(|e| std::fs::read_to_string(e.path()).is_ok_and(|t| t.contains(host))))
            .unwrap_or(false)
    })
}

/// Does a Brave policy install this web app (`WebAppInstallForceList`, brave-debloat): Brave makes
/// its own launcher the first time it starts, so a second launcher would only be a duplicate.
pub fn webapp_by_policy(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or(url);
    std::fs::read_dir("/etc/brave/policies/managed")
        .map(|rd| rd.flatten().any(|e| std::fs::read_to_string(e.path()).is_ok_and(|t| t.contains("WebAppInstallForceList") && t.contains(host))))
        .unwrap_or(false)
}

/// Which variant of an app is installed, if any.
pub fn installed_via(app: &App, sys: &System) -> Option<&'static str> {
    let p = &app.packages;
    if !p.pacman.is_empty() && p.pacman.iter().all(|x| sys.installed(x)) {
        return Some("repo");
    }
    if !p.aur.is_empty() && p.aur.iter().all(|x| sys.installed(x)) {
        return Some("aur");
    }
    if !p.aur_fallback.is_empty() && p.aur_fallback.iter().all(|x| sys.installed(x)) {
        return Some("aur");
    }
    if !p.flatpak.is_empty() && sys.flatpaks.contains(&p.flatpak) {
        return Some("flatpak");
    }
    if let Some(w) = &app.webapp {
        if webapp_installed(&w.url) {
            return Some("webapp");
        }
    }
    if app.own.as_ref().is_some_and(|o| std::path::Path::new(&o.file).exists()) {
        return Some("own");
    }
    None
}

/// Checks, made once per distinct action (the same task or key in two selected tweaks is checked
/// once: task checks can take seconds).
#[derive(Default)]
struct Checks {
    done: HashMap<String, Check>,
    /// packages (and Flatpak ids) this plan installs, for actions that depend on an app
    incoming: BTreeSet<String>,
}

impl Checks {
    fn get(&mut self, a: &Action, sys: &System) -> Check {
        let incoming = &self.incoming;
        self.done.entry(a.dedup_key()).or_insert_with(|| a.check_in(sys, incoming)).clone()
    }
}

/// Catalog apps the selected tweaks need (`requires_apps`), with the name of the first tweak that
/// needs each. A tweak whose actions all pass already brings nothing: whatever it needs is
/// evidently there (e.g. Win11 icons from the upstream installer instead of the AUR package).
fn required_apps(profile: &Profile, ids: &[String], cat: &Catalog, tweaks: &[Tweak], sys: &System, checks: &mut Checks, warnings: &mut Vec<Text>) -> Result<BTreeMap<String, Text>> {
    let mut req: BTreeMap<String, Text> = BTreeMap::new();
    for tid in ids {
        let Some(t) = tweaks.iter().find(|t| &t.id == tid) else { continue };
        if t.requires_apps.is_empty() {
            continue;
        }
        let done = t.actions.iter().all(|a| matches!(checks.get(a, sys), Check::Ok | Check::Unavailable(_))) && t.missing_part().is_none();
        for id in &t.requires_apps {
            let app = cat.app(id).ok_or_else(|| format!("tweak '{}': unknown app '{id}' in requires_apps", t.id))?;
            if done && installed_via(app, sys).is_none() {
                continue;
            }
            if profile.exclude.contains(id) {
                warnings.push(t!("needs_excluded", "{} needs {}, which the profile leaves out", tweak_name(t), app_arg(app)));
                continue;
            }
            req.entry(id.clone()).or_insert_with(|| tweak_name(t));
        }
    }
    Ok(req)
}

/// The tweak ids a profile means, in the order they run: its look preset's options (`look`) and
/// each tweak's `includes` before the tweak itself, every id once. Look options: one per choice
/// group; a pick the profile names itself wins over an included one (the user chose Papirus,
/// the Andalus desktop includes the Andalus icons), and the last named pick wins between two
/// (with a warning). Look options run in the Look page's group order (GTK theme before the icons
/// and fonts that edit its settings.ini).
pub fn expand_tweaks(profile: &Profile, tweaks: &[Tweak], warnings: &mut Vec<Text>) -> Result<Vec<String>> {
    let find = |id: &str| tweaks.iter().find(|t| t.id == id);
    let mut out: Vec<String> = vec![];
    // (id, named by the profile itself)
    let mut picks: Vec<(String, bool)> = vec![];
    let push = |id: &str, explicit: bool, out: &mut Vec<String>, picks: &mut Vec<(String, bool)>| {
        if find(id).is_some_and(|t| t.choice.is_some()) {
            picks.push((id.to_string(), explicit));
        } else if !out.iter().any(|x| x == id) {
            out.push(id.to_string());
        }
    };
    let look = if profile.look.is_some() || tweaks.iter().any(|t| t.choice.is_some()) { Some(crate::look::load()?) } else { None };
    if let (Some(p), Some(l)) = (&profile.look, &look) {
        for id in l.picks(p)? {
            push(&id, false, &mut out, &mut picks);
        }
    }
    for tid in &profile.tweaks {
        let t = find(tid).ok_or_else(|| format!("profile '{}': unknown tweak '{tid}'", profile.name))?;
        for inc in &t.included {
            push(inc, false, &mut out, &mut picks);
        }
        push(tid, true, &mut out, &mut picks);
    }
    // one option per group: named beats included, later beats earlier
    let mut chosen: Vec<(String, String, bool)> = vec![]; // (group, id, explicit)
    for (id, explicit) in picks {
        let group = find(&id).and_then(|t| t.choice.clone()).unwrap_or_default();
        match chosen.iter_mut().find(|c| c.0 == group) {
            Some(c) if c.1 == id => c.2 |= explicit,
            Some(c) if explicit || !c.2 => {
                if explicit && c.2 {
                    warnings.push(t!("two_picks", "two options of one look group: {} replaces {}", Arg::data("tweak", &id, "name", &id), Arg::data("tweak", &c.1, "name", &c.1)));
                }
                *c = (group, id, explicit);
            }
            Some(_) => {}
            None => chosen.push((group, id, explicit)),
        }
    }
    if let Some(l) = &look {
        chosen.sort_by_key(|c| l.choice_rank(&c.0));
    }
    // the look first: the tweaks that include it (the Andalus desktop) build on it
    let mut v: Vec<String> = chosen.into_iter().map(|c| c.1).collect();
    v.extend(out);
    Ok(v)
}

/// Two apps that must not be on one PC: the one that is here stays, a new one is left out. Of two
/// new ones the recommended one comes, else the first by name. Overlapping ones only get a word.
/// `leaving`: the packages this very plan removes (swapping one for the other in one go).
fn keep_one(cat: &Catalog, sys: &System, leaving: &[String], selected: &mut BTreeSet<String>, warnings: &mut Vec<Text>) {
    let here = |a: &App| installed_via(a, sys).is_some() && !a.packages.pacman.iter().chain(&a.packages.aur).any(|p| leaving.contains(p) && sys.packages.contains_key(p));
    let pair = |a: &App, b: &App, f: fn(&App) -> &Vec<String>| f(a).contains(&b.id) || f(b).contains(&a.id);
    for id in selected.clone() {
        let Some(a) = cat.app(&id) else { continue };
        for b in cat.apps.iter().filter(|b| b.id != id) {
            let chosen = selected.contains(&b.id);
            if pair(a, b, |x| &x.conflicts) {
                match (here(a), here(b)) {
                    (true, true) if chosen && a.id < b.id => warnings.push(t!("conflict", "{} and {} conflict: keep one", app_arg(a), app_arg(b))),
                    (false, true) => {
                        warnings.push(t!("conflict_here", "{} is left out: {} is already on this PC and does the same job, and the two would work against each other", app_arg(a), app_arg(b)));
                        selected.remove(&id);
                        break;
                    }
                    (false, false) if chosen && (b.recommended, &a.id) > (a.recommended, &b.id) => {
                        warnings.push(t!("conflict_both", "{} is left out: {} was chosen too and does the same job, and the two would work against each other", app_arg(a), app_arg(b)));
                        selected.remove(&id);
                        break;
                    }
                    _ => {}
                }
            }
            // told once, for the one that is new (both new: for the first)
            if pair(a, b, |x| &x.overlaps) && !here(a) && (here(b) || chosen && a.id < b.id) {
                warnings.push(t!("overlap", "{} and {} can both control the graphics card's fans: use only one of them for the card, or its fans may stop following the temperature", app_arg(a), app_arg(b)));
            }
        }
    }
}

/// The badges of an app's setup, from what its actions do.
fn risk_of<'a>(actions: impl Iterator<Item = &'a Action>) -> Vec<String> {
    let mut v: Vec<&str> = vec![];
    for a in actions {
        if a.needs_root() {
            v.push("root");
        }
        v.extend(match a {
            Action::Service { .. } => Some("service"),
            Action::File { .. } => Some("file"),
            Action::UfwAllow { .. } | Action::UfwEnable => Some("firewall"),
            Action::Packages { .. } => Some("package"),
            _ => None,
        });
    }
    let mut once = std::collections::HashSet::new();
    v.into_iter().filter(|r| once.insert(*r)).map(str::to_string).collect()
}

pub fn build(profile: &Profile, cat: &Catalog, tweaks: &[Tweak], sys: &System) -> Result<Plan> {
    let mut plan = Plan { profile: profile.name.clone(), ..Default::default() };
    if !sys.is_arch() {
        plan.warnings.push(t!("not_arch", "{}: only Arch-based systems have a backend so far", &sys.os_name));
    }
    let mut checks = Checks::default();
    let mut selected = profile.selected_apps(cat)?;
    // the profile's tweaks with what they include (the Andalus desktop's look), one option per
    // look group
    let ids = expand_tweaks(profile, tweaks, &mut plan.warnings)?;
    // apps the selected tweaks need, plus what those apps require in turn
    let mut required_by = required_apps(profile, &ids, cat, tweaks, sys, &mut checks, &mut plan.warnings)?;
    required_by.retain(|id, _| !selected.contains(id));
    let mut todo: Vec<String> = required_by.keys().cloned().collect();
    while let Some(id) = todo.pop() {
        if !selected.insert(id.clone()) {
            continue;
        }
        let by = required_by.get(&id).cloned().unwrap_or_else(|| Text::plain(""));
        for r in cat.app(&id).map(|a| a.requires.clone()).unwrap_or_default() {
            if !selected.contains(&r) && !profile.exclude.contains(&r) && cat.app(&r).is_some() {
                required_by.entry(r.clone()).or_insert_with(|| by.clone());
                todo.push(r);
            }
        }
    }
    keep_one(cat, sys, &profile.remove, &mut selected, &mut plan.warnings);
    plan.apps_selected = selected.len();
    let mut pacman: BTreeSet<String> = BTreeSet::new();
    let mut aur: BTreeSet<String> = BTreeSet::new();
    let mut flatpak: BTreeSet<String> = BTreeSet::new();
    // packages the selection keeps or brings (never removed as "replaced")
    let mut wanted: BTreeSet<String> = BTreeSet::new();
    // apps installed in this run whose `setup` actions follow the installation
    let mut setups: Vec<String> = vec![];

    for id in &selected {
        let app = cat.app(id).ok_or_else(|| format!("unknown app '{id}'"))?;
        if let Some(via) = installed_via(app, sys) {
            plan.apps_present += 1;
            // keep what actually provides the app (an AUR build may provide the repo name)
            let pkgs = match via {
                "repo" => &app.packages.pacman,
                "aur" => &app.packages.aur,
                _ => &vec![],
            };
            for p in pkgs {
                wanted.extend(sys.satisfied_by(p));
            }
            let real: Vec<String> = app.packages.pacman.iter().flat_map(|p| sys.satisfied_by(p)).filter(|p| !app.packages.pacman.contains(p)).collect();
            if via == "repo" && !real.is_empty() && app.source == Source::Repo {
                plan.suggestions.push(t!(
                    "repo_now",
                    "{}: installed as {} (outside the repos); the repos ship {} now (pacman -S {} replaces it)",
                    app_arg(app),
                    real.join(" "),
                    app.packages.pacman.join(" "),
                    app.packages.pacman.join(" ")
                ));
            }
            continue;
        }
        if app.source == Source::Own {
            plan.warnings.push(t!("own_installer", "{}: comes with its maker's own installer, which Andalus does not run", app_arg(app)));
            continue;
        }
        let p = &app.packages;
        // a repo package that only some distributions ship (CachyOS): its AUR stand-in elsewhere
        let repo_missing = !p.pacman.is_empty() && p.pacman.iter().any(|x| !sys.installed(x) && !sys.repo_of.contains_key(x));
        let (via, items): (&str, Vec<String>) = match app.source {
            Source::Repo | Source::Meta if repo_missing && !p.aur_fallback.is_empty() => ("aur", p.aur_fallback.iter().filter(|x| !sys.installed(x)).cloned().collect()),
            Source::Repo | Source::Meta if !p.pacman.is_empty() => {
                ("repo", p.pacman.iter().filter(|x| !sys.installed(x)).cloned().collect())
            }
            Source::Aur if !p.aur.is_empty() => ("aur", p.aur.iter().filter(|x| !sys.installed(x)).cloned().collect()),
            Source::Flatpak if !p.flatpak.is_empty() => ("flatpak", vec![p.flatpak.clone()]),
            Source::Webapp if app.webapp.is_some() => ("webapp", vec![app.webapp.as_ref().unwrap().url.clone()]),
            // the preferred source has nothing: fall back in a fixed order
            _ if !p.pacman.is_empty() => ("repo", p.pacman.iter().filter(|x| !sys.installed(x)).cloned().collect()),
            _ if !p.flatpak.is_empty() => ("flatpak", vec![p.flatpak.clone()]),
            _ if !p.aur.is_empty() => ("aur", p.aur.iter().filter(|x| !sys.installed(x)).cloned().collect()),
            _ => {
                plan.warnings.push(t!("no_source", "{}: nothing to install it from", app_arg(app)));
                continue;
            }
        };
        match via {
            "repo" => {
                for x in &items {
                    if !sys.repo_of.contains_key(x) {
                        plan.warnings.push(t!("not_in_repos", "{}: package '{}' is not in the enabled repositories", app_arg(app), x));
                    }
                }
                wanted.extend(p.pacman.iter().cloned());
                pacman.extend(items.iter().cloned());
            }
            "aur" => {
                wanted.extend(p.aur.iter().chain(&p.aur_fallback).cloned());
                aur.extend(items.iter().cloned());
            }
            "flatpak" => {
                flatpak.extend(items.iter().cloned());
            }
            _ => plan.webapps.push((app.id.clone(), items[0].clone())),
        }
        if !app.caution.is_empty() {
            plan.warnings.push(t!("caution", "{}: {}", app_arg(app), Arg::data("app", &app.id, "caution", &app.caution)));
        }
        let needed_by = required_by.get(id).cloned();
        plan.apps.push(AppChange { id: app.id.clone(), name: app.name.clone(), via: via.into(), items, needed_by });
        if !app.setup.is_empty() {
            setups.push(app.id.clone());
        }
    }
    // tools the transactions themselves need
    if !aur.is_empty() && !sys.has_paru {
        pacman.insert("paru".into());
    }
    if !flatpak.is_empty() && !sys.has_flatpak {
        pacman.insert("flatpak".into());
    }
    if !plan.webapps.is_empty() && !sys.installed("brave-bin") && !pacman.contains("brave-bin") {
        plan.warnings.push(t!("webapp_no_brave", "web apps open in Brave, which is not installed or selected"));
    }

    // removals: what the chosen apps replace, plus the profile's own list
    if profile.replace_defaults {
        for id in &selected {
            let app = cat.app(id).unwrap();
            for r in &app.replaces {
                if sys.packages.contains_key(r) && !wanted.contains(r) && !plan.remove.iter().any(|x| &x.package == r) {
                    plan.remove.push(Removal { package: r.clone(), reason: t!("replaced_by", "replaced by {}", app_arg(app)), replaced_by: Some(app.id.clone()), flatpak: false });
                }
            }
        }
    }
    // roles: the chosen app becomes the default for its job, and the other installed apps of that
    // job are removed (replace_defaults) unless the profile keeps them. Without set_defaults only
    // the roles the profile names an app for change their default
    if profile.set_defaults || profile.replace_defaults || !profile.defaults.is_empty() {
        for s in crate::roles::role_sets(cat, sys, &selected, &profile.defaults) {
            let (Some(role), Some(def)) = (cat.role(&s.role), cat.app(&s.default)) else { continue };
            let default = profile.set_defaults || profile.defaults.get(&s.role) == Some(&s.default);
            if !default && !profile.replace_defaults {
                continue;
            }
            let mut kept = vec![];
            for o in &s.others {
                let keep = profile.keep.contains(&o.id);
                if profile.replace_defaults && !keep && o.removable() {
                    for p in &o.packages {
                        if !wanted.contains(p) && !plan.remove.iter().any(|x| &x.package == p) {
                            plan.remove.push(Removal { package: p.clone(), reason: t!("replaced_by", "replaced by {}", app_arg(def)), replaced_by: Some(def.id.clone()), flatpak: false });
                        }
                    }
                    continue;
                }
                let reason = if !keep && !o.needed_by.is_empty() {
                    t!("kept_needed", "needed by {}", o.needed_by.join(", "))
                } else if !keep && o.via == "flatpak" {
                    t!("kept_flatpak", "a Flatpak (remove it in Flatpak Tools)")
                } else if !keep && o.via == "webapp" {
                    t!("kept_webapp", "a web app")
                } else {
                    t!("kept", "kept")
                };
                if profile.replace_defaults && !keep && !o.needed_by.is_empty() {
                    plan.warnings.push(t!("stays_installed", "{} stays installed: {} depends on it", o.arg(), o.needed_by.join(", ")));
                }
                let name = t!("name", "{}", o.arg());
                plan.kept.push(Kept { role: s.role.clone(), name: name.clone(), reason });
                kept.push(name);
            }
            if default && role.default_app {
                let p = &def.packages;
                let action = Action::RoleDefault {
                    role: role.clone(),
                    app: def.name.clone(),
                    desktop: def.desktop.clone(),
                    packages: p.pacman.iter().chain(&p.aur).cloned().collect(),
                    flatpak: p.flatpak.clone(),
                };
                if let Check::Needed(d) | Check::Unknown(d) = checks.get(&action, sys) {
                    plan.defaults.push(DefaultChange { role: s.role.clone(), app: def.id.clone(), name: def.name.clone(), kept, action, detail: d });
                }
            }
        }
    }
    for r in &profile.remove {
        if sys.flatpaks.contains(r) {
            // (the helper only touches what is there for the whole PC)
            if sys.flatpaks_own.contains(r) {
                plan.warnings.push(t!("stays_own_flatpak", "{} stays: it is installed for your account only (flatpak uninstall --user {})", r.as_str(), r.as_str()));
            } else if !plan.remove.iter().any(|x| &x.package == r) {
                plan.remove.push(Removal { package: r.clone(), reason: t!("in_profile", "listed in the profile"), replaced_by: None, flatpak: true });
            }
            continue;
        }
        if sys.packages.contains_key(r) && !plan.remove.iter().any(|x| &x.package == r) {
            plan.remove.push(Removal { package: r.clone(), reason: t!("in_profile", "listed in the profile"), replaced_by: None, flatpak: false });
        }
    }

    // tweaks
    let mut incoming: BTreeSet<String> = pacman.iter().chain(aur.iter()).cloned().collect();
    // packages that tweaks install count as incoming for `when_installed` of later tweaks
    let mut profile_wants: BTreeSet<String> = BTreeSet::new();
    for tid in &ids {
        if let Some(t) = tweaks.iter().find(|t| &t.id == tid) {
            for a in &t.actions {
                if let Action::Packages { install, .. } = a {
                    incoming.extend(install.iter().cloned());
                    profile_wants.extend(install.iter().cloned());
                }
            }
        }
    }
    checks.incoming = incoming.iter().cloned().chain(flatpak.iter().cloned()).collect();
    // checks made before (for requires_apps) did not know what this plan installs
    checks.done.clear();
    // the same action in two selected tweaks (a bundle and its single steps, a firewall rule that an
    // app's setup adds too) is done once, where it first appears: action key -> tweak name
    let mut seen: HashMap<String, Text> = HashMap::new();
    // packages a tweak put in the transactions -> its name
    let mut pkg_by: HashMap<String, Text> = HashMap::new();
    // what follows the desktop's colours follows the ones this plan chooses
    let dark = ids.iter().filter_map(|id| tweaks.iter().find(|t| &t.id == id)).flat_map(|t| &t.actions).find_map(|a| match a {
        Action::Theme { kind, name, .. } if kind == "colors" => Some(crate::settings::dark_scheme(name)),
        _ => None,
    });
    for tid in &ids {
        let t = tweaks.iter().find(|t| &t.id == tid).ok_or_else(|| format!("profile '{}': unknown tweak '{tid}'", profile.name))?;
        if !t.applicable(sys, &incoming) {
            plan.tweaks_skipped.push((t.id.clone(), t!("needs_pkgs", "needs {}", t.needs(sys, &incoming).join(", "))));
            continue;
        }
        match t.precheck(sys) {
            Some(Check::Unavailable(why)) => {
                plan.tweaks_skipped.push((t.id.clone(), why));
                continue;
            }
            Some(_) => {
                plan.tweaks_ok.push(t.id.clone());
                continue;
            }
            None => {}
        }
        let mut steps = vec![];
        let mut idx = vec![];
        let mut covered_by: Option<Text> = None;
        let my_name = tweak_name(t);
        let mut unavailable = false;
        let missing = t.missing_part().is_some();
        let arrives = missing
            || t.requires_apps.iter().any(|id| plan.apps.iter().any(|a| &a.id == id))
            || t.actions.iter().any(|a| matches!(a, Action::Packages { install, .. } if install.iter().any(|p| !sys.installed(p))));
        // an AUR build can fail or be stopped: what is used then comes along from the repositories
        if missing && t.requires_apps.iter().any(|id| cat.app(id).is_some_and(|x| x.source == Source::Aur)) {
            for a in t.fallback.first().and_then(|id| tweaks.iter().find(|x| &x.id == id)).map(|x| x.actions.as_slice()).unwrap_or(&[]) {
                if let Action::Packages { install, .. } = a {
                    for p in install.iter().filter(|p| !sys.installed(p) && sys.repo_of.contains_key(*p)) {
                        if pacman.insert(p.clone()) {
                            pkg_by.insert(p.clone(), my_name.clone());
                            steps.push(t!("plan_spare", "install {} as well: used if {} cannot be built", p, t.missing_part().and_then(|p| p.split_once(':')).map_or("", |p| p.1)));
                        }
                    }
                }
            }
        }
        for (i, a) in t.actions.iter().enumerate() {
            let coloured = dark.and_then(|d| a.by_colours(Some(d)));
            let a = coloured.as_ref().unwrap_or(a);
            let key = a.dedup_key();
            if let Some(first) = seen.get(&key) {
                if first != &my_name && !matches!(checks.get(a, sys), Check::Ok) {
                    covered_by.get_or_insert_with(|| first.clone());
                }
                continue;
            }
            seen.insert(key, my_name.clone());
            match checks.get(a, sys) {
                // a theme's name is set, the theme is not here (an earlier installation failed): all
                // of the option again, or what stands in for it
                Check::Ok if missing && !a.needs_root() => {
                    steps.push(a.text());
                    idx.push(i);
                }
                Check::Ok => {}
                Check::Needed(d) => {
                    if let Action::Packages { install, remove } = a {
                        // only what no earlier tweak or app already puts in the transactions
                        let add: Vec<String> = install.iter().filter(|p| !sys.installed(p) && !pacman.contains(*p)).cloned().collect();
                        let rm: Vec<String> = remove.iter().filter(|p| sys.packages.contains_key(*p) && !plan.remove.iter().any(|x| &x.package == *p)).cloned().collect();
                        if add.is_empty() && rm.is_empty() {
                            let by = install.iter().chain(remove.iter()).find_map(|p| pkg_by.get(p)).cloned();
                            covered_by.get_or_insert_with(|| by.unwrap_or_else(|| t!("selected_apps", "the selected apps")));
                            continue;
                        }
                        steps.push(crate::tweaks::packages_text(&add, &rm));
                        for p in &add {
                            pkg_by.insert(p.clone(), my_name.clone());
                            pacman.insert(p.clone());
                        }
                        for r in rm {
                            pkg_by.insert(r.clone(), my_name.clone());
                            plan.remove.push(Removal { package: r, reason: t!("by_tweak", "tweak {}", Arg::data("tweak", &t.id, "name", &t.id)), replaced_by: None, flatpak: false });
                        }
                        continue;
                    }
                    if let Action::RemoveOrphans = a {
                        let said = crate::system::output("pacman", &["-Qdtq"], 15).unwrap_or_default();
                        let before = plan.remove.len();
                        for r in crate::tweaks::orphans(&said, crate::tweaks::named_packages()) {
                            // never an "orphan" the profile itself wants
                            if !(wanted.contains(r) || pacman.contains(r) || profile_wants.contains(r) || plan.remove.iter().any(|x| x.package == r)) {
                                plan.remove.push(Removal { package: r.to_string(), reason: t!("orphan", "orphan (no longer needed)"), replaced_by: None, flatpak: false });
                            }
                        }
                        // (a step that would do nothing came back after every run)
                        if plan.remove.len() > before {
                            steps.push(d);
                        }
                        continue;
                    }
                    steps.push(d);
                    if let Action::Drivers = a {
                        plan.drivers = true;
                        let root = std::path::Path::new("/");
                        if crate::guard::secure_boot(root) && crate::sensors::graphics_cards().iter().any(|c| c.vendor == "10de") {
                            plan.warnings.push(t!("drivers_secure_boot", "Secure Boot is on: an NVIDIA driver that is not signed for it will not load, and the screen may stay black after the restart. Switch Secure Boot off in the firmware first, or sign the driver"));
                        }
                        if !root.join("etc/snapper/configs/root").exists() {
                            plan.warnings.push(t!("drivers_no_snapshot", "no system snapshots are set up here, so there is no easy way back if the new driver does not work"));
                        }
                    }
                    idx.push(i);
                }
                // the program the task sets up comes with this very run: it can only be looked at
                // afterwards. Left out here, a new PC got the app without its settings.
                Check::Unknown(_) if arrives && matches!(a, Action::Task { .. }) => {
                    steps.push(a.text());
                    idx.push(i);
                }
                Check::Unknown(why) => plan.unknown.push((t.id.clone(), t!("action_why", "{}: {}", a.text(), why))),
                Check::Unavailable(why) => {
                    unavailable = true;
                    plan.tweaks_skipped.push((t.id.clone(), why));
                }
            }
        }
        if !steps.is_empty() {
            let root = idx.iter().any(|&i| t.actions[i].needs_root());
            plan.tweaks.push(TweakChange { id: t.id.clone(), name: t.name.clone(), root, risk: t.risk.clone(), steps, actions: idx });
        } else if let Some(by) = covered_by {
            plan.tweaks_covered.push((t.id.clone(), by));
        } else if !unavailable {
            plan.tweaks_ok.push(t.id.clone());
        }
    }
    // a login screen that matches the desktop as it is, not as this run leaves it
    for t in tweaks {
        if !plan.tweaks_ok.contains(&t.id) {
            continue;
        }
        let Some(i) = t.actions.iter().position(|a| matches!(a, Action::LoginScreen { .. })) else { continue };
        let changes: Vec<&Action> = plan.tweaks.iter().filter_map(|c| tweaks.iter().find(|x| x.id == c.id).map(|x| (c, x))).flat_map(|(c, x)| c.actions.iter().filter_map(|&i| x.actions.get(i))).collect();
        if let Some(step) = crate::login::check_after(&t.actions[i], &changes) {
            plan.tweaks_ok.retain(|id| id != &t.id);
            plan.tweaks.push(TweakChange { id: t.id.clone(), name: t.name.clone(), root: true, risk: t.risk.clone(), steps: vec![step], actions: vec![i] });
        }
    }
    for id in &setups {
        let app = cat.app(id).unwrap();
        let mut steps = vec![];
        let mut idx = vec![];
        for (i, a) in app.setup.iter().enumerate() {
            let key = a.dedup_key();
            if seen.contains_key(&key) {
                continue;
            }
            seen.insert(key, t!("app_setup", "{}: setup", app_arg(app)));
            if let Check::Needed(d) | Check::Unknown(d) = checks.get(a, sys) {
                steps.push(d);
                idx.push(i);
            }
        }
        if !idx.is_empty() {
            let root = idx.iter().any(|&i| app.setup[i].needs_root());
            plan.tweaks.push(TweakChange { id: format!("app:{id}"), name: format!("{}: setup", app.name), root, risk: risk_of(idx.iter().map(|&i| &app.setup[i])), steps, actions: idx });
        }
    }
    // the selection wins: a package that a chosen app keeps or brings is never removed, whatever
    // a profile's `remove` list (an old remembered profile) or a tweak says
    let mut dropped = vec![];
    // whoever asked for it: one protected package would make the helper refuse the whole job
    let warnings = &mut plan.warnings;
    plan.remove.retain(|r| {
        let keep = !r.flatpak && crate::job::protected(&r.package);
        if keep {
            warnings.push(t!("remove_protected", "{} stays: the system needs it", r.package.as_str()));
        }
        !keep
    });
    plan.remove.retain(|r| {
        let chosen = wanted.contains(&r.package) || pacman.contains(&r.package) || aur.contains(&r.package) || flatpak.contains(&r.package);
        if chosen {
            dropped.push(r.package.clone());
        }
        !chosen
    });
    // what something that stays needs, stays: pacman would refuse the whole step. (A replacement
    // may provide what is needed: that is only known once it is there.)
    let mut going: Vec<String> = plan.remove.iter().filter(|r| !r.flatpak).map(|r| r.package.clone()).collect();
    let held = sys.held_back(&mut going);
    plan.remove.retain(|r| {
        let by = held.iter().find(|(p, _)| *p == r.package).filter(|_| !r.flatpak && r.replaced_by.is_none());
        if let Some((p, by)) = by {
            plan.warnings.push(t!("stays_installed", "{} stays installed: {} depends on it", p.as_str(), by.join(", ")));
        }
        by.is_none()
    });
    for p in dropped {
        plan.warnings.push(t!("remove_chosen", "{} is not removed: a chosen app needs it", p.as_str()));
    }
    plan.pacman = pacman.into_iter().collect();
    plan.aur = aur.into_iter().collect();
    plan.flatpak = flatpak.into_iter().collect();
    Ok(plan)
}

impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Plan for profile: {}  (dry run, nothing changed)", self.profile)?;
        writeln!(f, "  apps: {} selected, {} already here, {} to install", self.apps_selected, self.apps_present, self.apps.len())?;
        if self.is_empty() {
            writeln!(f, "\n  ✓ Nothing to change: this system already matches the profile.")?;
        } else {
            if self.updates() {
                writeln!(f, "\n  0. update the system first (pacman -Syu)")?;
            }
            let list = |f: &mut fmt::Formatter<'_>, title: &str, v: &[String]| -> fmt::Result {
                if !v.is_empty() {
                    writeln!(f, "\n  {title} ({}):", v.len())?;
                    for chunk in v.chunks(6) {
                        writeln!(f, "     {}", chunk.join("  "))?;
                    }
                }
                Ok(())
            };
            if !self.apps.is_empty() {
                writeln!(f, "\n  Apps to install:")?;
                for a in &self.apps {
                    let why = a.needed_by.as_ref().map(|t| format!("  (needed by {t})")).unwrap_or_default();
                    writeln!(f, "     + {:34} via {:8} {}{why}", a.name, a.via, a.items.join(" "))?;
                }
            }
            list(f, "pacman (repositories)", &self.pacman)?;
            list(f, "paru (AUR)", &self.aur)?;
            list(f, "flatpak (Flathub)", &self.flatpak)?;
            for (id, url) in &self.webapps {
                writeln!(f, "\n  web app {id}: {url}")?;
            }
            if !self.remove.is_empty() {
                writeln!(f, "\n  Remove ({}):", self.remove.len())?;
                for r in &self.remove {
                    writeln!(f, "     - {:34} {}", r.package, r.reason)?;
                }
            }
            if !self.defaults.is_empty() {
                writeln!(f, "\n  Default apps ({}):", self.defaults.len())?;
                for d in &self.defaults {
                    let kept = if d.kept.is_empty() { String::new() } else { format!("  ({} stay installed)", d.kept.iter().map(Text::to_string).collect::<Vec<_>>().join(", ")) };
                    writeln!(f, "     * {:34} {}{kept}", d.role, d.name)?;
                }
            }
            if !self.tweaks.is_empty() {
                writeln!(f, "\n  Settings ({}):", self.tweaks.len())?;
                for t in &self.tweaks {
                    let badges = if t.risk.is_empty() { String::new() } else { format!("  [{}]", t.risk.join(", ")) };
                    writeln!(f, "     • {}{badges}", t.name)?;
                    for s in &t.steps {
                        writeln!(f, "         {s}")?;
                    }
                }
            }
            let pw = match (self.needs_root(), self.paru_asks_password()) {
                (true, true) => "yes (asked once; paru asks again in its terminal for the AUR packages)",
                (true, false) => "yes (asked once)",
                _ => "no",
            };
            writeln!(f, "\n  needs administrator rights: {pw}")?;
        }
        if !self.tweaks_ok.is_empty() {
            writeln!(f, "\n  settings already right: {}", self.tweaks_ok.join(", "))?;
        }
        if !self.tweaks_covered.is_empty() {
            let v: Vec<String> = self.tweaks_covered.iter().map(|(id, by)| format!("{id} (in {by})")).collect();
            writeln!(f, "  included in another selected setting: {}", v.join(", "))?;
        }
        if !self.tweaks_skipped.is_empty() {
            let v: Vec<String> = self.tweaks_skipped.iter().map(|(id, why)| format!("{id} ({why})")).collect();
            writeln!(f, "  not applicable here: {}", v.join(", "))?;
        }
        if !self.unknown.is_empty() {
            writeln!(f, "\n  Could not check without root:")?;
            for (id, d) in &self.unknown {
                writeln!(f, "     ? {id}: {d}")?;
            }
        }
        if !self.suggestions.is_empty() {
            writeln!(f, "\n  Suggestions (not in the plan):")?;
            for s in &self.suggestions {
                writeln!(f, "     ~ {s}")?;
            }
        }
        if !self.warnings.is_empty() {
            writeln!(f, "\n  Warnings:")?;
            for w in &self.warnings {
                writeln!(f, "     ! {w}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::LocalPkg;

    const CAT: &str = r#"
[[category]]
id = "x"
name = "X"
[[app]]
id = "thunar"
name = "Thunar"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["thunar", "gvfs"]
recommended = true
replaces = ["dolphin"]
[[app]]
id = "steam"
name = "Steam"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["steam"]
recommended = true
requires = ["fonts"]
[[app]]
id = "fonts"
name = "Fonts"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["noto-fonts"]
recommended = true
[[app]]
id = "bottles"
name = "Bottles"
description = "d"
category = "x"
source = "flatpak"
packages.flatpak = "com.usebottles.bottles"
packages.aur = ["bottles"]
recommended = true
[[preset]]
id = "p"
name = "P"
apps = ["thunar", "steam", "bottles"]
"#;

    fn sys(installed: &[&str]) -> System {
        let mut s = System { os_id: "cachyos".into(), os_like: vec!["arch".into()], has_flatpak: true, has_paru: true, ..Default::default() };
        for p in installed {
            s.packages.insert(p.to_string(), LocalPkg { version: "1".into(), explicit: true, ..Default::default() });
        }
        for p in ["thunar", "gvfs", "steam", "noto-fonts", "dolphin"] {
            s.repo_of.insert(p.into(), "extra".into());
        }
        s
    }

    const RIVALS: &str = r#"
[[category]]
id = "c"
name = "C"
[[app]]
id = "corectrl"
name = "CoreCtrl"
description = "d"
category = "c"
source = "repo"
packages.pacman = ["corectrl"]
recommended = false
conflicts = ["lact"]
[[app]]
id = "lact"
name = "LACT"
description = "d"
category = "c"
source = "repo"
packages.pacman = ["lact"]
recommended = true
caution = "careful"
overlaps = ["cooler"]
setup = [{ type = "service", unit = "andalus-no-such.service", state = "enabled" }]
[[app]]
id = "cooler"
name = "Cooler"
description = "d"
category = "c"
source = "repo"
packages.pacman = ["cooler"]
recommended = false
"#;

    fn rivals(chosen: &[&str], installed: &[&str]) -> (Vec<String>, String) {
        let cat = Catalog::parse(RIVALS).unwrap();
        let mut s = sys(installed);
        for p in ["corectrl", "lact", "cooler"] {
            s.repo_of.insert(p.into(), "extra".into());
        }
        let prof = Profile { name: "t".into(), apps: chosen.iter().map(|a| a.to_string()).collect(), ..Default::default() };
        let p = build(&prof, &cat, &[], &s).unwrap();
        (p.pacman.clone(), p.warnings.iter().map(|w| w.to_string()).collect::<Vec<_>>().join("\n"))
    }

    #[test]
    fn never_two_tools_that_fight_over_one_part() {
        // the one already here wins, though it was not chosen (its "conflicts" is written on either side)
        let (new, w) = rivals(&["corectrl"], &["lact"]);
        assert!(new.is_empty() && w.contains("CoreCtrl is left out: LACT is already"), "{new:?} {w}");
        let (new, w) = rivals(&["lact"], &["corectrl"]);
        assert!(new.is_empty() && w.contains("LACT is left out"), "{new:?} {w}");
        // swapped in one go: the old one leaves, the new one comes
        let cat = Catalog::parse(RIVALS).unwrap();
        let mut sy = sys(&["lact", "snapper"]);
        sy.repo_of.insert("corectrl".into(), "extra".into());
        let prof = Profile { name: "t".into(), apps: vec!["corectrl".into()], remove: vec!["lact".into(), "snapper".into()], ..Default::default() };
        let p = build(&prof, &cat, &[], &sy).unwrap();
        assert_eq!(p.pacman, ["corectrl"], "{:?}", p.warnings);
        assert_eq!(p.remove.iter().map(|r| r.package.as_str()).collect::<Vec<_>>(), ["lact"], "a protected package is never in the list");
        // two new ones: the recommended one
        let (new, w) = rivals(&["corectrl", "lact"], &[]);
        assert_eq!(new, ["lact"]);
        assert!(w.contains("CoreCtrl is left out: LACT was chosen too"), "{w}");
        // both here already: nothing is removed, only said
        let (new, w) = rivals(&["corectrl", "lact"], &["corectrl", "lact"]);
        assert!(new.is_empty() && w.contains("keep one"), "{w}");
    }

    #[test]
    fn an_overlap_and_a_danger_are_said_before_installing() {
        let (new, w) = rivals(&["cooler"], &["lact"]);
        assert_eq!(new, ["cooler"]);
        assert_eq!(w.matches("graphics card's fans").count(), 1, "{w}");
        let (_, w) = rivals(&["cooler", "lact"], &[]);
        assert_eq!(w.matches("graphics card's fans").count(), 1, "said once: {w}");
        assert!(w.contains("LACT: careful"), "{w}");
        let (_, w) = rivals(&["lact"], &["lact"]);
        assert!(!w.contains("careful"), "nothing new, nothing to say: {w}");
    }

    #[test]
    fn an_apps_setup_shows_its_badges() {
        let cat = Catalog::parse(RIVALS).unwrap();
        assert_eq!(risk_of(cat.app("lact").unwrap().setup.iter()), ["root", "service"]);
    }

    /// The owner's rule: nothing that sets voltage, clocks or fans comes unasked, and the tools that
    /// can are never without a word about it.
    #[test]
    fn hardware_tools_are_never_preselected() {
        let cat = Catalog::load().unwrap();
        for id in ["lact", "corectrl", "coolercontrol", "openrgb", "rog-control-center", "ohman"] {
            let a = cat.app(id).unwrap();
            assert!(!a.recommended, "{id} is recommended");
            assert!(!a.caution.is_empty(), "{id} has no caution");
            for p in &cat.presets {
                assert!(!cat.preset_apps(&p.id).unwrap().contains(id), "{id} is in preset {}", p.id);
            }
        }
        // and none of our settings writes kernel, driver or memory options
        for a in crate::tweaks::load().unwrap().iter().flat_map(|t| &t.actions).chain(cat.apps.iter().flat_map(|a| &a.setup)) {
            if let Action::File { path, .. } = a {
                assert!(!["sysctl", "modprobe", "modules-load", "udev", "zram", "limits.d", "cmdline", "grub"].iter().any(|w| path.contains(w)), "{path}");
            }
            if let Action::Service { unit, .. } = a {
                assert_ne!(unit, "coolercontrold.service");
            }
        }
    }

    /// Its maker's installer runs as root from the net: Andalus says so and does nothing.
    #[test]
    fn an_app_with_its_own_installer_is_never_planned() {
        let cat = Catalog::load().unwrap();
        let own: Vec<String> = cat.apps.iter().filter(|a| a.source == Source::Own).map(|a| a.id.clone()).collect();
        assert!(own.contains(&"ohman".to_string()));
        for id in own {
            assert!(!cat.app(&id).unwrap().recommended, "{id}");
            let prof = Profile { name: "t".into(), apps: vec![id.clone()], ..Default::default() };
            let p = build(&prof, &cat, &[], &sys(&[])).unwrap();
            assert!(p.apps.is_empty() && p.pacman.is_empty() && p.aur.is_empty() && p.flatpak.is_empty(), "{id}");
            assert!(p.warnings.iter().any(|w| w.to_string().contains("does not run")), "{id}");
        }
    }

    #[test]
    fn installs_missing_and_replaces() {
        let cat = Catalog::parse(CAT).unwrap();
        let prof = Profile { name: "t".into(), presets: vec!["p".into()], replace_defaults: true, ..Default::default() };
        let plan = build(&prof, &cat, &[], &sys(&["thunar", "dolphin"])).unwrap();
        assert_eq!(plan.pacman, vec!["gvfs", "noto-fonts", "steam"], "missing parts + requires");
        assert_eq!(plan.flatpak, vec!["com.usebottles.bottles"]);
        assert_eq!(plan.remove.len(), 1);
        assert_eq!(plan.remove[0].package, "dolphin");
        assert!(!plan.is_empty());
    }

    #[test]
    fn provider_of_a_kept_app_is_not_removed() {
        let cat = Catalog::parse(&CAT.replace("replaces = [\"dolphin\"]", "replaces = [\"thunar-bin\"]")).unwrap();
        let prof = Profile { name: "t".into(), apps: vec!["thunar".into()], replace_defaults: true, ..Default::default() };
        let mut s = sys(&["thunar-bin", "gvfs"]);
        s.provides.insert("thunar".into(), vec!["thunar-bin".into()]);
        let plan = build(&prof, &cat, &[], &s).unwrap();
        assert!(plan.remove.is_empty(), "{plan}");
        assert_eq!(plan.suggestions.len(), 1);
    }

    #[test]
    fn matching_system_gives_empty_plan() {
        let cat = Catalog::parse(CAT).unwrap();
        let prof = Profile { name: "t".into(), presets: vec!["p".into()], replace_defaults: true, ..Default::default() };
        // bottles from the AUR counts as installed too
        let plan = build(&prof, &cat, &[], &sys(&["thunar", "gvfs", "steam", "noto-fonts", "bottles"])).unwrap();
        assert!(plan.is_empty(), "{plan}");
        assert_eq!(plan.apps_present, 4);
    }

    #[test]
    fn a_cachyos_only_package_falls_back_to_the_aur() {
        let cat = Catalog::parse(r#"
[[category]]
id = "x"
name = "X"
[[app]]
id = "bibata"
name = "Bibata"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["bibata-cursor-theme"]
packages.aur_fallback = ["bibata-cursor-theme-bin"]
recommended = false
"#)
        .unwrap();
        let prof = Profile { name: "t".into(), apps: vec!["bibata".into()], ..Default::default() };
        // plain Arch: not in the repos, so the AUR build
        let plan = build(&prof, &cat, &[], &sys(&[])).unwrap();
        assert!(plan.pacman.is_empty() && plan.aur == vec!["bibata-cursor-theme-bin"], "{plan}");
        // CachyOS: the repo package
        let mut s = sys(&[]);
        s.repo_of.insert("bibata-cursor-theme".into(), "cachyos".into());
        let plan = build(&prof, &cat, &[], &s).unwrap();
        assert!(plan.aur.is_empty() && plan.pacman == vec!["bibata-cursor-theme"], "{plan}");
        // the AUR build installed counts as the app
        assert_eq!(installed_via(&cat.apps[0], &sys(&["bibata-cursor-theme-bin"])), Some("aur"));
        assert!(build(&prof, &cat, &[], &sys(&["bibata-cursor-theme-bin"])).unwrap().is_empty());
    }

    const AUR_CAT: &str = r#"
[[category]]
id = "x"
name = "X"
[[app]]
id = "klassy"
name = "Klassy"
description = "d"
category = "x"
source = "aur"
packages.aur = ["klassy"]
recommended = true
"#;

    fn group_tweak(id: &str, apps: &[&str]) -> Tweak {
        let mut t: Tweak = toml::from_str(&format!("id = \"{id}\"\nname = \"{id} name\"\ndescription = \"d\"\ncategory = \"desktop\"\n[[action]]\ntype = \"group_add\"\ngroup = \"gamemode\"\n")).unwrap();
        t.requires_apps = apps.iter().map(|s| s.to_string()).collect();
        t
    }

    #[test]
    fn a_tweak_brings_the_apps_it_needs_and_paru() {
        let cat = Catalog::parse(AUR_CAT).unwrap();
        let tw = vec![group_tweak("desk", &["klassy"])];
        let prof = Profile { name: "t".into(), tweaks: vec!["desk".into()], ..Default::default() };
        let mut s = sys(&[]);
        s.has_paru = false;
        let plan = build(&prof, &cat, &tw, &s).unwrap();
        assert_eq!(plan.aur, vec!["klassy"]);
        assert!(plan.pacman.contains(&"paru".to_string()), "{plan}");
        assert_eq!(plan.apps[0].needed_by.as_ref().map(|t| t.to_string()).as_deref(), Some("desk name"));
        // already picked by the profile: no reason, no second entry
        let prof2 = Profile { apps: vec!["klassy".into()], ..prof.clone() };
        let plan = build(&prof2, &cat, &tw, &s).unwrap();
        assert_eq!(plan.apps.len(), 1);
        assert!(plan.apps[0].needed_by.is_none());
        // the tweak is already applied: nothing to bring
        s.groups.insert("gamemode".into());
        let plan = build(&prof, &cat, &tw, &s).unwrap();
        assert!(plan.is_empty(), "{plan}");
    }

    /// A new PC: the task of an option cannot say anything about a program that this run brings. It
    /// must run all the same, or the program arrives without its settings.
    #[test]
    fn a_task_whose_program_comes_with_the_run_is_planned() {
        let cat = Catalog::parse(AUR_CAT).unwrap();
        let task = |id: &str, more: &str| -> Tweak { toml::from_str(&format!("id = \"{id}\"\nname = \"{id}\"\ndescription = \"d\"\ncategory = \"look\"\n{more}\n[[action]]\ntype = \"task\"\nscript = \"cannot-tell-{id}.sh\"\n")).unwrap() };
        let tw = vec![task("files", "[[action]]\ntype = \"packages\"\ninstall = [\"thunar\"]"), task("aur", "requires_apps = [\"klassy\"]"), task("alone", "")];
        let prof = Profile { name: "t".into(), tweaks: tw.iter().map(|t| t.id.clone()).collect(), ..Default::default() };
        let plan = build(&prof, &cat, &tw, &sys(&[])).unwrap();
        let of = |p: &Plan, id: &str| p.tweaks.iter().find(|t| t.id == id).map(|t| t.actions.clone());
        assert_eq!(of(&plan, "files"), Some(vec![1]), "{plan}");
        assert_eq!(of(&plan, "aur"), Some(vec![0]), "{plan}");
        assert_eq!(of(&plan, "alone"), None, "nothing arrives: still not known");
        // all of it here already: a check that cannot tell is only said
        let plan = build(&prof, &cat, &tw, &sys(&["thunar", "klassy"])).unwrap();
        assert!(plan.tweaks.is_empty() && plan.unknown.len() == 3, "{plan}");
    }

    #[test]
    fn the_same_action_in_two_tweaks_is_planned_once() {
        let cat = Catalog::parse(AUR_CAT).unwrap();
        let tw = vec![group_tweak("bundle", &[]), group_tweak("single", &[])];
        let prof = Profile { name: "t".into(), tweaks: vec!["bundle".into(), "single".into()], ..Default::default() };
        let plan = build(&prof, &cat, &tw, &sys(&[])).unwrap();
        assert_eq!(plan.tweaks.len(), 1, "{plan}");
        assert_eq!(plan.tweaks[0].id, "bundle", "in the first position");
        assert_eq!(plan.tweaks_covered.iter().map(|(a, b)| (a.clone(), b.to_string())).collect::<Vec<_>>(), vec![("single".to_string(), "bundle name".to_string())]);
        // an app's setup that a selected tweak already does (LocalSend's firewall rule) is not repeated
        let cat = Catalog::parse(&AUR_CAT.replace("recommended = true", "recommended = true\nsetup = [{ type = \"group_add\", group = \"gamemode\" }]")).unwrap();
        let prof = Profile { name: "t".into(), apps: vec!["klassy".into()], tweaks: vec!["bundle".into()], ..Default::default() };
        let plan = build(&prof, &cat, &tw, &sys(&[])).unwrap();
        assert_eq!(plan.tweaks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["bundle"], "{plan}");
    }

    // apps with roles; package names that exist nowhere, so no check finds a real .desktop file
    const ROLE_CAT: &str = r#"
[[category]]
id = "x"
name = "X"
[[role]]
id = "terminal"
name = "Terminal"
kde = "terminal"
order = 1
[[role]]
id = "video-player"
name = "Video player"
prefix = ["video/"]
order = 2
[[app]]
id = "termx"
name = "TermX"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["andalus-test-termx"]
recommended = true
role = "terminal"
[[app]]
id = "termy"
name = "TermY"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["andalus-test-termy"]
recommended = false
role = "terminal"
[[app]]
id = "vidx"
name = "VidX"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["andalus-test-vidx"]
recommended = true
role = "video-player"
[[preinstalled]]
id = "konsole"
name = "Konsole"
role = "terminal"
packages = ["andalus-test-konsole"]
[[preinstalled]]
id = "haruna"
name = "Haruna"
role = "video-player"
packages = ["andalus-test-haruna"]
"#;

    fn role_sys(installed: &[&str]) -> System {
        let mut s = sys(installed);
        for p in ["andalus-test-termx", "andalus-test-termy", "andalus-test-vidx"] {
            s.repo_of.insert(p.into(), "extra".into());
        }
        s
    }

    fn role_profile(apps: &[&str]) -> Profile {
        Profile { name: "t".into(), apps: apps.iter().map(|s| s.to_string()).collect(), replace_defaults: true, set_defaults: true, ..Default::default() }
    }

    #[test]
    fn a_chosen_terminal_replaces_the_installed_one_and_becomes_the_default() {
        let cat = Catalog::parse(ROLE_CAT).unwrap();
        let s = role_sys(&["andalus-test-konsole", "andalus-test-haruna"]);
        let plan = build(&role_profile(&["termx"]), &cat, &[], &s).unwrap();
        assert_eq!(plan.pacman, ["andalus-test-termx"]);
        assert_eq!(plan.remove.len(), 1, "{plan}");
        assert_eq!(plan.remove[0].package, "andalus-test-konsole");
        assert_eq!(plan.remove[0].reason.to_string(), "replaced by TermX");
        assert_eq!(plan.defaults.len(), 1, "one default per chosen role, none for the video role nobody chose");
        assert_eq!(plan.defaults[0].role, "terminal");
        assert!(matches!(&plan.defaults[0].action, Action::RoleDefault { app, .. } if app == "TermX"));
        assert!(!plan.needs_root() || !plan.pacman.is_empty());
        // the default is a user step after the tweaks
        let w = crate::apply::prepare(&plan, &[], &cat);
        assert_eq!(w.user.len(), 1);
        assert!(matches!(w.user[0].action, Action::RoleDefault { .. }));
        assert!(w.job.ops.iter().any(|o| matches!(o, crate::job::RootOp::Remove { packages } if packages == &["andalus-test-konsole"])));
    }

    #[test]
    fn a_kept_app_stays_and_only_loses_the_default() {
        let cat = Catalog::parse(ROLE_CAT).unwrap();
        let s = role_sys(&["andalus-test-konsole"]);
        let prof = Profile { keep: vec!["konsole".into()], ..role_profile(&["termx"]) };
        let plan = build(&prof, &cat, &[], &s).unwrap();
        assert!(plan.remove.is_empty(), "{plan}");
        assert_eq!(plan.kept.len(), 1);
        assert_eq!((plan.kept[0].name.to_string(), plan.kept[0].reason.to_string()), ("Konsole".into(), "kept".into()));
        assert_eq!(plan.defaults[0].kept.iter().map(Text::to_string).collect::<Vec<_>>(), ["Konsole"]);
        // without replace_defaults nothing is removed either, but the default still changes
        let prof = Profile { replace_defaults: false, ..role_profile(&["termx"]) };
        let plan = build(&prof, &cat, &[], &s).unwrap();
        assert!(plan.remove.is_empty() && plan.defaults.len() == 1, "{plan}");
    }

    #[test]
    fn only_the_named_roles_change_their_default() {
        let cat = Catalog::parse(ROLE_CAT).unwrap();
        let s = role_sys(&["andalus-test-konsole"]);
        let mut prof = Profile { replace_defaults: false, set_defaults: false, ..role_profile(&["termx"]) };
        let plan = build(&prof, &cat, &[], &s).unwrap();
        assert!(plan.defaults.is_empty() && plan.kept.is_empty() && plan.remove.is_empty(), "{plan}");
        prof.defaults.insert("terminal".into(), "termx".into());
        let plan = build(&prof, &cat, &[], &s).unwrap();
        assert!(plan.defaults.len() == 1 && plan.remove.is_empty(), "{plan}");
    }

    #[test]
    fn several_chosen_apps_of_a_role_one_default_no_removal_between_them() {
        let cat = Catalog::parse(ROLE_CAT).unwrap();
        let s = role_sys(&["andalus-test-konsole", "andalus-test-termy"]);
        let mut prof = role_profile(&["termx", "termy"]);
        let plan = build(&prof, &cat, &[], &s).unwrap();
        assert_eq!(plan.remove.iter().map(|r| r.package.as_str()).collect::<Vec<_>>(), ["andalus-test-konsole"], "a chosen app is never removed");
        assert!(matches!(&plan.defaults[0].action, Action::RoleDefault { app, .. } if app == "TermX"), "the recommended one by default");
        prof.defaults.insert("terminal".into(), "termy".into());
        let plan = build(&prof, &cat, &[], &s).unwrap();
        assert_eq!(plan.defaults.len(), 1);
        assert!(matches!(&plan.defaults[0].action, Action::RoleDefault { app, .. } if app == "TermY"), "the user's pick");
        assert_eq!(plan.remove.iter().filter(|r| r.reason.to_string() == "replaced by TermY").count(), 1);
    }

    #[test]
    fn an_app_another_package_needs_is_kept_with_a_warning() {
        let cat = Catalog::parse(ROLE_CAT).unwrap();
        let mut s = role_sys(&["andalus-test-konsole", "andalus-test-meta"]);
        s.packages.get_mut("andalus-test-meta").unwrap().depends = vec!["andalus-test-konsole".into()];
        let plan = build(&role_profile(&["termx"]), &cat, &[], &s).unwrap();
        assert!(plan.remove.is_empty(), "{plan}");
        assert_eq!(plan.kept[0].reason.to_string(), "needed by andalus-test-meta");
        assert_eq!(plan.warnings.len(), 1);
    }

    #[test]
    fn what_is_needed_stays_and_a_flatpak_can_go() {
        let c = Catalog::parse(CAT).unwrap();
        let mut s = sys(&["codec", "player", "alone"]);
        s.packages.get_mut("player").unwrap().depends = vec!["codec".into()];
        s.flatpaks = ["org.a.App", "org.b.Own"].map(String::from).into();
        s.flatpaks_own = ["org.b.Own".to_string()].into();
        let remove = ["codec", "alone", "org.a.App", "org.b.Own"].map(String::from).to_vec();
        let p = Profile { name: "x".into(), remove, ..Default::default() };
        let plan = build(&p, &c, &[], &s).unwrap();
        assert_eq!(plan.remove.iter().map(|r| (r.package.as_str(), r.flatpak)).collect::<Vec<_>>(), [("alone", false), ("org.a.App", true)]);
        let w = plan.warnings.iter().map(|w| w.to_string()).collect::<Vec<_>>().join("|");
        assert!(w.contains("codec stays installed: player depends on it") && w.contains("org.b.Own stays"), "{w}");
        // together with what needs it, it goes
        let p = Profile { name: "x".into(), remove: vec!["codec".into(), "player".into()], ..Default::default() };
        assert_eq!(build(&p, &c, &[], &s).unwrap().remove.len(), 2);
    }

    #[test]
    fn a_chosen_app_is_never_removed() {
        // a remembered profile that once removed Thunar and now has it again (presets + remove)
        let cat = Catalog::parse(CAT).unwrap();
        let prof = Profile { name: "t".into(), presets: vec!["p".into()], remove: vec!["thunar".into(), "gvfs".into(), "dolphin".into()], ..Default::default() };
        let plan = build(&prof, &cat, &[], &sys(&["thunar", "gvfs", "steam", "noto-fonts", "bottles", "dolphin"])).unwrap();
        assert_eq!(plan.remove.iter().map(|r| r.package.as_str()).collect::<Vec<_>>(), ["dolphin"], "{plan}");
        assert_eq!(plan.warnings.len(), 2, "{plan}");
        // not installed yet and listed for removal: installed, not removed
        let plan = build(&prof, &cat, &[], &sys(&["dolphin"])).unwrap();
        assert!(plan.pacman.contains(&"thunar".to_string()));
        assert!(!plan.remove.iter().any(|r| r.package == "thunar"), "{plan}");
    }

    #[test]
    fn roles_do_nothing_unless_asked() {
        // the reference profile: replace_defaults only, nothing of the role installed: empty plan
        let cat = Catalog::parse(ROLE_CAT).unwrap();
        let prof = Profile { name: "t".into(), apps: vec!["termx".into()], replace_defaults: true, ..Default::default() };
        let plan = build(&prof, &cat, &[], &role_sys(&["andalus-test-termx"])).unwrap();
        assert!(plan.is_empty(), "{plan}");
    }
}
