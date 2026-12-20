//! What is playing, from any MPRIS player on the session bus (Brave tabs, Spotify, mpv, …):
//! title, artist, album-art location and playback state. The playing player wins; otherwise
//! the first paused one. Read on demand (cheap D-Bus calls, ~1 per second from the visual).
use gtk::{gio, glib, prelude::*};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    /// file:// or http(s):// URL from mpris:artUrl (only file:// is read; nothing is downloaded)
    pub art_url: String,
    pub playing: bool,
}

fn call(bus: &gio::DBusConnection, dest: &str, path: &str, iface: &str, method: &str, args: Option<&glib::Variant>) -> Option<glib::Variant> {
    bus.call_sync(Some(dest), path, iface, method, args, None, gio::DBusCallFlags::NONE, 300, None::<&gio::Cancellable>)
        .ok()
}

fn prop(bus: &gio::DBusConnection, dest: &str, name: &str) -> Option<glib::Variant> {
    let v = call(
        bus,
        dest,
        "/org/mpris/MediaPlayer2",
        "org.freedesktop.DBus.Properties",
        "Get",
        Some(&("org.mpris.MediaPlayer2.Player", name).to_variant()),
    )?;
    // (v) -> inner variant
    v.child_value(0).as_variant()
}

fn players(bus: &gio::DBusConnection) -> Vec<String> {
    call(bus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames", None)
        .and_then(|v| v.child_value(0).get::<Vec<String>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
        .collect()
}

fn meta_str(meta: &glib::VariantDict, key: &str) -> String {
    let Some(v) = meta.lookup_value(key, None) else { return String::new() };
    if let Some(s) = v.str() {
        return s.to_string();
    }
    // xesam:artist is a string array
    v.get::<Vec<String>>().map(|a| a.join(", ")).unwrap_or_default()
}

/// Browser tabs report "Song - YouTube"; keep just the song.
fn clean_title(t: &str) -> String {
    let mut s = t.trim().to_string();
    for suffix in [" - YouTube Music", " - YouTube", " | Spotify", " - SoundCloud", " - Deezer"] {
        if let Some(x) = s.strip_suffix(suffix) {
            s = x.trim_end().to_string();
        }
    }
    s
}

pub fn now_playing() -> Option<NowPlaying> {
    let bus = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()?;
    let mut best: Option<NowPlaying> = None;
    for p in players(&bus) {
        let status = prop(&bus, &p, "PlaybackStatus").and_then(|v| v.str().map(String::from)).unwrap_or_default();
        if status == "Stopped" || status.is_empty() {
            continue;
        }
        let Some(meta) = prop(&bus, &p, "Metadata") else { continue };
        let meta = glib::VariantDict::new(Some(&meta));
        let np = NowPlaying {
            title: clean_title(&meta_str(&meta, "xesam:title")),
            artist: meta_str(&meta, "xesam:artist"),
            art_url: meta_str(&meta, "mpris:artUrl"),
            playing: status == "Playing",
        };
        if np.playing {
            return Some(np);
        }
        best.get_or_insert(np);
    }
    best
}
