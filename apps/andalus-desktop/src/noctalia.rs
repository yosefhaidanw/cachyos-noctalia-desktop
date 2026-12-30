//! Thin wrappers around `noctalia msg` and friends, with fallbacks so the wallpaper part works
//! without Noctalia: KDE Plasma (`plasma-apply-wallpaperimage`) or swww. Desktop layouts need
//! Noctalia (its desktop widgets).
use crate::screens::{self, Choice, Scope, Screen};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

fn have(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

/// Noctalia's IPC socket in the runtime folder (`noctalia-<WAYLAND_DISPLAY>.sock`), if any.
fn ipc_socket() -> Option<PathBuf> {
    let rt = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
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
    plugins(true).into_iter().collect()
}

/// The plugins that are on this computer, or only those that are enabled.
pub fn plugins(enabled: bool) -> Vec<String> {
    let Some((_, out)) = run(Command::new("noctalia").args(["msg", "plugins", "list"]), 5, true) else { return vec![] };
    out.lines()
        .filter(|l| !enabled || l.trim_end().ends_with(" enabled"))
        .filter_map(|l| l.split_whitespace().next().filter(|w| w.contains('/')).map(String::from))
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

/// Write `path` anew from what is in it: `make` gives the new text (None: nothing to change), and
/// `check` has the last word on the finished file. Noctalia writes to its files too; when one
/// changed while we were at it, we start over from its new text instead of undoing its change.
pub fn rewrite(path: &Path, make: impl Fn(&str) -> Result<Option<String>, String>, check: impl Fn(&Path) -> Result<(), String>) -> Result<bool, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let staged = path.with_file_name(format!(".{name}.andalus-desktop.{}", std::process::id()));
    for _ in 0..6 {
        let old = std::fs::read_to_string(path).unwrap_or_default();
        let Some(new) = make(&old)? else { return Ok(false) };
        if new == old {
            return Ok(false);
        }
        std::fs::write(&staged, &new).map_err(|e| format!("{}: {e}", staged.display()))?;
        if let Err(e) = check(&staged) {
            let _ = std::fs::remove_file(&staged);
            return Err(e);
        }
        if std::fs::read_to_string(path).unwrap_or_default() == old {
            return std::fs::rename(&staged, path).map(|_| true).map_err(|e| format!("{}: {e}", path.display()));
        }
        sleep(Duration::from_millis(150));
    }
    let _ = std::fs::remove_file(&staged);
    Err(format!("{} keeps changing; nothing written", path.display()))
}

/// One wallpaper change: which picture on which screen, and what to remember about it.
#[derive(Clone, Debug)]
pub struct Change {
    pub walls: Vec<(Screen, PathBuf)>,
    /// All: one picture everywhere; One: the picture of one screen; None: each its own (kept as
    /// that screen's choice)
    pub scope: Option<Scope>,
}

impl Change {
    /// This change, not made yet, when `new` comes: is there a screen it alone changes?
    pub fn left_by(&self, new: &Change) -> bool {
        self.walls.iter().any(|(s, _)| !new.walls.iter().any(|(n, _)| n.connector == s.connector))
    }

    /// `path` on the screens of `scope`.
    pub fn one(path: &Path, scope: &Scope) -> Change {
        let l = screens::list();
        Change { walls: screens::of_scope(scope, &l).into_iter().map(|s| (s, path.to_path_buf())).collect(), scope: Some(scope.clone()) }
    }

    /// Set it now (worker threads; the transitions call it once their surfaces cover the screens).
    pub fn set(&self) -> bool {
        // one after the other: each looks after the pictures of all screens while it works
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let l = screens::list();
        let main_now = current_wallpaper().unwrap_or_default();
        let everywhere = self.scope == Some(Scope::All) || l.is_empty();
        let ok = match self.walls.first() {
            None => return false,
            Some((_, p)) if everywhere => set_wallpaper(p),
            _ => set_on(&self.walls, &l),
        };
        // a screen unplugged since it was asked for: its choice is kept, and shown when it is back
        let one_gone = matches!(self.scope, Some(Scope::One(_))) && available();
        if ok || one_gone {
            // ("all screens" were those connected when it was asked for)
            let asked: Vec<Screen> = self.walls.iter().map(|w| w.0.clone()).collect();
            screens::update(|st| match &self.scope {
                Some(s) => {
                    if let Some((_, p)) = self.walls.first() {
                        st.wall.choose(s, &p.to_string_lossy(), &main_now, if *s == Scope::All { &asked } else { &l });
                    }
                }
                None => {
                    for (s, p) in &self.walls {
                        st.wall.choose(&Scope::One(s.id.clone()), &p.to_string_lossy(), &main_now, &l);
                    }
                }
            });
        }
        ok
    }
}

/// Pictures set moments ago, by connector: Noctalia writes its state file a little later.
static JUST_SET: std::sync::Mutex<BTreeMap<String, (std::time::Instant, String)>> = std::sync::Mutex::new(BTreeMap::new());

/// Pictures on some of the connected screens `l`, the others keep theirs.
fn set_on(walls: &[(Screen, PathBuf)], l: &[Screen]) -> bool {
    // (one can have been unplugged since: it gets its picture when it is back)
    let walls: Vec<&(Screen, PathBuf)> = walls.iter().filter(|(s, _)| l.iter().any(|x| x.connector == s.connector)).collect();
    let mut want: BTreeMap<String, String> = wallpapers(l).into_iter().collect();
    for (s, p) in &walls {
        want.insert(s.connector.clone(), p.to_string_lossy().to_string());
    }
    let by_place: Vec<(&Screen, &String)> = l.iter().filter_map(|s| want.get(&s.connector).map(|p| (s, p))).collect();
    let mut ok = true;
    if available() {
        for (s, p) in &walls {
            ok &= quiet(Command::new("noctalia").args(["msg", "wallpaper-set", &s.connector]).arg(p));
        }
        // Noctalia 5.8 hands the picture to Plasma twice: to that screen, then to every screen
        // (`plasma-apply-wallpaperimage` knows no screens). The others get theirs back as soon as
        // that is seen (~15 ms later), before Plasma has loaded the wrong one.
        plasma_put(&by_place, true);
    } else if have("plasma-apply-wallpaperimage") {
        ok = plasma_put(&by_place, false);
    } else if have("swww") {
        for (s, p) in &walls {
            ok &= quiet(Command::new("swww").args(["img", "--transition-type", "none", "-o", &s.connector]).arg(p));
        }
    } else {
        return no_way_to_set();
    }
    if !ok {
        return false;
    }
    let now = std::time::Instant::now();
    if let Ok(mut j) = JUST_SET.lock() {
        for (s, p) in &walls {
            j.insert(s.connector.clone(), (now, p.to_string_lossy().to_string()));
        }
    }
    if let Some((_, p)) = walls.iter().find(|(s, _)| s.main) {
        after_set(p);
    }
    true
}

/// Give each screen's desktop its picture through Plasma's own scripting, only where it shows
/// another one. `watch`: something else is about to change them: keep looking for a moment.
fn plasma_put(want: &[(&Screen, &String)], watch: bool) -> bool {
    use gtk::{gio, glib, prelude::*};
    let map: serde_json::Map<String, serde_json::Value> =
        want.iter().map(|(s, p)| (format!("{},{}", s.x, s.y), serde_json::Value::String(format!("file://{p}")))).collect();
    let script = plasma_script(&serde_json::Value::Object(map).to_string());
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else { return false };
    let run = || {
        bus.call_sync(
            Some("org.kde.plasmashell"),
            "/PlasmaShell",
            "org.kde.PlasmaShell",
            "evaluateScript",
            Some(&(script.as_str(),).to_variant()),
            Some(glib::VariantTy::new("(s)").unwrap()),
            gio::DBusCallFlags::NO_AUTO_START,
            2000,
            None::<&gio::Cancellable>,
        )
        .ok()
        .and_then(|v| v.get::<(String,)>())
        .map(|(s,)| s.contains("set"))
    };
    let start = std::time::Instant::now();
    let mut quiet_since = start;
    loop {
        match run() {
            None => return false, // no Plasma here
            Some(true) => quiet_since = std::time::Instant::now(),
            Some(false) => {}
        }
        if !watch || quiet_since.elapsed().as_millis() > 400 || start.elapsed().as_millis() > 2000 {
            return true;
        }
        sleep(Duration::from_millis(12));
    }
}

/// `map`: a JSON object "x,y" (a screen's place) → picture URL.
fn plasma_script(map: &str) -> String {
    // (desktops of screens that are not connected report another screen's place: left alone)
    format!(
        "var m={map};var d=desktops();for(var i=0;i<d.length;i++){{if(d[i].screen<0||d[i].screen>=screenCount)continue;\
         var g=screenGeometry(d[i].screen);var p=m[g.x+','+g.y];if(!p)continue;\
         d[i].currentConfigGroup=['Wallpaper','org.kde.image','General'];\
         if(d[i].wallpaperPlugin=='org.kde.image'&&String(d[i].readConfig('Image'))==p)continue;\
         d[i].wallpaperPlugin='org.kde.image';d[i].currentConfigGroup=['Wallpaper','org.kde.image','General'];\
         d[i].writeConfig('Image',p);d[i].reloadConfig();print('set ');}}"
    )
}

/// The picture on each of the screens `l`, by connector. Never runs a program.
pub fn wallpapers(l: &[Screen]) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    if l.len() == 1 {
        if let Some(p) = current_wallpaper() {
            out.insert(l[0].connector.clone(), p);
        }
        return out;
    }
    if available() {
        let state = std::fs::read_to_string(crate::paths::noctalia_settings()).unwrap_or_default();
        let config = std::fs::read_to_string(config_home().join("noctalia/config.toml")).unwrap_or_default();
        for s in l {
            if let Some(p) = wallpaper_of(&state, &config, &s.connector) {
                out.insert(s.connector.clone(), p);
            }
        }
    }
    if let Ok(j) = JUST_SET.lock() {
        for s in l {
            if let Some((_, p)) = j.get(&s.connector).filter(|(t, _)| t.elapsed().as_secs() < 3) {
                out.insert(s.connector.clone(), p.clone());
            }
        }
    }
    if out.len() < l.len() {
        // without Noctalia: what was chosen here, else Plasma's own
        let st = screens::load();
        let base = last_known();
        for s in l {
            if !out.contains_key(&s.connector) {
                if let Some(p) = st.wall.wanted(s).cloned().filter(|p| !p.is_empty()).or_else(|| base.clone()) {
                    out.insert(s.connector.clone(), p);
                }
            }
        }
    }
    out
}

