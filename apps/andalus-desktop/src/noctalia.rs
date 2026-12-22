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

/// Noctalia's IPC socket in the runtime folder (`noctalia-<WAYLAND_DISPLAY>.sock`), if any.
fn ipc_socket() -> Option<std::path::PathBuf> {
    let rt = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    if let Some(d) = std::env::var_os("WAYLAND_DISPLAY").filter(|d| !d.is_empty()) {
        let p = rt.join(format!("noctalia-{}.sock", d.to_string_lossy()));
        return p.exists().then_some(p);
    }
    std::fs::read_dir(&rt).ok()?.flatten().map(|e| e.path()).find(|p| {
        let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        n.starts_with("noctalia-") && n.ends_with(".sock") && !n.contains("dmenu")
    })
}

/// Noctalia is installed and answering (re-checked at most every 20 s: it can start after us).
/// The check runs `noctalia msg` (~10 ms, a 28 MB program): on the GTK thread the answer comes
/// from its IPC socket instead and the real check is refreshed on a worker, so opening the picker
/// never waits for a subprocess.
pub fn available() -> bool {
    use std::sync::Mutex;
    use std::time::Instant;
    static C: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    static INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static REFRESHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !*INSTALLED.get_or_init(|| have("noctalia")) {
        return false;
    }
    let cached = C.lock().ok().and_then(|g| *g);
    if let Some((t, v)) = cached {
        if t.elapsed().as_secs() < 20 {
            return v;
        }
    }
    let check = || {
        let v = run(Command::new("noctalia").args(["msg", "wallpaper-get"]), 2, false).is_some_and(|(ok, _)| ok);
        if let Ok(mut g) = C.lock() {
            *g = Some((Instant::now(), v));
        }
        v
    };
    if gtk::is_initialized_main_thread() {
        if !REFRESHING.swap(true, std::sync::atomic::Ordering::SeqCst) {
            std::thread::spawn(move || {
                check();
                REFRESHING.store(false, std::sync::atomic::Ordering::SeqCst);
            });
        }
        // until the worker answers: the last answer when there is one, else the socket
        return cached.map(|c| c.1).unwrap_or_else(|| ipc_socket().is_some());
    }
    check()
}

/// Last known wallpaper for a moment: the picker, the visual and transitions all ask, often
/// together, and every answer is a subprocess. Updated directly when we set one.
static CURRENT: std::sync::Mutex<Option<(std::time::Instant, String)>> = std::sync::Mutex::new(None);

fn remember(path: &Path) {
    if let Ok(mut c) = CURRENT.lock() {
        *c = Some((std::time::Instant::now(), path.to_string_lossy().to_string()));
    }
    let f = crate::paths::state_dir().join("wallpaper");
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let _ = std::fs::write(f, path.to_string_lossy().as_bytes());
}

/// Run with a deadline: a hung IPC must never freeze the resident process (killed after `secs`).
fn run(cmd: &mut Command, secs: u64, capture: bool) -> Option<(bool, String)> {
    use std::io::Read;
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    cmd.stdout(if capture { Stdio::piped() } else { Stdio::null() });
    let mut child = cmd.spawn().ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                let mut out = String::new();
                if let Some(mut o) = child.stdout.take() {
                    let _ = o.read_to_string(&mut out);
                }
                return Some((st.success(), out));
            }
            Ok(None) if start.elapsed().as_secs() < secs => sleep(Duration::from_millis(3)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                eprintln!("andalus-desktop: {:?} timed out", cmd.get_program());
                return None;
            }
        }
    }
}

/// [`run`] with stdout captured, for other modules.
pub fn run_cmd(cmd: &mut Command, secs: u64) -> Option<(bool, String)> {
    run(cmd, secs, true)
}

fn quiet(cmd: &mut Command) -> bool {
    run(cmd, 15, false).is_some_and(|(ok, _)| ok)
}

pub fn validate(file: &Path) -> bool {
    quiet(Command::new("noctalia").args(["config", "validate"]).arg(file))
}

