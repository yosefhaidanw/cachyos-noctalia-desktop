//! Thin wrappers around `noctalia msg` and friends.
use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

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
    let ok = quiet(Command::new("noctalia").args(["msg", "wallpaper-set"]).arg(path));
    if ok && crate::settings::load().lockscreen_follows {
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
    let out = Command::new("noctalia").args(["msg", "wallpaper-get"]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

pub fn notify(icon: &str, title: &str, body: &str) {
    let icon = if icon.is_empty() { "preferences-desktop-wallpaper" } else { icon };
    let _ = Command::new("notify-send")
        .args(["-a", "Andalus Studio", "-i", icon, "-t", "1800", title, body])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
