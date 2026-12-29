//! Roles: the job an app does (browser, terminal, file manager, ...), from `data/catalog/roles.toml`.
//!
//! Choosing an app with a role makes it the **default for that role** (a [`Action::RoleDefault`]
//! step on the user side), and every other installed app of the same role is offered for removal:
//! catalog apps that are installed but not chosen, and the distribution's own apps the catalog does
//! not list ([`Preinstalled`]: Konsole, Haruna, KWrite, ...). An app the user keeps stays installed
//! and simply stops being the default.
//!
//! [`Action::RoleDefault`]: crate::tweaks::Action::RoleDefault
use crate::catalog::Catalog;
use crate::system::{output, System};
use crate::data;
use crate::l10n::{Arg, Lang};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub order: i32,
    /// MIME types this role is the default for (the app's own .desktop file must list them)
    #[serde(default)]
    pub mime: Vec<String>,
    /// whole MIME families ("image/"): the types of it that the app's .desktop file lists
    #[serde(default)]
    pub prefix: Vec<String>,
    /// also a KDE setting: "browser" (kdeglobals BrowserApplication) or "terminal"
    /// (TerminalApplication + TerminalService)
    #[serde(default)]
    pub kde: String,
    /// false when there is no such thing as a default app for it (a system monitor): choosing one
    /// only offers to remove the others
    #[serde(default = "yes")]
    pub default_app: bool,
    /// one type that tells which app is the default now (profile export)
    #[serde(default)]
    pub probe: String,
    /// every type in `mime` goes to the app, whether its .desktop file lists it or not (a browser:
    /// Brave's file lists http/https only under one of its actions)
    #[serde(default)]
    pub all_types: bool,
}

impl Role {
    pub fn wants(&self, mime: &str) -> bool {
        self.mime.iter().any(|m| m == mime) || self.prefix.iter().any(|p| mime.starts_with(p.as_str()))
    }

    /// The role's name in `l` (`role.<id>.name` in data/i18n).
    pub fn name_in(&self, l: Lang) -> &str {
        crate::l10n::field(l, "role", &self.id, "name", &self.name)
    }

    /// The role's name as an engine-text argument.
    pub fn arg(&self) -> Arg {
        Arg::data("role", &self.id, "name", &self.name)
    }
}

impl Preinstalled {
    /// Brands stay as they are; descriptive names ("Videos (GNOME)") are translated
    /// (`distro.<id>.name`).
    pub fn name_in(&self, l: Lang) -> &str {
        crate::l10n::field(l, "distro", &self.id, "name", &self.name)
    }
}

/// An app a distribution installs that the catalog does not list.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preinstalled {
    pub id: String,
    pub name: String,
    pub role: String,
    pub packages: Vec<String>,
    #[serde(default)]
    pub icon: String,
    /// distributions that ship it (informational)
    #[serde(default)]
    pub distro: Vec<String>,
}

/// Another installed app of a role the user chose an app for.
#[derive(Debug, Clone, Serialize)]
pub struct Other {
    /// catalog app id, or the [`Preinstalled`] id
    pub id: String,
    pub name: String,
    pub icon: String,
    /// "repo" | "aur" | "flatpak" | "webapp" | "distro" (a preinstalled app)
    pub via: String,
    /// the packages that removing it takes (its main package; empty for a Flatpak or web app)
    pub packages: Vec<String>,
    /// installed packages that depend on it: pacman would refuse to remove it
    pub needed_by: Vec<String>,
}

impl Other {
    /// Its name as an engine-text argument (a catalog app's or a distribution app's).
    pub fn arg(&self) -> Arg {
        let kind = if self.via == "distro" { "distro" } else { "app" };
        Arg::data(kind, &self.id, "name", &self.name)
    }

    /// Its name in `l`.
    pub fn name_in(&self, l: Lang) -> &str {
        let kind = if self.via == "distro" { "distro" } else { "app" };
        crate::l10n::field(l, kind, &self.id, "name", &self.name)
    }

    pub fn removable(&self) -> bool {
        !self.packages.is_empty() && self.needed_by.is_empty()
    }
}

