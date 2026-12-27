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

/// The taskbar settings with a fixed set of values (`bar tune`); the first is the default.
/// "style" (as each style has it) is kept as an empty value.
const CHOICES: &[(&str, &[&str])] = &[
    ("position", &["style", "bottom", "top", "left", "right"]),
    ("visibility", &["style", "always", "smart", "auto"]),
    ("size", &["style", "compact", "large"]),
    ("shape", &["style", "floating", "attached"]),
    ("space", &["style", "reserve", "overlap"]),
    ("reserve_while_shown", &["false", "true"]),
    ("show_on_workspace_switch", &["true", "false"]),
    ("above_fullscreen", &["false", "true"]),
    ("screens", &["all", "primary"]),
    ("rail_side", &["left", "right"]),
];

impl Taskbar {
    /// Every key `set` knows, with its values (for messages).
    pub fn keys() -> String {
        let l: Vec<String> = CHOICES.iter().map(|(k, v)| format!("  {k}={}", v.join("|"))).collect();
        format!("{}\n  opacity=style|0..1\n  delay_ms=style|0..600000", l.join("\n"))
    }

    /// One setting by its name in settings.json. An unknown key or value is an error and changes
    /// nothing.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let value = if value.is_empty() { "style" } else { value };
        let bad = |values: &str| Err(format!("{key}: no value '{value}' (one of: {values})"));
        let own = value == "style";
        match key {
            "opacity" => match value.parse::<f32>() {
                _ if own => self.opacity = None,
                Ok(o) if (0.0..=1.0).contains(&o) => self.opacity = Some(o),
                _ => return bad("style, 0 to 1"),
            },
            "delay_ms" => match value.parse::<u32>() {
                _ if own => self.delay_ms = None,
                Ok(d) if d <= 600_000 => self.delay_ms = Some(d),
                _ => return bad("style, 0 to 600000"),
            },
            _ => {
                let Some((_, values)) = CHOICES.iter().find(|c| c.0 == key) else {
                    return Err(format!("unknown taskbar setting '{key}'. The settings:\n{}", Taskbar::keys()));
                };
                if !values.contains(&value) {
                    return bad(&values.join(", "));
                }
                let v = if own { String::new() } else { value.to_string() };
                match key {
                    "position" => self.position = v,
                    "visibility" => self.visibility = v,
                    "size" => self.size = v,
                    "shape" => self.shape = v,
                    "space" => self.space = v,
                    "screens" => self.screens = v,
                    "rail_side" => self.rail_side = v,
                    "reserve_while_shown" => self.reserve_while_shown = v == "true",
                    "show_on_workspace_switch" => self.show_on_workspace_switch = v == "true",
                    _ => self.above_fullscreen = v == "true",
                }
            }
        }
        Ok(())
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
    /// what the desktop's "Enter Edit Mode" opens: "" = Andalus's arranging screen, "plasma"
    pub edit_mode: String,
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
            edit_mode: String::new(),
        }
    }
}

/// The settings; a file that cannot be read is kept aside, and said ([`say_damaged`]).
pub fn load() -> Settings {
    kept(&paths::settings_file())
}

/// One of the Studio's own files. A damaged one is moved to `<name>.broken` before the first save
/// would write over it.
pub fn kept<T: Default + serde::de::DeserializeOwned>(p: &std::path::Path) -> T {
    let (v, bad) = andalus_core::keep::read_json(p);
    if let Some(bad) = bad {
        let to = bad.kept.as_ref().map_or_else(|| "still there".to_string(), |k| format!("kept as {}", k.display()));
        eprintln!("andalus-desktop: {} could not be read ({to}); starting from the defaults", p.display());
        if let Ok(mut d) = DAMAGED.lock() {
            if !d.contains(&bad) {
                d.push(bad);
            }
        }
    }
    v
}

static DAMAGED: std::sync::Mutex<Vec<andalus_core::keep::Damaged>> = std::sync::Mutex::new(vec![]);

