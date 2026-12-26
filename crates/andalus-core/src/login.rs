//! The system-wide part of the desktop look (docs/14 §4.8): the login screen and the boot splash.
//!
//! **Login screen.** Two display managers draw a Plasma-style greeter:
//!
//! - **Plasma Login Manager** (`plasmalogin.service`, Plasma 6.6+; CachyOS's default). It has no
//!   themes: the greeter is Plasma itself, run as the `plasmalogin` user, and it takes its
//!   colours, fonts, icons, pointer and Plasma style from that user's `~/.config` (kdeglobals,
//!   kcminputrc, plasmarc). Its System Settings page ("Apply Plasma settings") copies the user's
//!   files there.
//! - **SDDM** (`sddm.service`). The theme, pointer and font come from `[Theme]` in
//!   `/etc/sddm.conf.d/kde_settings.conf` (the file and keys System Settings' SDDM page writes);
//!   the Breeze theme reads colours, fonts and icons from `/var/lib/sddm/.config` like Plasma
//!   Login Manager.
//!
//! Andalus does what those System Settings pages do, the KDE way, but stricter: the user side
//! reads its own settings and sends only allow-listed keys ([`allowed`]) in the job; the root
//! helper filters them again, keeps only a pointer, icon and Plasma theme that are installed
//! system-wide (the greeter cannot see `~/.local/share`), writes the greeter's files with the
//! greeter user as owner, and records what it did in [`MARKER`] (world-readable, so the user side
//! can tell whether the login screen still matches). Every file it writes or removes is backed up
//! first, so `andalus undo` restores the exact previous files.
//!
//! **Boot splash.** `plymouth-set-default-theme -R <theme>`: Plymouth's own tool, which writes
//! `/etc/plymouth/plymouthd.conf` and rebuilds the initramfs with the distribution's generator
//! (limine-mkinitcpio, mkinitcpio, dracut, booster). Only when Plymouth is already in the boot
//! image ([`plymouth_in_use`]); nothing here ever edits `mkinitcpio.conf`, the kernel command line
//! or the boot loader.
//!
//! Everything takes a `root` path so the tests run against a fake file system.
use crate::l10n::Text;
use crate::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What Andalus last wrote to the login screen (theme, pointer, font, colours, icons). Root-owned,
/// world-readable.
pub const MARKER: &str = "/var/lib/andalus/login-screen.conf";
/// SDDM's settings file, the one System Settings' SDDM page writes.
pub const SDDM_CONF: &str = "/etc/sddm.conf.d/kde_settings.conf";
/// The greeter's config files Andalus manages (in the greeter user's `~/.config`).
pub const GREETER_FILES: &[&str] = &["kdeglobals", "kcminputrc", "plasmarc"];
/// The SDDM keys Andalus sets in `[Theme]`.
const SDDM_KEYS: &[&str] = &["Current", "CursorTheme", "CursorSize", "Font"];

/// One setting copied to the greeter: `file` is one of [`GREETER_FILES`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginKey {
    pub file: String,
    pub group: String,
    pub key: String,
    pub value: String,
}

