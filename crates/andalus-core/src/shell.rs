//! The Andalus taskbar as look settings: the style (`andalus-desktop bar set`), how it behaves
//! (the taskbar part of Andalus Studio's settings.json) and whether Noctalia is dark or light.
//!
//! Noctalia draws the taskbar and Andalus Studio writes its styles, so a setting goes the way the
//! two take it themselves: the style through Studio's command, which checks the result before it
//! replaces the config; the mode through Noctalia's own message, or in its state file (which wins
//! over config.toml) while Noctalia is not running.
//!
//! The mode matters beyond the taskbar: Noctalia writes the colours of GTK apps (noctalia.css) and
//! chooses adw-gtk3 or adw-gtk3-dark and the desktop's light/dark wish by it, again with every new
//! wallpaper. A light GTK theme under a dark Noctalia lasts until the next wallpaper.
use crate::{data, settings, Result};
use std::process::{Command, Stdio};

/// The styles (data/bars/NN-<id>.toml) and the name of the bar each defines.
pub const STYLES: &[(&str, &str)] = &[("glass-pill", "main"), ("islands", "islands"), ("centered", "centered"), ("cupertino", "menubar"), ("minimal", "minimal"), ("side-rail", "rail")];

/// "as the style has it" (an empty value in Studio's settings)
pub const OWN: &str = "style";

pub const CONFIG: &str = "~/.config/noctalia/config.toml";
pub const SETTINGS: &str = "~/.config/andalus-desktop/settings.json";
pub const STATE: &str = "~/.local/state/noctalia/settings.toml";

const MARK: &str = "# >>> andalus-desktop taskbar:";

/// The values a setting may have; None: no such setting.
pub fn values(set: &str) -> Option<Vec<&'static str>> {
    Some(match set {
        "bar" => STYLES.iter().map(|s| s.0).collect(),
        "mode" => vec!["dark", "light"],
        "position" => vec![OWN, "bottom", "top", "left", "right"],
        "visibility" => vec![OWN, "always", "smart", "auto"],
        "size" => vec![OWN, "compact", "large"],
        _ => return None,
    })
}

fn read(p: &str) -> Option<String> {
    std::fs::read_to_string(data::expand(p)).ok()
}

/// Studio's program: the package's, or a build of the repository.
fn studio() -> Option<std::path::PathBuf> {
    let own = data::home().join(".local/bin/andalus-desktop");
    if crate::system::have("andalus-desktop") { Some("andalus-desktop".into()) } else { own.is_file().then_some(own) }
}

/// Noctalia with its config, and Andalus Studio, are here: there is a taskbar to set.
pub fn here() -> bool {
    crate::tweaks::studio_installed() && crate::system::have("noctalia") && data::expand(CONFIG).is_file()
}

/// The style in a Noctalia config: Studio's mark, else the name of its bar.
pub fn style_in(config: &str) -> Option<String> {
    if let Some(l) = config.lines().find_map(|l| l.strip_prefix(MARK)) {
        return l.split_whitespace().next().map(str::to_string);
    }
    let t: toml::Table = config.parse().ok()?;
    let order = t.get("bar")?.get("order")?.as_array()?;
    STYLES.iter().find(|s| order.iter().any(|o| o.as_str() == Some(s.1))).map(|s| s.0.to_string())
}

fn mode_in(toml: &str) -> Option<String> {
    settings::keyfile_get(toml, "theme", "mode").map(|v| v.split('#').next().unwrap_or("").trim().trim_matches('"').to_string()).filter(|v| !v.is_empty())
}

fn json() -> serde_json::Value {
    read(SETTINGS).and_then(|t| serde_json::from_str(&t).ok()).filter(serde_json::Value::is_object).unwrap_or_else(|| serde_json::json!({}))
}

/// The setting as it is written down (None: nowhere, the program's own default holds).
pub fn written(set: &str) -> Option<String> {
    match set {
        "bar" => read(CONFIG).and_then(|t| style_in(&t)),
        "mode" => read(STATE).and_then(|t| mode_in(&t)),
        _ => json().get("taskbar")?.get(set)?.as_str().map(str::to_string),
    }
}

/// The setting in effect. None: there is no taskbar of ours here.
pub fn live(set: &str) -> Option<String> {
    if set == "mode" {
        // (known without Noctalia, too: it starts with what is written here)
        return written("mode").or_else(|| read(CONFIG).and_then(|t| mode_in(&t))).or_else(|| Some("dark".into()));
    }
    if !here() {
        return None;
    }
    let v = written(set);
    if set == "bar" { v } else { Some(v.filter(|v| !v.is_empty()).unwrap_or_else(|| OWN.into())) }
}

fn write(p: &str, text: &str) -> Result<()> {
    let f = data::expand(p);
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    crate::apply::write_atomic(&f, text.as_bytes())
}