/// Tell the person, once, about the files that could not be read. (Not from [`kept`] itself: the
/// language of the message is one of the settings.)
pub fn say_damaged() {
    let all = DAMAGED.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default();
    for d in all.into_iter().filter(|d| d.kept.is_some()) {
        let name = |p: &std::path::Path| p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let (file, to) = (name(&d.file), d.kept.as_deref().map(name).unwrap_or_default());
        let body = if crate::i18n::is_arabic() {
            format!("الملف \u{2068}{file}\u{2069} تالف، فبدأ الاستوديو باختياراته المعتادة. لم يُحذف، وهو محفوظ بجانبه باسم \u{2068}{to}\u{2069}")
        } else {
            format!("{file} is damaged, so the Studio starts with its usual choices. It was not deleted: it is kept beside it as {to}")
        };
        crate::noctalia::notify_for(10_000, "dialog-warning", crate::i18n::t("Your choices could not be read", "تعذّرت قراءة اختياراتك"), &body);
    }
}

/// A choice that could not be saved is said, not swallowed.
pub fn say_not_saved(r: Result<(), String>) {
    if let Err(e) = r {
        eprintln!("andalus-desktop: not saved: {e}");
        crate::noctalia::notify_for(10_000, "dialog-warning", crate::i18n::t("This choice could not be saved", "تعذّر حفظ هذا الاختيار"), &format!("\u{2068}{e}\u{2069}"));
    }
}

pub fn save(s: &Settings) -> std::io::Result<()> {
    // (never half a file: the resident instance, the command line and Andalus Center all read it)
    andalus_core::keep::write(&paths::settings_file(), &serde_json::to_vec_pretty(s)?).map_err(std::io::Error::other)
}

/// The settings stay as they are while this is held: whoever reads them, writes something made
/// from them (the taskbar) and saves them does it without another process in between. Not twice in
/// one thread.
pub struct Held(#[allow(dead_code)] fs::File, #[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

pub fn hold() -> std::io::Result<Held> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    fs::create_dir_all(paths::config_dir())?;
    let lock = fs::OpenOptions::new().create(true).truncate(false).write(true).open(paths::config_dir().join(".settings.lock"))?;
    lock.lock()?;
    Ok(Held(lock, one))
}

/// Change the settings (`save` alone only under `hold`): the file as it is now, under a lock, with only what `f` changes. So the
/// resident instance and the command line never write an old copy over each other's changes.
pub fn edit(f: impl FnOnce(&mut Settings)) -> std::io::Result<()> {
    let _held = hold()?;
    let old = load();
    let mut s = old.clone();
    f(&mut s);
    if s == old && paths::settings_file().exists() {
        return Ok(());
    }
    save(&s)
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
        let _ = edit(|s| {
            if s.wall.every_min == 0 {
                s.wall.every_min = 20;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taskbar_settings_by_name() {
        let mut t = Taskbar::default();
        for (k, values) in CHOICES {
            for v in values.iter() {
                t.set(k, v).unwrap();
            }
            t.set(k, values[0]).unwrap(); // the first is the default
        }
        assert_eq!(t, Taskbar::default());
        t.set("opacity", "0.7").unwrap();
        t.set("delay_ms", "350").unwrap();
        t.set("position", "left").unwrap();
        assert_eq!((t.opacity, t.delay_ms, t.position.as_str()), (Some(0.7), Some(350), "left"));
        t.set("position", "").unwrap();
        assert_eq!(t.position, "");
        let before = t.clone();
        for (k, v) in [("position", "middle"), ("colour", "red"), ("opacity", "7"), ("opacity", "NaN"), ("delay_ms", "-1"), ("above_fullscreen", "yes"), ("screens", "style"), ("Position", "top")] {
            assert!(t.set(k, v).is_err(), "{k}={v}");
        }
        assert_eq!(t, before, "a refused value changes nothing");
        // every field of the struct can be set by name
        let j = serde_json::to_value(Taskbar::default()).unwrap();
        for k in j.as_object().unwrap().keys() {
            assert!(Taskbar::keys().contains(&format!("  {k}=")), "{k}");
        }
    }
}