/// One role of the selection: the chosen apps, which of them is the default, and the other
/// installed apps of the role.
#[derive(Debug, Clone, Serialize)]
pub struct RoleSet {
    pub role: String,
    /// chosen catalog apps of this role, in catalog order
    pub chosen: Vec<String>,
    /// the one that becomes the default
    pub default: String,
    pub others: Vec<Other>,
}

/// The roles of `selected`: for each role with at least one chosen app, the default (the one
/// `defaults` names when it is chosen; else the reference PC's, then a recommended one, then the
/// first in the catalog) and the other installed apps of that role.
pub fn role_sets(cat: &Catalog, sys: &System, selected: &BTreeSet<String>, defaults: &BTreeMap<String, String>) -> Vec<RoleSet> {
    // packages the selection keeps or brings: never offered for removal (KWrite comes with Kate)
    let mut wanted: BTreeSet<String> = BTreeSet::new();
    for id in selected {
        if let Some(a) = cat.app(id) {
            for p in a.packages.pacman.iter().chain(&a.packages.aur) {
                wanted.insert(p.clone());
                wanted.extend(sys.satisfied_by(p));
            }
        }
    }
    let mut out = vec![];
    for role in &cat.roles {
        let chosen: Vec<&crate::catalog::App> = cat.apps.iter().filter(|a| a.role.as_deref() == Some(role.id.as_str()) && selected.contains(&a.id)).collect();
        if chosen.is_empty() {
            continue;
        }
        let default = match defaults.get(&role.id) {
            Some(d) if chosen.iter().any(|a| &a.id == d) => d.clone(),
            _ => {
                let mut c = chosen.clone();
                // stable: catalog order breaks ties
                c.sort_by_key(|a| (!a.installed_on_reference, !a.recommended));
                c[0].id.clone()
            }
        };
        let mut others: Vec<Other> = vec![];
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for a in cat.apps.iter().filter(|a| a.role.as_deref() == Some(role.id.as_str()) && !selected.contains(&a.id)) {
            // installed = its main package is (a distribution installs Dolphin without the
            // thumbnailers the catalog adds), or its Flatpak / web app
            let p = &a.packages;
            let (via, main) = if p.pacman.first().is_some_and(|x| sys.installed(x)) {
                ("repo", p.pacman.first())
            } else if p.aur.first().is_some_and(|x| sys.installed(x)) {
                ("aur", p.aur.first())
            } else if let Some(v) = crate::plan::installed_via(a, sys) {
                (v, None)
            } else {
                continue;
            };
            let packages: Vec<String> = main.map(|p| sys.satisfied_by(p)).unwrap_or_default();
            // the same program as a chosen app (a package both list): not another app
            if packages.iter().any(|p| wanted.contains(p)) {
                continue;
            }
            taken.extend(packages.iter().cloned());
            others.push(Other { id: a.id.clone(), name: a.name.clone(), icon: a.icon.clone(), via: via.to_string(), packages, needed_by: vec![] });
        }
        for p in cat.preinstalled.iter().filter(|p| p.role == role.id) {
            let have: Vec<String> = p.packages.iter().filter(|x| sys.packages.contains_key(*x)).cloned().collect();
            if have.is_empty() || have.iter().any(|x| wanted.contains(x) || taken.contains(x)) {
                continue;
            }
            taken.extend(have.iter().cloned());
            others.push(Other { id: p.id.clone(), name: p.name.clone(), icon: p.icon.clone(), via: "distro".into(), packages: have, needed_by: vec![] });
        }
        for o in &mut others {
            let mut by: Vec<String> = o.packages.iter().flat_map(|p| sys.required_by(p, &o.packages)).collect();
            by.sort();
            by.dedup();
            o.needed_by = by;
        }
        out.push(RoleSet { role: role.id.clone(), chosen: chosen.iter().map(|a| a.id.clone()).collect(), default, others });
    }
    out
}