impl LoginKey {
    pub fn new(file: &str, group: &str, key: &str, value: &str) -> Self {
        LoginKey { file: file.into(), group: group.into(), key: key.into(), value: value.into() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manager {
    Sddm,
    PlasmaLogin,
}

impl Manager {
    /// The greeter's system user.
    pub fn user(self) -> &'static str {
        match self {
            Manager::Sddm => "sddm",
            Manager::PlasmaLogin => "plasmalogin",
        }
    }
    /// The greeter user's home (packaged tmpfiles / sysusers).
    pub fn home(self) -> &'static str {
        match self {
            Manager::Sddm => "/var/lib/sddm",
            Manager::PlasmaLogin => "/var/lib/plasmalogin",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Manager::Sddm => "SDDM",
            Manager::PlasmaLogin => "Plasma Login Manager",
        }
    }
}

/// The display manager systemd starts (`display-manager.service` → `sddm.service` /
/// `plasmalogin.service`); None for any other (GDM, LightDM, none).
pub fn manager_in(root: &Path) -> Option<Manager> {
    let l = std::fs::read_link(root.join("etc/systemd/system/display-manager.service")).ok()?;
    match l.file_name()?.to_str()? {
        "sddm.service" => Some(Manager::Sddm),
        "plasmalogin.service" => Some(Manager::PlasmaLogin),
        _ => None,
    }
}

/// [`manager_in`] for this PC. `ANDALUS_FAKE_LOGIN=sddm|plasmalogin|none` pretends (tests, UI).
pub fn manager() -> Option<Manager> {
    match std::env::var("ANDALUS_FAKE_LOGIN").ok().as_deref() {
        Some("sddm") => return Some(Manager::Sddm),
        Some("plasmalogin") => return Some(Manager::PlasmaLogin),
        Some(x) if !x.is_empty() => return None,
        _ => {}
    }
    manager_in(Path::new("/"))
}

/// Every path the helper may write or remove for the login screen (and so restore on undo).
pub fn managed_paths() -> Vec<String> {
    let mut v = vec![SDDM_CONF.to_string(), MARKER.to_string()];
    for m in [Manager::Sddm, Manager::PlasmaLogin] {
        for f in GREETER_FILES {
            v.push(format!("{}/.config/{f}", m.home()));
        }
    }
    v
}

/// Colour groups of a KDE colour scheme (kdeglobals and `.colors` files).
/// (Not `ColorEffects:*`: the greeter writes those itself when it starts.)
const COLOR_GROUPS: &[&str] = &[
    "Colors:Button",
    "Colors:Complementary",
    "Colors:Header",
    "Colors:Header][Inactive",
    "Colors:Selection",
    "Colors:Tooltip",
    "Colors:View",
    "Colors:Window",
];

fn plain_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 64 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// May this key be copied to the greeter? Appearance only: fonts, the colour scheme and its
/// colours, the title bar colours, icons, the widget style, the pointer and the Plasma style.
pub fn allowed(file: &str, group: &str, key: &str) -> bool {
    if !plain_key(key) {
        return false;
    }
    match (file, group) {
        ("kdeglobals", "General") => {
            ["ColorScheme", "ColorSchemeHash", "AccentColor", "font", "fixed", "menuFont", "smallestReadableFont", "toolBarFont"].contains(&key)
        }
        ("kdeglobals", "WM") => true,
        ("kdeglobals", "Icons") => key == "Theme",
        ("kdeglobals", "KDE") => ["widgetStyle", "contrast"].contains(&key),
        ("kdeglobals", g) => COLOR_GROUPS.contains(&g),
        ("kcminputrc", "Mouse") => ["cursorTheme", "cursorSize"].contains(&key),
        ("plasmarc", "Theme") => key == "name",
        _ => false,
    }
}

/// A value that cannot change the file's structure: printable, one line, not a group header.
pub fn valid_value(v: &str) -> bool {
    v.len() <= 256 && !v.chars().any(char::is_control) && !v.trim_start().starts_with('[')
}

pub fn valid_key(k: &LoginKey) -> bool {
    GREETER_FILES.contains(&k.file.as_str()) && allowed(&k.file, &k.group, &k.key) && valid_value(&k.value)
}

/// The allow-listed keys of a KDE ini file (`[Colors:Header][Inactive]` is the group
/// `Colors:Header][Inactive`). `$e`-style key flags and localized keys are skipped.
pub fn filter_ini(file: &str, text: &str) -> Vec<LoginKey> {
    let mut v = vec![];
    let mut group = String::new();
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with('[') && t.ends_with(']') {
            group = t[1..t.len() - 1].to_string();
            continue;
        }
        if t.starts_with('#') || t.is_empty() {
            continue;
        }
        let Some((k, val)) = t.split_once('=') else { continue };
        let k = LoginKey::new(file, &group, k.trim(), val.trim());
        if valid_key(&k) {
            v.retain(|x: &LoginKey| !(x.group == k.group && x.key == k.key));
            v.push(k);
        }
    }
    v
}

/// The text of one greeter file from its keys (groups in first-seen order).
pub fn render_ini(keys: &[LoginKey], file: &str) -> String {
    let mut groups: Vec<&str> = vec![];
    for k in keys.iter().filter(|k| k.file == file) {
        if !groups.contains(&k.group.as_str()) {
            groups.push(&k.group);
        }
    }
    let mut out = String::from("# Written by Andalus Center (the login screen matches the desktop). Undo: andalus undo\n");
    for g in groups {
        out.push_str(&format!("\n[{g}]\n"));
        for k in keys.iter().filter(|k| k.file == file && k.group == g) {
            out.push_str(&format!("{}={}\n", k.key, k.value));
        }
    }
    out
}

/// `over` on top of `base`: a colour group (or `WM`) that `over` has replaces the whole group
/// (a new colour scheme), other keys one by one.
pub fn merge(base: Vec<LoginKey>, over: &[LoginKey]) -> Vec<LoginKey> {
    let replaced: Vec<&str> = over.iter().filter(|k| k.group.starts_with("Colors:") || k.group == "WM").map(|k| k.group.as_str()).collect();
    // a new scheme name: the old scheme's hash would tell the greeter its colours are current
    let new_scheme = over.iter().any(|k| k.group == "General" && k.key == "ColorScheme");
    let mut v: Vec<LoginKey> = base
        .into_iter()
        .filter(|k| !(k.file == "kdeglobals" && replaced.contains(&k.group.as_str())))
        .filter(|k| !(new_scheme && k.group == "General" && k.key == "ColorSchemeHash"))
        .collect();
    for o in over {
        match v.iter_mut().find(|k| k.file == o.file && k.group == o.group && k.key == o.key) {
            Some(k) => k.value = o.value.clone(),
            None => v.push(o.clone()),
        }
    }
    v
}

fn get<'a>(keys: &'a [LoginKey], file: &str, group: &str, key: &str) -> Option<&'a str> {
    keys.iter().find(|k| k.file == file && k.group == group && k.key == key).map(|k| k.value.as_str())
}

