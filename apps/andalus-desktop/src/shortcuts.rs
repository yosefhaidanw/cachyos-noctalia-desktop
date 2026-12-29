//! The global shortcuts (Win+Alt+W / L / B / E), kept working by the resident instance.
//!
//! They belong to the launchers andalus-desktop-{wallpapers,layouts,bars,widgets}.desktop
//! (`X-KDE-Shortcuts`): KDE's kglobalaccel turns each into a component that runs the launcher when
//! its key is pressed. Two things break that on a live session:
//!
//! - **A stale component.** kglobalaccel remembers the launcher's *file*. When an older copy in
//!   ~/.local/share/applications is removed (an install from the repository replaced by the
//!   package), the component keeps pointing at the deleted file: the key is caught, nothing starts
//!   (KWin logs "Error opening service …"), until the next login. The same happens to a component
//!   that lost its launcher for a while (inactive, `isActive` false).
//! - **A conflict.** On a fresh KDE, Win+Alt+L is "Switch to Last-Used Keyboard Layout": the
//!   launcher then gets no key at all.
//!
//! `check` finds both (D-Bus, read only). `repair` makes kglobalaccel build the component again
//! from the installed launcher: it drops the old one and lets KDE's application database notice
//! the launcher twice (a short-lived copy in ~/.local/share/applications, then without it), which
//! is what kglobalaccel listens to. `claim` frees a key held by another action and gives it to
//! the launcher (only when the user asks: the first-run card, or `andalus-desktop shortcuts claim`).
use gtk::gio;
use gtk::glib::{self, prelude::*};
use std::path::PathBuf;
use std::time::Duration;

const QT_META: i32 = 0x1000_0000;
const QT_ALT: i32 = 0x0800_0000;

pub struct Spec {
    pub launcher: &'static str,
    /// the picker's page it opens
    pub page: &'static str,
    /// as KDE writes it
    pub keys: &'static str,
    pub code: i32,
    pub en: &'static str,
    pub ar: &'static str,
}

pub const SPECS: [Spec; 4] = [
    Spec { launcher: "andalus-desktop-wallpapers.desktop", page: "wallpapers", keys: "Meta+Alt+W", code: QT_META | QT_ALT | 0x57, en: "Wallpapers", ar: "الخلفيات" },
    Spec { launcher: "andalus-desktop-layouts.desktop", page: "layouts", keys: "Meta+Alt+L", code: QT_META | QT_ALT | 0x4c, en: "Desktop layouts", ar: "تخطيطات سطح المكتب" },
    Spec { launcher: "andalus-desktop-bars.desktop", page: "bars", keys: "Meta+Alt+B", code: QT_META | QT_ALT | 0x42, en: "Taskbars", ar: "أشرطة المهام" },
    Spec { launcher: "andalus-desktop-widgets.desktop", page: "widgets", keys: "Meta+Alt+E", code: QT_META | QT_ALT | 0x45, en: "Change the widgets", ar: "تعديل الودجتس" },
];

/// "Meta+Alt+W" as people read it on a PC keyboard: "Win + Alt + W".
pub fn display(keys: &str) -> String {
    keys.split('+').map(|k| if k == "Meta" { "Win" } else { k }).collect::<Vec<_>>().join(" + ")
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// working: the component exists, is active and has the key
    Ok,
    /// kglobalaccel is not running (not KDE): nothing to check
    NoKde,
    /// the launcher is not installed
    NoLauncher,
    /// no component, an inactive one, or one built from an older launcher file
    Broken(String),
    /// the key belongs to another action: (its component, action id, its name)
    Taken { component: String, action: String, name: String },
    /// the component has another key (chosen by the user in System Settings): left alone
    Custom(Vec<i32>),
}

fn conn() -> Option<gio::DBusConnection> {
    gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()
}

fn call(c: &gio::DBusConnection, path: &str, iface: &str, method: &str, args: Option<glib::Variant>) -> Option<glib::Variant> {
    c.call_sync(
        Some("org.kde.kglobalaccel"),
        path,
        iface,
        method,
        args.as_ref(),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        3000,
        None::<&gio::Cancellable>,
    )
    .ok()
}

fn component_path(launcher: &str) -> String {
    format!("/component/{}", launcher.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>())
}

/// (action, action name, component, component name, keys) of each a(ssssssaiai) entry.
fn infos(v: &glib::Variant) -> Vec<(String, String, String, String, Vec<i32>)> {
    let arr = v.child_value(0);
    (0..arr.n_children())
        .map(|i| {
            let e = arr.child_value(i);
            let s = |k: usize| e.child_value(k).get::<String>().unwrap_or_default();
            (s(0), s(1), s(2), s(3), e.child_value(6).get::<Vec<i32>>().unwrap_or_default())
        })
        .collect()
}