/// For each role with more than one of `apps` (installed catalog app ids), the one that is the
/// default now (for a profile export: the same choice on the next PC).
pub fn current_defaults(cat: &Catalog, apps: &BTreeSet<String>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for role in cat.roles.iter().filter(|r| r.default_app) {
        let mine: Vec<&crate::catalog::App> = cat.apps.iter().filter(|a| a.role.as_deref() == Some(role.id.as_str()) && apps.contains(&a.id)).collect();
        if mine.len() < 2 {
            continue;
        }
        let now = if role.kde == "terminal" {
            crate::kconfig::kreadconfig6(&["--file", "kdeglobals", "--group", "General", "--key", "TerminalService"]).map(|v| v.trim().to_string())
        } else if !role.probe.is_empty() {
            current_default(&role.probe)
        } else {
            None
        };
        let Some(now) = now.filter(|v| !v.is_empty()) else { continue };
        for a in mine {
            let p = &a.packages;
            let pk: Vec<String> = p.pacman.iter().chain(&p.aur).cloned().collect();
            if app_desktops(role, &a.desktop, &pk, &p.flatpak).iter().any(|d| d.id == now) {
                out.insert(role.id.clone(), a.id.clone());
                break;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// .desktop files and the user's default apps (read-only)
// ---------------------------------------------------------------------------------------------

/// Where .desktop files live, in XDG order.
pub fn app_dirs() -> Vec<PathBuf> {
    let home = data::home();
    let data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    let mut v = vec![data_home.join("applications"), data_home.join("flatpak/exports/share/applications")];
    let dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    for d in dirs.split(':').filter(|d| !d.is_empty()) {
        v.push(PathBuf::from(d).join("applications"));
    }
    v.push("/var/lib/flatpak/exports/share/applications".into());
    let mut seen = BTreeSet::new();
    v.retain(|p| seen.insert(p.clone()));
    v
}

pub fn find_desktop(id: &str) -> Option<PathBuf> {
    if id.is_empty() || id.contains('/') {
        return None;
    }
    app_dirs().into_iter().map(|d| d.join(id)).find(|p| p.is_file())
}

/// The parts of a .desktop file's main group that matter here.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DesktopFile {
    pub id: String,
    pub mime: Vec<String>,
    pub categories: Vec<String>,
    pub exec: String,
    pub hidden: bool,
}

pub fn parse_desktop(id: &str, text: &str) -> DesktopFile {
    let mut d = DesktopFile { id: id.to_string(), ..Default::default() };
    let mut main = false;
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            main = l == "[Desktop Entry]";
            continue;
        }
        if !main {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        let list = || v.split(';').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect::<Vec<_>>();
        match k.trim() {
            "MimeType" => d.mime = list(),
            "Categories" => d.categories = list(),
            "Exec" => d.exec = v.trim().to_string(),
            "NoDisplay" | "Hidden" if v.trim() == "true" => d.hidden = true,
            _ => {}
        }
    }
    d
}

impl DesktopFile {
    /// The command for KDE's TerminalApplication: the program (field codes and options dropped,
    /// KDE adds `-e`); a Flatpak keeps its whole `flatpak run` line.
    pub fn terminal_command(&self) -> String {
        let words: Vec<&str> = self.exec.split_whitespace().filter(|w| !w.starts_with('%')).collect();
        match words.first() {
            Some(w) if w.ends_with("flatpak") => words.join(" "),
            Some(w) => w.rsplit('/').next().unwrap_or(w).to_string(),
            None => String::new(),
        }
    }

    /// Does this file belong to `role`: it lists one of its types, or it is a terminal / browser.
    pub fn fits(&self, role: &Role) -> bool {
        self.mime.iter().any(|m| role.wants(m))
            || (role.kde == "terminal" && self.categories.iter().any(|c| c == "TerminalEmulator"))
            || (role.kde == "browser" && self.categories.iter().any(|c| c == "WebBrowser"))
    }
}

/// The .desktop files of an installed app that fit `role`, best first: the explicit id, then the
/// files its packages ship (`pacman -Qlq`), then its Flatpak's.
pub fn app_desktops(role: &Role, explicit: &str, packages: &[String], flatpak: &str) -> Vec<DesktopFile> {
    let mut paths: Vec<PathBuf> = vec![];
    if let Some(p) = find_desktop(explicit) {
        paths.push(p);
    }
    for pkg in packages {
        if !crate::job::valid_package(pkg) {
            continue;
        }
        for l in output("pacman", &["-Qlq", "--", pkg], 10).unwrap_or_default().lines() {
            let p = PathBuf::from(l.trim());
            if p.extension().is_some_and(|x| x == "desktop") && p.parent().is_some_and(|d| d.ends_with("share/applications")) {
                paths.push(p);
            }
        }
    }
    if !flatpak.is_empty() {
        if let Some(p) = find_desktop(&format!("{flatpak}.desktop")) {
            paths.push(p);
        }
    }
    let mut seen = BTreeSet::new();
    paths
        .into_iter()
        .filter(|p| seen.insert(p.clone()))
        .filter_map(|p| {
            let id = p.file_name()?.to_string_lossy().to_string();
            Some(parse_desktop(&id, &std::fs::read_to_string(&p).ok()?))
        })
        .filter(|d| !d.hidden && d.fits(role))
        .collect()
}

/// The file that stands for an app in KDE's browser / terminal setting and for `all_types`: the
/// first that is a terminal emulator / web browser, else the first. `files` must not be empty.
pub fn main_file<'a>(role: &Role, files: &'a [DesktopFile]) -> &'a DesktopFile {
    let cat = match role.kde.as_str() {
        "terminal" => "TerminalEmulator",
        "browser" => "WebBrowser",
        _ => "",
    };
    files.iter().find(|f| !cat.is_empty() && f.categories.iter().any(|c| c == cat)).unwrap_or(&files[0])
}

