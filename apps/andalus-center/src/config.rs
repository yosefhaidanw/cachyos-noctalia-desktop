//! What the Studio remembers between runs: `~/.config/andalus/studio.json` (language, appearance,
//! whether the first-run setup finished) and `~/.config/andalus/last-profile.toml` (the profile last applied,
//! which the dashboard compares the machine against).
use andalus_core::profile::Profile;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    /// "en" or "ar"
    #[serde(default)]
    pub language: String,
    /// the setup wizard ran through Apply at least once
    #[serde(default)]
    pub setup_done: bool,
    /// "light" (the default, also when empty), "dark" or "system"
    #[serde(default)]
    pub appearance: String,
}

pub fn dir() -> PathBuf {
    match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v).join("andalus"),
        None => andalus_core::data::home().join(".config/andalus"),
    }
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(dir().join("studio.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let d = dir();
        if std::fs::create_dir_all(&d).is_ok() {
            if let Ok(body) = serde_json::to_vec_pretty(self) {
                let _ = std::fs::write(d.join("studio.json"), body);
            }
        }
    }
}

pub fn last_profile() -> Option<Profile> {
    let p = dir().join("last-profile.toml");
    if !p.exists() {
        return None;
    }
    Profile::find(&p.to_string_lossy()).ok()
}

/// Merge `p` into the remembered profile (apps, presets and tweaks accumulate; a full setup run
/// replaces it).
pub fn remember_profile(p: &Profile, replace: bool) {
    let mut cur = if replace { None } else { last_profile() }.unwrap_or_default();
    if replace || cur.name.is_empty() {
        cur = p.clone();
    } else {
        for x in &p.presets {
            if !cur.presets.contains(x) {
                cur.presets.push(x.clone());
            }
        }
        for x in &p.apps {
            if !cur.apps.contains(x) {
                cur.apps.push(x.clone());
            }
            cur.exclude.retain(|e| e != x);
        }
        for x in &p.tweaks {
            if !cur.tweaks.contains(x) {
                cur.tweaks.push(x.clone());
            }
        }
        for x in &p.remove {
            if !cur.remove.contains(x) {
                cur.remove.push(x.clone());
            }
        }
        cur.replace_defaults |= p.replace_defaults;
        cur.set_defaults |= p.set_defaults;
        for x in &p.keep {
            if !cur.keep.contains(x) {
                cur.keep.push(x.clone());
            }
        }
        cur.defaults.extend(p.defaults.iter().map(|(r, a)| (r.clone(), a.clone())));
    }
    if cur.name.is_empty() {
        cur.name = "Andalus Center".into();
    }
    let d = dir();
    if std::fs::create_dir_all(&d).is_ok() {
        let _ = std::fs::write(d.join("last-profile.toml"), cur.to_toml());
    }
}
