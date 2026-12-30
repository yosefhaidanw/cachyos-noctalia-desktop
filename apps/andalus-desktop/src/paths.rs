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

/// The 0.3 build used the id "andalus-studio" (cache/state/data/config folders); move them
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
/// Read-only defaults from the andalus-studio package: layouts.toml, overlays/, bar-overlays/.
/// The user's own copy of a file, when there is one, wins (`ANDALUS_STUDIO_DATA` overrides).
pub fn system_data_dir() -> PathBuf {
    match env::var_os("ANDALUS_STUDIO_DATA") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from("/usr/share/andalus-studio"),
    }
}

/// Layout definitions: the user's ~/.config/desktop-layouts/layouts.toml when it exists (made by
/// Andalus Center, or copied there to edit), else the package's default.
pub fn layouts_file() -> PathBuf {
    if let Some(v) = env::var_os("DESKTOP_LAYOUTS") {
        return PathBuf::from(v);
    }
    let user = xdg("XDG_CONFIG_HOME", ".config").join("desktop-layouts/layouts.toml");
    let sys = system_data_dir().join("layouts.toml");
    if !user.exists() && sys.exists() { sys } else { user }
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
/// What Andalus Center remembers (its language, its look).
pub fn center_settings() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("andalus/studio.json")
}
/// What each screen shows, with several of them (screens.rs).
pub fn screens_file() -> PathBuf {
    config_dir().join("screens.json")
}
pub fn auto_state_file() -> PathBuf {
    state_dir().join("auto.json")
}
/// Transparent widget layers of each layout (scripts/capture-layout-previews.py): the user's
/// folder first, then the package's.
pub fn overlays_dirs() -> [PathBuf; 2] {
    [data_dir().join("overlays"), system_data_dir().join("overlays")]
}
/// The user's folder of layers: also the card of their own page, which the arranging screen makes.
pub fn own_overlays_dir() -> PathBuf {
    data_dir().join("overlays")
}
/// Layout cards: overlay composited over the current wallpaper's thumbnail.
pub fn composed_dir() -> PathBuf {
    cache_dir().join("layout-cards")
}
/// Transparent taskbar layers of each bar preset (scripts/capture-layout-previews.py --bars),
/// the user's folder first, then the package's.
pub fn bar_overlays_dirs() -> [PathBuf; 2] {
    [data_dir().join("bar-overlays"), system_data_dir().join("bar-overlays")]
}
/// Taskbar cards: bar overlay composited over the current wallpaper's thumbnail.
pub fn bar_cards_dir() -> PathBuf {
    cache_dir().join("bar-cards")
}
