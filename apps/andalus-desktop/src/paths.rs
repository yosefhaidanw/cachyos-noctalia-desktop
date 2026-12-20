//! XDG locations used by the app.
use std::env;
use std::path::PathBuf;

fn home() -> PathBuf {
    PathBuf::from(env::var_os("HOME").expect("HOME is not set"))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match env::var_os(var) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => home().join(fallback),
    }
}

/// Up to 0.3 the app was called "Andalus Studio" (that name is now the setup app): move its
/// cache/state/data/config folders once, so the index, favourites and settings survive.
pub fn migrate_legacy() {
    for (var, fallback) in [
        ("XDG_CACHE_HOME", ".cache"),
        ("XDG_STATE_HOME", ".local/state"),
        ("XDG_DATA_HOME", ".local/share"),
        ("XDG_CONFIG_HOME", ".config"),
    ] {
        let base = xdg(var, fallback);
        let (old, new) = (base.join("andalus-studio"), base.join("andalus-desktop"));
        if old.is_dir() && !new.exists() {
            let _ = std::fs::rename(&old, &new);
        }
    }
}

pub fn cache_dir() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache").join("andalus-desktop")
}
pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("andalus-desktop")
}
pub fn data_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("andalus-desktop")
}
pub fn thumbs_dir() -> PathBuf {
    cache_dir().join("thumbs")
}
pub fn index_file() -> PathBuf {
    cache_dir().join("index.json")
}
/// Layout definitions (shared with the older `desktop-layout` script).
pub fn layouts_file() -> PathBuf {
    match env::var_os("DESKTOP_LAYOUTS") {
        Some(v) => PathBuf::from(v),
        None => xdg("XDG_CONFIG_HOME", ".config").join("desktop-layouts/layouts.toml"),
    }
}
pub fn layout_state() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("desktop-layouts/current")
}
pub fn previews_dir() -> PathBuf {
    data_dir().join("previews")
}
pub fn noctalia_settings() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("noctalia/settings.toml")
}
pub fn favorites_file() -> PathBuf {
    state_dir().join("favorites.json")
}
pub fn ui_state_file() -> PathBuf {
    state_dir().join("ui.json")
}
pub fn wallpapers_root() -> PathBuf {
    match env::var_os("ANDALUS_WALLPAPERS") {
        Some(v) => PathBuf::from(v),
        None => {
            let s = crate::settings::load().wallpapers;
            if !s.trim().is_empty() {
                return expand_home(s.trim());
            }
            gtk::glib::user_special_dir(gtk::glib::UserDirectory::Pictures)
                .unwrap_or_else(|| xdg("XDG_PICTURES_DIR", "Pictures"))
                .join("Wallpapers")
        }
    }
}
pub fn expand_home(s: &str) -> PathBuf {
    match s.strip_prefix("~/") {
        Some(rest) => PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(rest),
        None => PathBuf::from(s),
    }
}
pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("andalus-desktop")
}
pub fn settings_file() -> PathBuf {
    config_dir().join("settings.json")
}
pub fn auto_state_file() -> PathBuf {
    state_dir().join("auto.json")
}
/// Transparent widget layers of each layout (scripts/capture-layout-previews.py).
pub fn overlays_dir() -> PathBuf {
    data_dir().join("overlays")
}
/// Layout cards: overlay composited over the current wallpaper's thumbnail.
pub fn composed_dir() -> PathBuf {
    cache_dir().join("layout-cards")
}
/// Transparent taskbar layers of each bar preset (scripts/capture-layout-previews.py --bars).
pub fn bar_overlays_dir() -> PathBuf {
    data_dir().join("bar-overlays")
}
/// Taskbar cards: bar overlay composited over the current wallpaper's thumbnail.
pub fn bar_cards_dir() -> PathBuf {
    cache_dir().join("bar-cards")
}
