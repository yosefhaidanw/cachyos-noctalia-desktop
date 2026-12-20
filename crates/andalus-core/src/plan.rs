//! Profile + catalog + tweaks + probed system → the changes that would be needed (a dry run).
//!
//! The plan is what the review page shows and what the root helper will execute (phase 3), in
//! this order: full system update (`pacman -Syu`, never `-Sy` alone), one pacman transaction, one
//! paru transaction, one flatpak transaction, web apps, removals, tweaks, post-install steps.
use crate::catalog::{App, Catalog, Source};
use crate::profile::Profile;
use crate::system::System;
use crate::tweaks::{Check, Tweak};
use crate::{data, Result};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fmt;

#[derive(Debug, Clone, Serialize)]
pub struct AppChange {
    pub id: String,
    pub name: String,
    /// "repo" | "aur" | "flatpak" | "webapp"
    pub via: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Removal {
    pub package: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TweakChange {
    pub id: String,
    pub name: String,
    pub root: bool,
    pub risk: Vec<String>,
    pub steps: Vec<String>,
    /// indices of the tweak's actions that need applying (package actions are merged into the
    /// pacman / remove transactions instead)
    pub actions: Vec<usize>,
}

#[derive(Debug, Default, Serialize)]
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
    pub tweaks: Vec<TweakChange>,
    pub tweaks_ok: Vec<String>,
    pub tweaks_skipped: Vec<String>,
    pub unknown: Vec<(String, String)>,
    pub warnings: Vec<String>,
    /// optional improvements (not part of the plan): e.g. an AUR build the repos now ship
    pub suggestions: Vec<String>,
}

impl Plan {
    /// Nothing to change (checks that could not be made are listed separately).
    pub fn is_empty(&self) -> bool {
        self.pacman.is_empty()
            && self.aur.is_empty()
            && self.flatpak.is_empty()
            && self.webapps.is_empty()
            && self.remove.is_empty()
            && self.tweaks.is_empty()
    }