fn data_dirs() -> Vec<PathBuf> {
    let home = match std::env::var_os("XDG_DATA_HOME") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => crate::paths::expand_home("~/.local/share"),
    };
    let sys = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    std::iter::once(home).chain(sys.split(':').map(PathBuf::from)).collect()
}

fn user_apps() -> PathBuf {
    data_dirs()[0].join("applications")
}

/// The installed launcher (the first in XDG order, as KDE finds it).
fn launcher_file(launcher: &str) -> Option<PathBuf> {
    data_dirs().into_iter().map(|d| d.join("applications").join(launcher)).find(|p| p.is_file())
}

/// Every `Name=` / `Name[xx]=` of a launcher (kglobalaccel names the component after it).
fn launcher_names(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with("Name=") || l.starts_with("Name["))
        .filter_map(|l| l.split_once('=').map(|(_, v)| v.trim().to_string()))
        .collect()
}

fn friendly_name(c: &gio::DBusConnection, path: &str) -> Option<String> {
    let v = call(
        c,
        path,
        "org.freedesktop.DBus.Properties",
        "Get",
        Some(("org.kde.kglobalaccel.Component", "friendlyName").to_variant()),
    )?;
    v.child_value(0).as_variant()?.get::<String>()
}

fn owners(c: &gio::DBusConnection, code: i32) -> Vec<(String, String, String, String, Vec<i32>)> {
    call(c, "/kglobalaccel", "org.kde.KGlobalAccel", "getGlobalShortcutsByKey", Some((code,).to_variant()))
        .map(|v| infos(&v))
        .unwrap_or_default()
}

fn kglobalaccel_running(c: &gio::DBusConnection) -> bool {
    c.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&("org.kde.kglobalaccel",).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        2000,
        None::<&gio::Cancellable>,
    )
    .ok()
    .and_then(|v| v.child_value(0).get::<bool>())
    .unwrap_or(false)
}

/// How one shortcut is doing.
pub fn check(spec: &Spec) -> State {
    let Some(c) = conn() else { return State::NoKde };
    if !kglobalaccel_running(&c) {
        return State::NoKde;
    }
    let Some(file) = launcher_file(spec.launcher) else { return State::NoLauncher };
    let names = launcher_names(&std::fs::read_to_string(file).unwrap_or_default());
    let path = component_path(spec.launcher);
    let mine = call(&c, &path, "org.kde.kglobalaccel.Component", "allShortcutInfos", None).map(|v| infos(&v));
    let Some(mine) = mine else { return State::Broken("no component".into()) };
    let keys = mine.iter().find(|i| i.0 == "_launch").map(|i| i.4.clone()).unwrap_or_default();
    let others: Vec<_> = owners(&c, spec.code).into_iter().filter(|o| o.2 != spec.launcher).collect();
    if keys.is_empty() {
        if let Some(o) = others.first() {
            return State::Taken { component: o.2.clone(), action: o.0.clone(), name: o.1.clone() };
        }
    }
    let active = call(&c, &path, "org.kde.kglobalaccel.Component", "isActive", None)
        .and_then(|v| v.child_value(0).get::<bool>())
        .unwrap_or(false);
    if !active {
        return State::Broken("inactive".into());
    }
    if let Some(n) = friendly_name(&c, &path) {
        if !names.is_empty() && !names.contains(&n) {
            return State::Broken(format!("built from an older launcher (\"{n}\")"));
        }
    }
    if keys.is_empty() {
        return State::Broken("no key".into());
    }
    if !keys.contains(&spec.code) {
        return State::Custom(keys);
    }
    State::Ok
}