/// MIME type -> .desktop id for a role: each type the role wants goes to the first file that lists
/// it (LibreOffice: documents to Writer, spreadsheets to Calc); with `all_types`, the rest of
/// `mime` goes to the main file.
pub fn mime_map(role: &Role, files: &[DesktopFile]) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for f in files {
        for t in f.mime.iter().filter(|t| role.wants(t)) {
            m.entry(t.clone()).or_insert_with(|| f.id.clone());
        }
    }
    if role.all_types && !files.is_empty() {
        let main = main_file(role, files);
        for t in &role.mime {
            m.entry(t.clone()).or_insert_with(|| main.id.clone());
        }
    }
    m
}

/// The user's default app for a MIME type, the way `xdg-mime query default` finds it, but read
/// directly (no process per type): the first *installed* entry of [Default Applications] in the
/// mimeapps.list files in XDG order (`$desktop-mimeapps.list` before `mimeapps.list`, config before
/// data dirs), else the first installed handler in the mimeinfo.cache files.
pub fn current_default(mime: &str) -> Option<String> {
    let home = data::home();
    let cfg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    let desktops: Vec<String> = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').filter(|s| !s.is_empty()).map(|s| s.to_lowercase()).collect();
    let mut dirs = vec![cfg];
    dirs.extend(std::env::var("XDG_CONFIG_DIRS").unwrap_or_else(|_| "/etc/xdg".into()).split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    dirs.extend(app_dirs());
    for d in &dirs {
        let mut names: Vec<String> = desktops.iter().map(|x| format!("{x}-mimeapps.list")).collect();
        names.push("mimeapps.list".into());
        for n in names {
            let Ok(t) = std::fs::read_to_string(d.join(&n)) else { continue };
            if let Some(v) = mimeapps_lookup(&t, mime, "Default Applications").into_iter().find(|id| find_desktop(id).is_some()) {
                return Some(v);
            }
        }
    }
    app_dirs().iter().filter_map(|d| std::fs::read_to_string(d.join("mimeinfo.cache")).ok()).find_map(|t| mimeapps_lookup(&t, mime, "MIME Cache").into_iter().find(|id| find_desktop(id).is_some()))
}

/// The .desktop ids of `mime=a.desktop;b.desktop;` in group `[group]` of a mimeapps.list (or
/// mimeinfo.cache, group "MIME Cache").
pub fn mimeapps_lookup(text: &str, mime: &str, group: &str) -> Vec<String> {
    let mut on = false;
    let head = format!("[{group}]");
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            on = l == head;
            continue;
        }
        if on {
            if let Some((k, v)) = l.split_once('=') {
                if k.trim() == mime {
                    return v.split(';').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
                }
            }
        }
    }
    vec![]
}