/// The user's own appearance keys (`$XDG_CONFIG_HOME` or `~/.config`).
pub fn user_keys() -> Vec<LoginKey> {
    let cfg = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::data::home().join(".config"));
    GREETER_FILES.iter().flat_map(|f| filter_ini(f, &std::fs::read_to_string(cfg.join(f)).unwrap_or_default())).collect()
}

/// The keys of a colour scheme file (`<name>.colors` in the user's or the system's
/// color-schemes), as kdeglobals keys, with `ColorScheme=<name>`.
pub fn scheme_keys(name: &str) -> Option<Vec<LoginKey>> {
    if !crate::settings::valid_theme_name(name) {
        return None;
    }
    let data_home = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::data::home().join(".local/share"));
    let text = [data_home.join("color-schemes"), PathBuf::from("/usr/share/color-schemes")]
        .iter()
        .find_map(|d| std::fs::read_to_string(d.join(format!("{name}.colors"))).ok())?;
    Some(keys_of(&text, name))
}

/// The wallpaper's colours are made during the first run that asks for them, after its root part:
/// until then the greeter gets the fixed Andalus colours of the same side, under the same name (the
/// name is what the check compares; the colours follow the wallpaper, the greeter's never did).
fn before_the_wallpapers(name: &str) -> Option<Vec<LoginKey>> {
    let file = match name {
        "MaterialYouDark" => "AndalusDark.colors",
        "MaterialYouLight" => "AndalusLight.colors",
        _ => return None,
    };
    Some(keys_of(&std::fs::read_to_string(crate::settings::template_path(file)?).ok()?, name))
}

fn keys_of(scheme: &str, name: &str) -> Vec<LoginKey> {
    let mut v: Vec<LoginKey> = filter_ini("kdeglobals", scheme).into_iter().filter(|k| k.group.starts_with("Colors:") || k.group == "WM").collect();
    v.push(LoginKey::new("kdeglobals", "General", "ColorScheme", name));
    v
}

/// One line per thing the login screen shows, for [`MARKER`] and the check: what Andalus wrote,
/// compared with what the desktop has now.
pub fn summary(theme: &str, sync: bool, keys: &[LoginKey]) -> String {
    let g = |f, gr, k| get(keys, f, gr, k).unwrap_or("").to_string();
    let font = g("kdeglobals", "General", "font");
    let font = crate::settings::qt_font(&font).map(|(f, s)| format!("{f} {}", s.round())).unwrap_or(font);
    format!(
        "theme={theme}\nsync={sync}\ncursor={}\ncursor-size={}\nfont={font}\ncolors={}\nicons={}\nplasma={}\n",
        g("kcminputrc", "Mouse", "cursorTheme"),
        g("kcminputrc", "Mouse", "cursorSize"),
        g("kdeglobals", "General", "ColorScheme"),
        g("kdeglobals", "Icons", "Theme"),
        g("plasmarc", "Theme", "name"),
    )
}

/// The marker file's text (None: Andalus has not changed the login screen).
pub fn marker_in(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join(MARKER.trim_start_matches('/'))).ok()
}

/// `theme=` of the marker.
pub fn marker_theme(marker: &str) -> &str {
    marker.lines().find_map(|l| l.strip_prefix("theme=")).unwrap_or("")
}

/// The value a login-screen action sets, for the look read-back ([`crate::tweaks::Action::wanted_value`]):
/// "" = the system's own, `breeze+sync`, `breeze`.
pub fn wanted(theme: &str, sync: bool, reset: bool) -> String {
    if reset { String::new() } else { format!("{theme}{}", if sync { "+sync" } else { "" }) }
}

/// The same, read from the marker ("" when Andalus has not changed the login screen).
pub fn live(root: &Path) -> String {
    match marker_in(root) {
        Some(m) => wanted(marker_theme(&m), m.lines().any(|l| l == "sync=true"), false),
        None => String::new(),
    }
}

/// The read-only check of a `login_screen` action.
pub fn check(a: &crate::tweaks::Action, theme: &str, sync: bool, reset: bool) -> crate::tweaks::Check {
    use crate::tweaks::Check;
    let root = Path::new("/");
    let Some(mgr) = manager() else {
        return Check::Unavailable(t!("cond_no_kde_login", "the login screen is not SDDM or Plasma Login Manager"));
    };
    if mgr == Manager::Sddm && !theme.is_empty() && !sddm_theme_installed(root, theme) {
        return Check::Unavailable(t!("login_theme_missing", "the SDDM theme {} is not installed", theme));
    }
    let marker = marker_in(root);
    if reset {
        return if marker.is_none() { Check::Ok } else { Check::Needed(a.text()) };
    }
    let want = summary(theme, sync, &if sync { user_keys() } else { vec![] });
    match marker {
        Some(m) if m == want => Check::Ok,
        Some(m) => {
            Check::Needed(t!("login_differs", "{} (differs: {})", a.text(), differences(&want, &m)))
        }
        None => Check::Needed(a.text()),
    }
}

fn differences(want: &str, marker: &str) -> String {
    want.lines().filter(|l| !marker.lines().any(|x| x == *l)).collect::<Vec<_>>().join(", ")
}