/// A connector's picture in Noctalia's files: its own entry, else the default (the state file's
/// wins over the config's).
fn wallpaper_of(state: &str, config: &str, connector: &str) -> Option<String> {
    let path = |v: &toml::Value| v.get("path").and_then(|p| p.as_str()).filter(|s| !s.is_empty()).map(String::from);
    let wall = |t: &str| t.parse::<toml::Table>().ok().and_then(|t| t.get("wallpaper").cloned());
    let (st, cf) = (wall(state), wall(config));
    let own = |w: &Option<toml::Value>| w.as_ref().and_then(|w| w.get("monitors")).and_then(|m| m.get(connector)).and_then(path);
    let def = |w: &Option<toml::Value>| w.as_ref().and_then(|w| w.get("default")).and_then(path);
    own(&st).or_else(|| own(&cf)).or_else(|| def(&st)).or_else(|| def(&cf))
}

/// What a screen showed when it went, and whether that was the main screen's picture.
static GONE: std::sync::Mutex<BTreeMap<String, (String, bool)>> = std::sync::Mutex::new(BTreeMap::new());

/// The picture a screen that has just come should show: chosen for it, or as when it went. None:
/// nothing known about it, it is left as it is.
fn picture_for(s: &Screen, chosen: &Choice, gone: Option<&(String, bool)>, main_now: Option<&String>) -> Option<String> {
    chosen.wanted(s).cloned().filter(|p| !p.is_empty()).or_else(|| match gone {
        Some((_, true)) => main_now.cloned(),
        Some((p, false)) => Some(p.clone()),
        None => None,
    })
}