/// Give a setting a value; None: take what is written down away again (Undo).
pub fn set(set: &str, value: Option<&str>) -> Result<()> {
    if value.is_some_and(|v| !v.is_empty() && !values(set).is_some_and(|all| all.contains(&v))) {
        return Err(format!("taskbar: no value {value:?} for {set}"));
    }
    match (set, value) {
        ("bar", Some(id)) => bar(id),
        ("bar", None) => Ok(()),
        ("mode", v) => mode(v),
        (_, v) => {
            // (a file that cannot be read as settings is the person's to mend, not ours to replace)
            if read(SETTINGS).is_some_and(|t| !t.trim().is_empty() && !serde_json::from_str::<serde_json::Value>(&t).is_ok_and(|v| v.is_object())) {
                return Err(format!("{SETTINGS} is not valid: open Andalus Studio's settings, or remove the file, and try again"));
            }
            let mut j = json();
            let t = j.as_object_mut().ok_or("settings.json")?.entry("taskbar").or_insert_with(|| serde_json::json!({}));
            let t = t.as_object_mut().ok_or("settings.json: taskbar is not a table")?;
            match v {
                Some(v) => t.insert(set.into(), serde_json::json!(if v == OWN { "" } else { v })),
                None => t.remove(set),
            };
            write(SETTINGS, &serde_json::to_string_pretty(&j).map_err(|e| e.to_string())?)?;
            // the style in use, with the new settings
            match written("bar") {
                Some(id) => bar(&id),
                None => Ok(()),
            }
        }
    }
}

fn bar(id: &str) -> Result<()> {
    let p = studio().ok_or("Andalus Studio is not installed")?;
    let o = Command::new(p).args(["bar", "set", id]).stdin(Stdio::null()).output().map_err(|e| format!("andalus-desktop: {e}"))?;
    if o.status.success() { Ok(()) } else { Err(format!("the taskbar was not changed: {}", String::from_utf8_lossy(&o.stderr).trim())) }
}

fn mode(v: Option<&str>) -> Result<()> {
    if let Some(v) = v {
        // Noctalia itself, when it runs here: it writes its state file and all its colour files
        if std::env::var_os("WAYLAND_DISPLAY").is_some() && crate::system::have("noctalia") && crate::system::output("noctalia", &["msg", "theme-mode-set", v], 5).is_some() && written("mode").as_deref() == Some(v) {
            return Ok(());
        }
    }
    let old = read(STATE).unwrap_or_default();
    if v.is_none() && old.is_empty() {
        return Ok(());
    }
    let new = settings::keyfile_set(&old, "theme", "mode", v.map(|v| format!("\"{v}\"")).as_deref(), " = ");
    if v.is_none() && new.trim() == "[theme]" {
        // there was no file before it
        return std::fs::remove_file(data::expand(STATE)).map_err(|e| format!("{STATE}: {e}"));
    }
    write(STATE, &new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_styles_are_the_ones_shipped() {
        let mut shipped: Vec<(String, String)> = data::tomls(&data::dir().join("bars"))
            .iter()
            .map(|p| {
                let t: toml::Table = std::fs::read_to_string(p).unwrap().parse().unwrap();
                let id = p.file_stem().unwrap().to_string_lossy().split_once('-').unwrap().1.to_string();
                (id, t["bar"]["order"][0].as_str().unwrap().to_string())
            })
            .collect();
        let mut ours: Vec<(String, String)> = STYLES.iter().map(|s| (s.0.into(), s.1.into())).collect();
        shipped.sort();
        ours.sort();
        assert_eq!(shipped, ours);
    }

    /// Noctalia 5.8 warns above 5, and Studio does not write a config Noctalia warns about: the
    /// whole style could not be chosen.
    #[test]
    fn no_style_goes_beyond_noctalias_limits() {
        fn columns(v: &toml::Value) -> Vec<i64> {
            let t = v.as_table().into_iter().flatten();
            t.flat_map(|(k, v)| if k == "drawer_columns" { v.as_integer().into_iter().collect() } else { columns(v) }).collect()
        }
        for p in data::tomls(&data::dir().join("bars")) {
            let t: toml::Value = std::fs::read_to_string(&p).unwrap().parse::<toml::Table>().unwrap().into();
            assert!(columns(&t).iter().all(|c| (1..=5).contains(c)), "{}: drawer_columns", p.display());
        }
    }

    #[test]
    fn the_style_and_the_mode_are_read() {
        assert_eq!(style_in("a = 1\n# >>> andalus-desktop taskbar: islands (managed by x)\n[bar]\norder = [\"main\"]\n").as_deref(), Some("islands"));
        assert_eq!(style_in("[bar]\norder = [\"rail\"]\n").as_deref(), Some("side-rail"));
        assert_eq!(style_in("[bar]\norder = [\"mine\"]\n"), None);
        assert_eq!(mode_in("[wallpaper]\nmode = \"x\"\n[theme]\nmode = \"light\" # day\n").as_deref(), Some("light"));
        assert_eq!(mode_in("[theme]\nsource = \"wallpaper\"\n"), None);
    }
}
