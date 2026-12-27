//! Profiles: what a machine should have (`data/profiles/*.toml`, or any file the user exports).
//!
//! ```toml
//! name = "Gamer PC"
//! presets = ["gamer"]            # catalog presets
//! apps = ["krita"]               # extra catalog apps
//! exclude = ["discord"]          # taken out of the presets
//! replace_defaults = true        # remove the other installed apps of each chosen app's role
//!                                # (Konsole when Ghostty is chosen) and what `replaces` names
//! keep = ["konsole"]             # ...except these: they stay installed, only not the default
//! set_defaults = true            # make each chosen app the default for its role
//! remove = ["kate"]              # extra packages to remove
//! tweaks = ["keyd-win-search"]   # tweak ids (data/tweaks, data/appearance)
//! look = "andalus"               # a look preset (data/appearance/presets.toml): its options
//!
//! [defaults]                     # which app, when several chosen apps share a role
//! terminal = "kitty"
//! ```
use crate::catalog::Catalog;
use crate::{data, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The fields of a profile file (a person's own may have ones of a newer Andalus: they are passed
/// over; ours are checked against this list, `andalus data check`).
pub const FIELDS: &[&str] = &["name", "description", "presets", "apps", "exclude", "replace_defaults", "remove", "tweaks", "look", "set_defaults", "keep", "defaults"];

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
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
    /// a look preset id: its options are planned like tweaks (before `tweaks`, which win over it)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    /// make each chosen app the default for its role (browser, terminal, ...: roles.toml)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub set_defaults: bool,
    /// installed apps (catalog or distribution ids) of a chosen role that stay installed with
    /// `replace_defaults`; they only stop being the default
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<String>,
    /// role -> app id, when several chosen apps share a role (else the reference PC's choice, a
    /// recommended one, the first in the catalog). Without `set_defaults` only these roles change
    /// their default
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub defaults: BTreeMap<String, String>,
}

impl Profile {
    /// `path/to/file.toml`, a profile id from data/profiles, `preset:<id>` (catalog preset), or
    /// `look:<id>` (a look preset, or one look option / tweak id).
    pub fn find(spec: &str) -> Result<Profile> {
        if let Some(p) = spec.strip_prefix("preset:") {
            return Ok(Profile { name: format!("preset {p}"), presets: vec![p.to_string()], ..Default::default() });
        }
        if let Some(p) = spec.strip_prefix("look:") {
            if crate::look::load()?.preset(p).is_some() {
                return Ok(Profile { name: format!("look {p}"), look: Some(p.to_string()), ..Default::default() });
            }
            if crate::tweaks::load()?.iter().any(|t| t.id == p) {
                return Ok(Profile { name: format!("look {p}"), tweaks: vec![p.to_string()], ..Default::default() });
            }
            return Err(format!("unknown look preset or option '{p}' (andalus look list)"));
        }
        let path = Path::new(spec);
        let file = if path.extension().is_some_and(|x| x == "toml") || path.exists() {
            path.to_path_buf()
        } else {
            data::dir().join("profiles").join(format!("{spec}.toml"))
        };
        let mut p: Profile = data::read_toml(&file)?;
        p.rename_ids();
        if p.name.is_empty() {
            p.name = spec.to_string();
        }
        Ok(p)
    }

    /// The ids of now for the ones it was saved with (data/renamed.toml).
    fn rename_ids(&mut self) {
        fn list(kind: &str, v: &mut Vec<String>) {
            let mut seen = BTreeSet::new();
            *v = v.iter().map(|id| data::current_id(kind, id).to_string()).filter(|id| !id.is_empty() && seen.insert(id.clone())).collect();
        }
        list("preset", &mut self.presets);
        list("tweak", &mut self.tweaks);
        for v in [&mut self.apps, &mut self.exclude, &mut self.keep] {
            list("app", v);
        }
        self.defaults.values_mut().for_each(|a| *a = data::current_id("app", a).to_string());
        if let Some(l) = &mut self.look {
            *l = data::current_id("look_preset", l).to_string();
        }
    }

    pub fn builtin() -> Vec<(String, Profile)> {
        data::tomls(&data::dir().join("profiles"))
            .into_iter()
            .filter_map(|f| {
                let id = f.file_stem()?.to_string_lossy().to_string();
                let p: Profile = data::read_toml(&f).map_err(|e| eprintln!("andalus: {e}")).ok()?;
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
