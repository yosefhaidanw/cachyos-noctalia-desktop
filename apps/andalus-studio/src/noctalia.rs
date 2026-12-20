//! Thin wrappers around `noctalia msg` and friends, with fallbacks so the wallpaper part works
//! without Noctalia: KDE Plasma (`plasma-apply-wallpaperimage`) or swww. Desktop layouts need
//! Noctalia (its desktop widgets).
use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

fn have(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

/// Noctalia is installed and answering (re-checked at most every 20 s: it can start after us).
pub fn available() -> bool {
    use std::sync::Mutex;
    use std::time::Instant;
    static C: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    if let Ok(g) = C.lock() {
        if let Some((t, v)) = *g {
            if t.elapsed().as_secs() < 20 {
                return v;
            }
        }
    }
    let v = have("noctalia") && quiet(Command::new("noctalia").args(["msg", "wallpaper-get"]));
    if let Ok(mut g) = C.lock() {
        *g = Some((Instant::now(), v));
    }
    v
}

fn remember(path: &Path) {
    let f = crate::paths::state_dir().join("wallpaper");
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let _ = std::fs::write(f, path.to_string_lossy().as_bytes());
}

fn quiet(cmd: &mut Command) -> bool {
    cmd.stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

pub fn validate(file: &Path) -> bool {
    quiet(Command::new("noctalia").args(["config", "validate"]).arg(file))
}

pub fn enabled_plugins() -> BTreeSet<String> {
    let out = Command::new("noctalia").args(["msg", "plugins", "list"]).output();
    let Ok(out) = out else { return BTreeSet::new() };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.trim_end().ends_with(" enabled"))
        .filter_map(|l| l.split_whitespace().next().map(String::from))
        .collect()
}

/// `noctalia msg plugins <verb> <id>`, retried: a burst of IPC calls can fail with EAGAIN.
pub fn plugin(verb: &str, id: &str) -> bool {
    for _ in 0..3 {
        if quiet(Command::new("noctalia").args(["msg", "plugins", verb, id])) {
            return true;
        }
        sleep(Duration::from_millis(800));
    }
    false
}

/// Sets the wallpaper on every output: Noctalia hands it to Plasma and regenerates the theme.
/// With the setting on (default), KDE's lock screen gets the same picture.
pub fn set_wallpaper(path: &Path) -> bool {
    let ok = if available() {
        quiet(Command::new("noctalia").args(["msg", "wallpaper-set"]).arg(path))
    } else if have("plasma-apply-wallpaperimage") {
        quiet(Command::new("plasma-apply-wallpaperimage").arg(path))
    } else if have("swww") {
        quiet(Command::new("swww").args(["img", "--transition-type", "none"]).arg(path))
    } else {
        notify("dialog-error", "Cannot set the wallpaper", "Needs Noctalia, KDE Plasma or swww");
        false
    };
    if ok {
        remember(path);
    }
    if ok && crate::settings::load().lockscreen_follows && have("kwriteconfig6") {
        set_lockscreen_wallpaper(path);
    }
    ok
}

/// ~/.config/kscreenlockerrc [Greeter][Wallpaper][org.kde.image][General] Image/PreviewImage.
pub fn set_lockscreen_wallpaper(path: &Path) -> bool {
    let url = format!("file://{}", path.display());
    ["Image", "PreviewImage"].iter().all(|key| {
        quiet(Command::new("kwriteconfig6").args([
            "--file", "kscreenlockerrc", "--group", "Greeter", "--group", "Wallpaper", "--group", "org.kde.image",
            "--group", "General", "--key", key, &url,
        ]))
    })
}

pub fn current_wallpaper() -> Option<String> {
    if available() {
        if let Ok(out) = Command::new("noctalia").args(["msg", "wallpaper-get"]).output() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    // without Noctalia: the last one we set, else Plasma's own setting
    let mine = std::fs::read_to_string(crate::paths::state_dir().join("wallpaper")).ok().map(|s| s.trim().to_string());
    if let Some(s) = mine.filter(|s| Path::new(s).exists()) {
        return Some(s);
    }
    let rc = crate::paths::expand_home("~/.config/plasma-org.kde.plasma.desktop-appletsrc");
    let text = std::fs::read_to_string(rc).ok()?;
    text.lines()
        .filter_map(|l| l.strip_prefix("Image="))
        .map(|v| v.trim_start_matches("file://").to_string())
        .find(|p| Path::new(p).exists())
}

pub fn notify(icon: &str, title: &str, body: &str) {
    let icon = if icon.is_empty() { "preferences-desktop-wallpaper" } else { icon };
    let _ = Command::new("notify-send")
        .args(["-a", "Andalus Studio", "-i", icon, "-t", "1800", title, body])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