/// `text` without the `mime=` line of [Default Applications] (undo of a default that was unset).
pub fn mimeapps_unset(text: &str, mime: &str) -> String {
    let mut on = false;
    let mut out = String::new();
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with('[') {
            on = t == "[Default Applications]";
        } else if on && t.split_once('=').is_some_and(|(k, _)| k.trim() == mime) {
            continue;
        }
        out.push_str(l);
        out.push('\n');
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::system::LocalPkg;

    pub const CAT: &str = r#"
[[category]]
id = "x"
name = "X"
[[role]]
id = "terminal"
name = "Terminal"
order = 1
kde = "terminal"
[[role]]
id = "browser"
name = "Browser"
order = 2
mime = ["text/html"]
kde = "browser"
[[role]]
id = "monitor"
name = "System monitor"
order = 3
default_app = false
[[app]]
id = "ghostty"
name = "Ghostty"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["ghostty"]
recommended = true
role = "terminal"
[[app]]
id = "kitty"
name = "kitty"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["kitty", "kitty-shell-integration"]
recommended = false
role = "terminal"
[[app]]
id = "kate"
name = "Kate"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["kate"]
recommended = true
[[app]]
id = "bottles"
name = "Bottles"
description = "d"
category = "x"
source = "flatpak"
packages.flatpak = "com.example.Term"
recommended = false
role = "terminal"
[[preinstalled]]
id = "konsole"
name = "Konsole"
role = "terminal"
packages = ["konsole"]
[[preinstalled]]
id = "kwrite"
name = "KWrite"
role = "terminal"
packages = ["kate"]
[[preinstalled]]
id = "plasma-systemmonitor"
name = "System Monitor"
role = "monitor"
packages = ["plasma-systemmonitor"]
"#;

    pub fn sys(installed: &[&str]) -> System {
        let mut s = System { os_id: "cachyos".into(), os_like: vec!["arch".into()], has_flatpak: true, has_paru: true, ..Default::default() };
        for p in installed {
            s.packages.insert(p.to_string(), LocalPkg { version: "1".into(), explicit: true, ..Default::default() });
        }
        s
    }

    fn sel(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn choosing_a_terminal_lists_the_other_installed_terminals() {
        let cat = Catalog::parse(CAT).unwrap();
        let s = sys(&["konsole", "kitty", "kate"]);
        let sets = role_sets(&cat, &s, &sel(&["ghostty", "kate"]), &BTreeMap::new());
        assert_eq!(sets.len(), 1, "{sets:?}");
        assert_eq!(sets[0].role, "terminal");
        assert_eq!(sets[0].default, "ghostty");
        let ids: Vec<&str> = sets[0].others.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(ids, ["kitty", "konsole"], "catalog apps first (its main package is enough), then the distro's; KWrite is Kate's package (chosen)");
        assert_eq!(sets[0].others[0].packages, ["kitty"], "only the main package is removed");
        assert!(sets[0].others.iter().all(Other::removable));
        // nothing installed of the role: nothing listed, but the role is still there (its default)
        let sets = role_sets(&cat, &sys(&[]), &sel(&["ghostty"]), &BTreeMap::new());
        assert!(sets[0].others.is_empty());
        // no chosen app with a role: no role at all
        assert!(role_sets(&cat, &s, &sel(&["kate"]), &BTreeMap::new()).is_empty());
    }

    #[test]
    fn several_chosen_apps_of_one_role() {
        let cat = Catalog::parse(CAT).unwrap();
        let s = sys(&["konsole", "kitty"]);
        let sets = role_sets(&cat, &s, &sel(&["ghostty", "kitty"]), &BTreeMap::new());
        assert_eq!(sets[0].chosen, ["ghostty", "kitty"]);
        assert_eq!(sets[0].default, "ghostty", "the recommended one");
        assert_eq!(sets[0].others.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["konsole"], "a chosen app is never offered for removal");
        let mut d = BTreeMap::new();
        d.insert("terminal".to_string(), "kitty".to_string());
        assert_eq!(role_sets(&cat, &s, &sel(&["ghostty", "kitty"]), &d)[0].default, "kitty", "the user's pick");
        // a pick that is no longer chosen falls back
        assert_eq!(role_sets(&cat, &s, &sel(&["ghostty"]), &d)[0].default, "ghostty");
    }

    #[test]
    fn a_needed_or_flatpak_app_is_not_removable() {
        let cat = Catalog::parse(CAT).unwrap();
        let mut s = sys(&["konsole", "plasma-meta"]);
        s.packages.get_mut("plasma-meta").unwrap().depends = vec!["konsole".into()];
        s.flatpaks.insert("com.example.Term".into());
        let sets = role_sets(&cat, &s, &sel(&["ghostty"]), &BTreeMap::new());
        let k = sets[0].others.iter().find(|o| o.id == "konsole").unwrap();
        assert_eq!(k.needed_by, ["plasma-meta"]);
        assert!(!k.removable());
        let f = sets[0].others.iter().find(|o| o.id == "bottles").unwrap();
        assert_eq!(f.via, "flatpak");
        assert!(!f.removable() && f.packages.is_empty());
    }

    #[test]
    fn desktop_files() {
        let t = "[Desktop Entry]\nName=Ghostty\nExec=ghostty --gtk-single-instance=true\nCategories=System;TerminalEmulator;\n\n[Desktop Action new-window]\nExec=ghostty --new\nMimeType=text/html;\n";
        let d = parse_desktop("com.mitchellh.ghostty.desktop", t);
        assert_eq!(d.terminal_command(), "ghostty");
        assert!(d.mime.is_empty(), "actions are not the main group");
        let cat = Catalog::parse(CAT).unwrap();
        assert!(d.fits(cat.role("terminal").unwrap()) && !d.fits(cat.role("browser").unwrap()));
        let f = parse_desktop("x.desktop", "[Desktop Entry]\nExec=/usr/bin/flatpak run --branch=stable org.x.Term %U\n");
        assert_eq!(f.terminal_command(), "/usr/bin/flatpak run --branch=stable org.x.Term");
        // first file that lists a type gets it
        let role = Role { id: "office".into(), name: "o".into(), order: 0, mime: vec![], prefix: vec!["application/vnd.oasis.".into()], kde: String::new(), default_app: true, probe: String::new(), all_types: false };
        let w = DesktopFile { id: "writer.desktop".into(), mime: vec!["application/vnd.oasis.opendocument.text".into(), "text/plain".into()], ..Default::default() };
        let c = DesktopFile { id: "calc.desktop".into(), mime: vec!["application/vnd.oasis.opendocument.spreadsheet".into(), "application/vnd.oasis.opendocument.text".into()], ..Default::default() };
        let m = mime_map(&role, &[w, c]);
        assert_eq!(m.len(), 2);
        assert_eq!(m["application/vnd.oasis.opendocument.text"], "writer.desktop");
        assert_eq!(m["application/vnd.oasis.opendocument.spreadsheet"], "calc.desktop");
    }

    #[test]
    fn mimeapps_files() {
        let t = "[Added Associations]\ntext/html=a.desktop;\n\n[Default Applications]\ntext/html=brave-browser.desktop;firefox.desktop;\ninode/directory=thunar.desktop\n";
        let d = "Default Applications";
        assert_eq!(mimeapps_lookup(t, "text/html", d), ["brave-browser.desktop", "firefox.desktop"]);
        assert_eq!(mimeapps_lookup(t, "inode/directory", d), ["thunar.desktop"]);
        assert!(mimeapps_lookup(t, "image/png", d).is_empty());
        let u = mimeapps_unset(t, "text/html");
        assert!(mimeapps_lookup(&u, "text/html", d).is_empty());
        assert!(u.contains("[Added Associations]\ntext/html=a.desktop;"), "other groups untouched");
    }
}
