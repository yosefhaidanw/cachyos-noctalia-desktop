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
    /// music rather than a video: a music player, or a browser tab of a music site (YouTube
    /// Music, Spotify, SoundCloud, Deezer…); a plain YouTube or other video tab is not
    pub music: bool,
    /// track length and position (µs), 0 when the player does not say
    pub length_us: i64,
    pub position_us: i64,
    /// its name on the bus
    pub player: String,
}

/// "PlayPause", "Next" or "Previous", said to this player.
pub fn control(player: &str, method: &'static str) {
    let player = player.to_string();
    glib::spawn_future_local(async move {
        let Ok(bus) = gio::bus_get_future(gio::BusType::Session).await else { return };
        let _ = bus.call_future(Some(&player), "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", method, None, None, gio::DBusCallFlags::NO_AUTO_START, 2000).await;
    });
}

/// Players that are browsers (their tabs may be videos).
fn is_browser(bus_name: &str) -> bool {
    let n = bus_name.to_ascii_lowercase();
    ["chromium", "chrome", "brave", "firefox", "vivaldi", "opera", "edge", "plasma-browser-integration", "librewolf", "zen", "epiphany", "falkon", "qutebrowser"]
        .iter()
        .any(|b| n.contains(b))
}

/// Video players: never "music".
fn is_video_player(bus_name: &str) -> bool {
    let n = bus_name.to_ascii_lowercase();
    ["vlc", "mpv", "celluloid", "totem", "haruna", "smplayer", "kodi", "showtime", "clapper"].iter().any(|b| n.contains(b))
}

/// Is this track music? `raw_title` is the title as the player gave it (with " - YouTube Music"…).
pub fn looks_like_music(bus_name: &str, raw_title: &str, url: &str) -> bool {
    let music_sites = ["music.youtube.com", "open.spotify.com", "soundcloud.com", "deezer.com", "music.apple.com", "tidal.com", "bandcamp.com"];
    let music_suffixes = [" - YouTube Music", " | Spotify", " - SoundCloud", " - Deezer"];
    if is_browser(bus_name) {
        return music_sites.iter().any(|s| url.contains(s)) || music_suffixes.iter().any(|s| raw_title.trim_end().ends_with(s));
    }
    if is_video_player(bus_name) {
        // mpv/VLC playing an audio file is music; a film is not
        let u = url.to_ascii_lowercase();
        return [".mp3", ".flac", ".ogg", ".opus", ".m4a", ".wav", ".aac"].iter().any(|e| u.ends_with(e));
    }
    true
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
        let raw = meta_str(&meta, "xesam:title");
        let url = meta_str(&meta, "xesam:url");
        let num = |v: Option<glib::Variant>| v.and_then(|v| v.get::<i64>().or_else(|| v.get::<u64>().map(|u| u as i64))).unwrap_or(0);
        let np = NowPlaying {
            title: clean_title(&raw),
            artist: meta_str(&meta, "xesam:artist"),
            art_url: meta_str(&meta, "mpris:artUrl"),
            playing: status == "Playing",
            music: looks_like_music(&p, &raw, &url),
            length_us: num(meta.lookup_value("mpris:length", None)),
            position_us: num(prop(&bus, &p, "Position")),
            player: p.clone(),
        };
        if np.playing {
            return Some(np);
        }
        best.get_or_insert(np);
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_or_video() {
        let brave = "org.mpris.MediaPlayer2.brave.instance123";
        assert!(!looks_like_music(brave, "Some talk - YouTube", "https://www.youtube.com/watch?v=x"));
        assert!(looks_like_music(brave, "Song - YouTube Music", ""));
        assert!(looks_like_music(brave, "Song", "https://open.spotify.com/track/1"));
        assert!(looks_like_music("org.mpris.MediaPlayer2.spotify", "Song", ""));
        assert!(!looks_like_music("org.mpris.MediaPlayer2.mpv", "film", "file:///v/film.mkv"));
        assert!(looks_like_music("org.mpris.MediaPlayer2.mpv", "song", "file:///m/song.flac"));
    }
}