fn sycoca() {
    let _ = std::process::Command::new("kbuildsycoca6")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// Have kglobalaccel build the component again from the installed launcher (see the top).
/// A key the user chose in System Settings is kept.
pub fn repair(spec: &Spec) -> bool {
    let Some(c) = conn() else { return false };
    let Some(src) = launcher_file(spec.launcher) else { return false };
    let path = component_path(spec.launcher);
    let custom: Vec<i32> = call(&c, &path, "org.kde.kglobalaccel.Component", "allShortcutInfos", None)
        .map(|v| infos(&v))
        .and_then(|i| i.into_iter().find(|x| x.0 == "_launch").map(|x| x.4))
        .unwrap_or_default()
        .into_iter()
        .filter(|k| *k != spec.code && *k != 0)
        .collect();
    let _ = call(&c, "/kglobalaccel", "org.kde.KGlobalAccel", "unregister", Some((spec.launcher, "_launch").to_variant()));
    // the database must change twice: kglobalaccel drops a component on the first change and
    // looks for launchers with shortcuts on the next one
    let tmp = user_apps().join(spec.launcher);
    let own = tmp.exists(); // the user's own copy: only touch it
    if own {
        let _ = std::process::Command::new("touch").arg(&tmp).status();
        sycoca();
        std::thread::sleep(Duration::from_millis(1200));
        let _ = std::process::Command::new("touch").arg(&tmp).status();
    } else {
        let _ = std::fs::create_dir_all(user_apps());
        if std::fs::copy(&src, &tmp).is_err() {
            return false;
        }
        sycoca();
        std::thread::sleep(Duration::from_millis(1200));
        let _ = std::fs::remove_file(&tmp);
    }
    sycoca();
    let mut ok = false;
    for _ in 0..25 {
        std::thread::sleep(Duration::from_millis(200));
        if matches!(check(spec), State::Ok | State::Taken { .. } | State::Custom(_)) {
            ok = true;
            break;
        }
    }
    if ok && !custom.is_empty() {
        let id = vec![spec.launcher.to_string(), "_launch".into(), String::new(), String::new()];
        let _ = call(&c, "/kglobalaccel", "org.kde.KGlobalAccel", "setForeignShortcut", Some((id, custom).to_variant()));
    }
    ok
}

/// Give the key to the launcher, taking it from the action that has it (user's choice only).
pub fn claim(spec: &Spec) -> bool {
    let Some(c) = conn() else { return false };
    for o in owners(&c, spec.code).into_iter().filter(|o| o.2 != spec.launcher) {
        let id = vec![o.2.clone(), o.0.clone(), o.3.clone(), o.1.clone()];
        let rest: Vec<i32> = o.4.iter().copied().filter(|k| *k != spec.code).collect();
        let _ = call(&c, "/kglobalaccel", "org.kde.KGlobalAccel", "setForeignShortcut", Some((id, rest).to_variant()));
    }
    let id = vec![spec.launcher.to_string(), "_launch".into(), String::new(), String::new()];
    let _ = call(&c, "/kglobalaccel", "org.kde.KGlobalAccel", "setForeignShortcut", Some((id, vec![spec.code]).to_variant()));
    check(spec) == State::Ok
}

/// At the resident instance's start (worker thread): repair broken shortcuts. Conflicts are
/// left for the user to decide (the shortcuts card offers to resolve them).
pub fn doctor() {
    for s in SPECS.iter() {
        let mut st = check(s);
        if let State::Broken(why) = &st {
            eprintln!("andalus-desktop: shortcut {} ({}) does not work: {why}; repairing", display(s.keys), s.launcher);
            let ok = repair(s);
            st = check(s);
            eprintln!("andalus-desktop: shortcut {}: {}", display(s.keys), if ok { "repaired" } else { "still not working (log out and in once)" });
        }
        if let State::Taken { name, component, .. } = st {
            eprintln!("andalus-desktop: shortcut {} is taken by \"{name}\" ({component})", display(s.keys));
        }
    }
}

/// CLI: shortcuts [check] | repair | claim
pub fn cli(args: &[String]) -> Result<(), String> {
    let verb = args.first().map(String::as_str).unwrap_or("check");
    for s in &SPECS {
        let before = check(s);
        let after = match (verb, &before) {
            ("check", _) => before.clone(),
            ("repair", State::Broken(_)) => {
                repair(s);
                check(s)
            }
            ("claim", State::Taken { .. }) => {
                claim(s);
                check(s)
            }
            ("repair" | "claim", _) => before.clone(),
            _ => return Err("usage: shortcuts [check|repair|claim]".into()),
        };
        let what = match &after {
            State::Ok => "works".to_string(),
            State::NoKde => "no KDE global shortcuts service".into(),
            State::NoLauncher => format!("{} is not installed", s.launcher),
            State::Broken(w) => format!("does not work: {w} (andalus-desktop shortcuts repair)"),
            State::Taken { name, component, .. } => format!("taken by \"{name}\" ({component}) (andalus-desktop shortcuts claim)"),
            State::Custom(k) => format!("set to another key in System Settings ({k:?})"),
        };
        println!("{:<16} {:<16} {what}", display(s.keys), s.page);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_paths() {
        assert_eq!(component_path("andalus-desktop-wallpapers.desktop"), "/component/andalus_desktop_wallpapers_desktop");
        assert_eq!(display("Meta+Alt+W"), "Win + Alt + W");
        let t = "[Desktop Entry]\nName=Andalus Studio: Wallpapers\nName[ar]=استوديو أندلس: الخلفيات\nExec=x\n";
        assert_eq!(launcher_names(t).len(), 2);
        assert_eq!(SPECS[0].code, 402653271, "Meta+Alt+W as kglobalaccel stores it");
    }
}
