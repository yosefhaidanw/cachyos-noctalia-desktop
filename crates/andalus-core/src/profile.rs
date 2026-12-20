//! Profiles: what a machine should have (`data/profiles/*.toml`, or any file the user exports).
//!
//! ```toml
//! name = "Gamer PC"
//! presets = ["gamer"]            # catalog presets
//! apps = ["krita"]               # extra catalog apps
//! exclude = ["discord"]          # taken out of the presets
//! replace_defaults = true        # remove what the chosen apps replace (Dolphin, Konsole, …)
//! remove = ["kate"]              # extra packages to remove
//! tweaks = ["keyd-win-search"]   # tweak ids (data/tweaks)
//! ```
use crate::catalog::Catalog;
use crate::{data, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Profile {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub presets: Vec<String>,
    #[serde(default)]
    pub apps: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub replace_defaults: bool,
    #[serde(default)]
    pub remove: Vec<String>,
    #[serde(default)]
    pub tweaks: Vec<String>,
}

impl Profile {
    /// `path/to/file.toml`, a profile id from data/profiles, or `preset:<id>`.
    pub fn find(spec: &str) -> Result<Profile> {
        if let Some(p) = spec.strip_prefix("preset:") {
            return Ok(Profile { name: format!("preset {p}"), presets: vec![p.to_string()], ..Default::default() });
        }
        let path = Path::new(spec);
        let file = if path.extension().is_some_and(|x| x == "toml") || path.exists() {
            path.to_path_buf()
        } else {
            data::dir().join("profiles").join(format!("{spec}.toml"))
        };
        let mut p: Profile = toml::from_str(&data::read(&file)?).map_err(|e| format!("{}: {e}", file.display()))?;
        if p.name.is_empty() {
            p.name = spec.to_string();
        }
        Ok(p)
    }

    pub fn builtin() -> Vec<(String, Profile)> {
        data::tomls(&data::dir().join("profiles"))
            .into_iter()
            .filter_map(|f| {
                let id = f.file_stem()?.to_string_lossy().to_string();
                let p: Profile = toml::from_str(&std::fs::read_to_string(&f).ok()?).ok()?;
                Some((id, p))
            })
            .collect()
    }

    /// Catalog app ids this profile selects (presets + apps − exclude, plus `requires`).
    pub fn selected_apps(&self, cat: &Catalog) -> Result<BTreeSet<String>> {
        let mut s = BTreeSet::new();
        for p in &self.presets {
            s.extend(cat.preset_apps(p)?);
        }
        for a in &self.apps {
            if cat.app(a).is_none() {
                return Err(format!("profile '{}': unknown app '{a}'", self.name));
            }
            s.insert(a.clone());
        }
        for x in &self.exclude {
            s.remove(x);
        }
        // pull in requirements until nothing new
        loop {
            let more: Vec<String> = s
                .iter()
                .filter_map(|id| cat.app(id))
                .flat_map(|a| a.requires.iter().cloned())
                .filter(|r| !s.contains(r) && !self.exclude.contains(r))
                .collect();
            if more.is_empty() {
                break;
            }
            s.extend(more);
        }
        Ok(s)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
}