pub fn enabled_plugins() -> BTreeSet<String> {
    let Some((_, out)) = run(Command::new("noctalia").args(["msg", "plugins", "list"]), 5, true) else { return BTreeSet::new() };
    out.lines()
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
        notify(
            "dialog-error",
            crate::i18n::t("Cannot set the wallpaper", "تعذّر تعيين الخلفية"),
            crate::i18n::t("Needs Noctalia, KDE Plasma or swww", "يحتاج Noctalia أو KDE Plasma أو swww"),
        );
        false
    };
    if ok {
        remember(path);
        if available() {
            let p = path.to_path_buf();
            std::thread::spawn(move || crate::preview::warm(&p));
        }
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
    if let Ok(c) = CURRENT.lock() {
        if let Some((t, s)) = c.as_ref().filter(|(t, _)| t.elapsed().as_secs() < 3) {
            let _ = t;
            return Some(s.clone());
        }
    }
    if available() {
        // Noctalia writes the wallpaper to its state file when it changes: read it there (a stat,
        // and a parse when it changed) instead of asking over IPC (a subprocess, ~10 ms)
        if let Some(s) = state_file_wallpaper() {
            return Some(s);
        }
        if let Some((_, out)) = run(Command::new("noctalia").args(["msg", "wallpaper-get"]), 2, true) {
            let s = out.trim().to_string();
            if !s.is_empty() {
                if let Ok(mut c) = CURRENT.lock() {
                    *c = Some((std::time::Instant::now(), s.clone()));
                }
                return Some(s);
            }
        }
    }
    // Noctalia not answering (not running, busy, or not installed): the last one we set, what
    // Noctalia saved, else Plasma's own setting
    let mine = std::fs::read_to_string(crate::paths::state_dir().join("wallpaper")).ok().map(|s| s.trim().to_string());
    if let Some(s) = mine.filter(|s| Path::new(s).is_file()) {
        return Some(s);
    }
    if let Some(p) = noctalia_saved_wallpaper() {
        return Some(p.to_string_lossy().to_string());
    }
    plasma_wallpaper().map(|p| p.to_string_lossy().to_string())
}

/// The wallpaper on screen as Noctalia's state file has it: the one monitor's entry (or
/// `[wallpaper.last]` when there is none). None — ask Noctalia instead — when the file is missing or
/// unreadable, or with several monitors (which one `wallpaper-get` means is Noctalia's choice).
/// Parsed again only when the file changed.
fn state_file_wallpaper() -> Option<String> {
    use std::sync::Mutex;
    use std::time::SystemTime;
    type Parsed = (SystemTime, u64, Vec<String>, Option<String>);
    static PARSED: Mutex<Option<Parsed>> = Mutex::new(None);
    let screens = crate::layouts::remembered_screens()?;
    let f = crate::paths::noctalia_settings();
    let meta = std::fs::metadata(&f).ok()?;
    let (mtime, len) = (meta.modified().ok()?, meta.len());
    let mut g = PARSED.lock().ok()?;
    if let Some((m, l, sc, v)) = g.as_ref() {
        if (*m, *l) == (mtime, len) && *sc == screens {
            return v.clone();
        }
    }
    let v = std::fs::read_to_string(&f).ok().and_then(|t| wallpaper_in_state(&t, &screens));
    *g = Some((mtime, len, screens, v.clone()));
    v
}

/// See `state_file_wallpaper`: the text of ~/.local/state/noctalia/settings.toml and the screens'
/// connectors → the wallpaper. Only with one screen, and only when the file's monitor entries are
/// that screen's (or there are none: then `[wallpaper.last]`).
fn wallpaper_in_state(text: &str, screens: &[String]) -> Option<String> {
    let [screen] = screens else { return None };
    let t = text.parse::<toml::Table>().ok()?;
    let w = t.get("wallpaper")?;
    let path_of = |v: &toml::Value| v.get("path").and_then(|p| p.as_str()).filter(|s| !s.is_empty()).map(String::from);
    match w.get("monitors").and_then(|m| m.as_table()).filter(|m| !m.is_empty()) {
        Some(m) if m.len() == 1 => m.get(screen.as_str()).and_then(path_of),
        Some(_) => None,
        None => w.get("last").and_then(path_of),
    }
}

/// The wallpaper in Noctalia's own files: ~/.local/state/noctalia/settings.toml (`[wallpaper.last]`,
/// then a monitor's), else `[wallpaper.default]` of ~/.config/noctalia/config.toml.
pub fn noctalia_saved_wallpaper() -> Option<std::path::PathBuf> {
    saved_wallpaper_in(&crate::paths::noctalia_settings(), &config_home().join("noctalia/config.toml"))
}