    pub fn needs_root(&self) -> bool {
        !self.pacman.is_empty() || !self.remove.is_empty() || self.tweaks.iter().any(|t| t.root)
    }
}

/// Is a web app (Brave PWA) set up: a launcher or a Brave policy mentions its URL host.
fn webapp_installed(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or(url);
    let dirs = [data::home().join(".local/share/applications"), "/etc/brave/policies/managed".into()];
    dirs.iter().any(|d| {
        std::fs::read_dir(d)
            .map(|rd| rd.flatten().any(|e| std::fs::read_to_string(e.path()).is_ok_and(|t| t.contains(host))))
            .unwrap_or(false)
    })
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
    if !p.flatpak.is_empty() && sys.flatpaks.contains(&p.flatpak) {
        return Some("flatpak");
    }
    if let Some(w) = &app.webapp {
        if webapp_installed(&w.url) {
            return Some("webapp");
        }
    }
    None
}

pub fn build(profile: &Profile, cat: &Catalog, tweaks: &[Tweak], sys: &System) -> Result<Plan> {
    let mut plan = Plan { profile: profile.name.clone(), ..Default::default() };
    if !sys.is_arch() {
        plan.warnings.push(format!("{}: only Arch-based systems have a backend so far", sys.os_name));
    }
    let selected = profile.selected_apps(cat)?;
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
        for c in &app.conflicts {
            if selected.contains(c) && id < c {
                plan.warnings.push(format!("{} and {} conflict: keep one", app.name, cat.app(c).map_or(c.as_str(), |a| &a.name)));
            }
        }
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
                plan.suggestions.push(format!(
                    "{}: installed as {} (outside the repos); the repos ship {} now (pacman -S {} replaces it)",
                    app.name,
                    real.join(" "),
                    app.packages.pacman.join(" "),
                    app.packages.pacman.join(" ")
                ));
            }
            continue;
        }
        let p = &app.packages;
        let (via, items): (&str, Vec<String>) = match app.source {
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
                plan.warnings.push(format!("{}: nothing to install it from", app.name));
                continue;
            }
        };
        match via {
            "repo" => {
                for x in &items {
                    if !sys.repo_of.contains_key(x) {
                        plan.warnings.push(format!("{}: package '{x}' is not in the enabled repositories", app.name));
                    }
                }
                wanted.extend(p.pacman.iter().cloned());
                pacman.extend(items.iter().cloned());
            }
            "aur" => {
                wanted.extend(p.aur.iter().cloned());
                aur.extend(items.iter().cloned());
            }
            "flatpak" => {
                flatpak.extend(items.iter().cloned());
            }
            _ => plan.webapps.push((app.id.clone(), items[0].clone())),
        }
        plan.apps.push(AppChange { id: app.id.clone(), name: app.name.clone(), via: via.into(), items });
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
        plan.warnings.push("web apps open in Brave, which is not installed or selected".into());
    }

    // removals: what the chosen apps replace, plus the profile's own list
    if profile.replace_defaults {
        for id in &selected {
            let app = cat.app(id).unwrap();
            for r in &app.replaces {
                if sys.packages.contains_key(r) && !wanted.contains(r) && !plan.remove.iter().any(|x| &x.package == r) {
                    plan.remove.push(Removal { package: r.clone(), reason: format!("replaced by {}", app.name) });
                }
            }
        }
    }
    for r in &profile.remove {
        if sys.packages.contains_key(r) && !plan.remove.iter().any(|x| &x.package == r) {
            plan.remove.push(Removal { package: r.clone(), reason: "listed in the profile".into() });
        }
    }

    // tweaks
    let mut incoming: BTreeSet<String> = pacman.iter().chain(aur.iter()).cloned().collect();
    // packages that tweaks install count as incoming for `when_installed` of later tweaks
    let mut profile_wants: BTreeSet<String> = BTreeSet::new();
    for tid in &profile.tweaks {
        if let Some(t) = tweaks.iter().find(|t| &t.id == tid) {
            for a in &t.actions {
                if let crate::tweaks::Action::Packages { install, .. } = a {
                    incoming.extend(install.iter().cloned());
                    profile_wants.extend(install.iter().cloned());
                }
            }
        }
    }
    for tid in &profile.tweaks {
        let t = tweaks.iter().find(|t| &t.id == tid).ok_or_else(|| format!("profile '{}': unknown tweak '{tid}'", profile.name))?;
        if !t.applicable(sys, &incoming) {
            plan.tweaks_skipped.push(format!("{} (needs {})", t.id, t.when_installed.join(", ")));
            continue;
        }
        let mut steps = vec![];
        let mut idx = vec![];
        for (i, a) in t.actions.iter().enumerate() {
            match a.check(sys) {
                Check::Ok => {}
                Check::Needed(d) => {
                    steps.push(d);
                    if let crate::tweaks::Action::Packages { install, remove } = a {
                        pacman.extend(install.iter().filter(|p| !sys.installed(p)).cloned());
                        for r in remove.iter().filter(|p| sys.packages.contains_key(*p)) {
                            if !plan.remove.iter().any(|x| &x.package == r) {
                                plan.remove.push(Removal { package: r.clone(), reason: format!("tweak {}", t.id) });
                            }
                        }
                    } else if let crate::tweaks::Action::RemoveOrphans = a {
                        for r in crate::system::output("pacman", &["-Qdtq"], 15).unwrap_or_default().split_whitespace() {
                            // never an "orphan" the profile itself wants (a desktop font nothing depends on)
                            if wanted.contains(r) || pacman.contains(r) || profile_wants.contains(r) {
                                continue;
                            }
                            if !crate::job::protected(r) && !plan.remove.iter().any(|x| x.package == r) {
                                plan.remove.push(Removal { package: r.to_string(), reason: "orphan (no longer needed)".into() });
                            }
                        }
                    } else {
                        idx.push(i);
                    }
                }
                Check::Unknown(why) => plan.unknown.push((t.id.clone(), format!("{}: {why}", a.describe()))),
            }
        }
        if steps.is_empty() {
            plan.tweaks_ok.push(t.id.clone());
        } else {
            let root = idx.iter().any(|&i| t.actions[i].needs_root());
            plan.tweaks.push(TweakChange { id: t.id.clone(), name: t.name.clone(), root, risk: t.risk.clone(), steps, actions: idx });
        }
    }
    for id in &setups {
        let app = cat.app(id).unwrap();
        let mut steps = vec![];
        let mut idx = vec![];
        for (i, a) in app.setup.iter().enumerate() {
            if let Check::Needed(d) | Check::Unknown(d) = a.check(sys) {
                steps.push(d);
                idx.push(i);
            }
        }
        if !idx.is_empty() {
            let root = idx.iter().any(|&i| app.setup[i].needs_root());
            plan.tweaks.push(TweakChange { id: format!("app:{id}"), name: format!("{}: setup", app.name), root, risk: vec![], steps, actions: idx });
        }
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
            if !self.pacman.is_empty() || !self.aur.is_empty() {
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
                    writeln!(f, "     + {:34} via {:8} {}", a.name, a.via, a.items.join(" "))?;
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
            writeln!(f, "\n  needs administrator rights: {}", if self.needs_root() { "yes (asked once)" } else { "no" })?;
        }
        if !self.tweaks_ok.is_empty() {
            writeln!(f, "\n  settings already right: {}", self.tweaks_ok.join(", "))?;
        }
        if !self.tweaks_skipped.is_empty() {
            writeln!(f, "  not applicable here: {}", self.tweaks_skipped.join(", "))?;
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
            s.packages.insert(p.to_string(), LocalPkg { version: "1".into(), explicit: true });
        }
        for p in ["thunar", "gvfs", "steam", "noto-fonts", "dolphin"] {
            s.repo_of.insert(p.into(), "extra".into());
        }
        s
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
}