/// Screens went and came (`before` → `now`): one that came back gets its picture back. (Noctalia
/// keeps an entry per connector: a screen back on another port has none, and one that was away
/// while the wallpaper changed everywhere comes back with the old one.)
pub fn bring_back(before: &[Screen], now: &[Screen]) {
    let has = |l: &[Screen], s: &Screen| l.iter().any(|x| x.id == s.id && x.connector == s.connector);
    let mut all = now.to_vec();
    all.extend(before.iter().filter(|s| !now.iter().any(|n| n.connector == s.connector)).cloned());
    let pics = wallpapers(&all);
    let Ok(mut gone) = GONE.lock() else { return };
    let main_before = screens::main_of(before).and_then(|m| pics.get(&m.connector));
    for s in before.iter().filter(|s| !has(now, s)) {
        if let Some(p) = pics.get(&s.connector) {
            gone.insert(s.id.clone(), (p.clone(), Some(p) == main_before));
        }
    }
    let st = screens::load();
    // what "the same everywhere" is now: the picture of a screen that stayed (the one that comes back
    // may be the main one itself)
    let stayed: Vec<Screen> = now.iter().filter(|s| has(before, s)).cloned().collect();
    let main_now = screens::main_of(&stayed).and_then(|m| pics.get(&m.connector));
    let mut walls = vec![];
    // where Noctalia has the right picture already but Plasma may not: each keeps its own memory of
    // an absent screen, and Plasma's is the one last set anywhere
    let mut plasma = vec![];
    for s in now.iter().filter(|s| !has(before, s)) {
        let was = gone.remove(&s.id);
        let want = picture_for(s, &st.wall, was.as_ref(), main_now);
        // (a picture set in Plasma itself, that nobody changed since, is left alone)
        let changed = st.wall.wanted(s).is_some() || was.is_some_and(|(p, _)| want.as_ref() != Some(&p));
        if let Some(p) = want.clone().filter(|p| changed && pics.get(&s.connector) == Some(p) && Path::new(p).is_file()) {
            plasma.push((s, p));
        }
        if let Some(p) = want.filter(|p| pics.get(&s.connector) != Some(p) && Path::new(p).is_file()) {
            walls.push((s.clone(), PathBuf::from(p)));
        }
    }
    drop(gone);
    if !plasma.is_empty() {
        plasma_put(&plasma.iter().map(|(s, p)| (*s, p)).collect::<Vec<_>>(), false);
    }
    if !walls.is_empty() {
        eprintln!("andalus-desktop: screens: wallpaper back on {}", walls.iter().map(|w| w.0.connector.as_str()).collect::<Vec<_>>().join(", "));
        set_on(&walls, now);
    }
}