/// A login screen that matches the desktop now ([`check`] says Ok) and no longer will once these
/// actions of the same run are done: the step text of matching it again. (Without this, changing
/// from the dark to the light look left the login screen dark.)
pub fn check_after(a: &crate::tweaks::Action, actions: &[&crate::tweaks::Action]) -> Option<Text> {
    let crate::tweaks::Action::LoginScreen { theme, sync: true, reset: false } = a else { return None };
    let diff = left_behind(&marker_in(Path::new("/"))?, theme, user_keys(), actions)?;
    Some(t!("login_differs", "{} (differs: {})", a.text(), diff))
}

fn left_behind(marker: &str, theme: &str, base: Vec<LoginKey>, actions: &[&crate::tweaks::Action]) -> Option<String> {
    let (over, _) = overrides(actions, &base);
    let diff = differences(&summary(theme, true, &merge(base, &over)), marker);
    (!diff.is_empty()).then_some(diff)
}

/// What a run's own user steps will set that the greeter copies (pointer, fonts, colours, icons,
/// Plasma style), so a run that picks a new pointer *and* "match the login screen" gives the
/// login screen the new pointer, although the root part runs before the user steps. Notes: what
/// cannot be known in advance (a colour scheme that is generated during the run).
pub fn overrides(actions: &[&crate::tweaks::Action], base: &[LoginKey]) -> (Vec<LoginKey>, Vec<String>) {
    use crate::settings as st;
    use crate::tweaks::Action;
    let mut v: Vec<LoginKey> = vec![];
    let mut notes = vec![];
    let set = |v: &mut Vec<LoginKey>, k: LoginKey| {
        if valid_key(&k) {
            v.retain(|x| !(x.file == k.file && x.group == k.group && x.key == k.key));
            v.push(k);
        }
    };
    for a in actions {
        match a {
            Action::Theme { kind, name, size } => {
                match kind.as_str() {
                    "cursor" => {
                        if !name.is_empty() {
                            set(&mut v, LoginKey::new("kcminputrc", "Mouse", "cursorTheme", name));
                        }
                        if *size > 0 {
                            set(&mut v, LoginKey::new("kcminputrc", "Mouse", "cursorSize", &size.to_string()));
                        }
                    }
                    "icons" => set(&mut v, LoginKey::new("kdeglobals", "Icons", "Theme", name)),
                    "plasma" => set(&mut v, LoginKey::new("plasmarc", "Theme", "name", name)),
                    "colors" => {
                        let made = scheme_keys(name);
                        if made.is_none() {
                            notes.push(match name.starts_with("MaterialYou") {
                                true => format!("the colours from the wallpaper ({name}) are made during this run: the login screen gets the Andalus colours"),
                                false => format!("the colour scheme {name} does not exist yet: choose \"match the desktop\" for the login screen again after this run to copy its colours"),
                            });
                        }
                        if let Some(ks) = made.or_else(|| before_the_wallpapers(name)) {
                            v.retain(|x| !(x.group.starts_with("Colors:") || x.group == "WM"));
                            for k in ks {
                                set(&mut v, k);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Action::Font { role, family, size } if role == "ui" => {
                let Some((keys, _, def_family, def_size)) = st::font_role(role) else { continue };
                for k in keys {
                    let cur = v.iter().chain(base.iter()).find(|x| x.file == "kdeglobals" && x.group == k.group && x.key == k.key).map(|x| x.value.clone());
                    let now = cur.as_deref().and_then(st::qt_font);
                    let (f, sz) = st::font_target(now, family, *size, def_family, def_size, k.offset);
                    set(&mut v, LoginKey::new("kdeglobals", k.group, k.key, &st::qt_font_string(&f, sz, k.weight)));
                }
            }
            Action::Kconfig { file, group, key, value } => {
                let g = group.list();
                if g.len() == 1 {
                    set(&mut v, LoginKey::new(file, &g[0], key, value));
                }
            }
            _ => {}
        }
    }
    (v, notes)
}

/// An SDDM theme installed system-wide.
pub fn sddm_theme_installed(root: &Path, theme: &str) -> bool {
    crate::settings::valid_theme_name(theme) && root.join("usr/share/sddm/themes").join(theme).join("metadata.desktop").is_file()
}

/// The appearance keys of a greeter file that the greeter does not recompute (fonts, scheme
/// name, icons, style, pointer, Plasma style), one `[group]key=value` line each, sorted. None for
/// a path that is not a greeter file. See [`greeter_unchanged`].
pub fn greeter_fingerprint(path: &str, text: &str) -> Option<Vec<String>> {
    let file = GREETER_FILES.iter().find(|f| [Manager::Sddm, Manager::PlasmaLogin].iter().any(|m| path == format!("{}/.config/{f}", m.home())))?;
    let mut keys: Vec<String> = filter_ini(file, text)
        .into_iter()
        .filter(|k| !(k.group.starts_with("Colors:") || k.group == "WM" || k.key == "ColorSchemeHash"))
        .map(|k| format!("[{}]{}={}", k.group, k.key, k.value))
        .collect();
    keys.sort();
    Some(keys)
}

/// Is a greeter file still as Andalus wrote it (`written` = [`greeter_fingerprint`] then)? The
/// greeter rewrites its own files when it starts: KConfig sorts them, adds keys of its own,
/// recomputes the colours from the scheme's name and drops keys equal to the look-and-feel
/// defaults. So it is unchanged when every appearance key now is one Andalus wrote; a new font or
/// pointer (System Settings' "Apply Plasma settings" ran since) is a change.
pub fn greeter_unchanged(path: &str, now: &str, written: &[String]) -> bool {
    greeter_fingerprint(path, now).is_some_and(|n| n.iter().all(|l| written.contains(l)))
}

/// One file the helper writes (`Some` content) or removes (`None`), with its owner.
#[derive(Debug, Clone, PartialEq)]
pub struct FileChange {
    /// absolute path on the real system (`root` is only prefixed for reading)
    pub path: String,
    pub content: Option<String>,
    /// the greeter user for its own files, else root
    pub owner: Option<&'static str>,
}

/// What the login-screen op changes, computed from the files under `root` (the helper passes
/// "/"). `keys` were checked with [`valid_key`] already; a pointer, icon or Plasma theme that is
/// not installed system-wide is left out (a note says so).
pub fn login_changes(root: &Path, mgr: Manager, theme: &str, sync: bool, reset: bool, keys: &[LoginKey]) -> Result<(Vec<FileChange>, Vec<String>)> {
    let mut notes = vec![];
    let r = |p: &str| root.join(p.trim_start_matches('/'));
    if mgr == Manager::Sddm && !theme.is_empty() && !sddm_theme_installed(root, theme) {
        return Err(format!("the SDDM theme '{theme}' is not installed in /usr/share/sddm/themes"));
    }
    let mut keep: Vec<LoginKey> = vec![];
    for k in keys {
        let installed = |dir: &str, sub: &str| crate::settings::valid_theme_name(&k.value) && r(dir).join(&k.value).join(sub).exists();
        let ok = match (k.file.as_str(), k.group.as_str(), k.key.as_str()) {
            ("kcminputrc", "Mouse", "cursorTheme") => installed("/usr/share/icons", "cursors"),
            ("kdeglobals", "Icons", "Theme") => installed("/usr/share/icons", "index.theme"),
            ("plasmarc", "Theme", "name") => installed("/usr/share/plasma/desktoptheme", ""),
            _ => true,
        };
        if ok {
            keep.push(k.clone());
        } else {
            notes.push(format!("{} '{}' is not installed system-wide: the login screen keeps its own", k.key, k.value));
        }
    }
    let home = mgr.home();
    let mut v = vec![];
    for f in GREETER_FILES {
        let path = format!("{home}/.config/{f}");
        let content = if reset || !keep.iter().any(|k| &k.file == f) { None } else { Some(render_ini(&keep, f)) };
        // nothing to remove: leave it out
        if content.is_none() && !r(&path).exists() {
            continue;
        }
        v.push(FileChange { path, content, owner: Some(mgr.user()) });
    }
    if mgr == Manager::Sddm {
        let now = std::fs::read_to_string(r(SDDM_CONF)).unwrap_or_default();
        let cursor = get(&keep, "kcminputrc", "Mouse", "cursorTheme");
        let size = get(&keep, "kcminputrc", "Mouse", "cursorSize");
        let font = get(&keep, "kdeglobals", "General", "font");
        let want: Vec<(&str, Option<&str>)> = vec![
            ("Current", if reset || theme.is_empty() { None } else { Some(theme) }),
            ("CursorTheme", if reset { None } else { cursor }),
            ("CursorSize", if reset { None } else { size }),
            ("Font", if reset { None } else { font }),
        ];
        let mut text = now.clone();
        for (k, val) in want {
            debug_assert!(SDDM_KEYS.contains(&k));
            text = crate::settings::keyfile_set(&text, "Theme", k, val, "=");
        }
        // a [Theme] header with nothing left under it
        let text = drop_empty_group(&text, "Theme");
        if text != now {
            let content = if text.trim().is_empty() { None } else { Some(text) };
            if content.is_some() || r(SDDM_CONF).exists() {
                v.push(FileChange { path: SDDM_CONF.into(), content, owner: None });
            }
        }
    }
    // what was asked for (a pointer left out above is still "matched": the check compares it)
    let marker = if reset { None } else { Some(summary(theme, sync, keys)) };
    if marker.is_some() || r(MARKER).exists() {
        v.push(FileChange { path: MARKER.into(), content: marker, owner: None });
    }
    Ok((v, notes))
}

fn drop_empty_group(text: &str, group: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let Some(i) = lines.iter().position(|l| l.trim() == format!("[{group}]")) else { return text.to_string() };
    let end = lines[i + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |p| i + 1 + p);
    if lines[i + 1..end].iter().any(|l| !l.trim().is_empty()) {
        return text.to_string();
    }
    let mut out: Vec<&str> = lines[..i].to_vec();
    out.extend_from_slice(&lines[end..]);
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    if out.is_empty() { String::new() } else { out.join("\n") + "\n" }
}

// --- Plymouth ------------------------------------------------------------------------------------

/// `HOOKS=(… plymouth …)` in an uncommented line of a mkinitcpio config.
pub fn hooks_have_plymouth(text: &str) -> bool {
    text.lines().map(str::trim).filter(|l| l.starts_with("HOOKS=")).any(|l| {
        l.trim_start_matches("HOOKS=").trim_matches(|c| c == '(' || c == ')' || c == '"').split_whitespace().any(|h| h == "plymouth" || h == "sd-plymouth")
    })
}

/// Plymouth is in the boot image here: its tool is installed and the initramfs includes it
/// (mkinitcpio HOOKS, or dracut with its plymouth module and no mkinitcpio). Err = why not.
pub fn plymouth_in_use(root: &Path) -> std::result::Result<(), String> {
    if !root.join("usr/bin/plymouth-set-default-theme").exists() {
        return Err("Plymouth is not installed".into());
    }
    let mk = root.join("etc/mkinitcpio.conf");
    if mk.exists() {
        let mut texts = vec![std::fs::read_to_string(&mk).unwrap_or_default()];
        if let Ok(rd) = std::fs::read_dir(root.join("etc/mkinitcpio.conf.d")) {
            texts.extend(rd.flatten().filter_map(|e| std::fs::read_to_string(e.path()).ok()));
        }
        // the last HOOKS line wins (conf.d after the main file)
        let last = texts.iter().rev().find(|t| t.lines().any(|l| l.trim().starts_with("HOOKS=")));
        return if last.is_some_and(|t| hooks_have_plymouth(t)) { Ok(()) } else { Err("Plymouth is not in the boot image (mkinitcpio HOOKS)".into()) };
    }
    let dracut = std::fs::read_dir(root.join("usr/lib/dracut/modules.d")).is_ok_and(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().ends_with("plymouth")));
    if dracut { Ok(()) } else { Err("Plymouth is not in the boot image".into()) }
}

pub fn plymouth_theme_installed(root: &Path, theme: &str) -> bool {
    crate::settings::valid_theme_name(theme) && root.join("usr/share/plymouth/themes").join(theme).join(format!("{theme}.plymouth")).is_file()
}

/// The theme Plymouth uses: `/etc/plymouth/plymouthd.conf`, else the packaged defaults.
pub fn plymouth_current(root: &Path) -> Option<String> {
    ["etc/plymouth/plymouthd.conf", "usr/share/plymouth/plymouthd.defaults"].iter().find_map(|p| {
        let t = std::fs::read_to_string(root.join(p)).ok()?;
        crate::settings::keyfile_get(&t, "Daemon", "Theme").map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> crate::scratch::Scratch {
        crate::scratch::Scratch::new("login")
    }
    fn put(root: &Path, p: &str, body: &str) {
        let f = root.join(p.trim_start_matches('/'));
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, body).unwrap();
    }

    const KDEGLOBALS: &str = "[$Version]\nupdate_info=x\n\n[Colors:Header][Inactive]\nBackgroundNormal=30,30,30\n\n[Colors:Window]\nBackgroundNormal=20,20,20\n\n[General]\nColorScheme=BreezeDark\nColorSchemeHash=abc\nfont=Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1\nBrowserApplication=brave.desktop\nTerminalApplication=ghostty\n\n[KDE]\nwidgetStyle=Darkly\nLookAndFeelPackage=org.kde.breezedark.desktop\n\n[Icons]\nTheme=klassy-dark\n\n[KFileDialog Settings]\nRecent Files=/home/x/secret.txt\n";

    #[test]
    fn only_appearance_keys_reach_the_greeter() {
        let k = filter_ini("kdeglobals", KDEGLOBALS);
        let names: Vec<String> = k.iter().map(|k| format!("{}/{}", k.group, k.key)).collect();
        assert_eq!(names, ["Colors:Header][Inactive/BackgroundNormal", "Colors:Window/BackgroundNormal", "General/ColorScheme", "General/ColorSchemeHash", "General/font", "KDE/widgetStyle", "Icons/Theme"]);
        assert!(!allowed("kdeglobals", "General", "TerminalApplication") && !allowed("kdeglobals", "KFileDialog Settings", "Recent Files"));
        assert!(!allowed("kwinrc", "Plugins", "x") && !allowed("kcminputrc", "Keyboard", "NumLock") && !allowed("kdeglobals", "General", "font[$e]"));
        assert!(!valid_value("a\nb") && !valid_value("[General]") && valid_value("Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"));
        let ini = render_ini(&k, "kdeglobals");
        assert!(ini.contains("\n[Colors:Header][Inactive]\nBackgroundNormal=30,30,30\n") && !ini.contains("brave"), "{ini}");
        assert_eq!(filter_ini("kdeglobals", &ini), k, "the written file reads back the same keys");
    }

    #[test]
    fn the_wallpapers_colours_have_a_stand_in_until_they_are_made() {
        let dark = before_the_wallpapers("MaterialYouDark").expect("AndalusDark.colors");
        assert_eq!(get(&dark, "kdeglobals", "General", "ColorScheme"), Some("MaterialYouDark"), "the name the check compares");
        assert!(get(&dark, "kdeglobals", "Colors:Window", "BackgroundNormal").is_some());
        let light = before_the_wallpapers("MaterialYouLight").expect("AndalusLight.colors");
        assert_ne!(get(&dark, "kdeglobals", "Colors:Window", "BackgroundNormal"), get(&light, "kdeglobals", "Colors:Window", "BackgroundNormal"));
        assert!(before_the_wallpapers("Nord").is_none());
    }

    #[test]
    fn the_login_screen_follows_what_the_same_run_changes() {
        use crate::tweaks::Action;
        let base = filter_ini("kdeglobals", KDEGLOBALS);
        let marker = summary("breeze", true, &base);
        let theme = |kind: &str, name: &str| Action::Theme { kind: kind.into(), name: name.into(), size: 0 };
        assert_eq!(left_behind(&marker, "breeze", base.clone(), &[]), None);
        assert_eq!(left_behind(&marker, "breeze", base.clone(), &[&theme("icons", "klassy-dark")]), None, "the same icons");
        assert_eq!(left_behind(&marker, "breeze", base.clone(), &[&theme("icons", "klassy")]).as_deref(), Some("icons=klassy"));
        assert_eq!(left_behind(&marker, "breeze", base, &[&theme("colors", "MaterialYouLight")]).as_deref(), Some("colors=MaterialYouLight"));
    }

    #[test]
    fn a_new_colour_scheme_replaces_the_colour_groups() {
        let base = filter_ini("kdeglobals", KDEGLOBALS);
        let over = vec![LoginKey::new("kdeglobals", "Colors:Window", "ForegroundNormal", "1,2,3"), LoginKey::new("kdeglobals", "General", "ColorScheme", "Nord"), LoginKey::new("kcminputrc", "Mouse", "cursorTheme", "Bibata-Modern-Classic")];
        let m = merge(base, &over);
        assert_eq!(get(&m, "kdeglobals", "Colors:Window", "BackgroundNormal"), None, "the old scheme's colours are gone");
        assert_eq!(get(&m, "kdeglobals", "Colors:Header][Inactive", "BackgroundNormal"), Some("30,30,30"), "a group the new scheme lacks stays");
        assert_eq!(get(&m, "kdeglobals", "General", "ColorScheme"), Some("Nord"));
        assert_eq!(get(&m, "kdeglobals", "General", "ColorSchemeHash"), None, "the old scheme's hash goes with it");
        assert_eq!(get(&m, "kcminputrc", "Mouse", "cursorTheme"), Some("Bibata-Modern-Classic"));
        assert_eq!(get(&m, "kdeglobals", "General", "font"), Some("Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"));
    }

    #[test]
    fn display_manager_is_read_from_systemd() {
        let r = root();
        assert_eq!(manager_in(&r), None);
        std::fs::create_dir_all(r.join("etc/systemd/system")).unwrap();
        std::os::unix::fs::symlink("/usr/lib/systemd/system/plasmalogin.service", r.join("etc/systemd/system/display-manager.service")).unwrap();
        assert_eq!(manager_in(&r), Some(Manager::PlasmaLogin));
        assert!(managed_paths().contains(&"/var/lib/plasmalogin/.config/kdeglobals".to_string()));
    }

    #[test]
    fn sddm_gets_its_theme_keys_and_greeter_files() {
        let r = root();
        put(&r, "/usr/share/sddm/themes/breeze/metadata.desktop", "x");
        put(&r, "/usr/share/icons/Bibata-Modern-Classic/cursors/left_ptr", "x");
        put(&r, SDDM_CONF, "[Autologin]\nUser=\n\n[Theme]\nCurrent=breeze\nCursorTheme=capitaine-cursors\n");
        let mut keys = filter_ini("kdeglobals", KDEGLOBALS);
        keys.push(LoginKey::new("kcminputrc", "Mouse", "cursorTheme", "Bibata-Modern-Classic"));
        keys.push(LoginKey::new("kcminputrc", "Mouse", "cursorSize", "24"));
        let (ch, notes) = login_changes(&r, Manager::Sddm, "breeze", true, false, &keys).unwrap();
        assert_eq!(notes.len(), 1, "klassy-dark icons are not installed under this root: {notes:?}");
        let conf = ch.iter().find(|c| c.path == SDDM_CONF).unwrap().content.clone().unwrap();
        assert_eq!(conf, "[Autologin]\nUser=\n\n[Theme]\nCurrent=breeze\nCursorTheme=Bibata-Modern-Classic\nCursorSize=24\nFont=Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1\n");
        let kg = ch.iter().find(|c| c.path == "/var/lib/sddm/.config/kdeglobals").unwrap();
        assert_eq!(kg.owner, Some("sddm"));
        assert!(!kg.content.as_ref().unwrap().contains("klassy-dark"));
        assert!(ch.iter().any(|c| c.path == "/var/lib/sddm/.config/kcminputrc" && c.content.as_ref().unwrap().contains("cursorTheme=Bibata-Modern-Classic")));
        assert!(!ch.iter().any(|c| c.path.ends_with("plasmarc")), "no plasmarc keys, no file");
        let m = ch.iter().find(|c| c.path == MARKER).unwrap().content.clone().unwrap();
        assert!(m.contains("theme=breeze\nsync=true\ncursor=Bibata-Modern-Classic\ncursor-size=24\nfont=Inter 10\ncolors=BreezeDark\nicons=klassy-dark\n"), "{m}");
        // a theme that is not installed is refused
        assert!(login_changes(&r, Manager::Sddm, "sugar-candy", true, false, &keys).is_err());
        // reset: our keys out of kde_settings.conf, the greeter files and the marker removed
        for c in &ch {
            if let Some(t) = &c.content {
                put(&r, &c.path, t);
            }
        }
        let (ch, _) = login_changes(&r, Manager::Sddm, "", false, true, &[]).unwrap();
        assert_eq!(ch.iter().find(|c| c.path == SDDM_CONF).unwrap().content.as_deref(), Some("[Autologin]\nUser=\n"));
        assert!(ch.iter().filter(|c| c.path != SDDM_CONF).all(|c| c.content.is_none()));
        assert_eq!(ch.len(), 4, "conf, kdeglobals, kcminputrc, marker: {ch:?}");
    }

    #[test]
    fn plasma_login_manager_has_no_theme_file() {
        let r = root();
        let keys = vec![LoginKey::new("kdeglobals", "General", "ColorScheme", "BreezeDark")];
        let (ch, _) = login_changes(&r, Manager::PlasmaLogin, "breeze", true, false, &keys).unwrap();
        let paths: Vec<&str> = ch.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths, ["/var/lib/plasmalogin/.config/kdeglobals", MARKER]);
        // nothing there and nothing to write: a reset changes nothing
        assert!(login_changes(&r, Manager::PlasmaLogin, "", false, true, &[]).unwrap().0.is_empty());
    }

    #[test]
    fn plymouth_only_where_it_is_in_the_boot_image() {
        let r = root();
        assert!(plymouth_in_use(&r).is_err());
        put(&r, "/usr/bin/plymouth-set-default-theme", "#!/bin/sh");
        put(&r, "/etc/mkinitcpio.conf", "#HOOKS=(plymouth)\nHOOKS=(base systemd autodetect microcode kms modconf block keyboard sd-vconsole filesystems)\n");
        assert!(plymouth_in_use(&r).is_err(), "commented line does not count");
        put(&r, "/etc/mkinitcpio.conf.d/10-splash.conf", "HOOKS=(base systemd plymouth filesystems)\n");
        assert!(plymouth_in_use(&r).is_ok(), "conf.d wins");
        assert!(hooks_have_plymouth("HOOKS=\"base udev sd-plymouth\""));
        put(&r, "/usr/share/plymouth/plymouthd.defaults", "[Daemon]\nTheme=bgrt\n");
        assert_eq!(plymouth_current(&r).as_deref(), Some("bgrt"));
        put(&r, "/etc/plymouth/plymouthd.conf", "# x\n[Daemon]\nTheme=cachyos\n");
        assert_eq!(plymouth_current(&r).as_deref(), Some("cachyos"));
        put(&r, "/usr/share/plymouth/themes/spinner/spinner.plymouth", "x");
        assert!(plymouth_theme_installed(&r, "spinner") && !plymouth_theme_installed(&r, "bgrt") && !plymouth_theme_installed(&r, "../x"));
    }

    #[test]
    fn the_greeter_may_add_its_own_keys() {
        let p = "/var/lib/plasmalogin/.config/kdeglobals";
        let ours = render_ini(&filter_ini("kdeglobals", KDEGLOBALS), "kdeglobals");
        let written = greeter_fingerprint(p, &ours).unwrap();
        // KConfig's rewrite: sorted groups and keys, its own keys added, our comment gone, the
        // colours recomputed, a key equal to the look-and-feel default (the scheme) dropped
        let rewritten = "[ColorEffects:Disabled]\nColor=56,56,56\n\n[Colors:Header][Inactive]\nBackgroundNormal=30,30,30\n\n[Colors:Window]\nBackgroundNormal=239,240,241\n\n[General]\nColorSchemeHash=abc\nfont=Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1\n\n[Icons]\nTheme=klassy-dark\n\n[KDE]\nframeContrast=0.2\nwidgetStyle=Darkly\n";
        assert!(greeter_unchanged(p, rewritten, &written));
        assert!(!greeter_unchanged(p, &rewritten.replace("Inter,10", "Hack,10"), &written), "a changed font is a change");
        assert!(!greeter_unchanged(p, &format!("{rewritten}\n[Icons]\nTheme=Papirus\n"), &written));
        assert_eq!(greeter_fingerprint("/etc/sddm.conf.d/kde_settings.conf", ""), None);
    }

    #[test]
    fn empty_groups_disappear() {
        assert_eq!(drop_empty_group("[A]\nx=1\n\n[Theme]\n\n[B]\ny=2\n", "Theme"), "[A]\nx=1\n\n[B]\ny=2\n");
        assert_eq!(drop_empty_group("[Theme]\n", "Theme"), "");
        assert_eq!(drop_empty_group("[Theme]\nx=1\n", "Theme"), "[Theme]\nx=1\n");
    }
}
