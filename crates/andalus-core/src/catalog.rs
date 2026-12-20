//! The app catalog (`data/catalog/apps.toml` + `apps-extra.toml`): categories, apps and presets.
use crate::{data, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, Deserialize, Serialize)]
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
pub struct Packages {
    #[serde(default)]
    pub pacman: Vec<String>,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub aur: Vec<String>,
    #[serde(default)]
    pub flatpak: String,
    #[serde(default)]
    pub apt: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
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
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    #[serde(default)]
    pub icon: String,
    pub source: Source,
    #[serde(default)]
    pub packages: Packages,
    #[serde(default)]
    pub webapp: Option<WebApp>,
    pub recommended: bool,
    #[serde(default)]
    pub installed_on_reference: bool,
    #[serde(default)]
    pub replaces: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub proprietary: bool,
    #[serde(default)]
    pub license: String,
    /// typed actions applied right after the app is installed (same types as tweaks)
    #[serde(default)]
    pub setup: Vec<crate::tweaks::Action>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// true for entries from apps-extra.toml (the "Show more" alternatives)
    #[serde(skip)]
    pub extra: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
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
struct File {
    #[serde(default)]
    category: Vec<Category>,
    #[serde(default)]
    app: Vec<App>,
    #[serde(default)]
    preset: Vec<Preset>,
}

#[derive(Debug, Default)]
pub struct Catalog {
    pub categories: Vec<Category>,
    pub apps: Vec<App>,
    pub presets: Vec<Preset>,
    index: HashMap<String, usize>,
}

impl Catalog {
    pub fn load() -> Result<Catalog> {
        let dir = data::dir().join("catalog");
        let main: File = toml::from_str(&data::read(&dir.join("apps.toml"))?).map_err(|e| format!("apps.toml: {e}"))?;
        let mut c = Catalog { categories: main.category, apps: main.app, presets: main.preset, index: HashMap::new() };
        let extra = dir.join("apps-extra.toml");
        if extra.exists() {
            let x: File = toml::from_str(&data::read(&extra)?).map_err(|e| format!("apps-extra.toml: {e}"))?;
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
        let f: File = toml::from_str(main).map_err(|e| e.to_string())?;
        let mut c = Catalog { categories: f.category, apps: f.app, presets: f.preset, index: HashMap::new() };
        c.reindex();
        Ok(c)
    }

    fn reindex(&mut self) {
        self.index = self.apps.iter().enumerate().map(|(i, a)| (a.id.clone(), i)).collect();
    }

    pub fn app(&self, id: &str) -> Option<&App> {
        self.index.get(id).map(|&i| &self.apps[i])
    }

    pub fn preset(&self, id: &str) -> Option<&Preset> {
        self.presets.iter().find(|p| p.id == id)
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
                    out.extend(self.apps.iter().filter(|a| a.installed_on_reference).map(|a| a.id.clone()))
                }
                Some(d) => return Err(format!("preset '{pid}': unknown dynamic rule '{d}'")),
                None => {}
            }
            cur = p.extends.clone();
        }
        Ok(out)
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
            for r in a.requires.iter().chain(&a.conflicts) {
                if self.app(r).is_none() {
                    v.push(format!("{}: requires/conflicts unknown app '{r}'", a.id));
                }
            }
            let has = !a.packages.pacman.is_empty()
                || !a.packages.aur.is_empty()
                || !a.packages.flatpak.is_empty()
                || a.webapp.is_some();
            if !has {
                v.push(format!("{}: nothing to install", a.id));
            }
            if a.source == Source::Webapp && a.webapp.is_none() {
                v.push(format!("{}: source webapp without webapp.url", a.id));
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
        assert!(!c.preset_apps("reference").unwrap().is_empty());
    }
}
