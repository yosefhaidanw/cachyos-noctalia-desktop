//! User settings (~/.config/andalus-desktop/settings.json) and the time of the last automatic or
//! manual change (~/.local/state/andalus-desktop/auto.json).
use crate::paths;
use serde::{Deserialize, Serialize};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

/// When to change something automatically. `every_min = 0` = no timer.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Auto {
    pub every_min: u32,
    pub on_login: bool,
    pub on_wake: bool,
    pub on_lock: bool,
}

/// How the Noctalia taskbar behaves, the same for every taskbar style (bars.rs applies it on top
/// of the style). An empty value keeps what the style itself does.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Taskbar {
    /// "" | "always" (always shown) | "smart" (hides while windows are open on the desktop, shows
    /// on an empty desktop) | "auto" (hides whenever the pointer leaves it)
    pub visibility: String,
    /// always shown: "" | "reserve" (windows stop at the taskbar) | "overlap" (windows go under it)
    pub space: String,
    /// hiding: windows make room for it only while it is shown
    pub reserve_while_shown: bool,
    /// hiding: wait this long after the pointer leaves (ms); None = the style's
    pub delay_ms: Option<u32>,
    /// hiding: show it for a moment when switching virtual desktops
    pub show_on_workspace_switch: bool,
    /// stay above full-screen windows (Noctalia's "overlay" layer)
    pub above_fullscreen: bool,
    /// "" | "top" | "bottom" | "left" | "right"
    pub position: String,
    /// "" | "compact" | "large"
    pub size: String,
    /// "" | "floating" (away from the edge) | "attached" (on the edge, square)
    pub shape: String,
    /// background opacity 0..1; None = the style's
    pub opacity: Option<f32>,
    /// "all" screens, or "primary" (the first) only
    pub screens: String,
    /// the Side Rail style's edge: "left" (default) | "right" (the Position choice above wins)
    pub rail_side: String,
}

impl Default for Taskbar {
    fn default() -> Self {
        Taskbar {
            visibility: String::new(),
            space: String::new(),
            reserve_while_shown: false,
            delay_ms: None,
            show_on_workspace_switch: true,
            above_fullscreen: false,
            position: String::new(),
            size: String::new(),
            shape: String::new(),
            opacity: None,
            screens: "all".into(),
            rail_side: "left".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// "random" | one of transition::KINDS | "off"
    pub transition: String,
    pub transition_ms: u32,
    pub wall: Auto,
    pub layout: Auto,
    /// KDE's lock screen shows the desktop wallpaper too
    pub lockscreen_follows: bool,
    /// wallpaper folder; empty = ~/Pictures/Wallpapers (subfolders become categories)
    pub wallpapers: String,
    /// taskbar behaviour, applied to every taskbar style
    pub taskbar: Taskbar,
    /// the side card of the layouts that have one (Horizon, Resonance; card.rs): "" = each
    /// layout's own, "system", "music" (music when it plays, else the system), "none"
    pub side_card: String,
    /// the second card of the layouts that have one (Resonance: sound, Vantage: storage and
    /// network, Script: the day line; card.rs `draw2`): "" = each layout's own, "none"
    pub second_card: String,
    /// the Studio's language: "" = the system's (English unless the session is Arabic), "en", "ar"
    pub language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            transition: "random".into(),
            transition_ms: 1200,
            wall: Auto::default(),
            layout: Auto::default(),
            lockscreen_follows: true,
            wallpapers: String::new(),
            taskbar: Taskbar::default(),
            side_card: String::new(),
            second_card: String::new(),
            language: String::new(),
        }
    }
}

pub fn load() -> Settings {
    fs::read(paths::settings_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(s: &Settings) {
    let _ = fs::create_dir_all(paths::config_dir());
    let _ = fs::write(paths::settings_file(), serde_json::to_vec_pretty(s).unwrap_or_default());
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Stamps {
    wall: u64,
    layout: u64,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn stamps() -> Stamps {
    fs::read(paths::auto_state_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Seconds since the wallpaper ("wall") or layout ("layout") last changed.
pub fn since(what: &str) -> u64 {
    let s = stamps();
    let t = if what == "wall" { s.wall } else { s.layout };
    now().saturating_sub(t)
}

/// Record a change, so the timer counts from the latest one (manual changes included).
pub fn touch(what: &str) {
    let mut s = stamps();
    if what == "wall" {
        s.wall = now();
    } else {
        s.layout = now();
    }
    let _ = fs::create_dir_all(paths::state_dir());
    let _ = fs::write(paths::auto_state_file(), serde_json::to_vec(&s).unwrap_or_default());
}

/// Installed from the andalus-studio package alone (no Andalus Center to set it up): turn on the
/// package's user unit once, so the app is resident from the next login (instant shortcut, the
/// automatic changes). Only once per user: a later `systemctl --user disable` is respected.
/// Runs on a worker thread of the resident instance.
pub fn enable_service_once() {
    let unit = "andalus-desktop.service";
    let marker = paths::state_dir().join("service-enabled-once");
    if marker.exists() || !std::path::Path::new("/usr/lib/systemd/user").join(unit).exists() {
        return;
    }
    let state = std::process::Command::new("systemctl")
        .args(["--user", "is-enabled", unit])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    // "enabled" (by Andalus Center, or by hand), "masked", "static"…: leave it as it is
    let ok = match state.as_str() {
        "disabled" => std::process::Command::new("systemctl")
            .args(["--user", "enable", unit])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success()),
        "" => false, // no user manager to ask: try again next time
        _ => true,
    };
    if ok {
        let _ = fs::create_dir_all(paths::state_dir());
        let _ = fs::write(&marker, format!("{state}\n"));
    }
}

/// The 0.1 slideshow was a systemd user timer; carry it over as "every 20 min" and remove it.
pub fn migrate_slideshow() {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join("systemd/user");
    let timer = dir.join("andalus-slideshow.timer");
    if !timer.exists() {
        return;
    }
    let was_on = std::process::Command::new("systemctl")
        .args(["--user", "is-enabled", "--quiet", "andalus-slideshow.timer"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = std::process::Command::new("systemctl").args(["--user", "disable", "--now", "andalus-slideshow.timer"]).status();
    let _ = fs::remove_file(&timer);
    let _ = fs::remove_file(dir.join("andalus-slideshow.service"));
    let _ = std::process::Command::new("systemctl").args(["--user", "daemon-reload"]).status();
    if was_on {
        let mut s = load();
        if s.wall.every_min == 0 {
            s.wall.every_min = 20;
            save(&s);
        }
    }
}