/// Sets the wallpaper on every output: Noctalia hands it to Plasma and regenerates the theme.
/// With the setting on (default), KDE's lock screen gets the same picture.
fn set_wallpaper(path: &Path) -> bool {
    let ok = if available() {
        quiet(Command::new("noctalia").args(["msg", "wallpaper-set"]).arg(path))
    } else if have("plasma-apply-wallpaperimage") {
        quiet(Command::new("plasma-apply-wallpaperimage").arg(path))
    } else if have("swww") {
        quiet(Command::new("swww").args(["img", "--transition-type", "none"]).arg(path))
    } else {
        no_way_to_set()
    };
    if ok {
        if let Ok(mut j) = JUST_SET.lock() {
            j.clear();
            for s in screens::list() {
                j.insert(s.connector, (std::time::Instant::now(), path.to_string_lossy().to_string()));
            }
        }
        after_set(path);
    }
    ok
}

fn no_way_to_set() -> bool {
    notify(
        "dialog-error",
        crate::i18n::t("Cannot set the wallpaper", "تعذّر تعيين الخلفية"),
        crate::i18n::t("Needs Noctalia, KDE Plasma or swww", "يحتاج Noctalia أو KDE Plasma أو swww"),
    );
    false
}

/// The main screen shows a new picture: remembered, its cards made ahead, and the lock screen
/// follows (it has one picture for all screens: the main one's).
fn after_set(path: &Path) {
    remember(path);
    if available() {
        let p = path.to_path_buf();
        std::thread::spawn(move || crate::preview::warm(&p));
    }
    if crate::settings::load().lockscreen_follows && have("kwriteconfig6") {
        set_lockscreen_wallpaper(path);
    }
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

/// The main screen's wallpaper. On the GTK thread it never runs a program: what is in Noctalia's
/// files, else the last answer while a worker asks again.
pub fn current_wallpaper() -> Option<String> {
    let known = CURRENT.lock().ok().and_then(|c| c.clone());
    if let Some((_, s)) = known.as_ref().filter(|(t, _)| t.elapsed().as_secs() < 3) {
        return Some(s.clone());
    }
    let l = screens::list();
    if l.len() > 1 {
        if let Some(p) = screens::main_of(&l).and_then(|m| wallpapers(&l).remove(&m.connector)) {
            return Some(p);
        }
    }
    if available() {
        // Noctalia writes the wallpaper to its state file when it changes: read it there (a stat,
        // and a parse when it changed) instead of asking over IPC (a subprocess, ~10 ms)
        if let Some(s) = state_file_wallpaper() {
            return Some(s);
        }
        if gtk::is_initialized_main_thread() {
            std::thread::spawn(ask_noctalia);
            if let Some((_, s)) = known {
                return Some(s);
            }
        } else if let Some(s) = ask_noctalia() {
            return Some(s);
        }
    }
    last_known()
}

fn ask_noctalia() -> Option<String> {
    let (_, out) = run(Command::new("noctalia").args(["msg", "wallpaper-get"]), 2, true)?;
    let s = out.trim().to_string();
    if s.is_empty() {
        return None;
    }
    if let Ok(mut c) = CURRENT.lock() {
        *c = Some((std::time::Instant::now(), s.clone()));
    }
    Some(s)
}

/// The wallpaper from files alone.
fn last_known() -> Option<String> {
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
    let screens: Vec<String> = screens::list().into_iter().map(|s| s.connector).collect();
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
pub fn noctalia_saved_wallpaper() -> Option<PathBuf> {
    saved_wallpaper_in(&crate::paths::noctalia_settings(), &config_home().join("noctalia/config.toml"))
}

fn saved_wallpaper_in(settings: &Path, config: &Path) -> Option<PathBuf> {
    let read = |f: &Path| std::fs::read_to_string(f).ok().and_then(|t| t.parse::<toml::Table>().ok());
    let path_of = |v: Option<&toml::Value>| v.and_then(|t| t.get("path")).and_then(|p| p.as_str()).map(PathBuf::from);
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

fn config_home() -> PathBuf {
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
fn plasma_wallpaper() -> Option<PathBuf> {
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
pub fn resolve_image(v: &str) -> Option<PathBuf> {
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
    notify_for(1800, icon, title, body);
}

/// [`notify`] for as long as it takes to read it.
pub fn notify_for(ms: u32, icon: &str, title: &str, body: &str) {
    let icon = if icon.is_empty() { "preferences-desktop-wallpaper" } else { icon };
    let child = Command::new("notify-send")
        .args(["-a", crate::i18n::app_name(), "-i", icon, "-t", &ms.to_string(), title, body])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    // (its end is waited for, or it stays in the process list as long as we run)
    if let Ok(mut c) = child {
        std::thread::spawn(move || c.wait());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_replaced_by_another_screens_is_not_lost() {
        let l = screens::tests::screens(3);
        let c = |of: &[usize]| Change { walls: of.iter().map(|i| (l[*i].clone(), PathBuf::from("/a"))).collect(), scope: None };
        assert!(c(&[2]).left_by(&c(&[1])));
        assert!(c(&[0, 1, 2]).left_by(&c(&[1])));
        assert!(!c(&[1]).left_by(&c(&[0, 1, 2])) && !c(&[1]).left_by(&c(&[1])));
    }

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
        let d = std::env::current_exe().unwrap().with_file_name("scratch-noctalia");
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
    fn each_screen_has_its_own_picture_in_noctalias_files() {
        let st = "[wallpaper.default]\npath = \"/d.jpg\"\n[wallpaper.last]\npath = \"/l.jpg\"\n[wallpaper.monitors.DP-3]\npath = \"/m.jpg\"\n";
        let cf = "[wallpaper.default]\npath = \"/c.jpg\"\n";
        assert_eq!(wallpaper_of(st, cf, "DP-3").as_deref(), Some("/m.jpg"));
        assert_eq!(wallpaper_of(st, cf, "DP-1").as_deref(), Some("/d.jpg"), "the default, not the last one set");
        assert_eq!(wallpaper_of("", cf, "DP-1").as_deref(), Some("/c.jpg"));
        assert_eq!(wallpaper_of("not toml [", "", "DP-1"), None);
    }

    #[test]
    fn a_screen_that_comes_back_gets_its_picture() {
        let l = screens::tests::screens(2);
        let main = "/main.jpg".to_string();
        let free = Choice::default();
        assert_eq!(picture_for(&l[1], &free, Some(&("/old.jpg".into(), true)), Some(&main)), Some(main.clone()), "it followed the main screen");
        assert_eq!(picture_for(&l[1], &free, Some(&("/own.jpg".into(), false)), Some(&main)).as_deref(), Some("/own.jpg"));
        assert_eq!(picture_for(&l[1], &free, None, Some(&main)), None, "never seen: left alone");
        let mut c = Choice::default();
        c.choose(&Scope::One(l[1].id.clone()), "/chosen.jpg", &main, &l);
        assert_eq!(picture_for(&l[1], &c, None, Some(&main)).as_deref(), Some("/chosen.jpg"));
        assert_eq!(picture_for(&l[0], &c, None, None), Some(main));
    }

    #[test]
    fn the_plasma_script_takes_any_file_name() {
        let map = serde_json::json!({ "0,0": "file:///a'b\"c\\d.jpg" }).to_string();
        let s = plasma_script(&map);
        assert!(s.starts_with(r#"var m={"0,0":"file:///a'b\"c\\d.jpg"};"#), "{s}");
        assert_eq!(s.matches('{').count(), s.matches('}').count());
    }

    #[test]
    fn a_file_changed_meanwhile_is_not_overwritten() {
        let d = std::env::current_exe().unwrap().with_file_name("scratch-rewrite");
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.toml");
        std::fs::write(&f, "a\n").unwrap();
        let first = std::cell::Cell::new(true);
        let r = rewrite(&f, |t| Ok(Some(format!("{t}ours\n"))), |_| {
            if first.replace(false) {
                std::fs::write(&f, "a\ntheirs\n").unwrap(); // someone else writes while we check
            }
            Ok(())
        });
        assert_eq!(r, Ok(true));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "a\ntheirs\nours\n");
        assert_eq!(rewrite(&f, |_| Ok(None), |_| Ok(())), Ok(false));
        assert!(rewrite(&f, |_| Ok(Some("bad".into())), |_| Err("no".into())).is_err());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "no staged file left");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ini_values_by_group() {
        let t = "[General]\nImage=x\n[Wallpaper]\nImage=Next\n";
        assert_eq!(ini_value(t, "Wallpaper", "Image").as_deref(), Some("Next"));
        assert_eq!(ini_value(t, "KDE", "Image"), None);
    }
}
