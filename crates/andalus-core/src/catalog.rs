//! The app catalog (`data/catalog/apps.toml` + `apps-extra.toml`): categories, apps and presets;
//! the parts of long sections and the launchers known by name (`launchers.toml`).
use crate::{data, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Category {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub order: i32,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Packages {
    #[serde(default)]
    pub pacman: Vec<String>,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub aur: Vec<String>,
    /// AUR packages used only when no enabled repository has `pacman` (Bibata is in the CachyOS
    /// repositories only; plain Arch gets `bibata-cursor-theme-bin` from the AUR)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aur_fallback: Vec<String>,
    #[serde(default)]
    pub flatpak: String,
    #[serde(default)]
    pub apt: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WebApp {
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Repo,
    Aur,
    Flatpak,
    Webapp,
    Meta,
    /// in no repository: its maker's own installer ([`App::own`]). Andalus shows the way and never
    /// runs it, so such an app is never chosen, planned or part of a set
    Own,
}

/// How an app comes that only its maker hands out.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Own {
    /// where its maker says how it is installed
    pub page: String,
    /// its maker's command, shown and copied
    pub command: String,
    /// the same for taking it out again
    pub remove: String,
    /// the program: it is installed when this is there
    pub file: String,
    /// the only PCs it is for; empty: any
    #[serde(default)]
    pub fits: Fits,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fits {
    #[default]
    Any,
    /// HP OMEN and Victus
    HpGaming,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    /// the heading it stands under, in a section that has parts (`launchers.toml`)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub part: String,
    #[serde(default)]
    pub icon: String,
    pub source: Source,
    #[serde(default)]
    pub packages: Packages,
    #[serde(default)]
    pub webapp: Option<WebApp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<Own>,
    pub recommended: bool,
    #[serde(default)]
    pub installed_on_reference: bool,
    #[serde(default)]
    pub replaces: Vec<String>,
    /// apps that must not be on the same PC (two tools setting the same graphics card, two snapshot
    /// tools): the plan never adds one next to another
    #[serde(default)]
    pub conflicts: Vec<String>,
    /// apps that can do the same job at one point: both may stay, with a word about it
    #[serde(default)]
    pub overlaps: Vec<String>,
    /// what can go wrong with it (shown before it is installed)
    #[serde(default)]
    pub caution: String,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub proprietary: bool,
    #[serde(default)]
    pub license: String,
    /// false: a package name could not be checked when it was written down
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub verified: bool,
    /// typed actions applied right after the app is installed (same types as tweaks)
    #[serde(default)]
    pub setup: Vec<crate::tweaks::Action>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// the job it does (browser, terminal, file-manager, ...: a role id from roles.toml). Choosing
    /// it makes it the default for that job and offers to remove the other installed apps of it.
    #[serde(default)]
    pub role: Option<String>,
    /// its main .desktop id, only where the packages' own files would not find it
    #[serde(default)]
    pub desktop: String,
    /// true for entries from apps-extra.toml (the "Show more" alternatives)
    #[serde(skip)]
    pub extra: bool,
}

/// A heading within a long section. A section that has parts shows all of its apps under them.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub id: String,
    pub category: String,
    pub name: String,
    /// a line under the part's apps
    #[serde(default)]
    pub note: String,
    /// the program of the Windows guide that says more about the note
    #[serde(default)]
    pub see: String,
}

/// A store or launcher that people look for by its name and that another app of the catalog
/// brings: choosing it chooses that app. It is not a package, so nothing is recorded under its id.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Launcher {
    pub id: String,
    pub name: String,
    pub description: String,
    pub part: String,
    #[serde(default)]
    pub icon: String,
    /// the app that brings it
    pub through: String,
    /// what to press in that app
    pub how: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Launcher {
    /// It as an app without packages, for what draws an app's icon and name.
    pub fn face(&self) -> App {
        App {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            category: String::new(),
            part: self.part.clone(),
            icon: self.icon.clone(),
            source: Source::Meta,
            packages: Packages::default(),
            webapp: None,
            own: None,
            recommended: false,
            installed_on_reference: false,
            replaces: vec![],
            conflicts: vec![],
            overlaps: vec![],
            caution: String::new(),
            requires: vec![],
            proprietary: true,
            license: String::new(),
            verified: true,
            setup: vec![],
            notes: String::new(),
            tags: self.tags.clone(),
            role: None,
            desktop: String::new(),
            extra: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub apps: Vec<String>,
    #[serde(default)]
    pub extends: Option<String>,
    /// computed membership instead of a list: "installed_on_reference"
    #[serde(default)]
    pub dynamic: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    category: Vec<Category>,
    #[serde(default)]
    app: Vec<App>,
    #[serde(default)]
    preset: Vec<Preset>,
    #[serde(default)]
    role: Vec<crate::roles::Role>,
    #[serde(default)]
    preinstalled: Vec<crate::roles::Preinstalled>,
    #[serde(default)]
    part: Vec<Part>,
    #[serde(default)]
    launcher: Vec<Launcher>,
}

#[derive(Debug, Default)]
pub struct Catalog {
    pub categories: Vec<Category>,
    pub apps: Vec<App>,
    pub presets: Vec<Preset>,
    /// the jobs an app can do (roles.toml), in display order
    pub roles: Vec<crate::roles::Role>,
    /// apps a distribution ships that the catalog does not list (Konsole, Haruna, ...), by role
    pub preinstalled: Vec<crate::roles::Preinstalled>,
    /// the headings within long sections, in display order
    pub parts: Vec<Part>,
    /// launchers of Windows shown by name, brought by an app
    pub launchers: Vec<Launcher>,
    index: HashMap<String, usize>,
}

impl Catalog {
    pub fn load() -> Result<Catalog> {
        let dir = data::dir().join("catalog");
        let main: File = data::read_toml(&dir.join("apps.toml"))?;
        let mut c = Catalog { categories: main.category, apps: main.app, presets: main.preset, roles: main.role, preinstalled: main.preinstalled, parts: main.part, launchers: main.launcher, index: HashMap::new() };
        let roles = dir.join("roles.toml");
        if roles.exists() {
            let r: File = data::read_toml(&roles)?;
            c.roles.extend(r.role);
            c.preinstalled.extend(r.preinstalled);
        }
        c.roles.sort_by_key(|r| r.order);
        let launchers = dir.join("launchers.toml");
        if launchers.exists() {
            let l: File = data::read_toml(&launchers)?;
            c.parts.extend(l.part);
            c.launchers.extend(l.launcher);
        }
        let extra = dir.join("apps-extra.toml");
        if extra.exists() {
            let x: File = data::read_toml(&extra)?;
            for mut a in x.app {
                a.extra = true;
                c.apps.push(a);
            }
            for cat in x.category {
                if !c.categories.iter().any(|k| k.id == cat.id) {
                    c.categories.push(cat);
                }
            }
        }
        c.categories.sort_by_key(|k| k.order);
        c.reindex();
        c.check_names()?;
        Ok(c)
    }

    /// Ids become file names (web-app launchers) and names go into .desktop files: refuse odd ones.
    fn check_names(&self) -> Result<()> {
        let id_ok = |s: &str| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        for a in &self.apps {
            if !id_ok(&a.id) {
                return Err(format!("catalog: invalid app id {:?} (a-z, 0-9, -)", a.id));
            }
            if a.name.chars().any(char::is_control) || a.description.chars().any(char::is_control) {
                return Err(format!("catalog: {}: control characters in the name or description", a.id));
            }
        }
        Ok(())
    }

    pub fn parse(main: &str) -> Result<Catalog> {
        let f: File = data::parse_toml(main, "catalog")?;
        let mut c = Catalog { categories: f.category, apps: f.app, presets: f.preset, roles: f.role, preinstalled: f.preinstalled, parts: f.part, launchers: f.launcher, index: HashMap::new() };
        c.roles.sort_by_key(|r| r.order);
        c.reindex();
        Ok(c)
    }

    fn reindex(&mut self) {
        self.index = self.apps.iter().enumerate().map(|(i, a)| (a.id.clone(), i)).collect();
    }

    pub fn app(&self, id: &str) -> Option<&App> {
        self.index.get(id).or_else(|| self.index.get(data::current_id("app", id))).map(|&i| &self.apps[i])
    }

    /// A preset by id, or by one it had before (data/renamed.toml).
    pub fn preset(&self, id: &str) -> Option<&Preset> {
        let id = data::current_id("preset", id);
        self.presets.iter().find(|p| p.id == id)
    }

    /// The icon that stands in for an app without one of its own: its section's; none for web apps
    /// and AI apps, of which many have theirs only once installed (their first letters tell them
    /// apart, one sign for all would not).
    pub fn stand_in(&self, a: &App) -> &str {
        if a.webapp.is_some() || a.category == "ai" {
            return "";
        }
        self.categories.iter().find(|c| c.id == a.category).map_or("", |c| c.icon.as_str())
    }

    /// The headings of a section (none: its apps stand in one list).
    pub fn parts_of<'a>(&'a self, category: &'a str) -> impl Iterator<Item = &'a Part> {
        self.parts.iter().filter(move |p| p.category == category)
    }

    pub fn launcher(&self, id: &str) -> Option<&Launcher> {
        self.launchers.iter().find(|l| l.id == id)
    }

    pub fn role(&self, id: &str) -> Option<&crate::roles::Role> {
        self.roles.iter().find(|r| r.id == id)
    }

    /// App ids of a preset, `extends` followed and dynamic presets computed.
    pub fn preset_apps(&self, id: &str) -> Result<BTreeSet<String>> {
        let mut out = BTreeSet::new();
        let mut cur = Some(id.to_string());
        let mut seen = BTreeSet::new();
        while let Some(pid) = cur {
            if !seen.insert(pid.clone()) {
                return Err(format!("preset '{id}': `extends` loops at '{pid}'"));
            }
            let p = self.preset(&pid).ok_or_else(|| format!("unknown preset '{pid}'"))?;
            out.extend(p.apps.iter().cloned());
            match p.dynamic.as_deref() {
                Some("installed_on_reference") => {
                    // what can harm hardware is only ever chosen by hand
                    out.extend(self.apps.iter().filter(|a| a.installed_on_reference && a.caution.is_empty()).map(|a| a.id.clone()))
                }
                Some(d) => return Err(format!("preset '{pid}': unknown dynamic rule '{d}'")),
                None => {}
            }
            cur = p.extends.clone();
        }
        Ok(out)
    }

    /// The catalog as the Apps page lists it: every category that has apps, in order, each with
    /// all of its apps (the main ones first, then the "Show more" alternatives), and last an
    /// "Other" group (`None`) for apps whose category is missing or unknown. Every app is in
    /// exactly one group, so the groups always add up to the whole catalog.
    pub fn groups(&self) -> Vec<(Option<&Category>, Vec<&App>)> {
        let mut out: Vec<(Option<&Category>, Vec<&App>)> = vec![];
        for c in &self.categories {
            let mut apps: Vec<&App> = self.apps.iter().filter(|a| a.category == c.id).collect();
            if apps.is_empty() || out.iter().any(|(k, _)| k.is_some_and(|k| k.id == c.id)) {
                continue;
            }
            apps.sort_by_key(|a| a.extra);
            out.push((Some(c), apps));
        }
        let mut other: Vec<&App> = self.apps.iter().filter(|a| !self.categories.iter().any(|c| c.id == a.category)).collect();
        if !other.is_empty() {
            other.sort_by_key(|a| a.extra);
            out.push((None, other));
        }
        out
    }

    /// Consistency problems (empty = fine): duplicate ids, unknown categories / app references,
    /// presets that do not resolve, apps without anything to install.
    pub fn problems(&self) -> Vec<String> {
        let mut v = vec![];
        let mut ids = BTreeSet::new();
        for a in &self.apps {
            if !ids.insert(&a.id) {
                v.push(format!("duplicate app id '{}'", a.id));
            }
            if !self.categories.iter().any(|c| c.id == a.category) {
                v.push(format!("{}: unknown category '{}'", a.id, a.category));
            }
            for r in a.requires.iter().chain(&a.conflicts).chain(&a.overlaps) {
                if self.app(r).is_none() {
                    v.push(format!("{}: requires/conflicts unknown app '{r}'", a.id));
                }
            }
            let has = !a.packages.pacman.is_empty()
                || !a.packages.aur.is_empty()
                || !a.packages.flatpak.is_empty()
                || a.webapp.is_some()
                || a.own.is_some();
            if !has {
                v.push(format!("{}: nothing to install", a.id));
            }
            if !a.packages.aur_fallback.is_empty() && a.packages.pacman.is_empty() {
                v.push(format!("{}: aur_fallback without packages.pacman", a.id));
            }
            if a.source == Source::Webapp && a.webapp.is_none() {
                v.push(format!("{}: source webapp without webapp.url", a.id));
            }
            match (&a.own, a.source == Source::Own) {
                (None, false) => {}
                (Some(o), true) => {
                    if !o.page.starts_with("https://") || !o.file.starts_with('/') || o.command.is_empty() || o.remove.is_empty() {
                        v.push(format!("{}: own needs page (https), command, remove and file", a.id));
                    }
                    if a.caution.is_empty() {
                        v.push(format!("{}: an installer that is not from a repository needs a caution", a.id));
                    }
                    if self.presets.iter().any(|p| p.apps.contains(&a.id)) || self.apps.iter().any(|x| x.requires.contains(&a.id)) {
                        v.push(format!("{}: Andalus cannot install it, so no set and no app may need it", a.id));
                    }
                }
                _ => v.push(format!("{}: source own and [app.own] go together", a.id)),
            }
            if let Some(r) = &a.role {
                if self.role(r).is_none() {
                    v.push(format!("{}: unknown role '{r}'", a.id));
                }
            }
        }
        let mut parts = BTreeSet::new();
        for p in &self.parts {
            if !parts.insert(&p.id) {
                v.push(format!("duplicate part '{}'", p.id));
            }
            if !self.categories.iter().any(|c| c.id == p.category) {
                v.push(format!("part {}: unknown category '{}'", p.id, p.category));
            }
        }
        // (the page shows such a section by its parts only: an app without one would be missing)
        for a in &self.apps {
            let known = self.parts_of(&a.category).any(|p| p.id == a.part);
            if !known && (!a.part.is_empty() || self.parts_of(&a.category).next().is_some()) {
                v.push(format!("{}: '{}' is no part of the section '{}'", a.id, a.part, a.category));
            }
        }
        for l in &self.launchers {
            // (both are found by their id: search leads to one of them)
            if !ids.insert(&l.id) {
                v.push(format!("launcher '{}': an app or launcher has that id", l.id));
            }
            if !parts.contains(&l.part) {
                v.push(format!("launcher {}: unknown part '{}'", l.id, l.part));
            }
            if self.app(&l.through).is_none() {
                v.push(format!("launcher {}: comes through the unknown app '{}'", l.id, l.through));
            }
        }
        let mut rids = BTreeSet::new();
        for r in &self.roles {
            if !rids.insert(&r.id) {
                v.push(format!("duplicate role '{}'", r.id));
            }
        }
        for p in &self.preinstalled {
            if self.role(&p.role).is_none() {
                v.push(format!("preinstalled {}: unknown role '{}'", p.id, p.role));
            }
            if p.packages.is_empty() {
                v.push(format!("preinstalled {}: no packages", p.id));
            }
            if self.app(&p.id).is_some() {
                v.push(format!("preinstalled {}: also a catalog app (give the app a role instead)", p.id));
            }
        }
        for p in &self.presets {
            match self.preset_apps(&p.id) {
                Ok(apps) => {
                    for id in apps {
                        if self.app(&id).is_none() {
                            v.push(format!("preset {}: unknown app '{id}'", p.id));
                        }
                    }
                }
                Err(e) => v.push(e),
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_catalog_is_consistent() {
        let c = Catalog::load().expect("catalog loads");
        assert!(c.apps.len() > 100);
        assert_eq!(c.problems(), Vec::<String>::new());
        let gamer = c.preset_apps("gamer").unwrap();
        assert!(gamer.contains("steam") && gamer.contains("brave"), "gamer extends essentials");
        let andalus = c.preset_apps("andalus").unwrap();
        assert!(andalus.contains("free-download-manager"), "the Andalus preset adds Free Download Manager");
        assert!(c.apps.iter().filter(|a| a.installed_on_reference && a.caution.is_empty()).all(|a| andalus.contains(&a.id)), "and every app of the reference PC");
        assert!(!andalus.contains("lact"), "but no tool that can harm the hardware");
        assert_eq!(c.preset_apps("reference").unwrap(), andalus, "the old id still works");
        assert!(c.roles.len() >= 10 && c.roles.iter().any(|r| r.id == "terminal"));
        assert!(c.app("ghostty").and_then(|a| a.role.as_deref()) == Some("terminal"));
    }

    #[test]
    fn sentences_are_short_and_say_what_one_does() {
        use crate::l10n::{field, Lang};
        let c = Catalog::load().expect("catalog loads");
        for a in &c.apps {
            for lang in [Lang::En, Lang::Ar] {
                let d = field(lang, "app", &a.id, "description", &a.description);
                // (two lines of a card: nothing is ever cut off)
                let n = d.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}')).count();
                assert!(n <= 80, "{} {lang:?}: {n} letters", a.id);
                assert!(d.ends_with(['.', '…']), "{} {lang:?}: one whole sentence", a.id);
                // what it is made with, and the words of the trade, help nobody to choose
                for w in ["client", "frontend", "front end", "GTK", "Qt", "Electron", "Rust", "PWA", "IDE", "GUI", "Wayland", "عميل", "واجهة رسومية"] {
                    assert!(!d.split(|c: char| !c.is_alphanumeric()).any(|x| x == w) && !(w.contains(' ') && d.contains(w)), "{} {lang:?}: {w}", a.id);
                }
                // a note is for the person who reads it, not about the PC this was made on
                let note = field(lang, "app", &a.id, "notes", &a.notes);
                assert!(!note.contains("reference PC") && !note.contains("reference setup") && !note.contains("المرجعي"), "{} {lang:?}: {note}", a.id);
                // (what only a packager needs is a comment in the file)
                for w in ["AUR", "PKGBUILD", "Flathub", "-bin", "GUI"] {
                    assert!(!note.contains(w), "{} {lang:?}: {w}: {note}", a.id);
                }
            }
        }
    }

    #[test]
    fn launchers_come_through_an_app() {
        let mut c = Catalog::load().expect("catalog loads");
        for id in ["gog-galaxy", "ea-app", "ubisoft-connect", "battle-net", "rockstar", "amazon-games"] {
            let l = c.launcher(id).unwrap_or_else(|| panic!("{id} is shown by name"));
            assert!(c.app(&l.through).is_some_and(|a| a.category == "gaming"));
            assert!(l.how.contains(c.app(&l.through).unwrap().name.split(' ').next().unwrap()), "{id}: says which app to open");
        }
        // every app of a section with parts stands under one of them
        for p in &c.parts {
            assert!(c.apps.iter().any(|a| a.part == p.id && a.category == p.category), "{}: empty", p.id);
        }
        c.launchers[0].through = "no-such-app".into();
        c.apps.iter_mut().find(|a| a.id == "steam").unwrap().part.clear();
        assert_eq!(c.problems().len(), 2, "{:?}", c.problems());
    }

    #[test]
    fn groups_cover_the_whole_catalog() {
        let c = Catalog::load().expect("catalog loads");
        let g = c.groups();
        let total: usize = g.iter().map(|(_, a)| a.len()).sum();
        assert_eq!(total, c.apps.len(), "the category tiles add up to every app");
        assert!(c.apps.iter().any(|a| a.extra), "the alternatives are counted too");
        // within a group the main apps come before the alternatives
        for (_, apps) in &g {
            assert!(apps.windows(2).all(|w| !(w[0].extra && !w[1].extra)));
        }
        // an app with an unknown category lands in "Other" instead of vanishing
        let mut c2 = Catalog::parse(
            "[[category]]\nid = \"a\"\nname = \"A\"\n\n[[app]]\nid = \"x\"\nname = \"X\"\ndescription = \"\"\ncategory = \"a\"\nsource = \"repo\"\nrecommended = false\n\n[[app]]\nid = \"y\"\nname = \"Y\"\ndescription = \"\"\ncategory = \"zzz\"\nsource = \"repo\"\nrecommended = false\n",
        )
        .unwrap();
        c2.reindex();
        let g2 = c2.groups();
        assert_eq!(g2.len(), 2);
        assert!(g2[1].0.is_none() && g2[1].1[0].id == "y");
    }
}