fn saved_wallpaper_in(settings: &Path, config: &Path) -> Option<std::path::PathBuf> {
    let read = |f: &Path| std::fs::read_to_string(f).ok().and_then(|t| t.parse::<toml::Table>().ok());
    let path_of = |v: Option<&toml::Value>| v.and_then(|t| t.get("path")).and_then(|p| p.as_str()).map(std::path::PathBuf::from);
    let mut found = vec![];
    if let Some(t) = read(settings) {
        if let Some(w) = t.get("wallpaper") {
            found.push(path_of(w.get("last")));
            if let Some(m) = w.get("monitors").and_then(|m| m.as_table()) {
                found.extend(m.values().map(|v| path_of(Some(v))));
            }
            found.push(path_of(w.get("default")));
        }
    }
    if let Some(t) = read(config) {
        found.push(path_of(t.get("wallpaper").and_then(|w| w.get("default"))));
    }
    found.into_iter().flatten().find(|p| p.is_file())
}

fn config_home() -> std::path::PathBuf {
    match std::env::var_os("XDG_CONFIG_HOME") {
        Some(v) if !v.is_empty() => v.into(),
        _ => crate::paths::expand_home("~/.config"),
    }
}

/// `key=` of `[group]` in an INI-style text.
fn ini_value(text: &str, group: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            inside = l == format!("[{group}]");
        } else if inside {
            if let Some(v) = l.strip_prefix(key).and_then(|r| r.strip_prefix('=')) {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

/// Plasma's wallpaper: the `Image=` of the desktop (a file, or a wallpaper package such as
/// "Next"), else the default of the global theme (look-and-feel), which is what a fresh KDE shows
/// without ever writing it down.
fn plasma_wallpaper() -> Option<std::path::PathBuf> {
    let rc = std::fs::read_to_string(config_home().join("plasma-org.kde.plasma.desktop-appletsrc")).unwrap_or_default();
    if let Some(p) = rc.lines().filter_map(|l| l.trim().strip_prefix("Image=")).find_map(resolve_image) {
        return Some(p);
    }
    let globals = [config_home().join("kdeglobals"), "/etc/xdg/kdeglobals".into()];
    let lnf = globals
        .iter()
        .find_map(|f| std::fs::read_to_string(f).ok().and_then(|t| ini_value(&t, "KDE", "LookAndFeelPackage")))
        .unwrap_or_else(|| "org.kde.breeze.desktop".into());
    let image = (!lnf.contains('/'))
        .then(|| {
            [crate::paths::expand_home("~/.local/share/plasma/look-and-feel"), "/usr/share/plasma/look-and-feel".into()]
                .iter()
                .find_map(|d| std::fs::read_to_string(d.join(&lnf).join("contents/defaults")).ok())
                .and_then(|t| ini_value(&t, "Wallpaper", "Image"))
        })
        .flatten();
    resolve_image(image.as_deref().unwrap_or("Next"))
}

/// A picture from `Image=`: a file (`file://` or a path), or a wallpaper package (its folder, or
/// a name in ~/.local/share/wallpapers or /usr/share/wallpapers) → its best landscape picture.
pub fn resolve_image(v: &str) -> Option<std::path::PathBuf> {
    let v = v.trim().trim_start_matches("file://");
    if v.is_empty() {
        return None;
    }
    let p = Path::new(v);
    if p.is_file() {
        return Some(p.to_path_buf());
    }
    let dir = if p.is_absolute() {
        p.to_path_buf()
    } else if !v.contains('/') && !v.starts_with('.') {
        [crate::paths::expand_home("~/.local/share/wallpapers"), "/usr/share/wallpapers".into()].into_iter().map(|d| d.join(v)).find(|d| d.is_dir())?
    } else {
        return None;
    };
    let images = dir.join("contents/images");
    let names: Vec<String> = std::fs::read_dir(&images).ok()?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    pick_package_image(&names).map(|n| images.join(n))
}

/// From a wallpaper package's `WxH.ext` pictures: a landscape one closest to 16:9, and of those
/// the one nearest 2560 px wide (enough for a blurred backdrop, quick to decode).
pub fn pick_package_image(names: &[String]) -> Option<String> {
    let size = |n: &str| -> Option<(u32, u32)> {
        let stem = n.rsplit_once('.').map(|x| x.0)?;
        let (w, h) = stem.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    };
    let pics = names.iter().filter(|n| {
        let l = n.to_lowercase();
        [".png", ".jpg", ".jpeg", ".webp"].iter().any(|x| l.ends_with(x))
    });
    pics.min_by_key(|n| match size(n) {
        Some((w, h)) if w >= h && h > 0 => {
            let aspect = ((w as f64 / h as f64 - 16.0 / 9.0).abs() * 1000.0) as u64;
            (0, aspect, (w as i64 - 2560).unsigned_abs())
        }
        Some(_) => (1, 0, 0),
        None => (2, 0, 0),
    })
    .cloned()
}

pub fn notify(icon: &str, title: &str, body: &str) {
    let icon = if icon.is_empty() { "preferences-desktop-wallpaper" } else { icon };
    let _ = Command::new("notify-send")
        .args(["-a", crate::i18n::app_name(), "-i", icon, "-t", "1800", title, body])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_gives_its_landscape_16_9_picture() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(pick_package_image(&v(&["1440x2960.png", "5120x2880.png", "7680x2160.png"])).as_deref(), Some("5120x2880.png"));
        assert_eq!(pick_package_image(&v(&["1920x1080.jpg", "3840x2160.jpg", "1080x1920.jpg"])).as_deref(), Some("1920x1080.jpg"), "the one nearest 2560 wide");
        assert_eq!(pick_package_image(&v(&["3840x2180.png"])).as_deref(), Some("3840x2180.png"));
        assert_eq!(pick_package_image(&v(&["readme.txt"])), None);
    }

    #[test]
    fn noctalia_files_give_the_wallpaper() {
        let d = std::env::temp_dir().join(format!("andalus-noct-{}", std::process::id()));
        let pic = d.join("pic.jpg");
        std::fs::create_dir_all(d.join("state/noctalia")).unwrap();
        std::fs::write(&pic, b"x").unwrap();
        std::fs::write(
            d.join("state/noctalia/settings.toml"),
            format!("[wallpaper]\nfill_mode = \"center\"\n[wallpaper.last]\npath = \"{}\"\n[wallpaper.monitors.DP-3]\npath = \"/nope.jpg\"\n", pic.display()),
        )
        .unwrap();
        assert_eq!(saved_wallpaper_in(&d.join("state/noctalia/settings.toml"), &d.join("none.toml")), Some(pic));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_state_file_gives_the_wallpaper_on_one_screen_only() {
        let one = "[wallpaper]\nfill_mode = \"center\"\n[wallpaper.default]\npath = \"/d.jpg\"\n[wallpaper.last]\npath = \"/l.jpg\"\n[wallpaper.monitors.DP-3]\npath = \"/m.jpg\"\n[[wallpaper.favorite]]\npath = \"/f.jpg\"\n";
        let dp = ["DP-3".to_string()];
        assert_eq!(wallpaper_in_state(one, &dp).as_deref(), Some("/m.jpg"));
        assert_eq!(wallpaper_in_state(one, &["eDP-1".to_string()]), None, "another screen's entry: ask Noctalia");
        assert_eq!(wallpaper_in_state(one, &["DP-3".to_string(), "HDMI-1".to_string()]), None, "two screens: ask Noctalia");
        let two = format!("{one}[wallpaper.monitors.HDMI-1]\npath = \"/n.jpg\"\n");
        assert_eq!(wallpaper_in_state(&two, &dp), None, "entries for two screens: ask Noctalia");
        assert_eq!(wallpaper_in_state("[wallpaper]\n[wallpaper.last]\npath = \"/l.jpg\"\n", &dp).as_deref(), Some("/l.jpg"));
        assert_eq!(wallpaper_in_state("[bar]\nx = 1\n", &dp), None);
        assert_eq!(wallpaper_in_state("not toml [", &dp), None);
    }

    #[test]
    fn ini_values_by_group() {
        let t = "[General]\nImage=x\n[Wallpaper]\nImage=Next\n";
        assert_eq!(ini_value(t, "Wallpaper", "Image").as_deref(), Some("Next"));
        assert_eq!(ini_value(t, "KDE", "Image"), None);
    }
}
