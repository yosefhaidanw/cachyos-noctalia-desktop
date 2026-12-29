//! `andalus shortcuts check | fix | guard`: KWin's global shortcuts (Alt+Tab, Win+Tab, Alt+F4, the
//! keyboard layout keys, …) die for the rest of the session when *another* KWin runs on the same
//! session bus and closes: it says goodbye in the name of the component "kwin", and KDE's shortcut
//! service then takes the real KWin's shortcuts out of use. Their keys stay saved, so System
//! Settings still looks right while nothing answers.
//!
//! `fix` marks them present again with the keys they already have (nothing is written that was not
//! there). `guard` is the small user service that does it by itself: it sleeps until a program
//! leaves the session bus, plus one look a minute.

use gio::glib::{self, variant::ToVariant, Variant, VariantTy};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

type Result<T> = std::result::Result<T, String>;

const ACCEL: &str = "org.kde.kglobalaccel";
/// The components KWin itself owns: its D-Bus path and a name to show.
const COMPONENTS: &[(&str, &str)] = &[("/component/kwin", "KWin"), ("/component/KDE_Keyboard_Layout_Switcher", "keyboard layout switch")];
/// setShortcut's flags: SetPresent, and nothing else: the saved keys are loaded, not replaced.
const SET_PRESENT: u32 = 2;

fn call(bus: &gio::DBusConnection, dest: &str, path: &str, iface: &str, method: &str, args: Option<&Variant>) -> Result<Variant> {
    bus.call_sync(Some(dest), path, iface, method, args, None, gio::DBusCallFlags::NO_AUTO_START, 3000, gio::Cancellable::NONE).map_err(|e| e.message().to_string())
}

fn daemon(bus: &gio::DBusConnection, method: &str, args: Option<&Variant>) -> Result<Variant> {
    call(bus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", method, args)
}

fn session() -> Result<gio::DBusConnection> {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).map_err(|e| format!("no desktop session: {}", e.message()))
}

/// Is this component in use? None when KDE does not know it (one layout only, no session yet).
fn active(bus: &gio::DBusConnection, path: &str) -> Option<bool> {
    call(bus, ACCEL, path, "org.kde.kglobalaccel.Component", "isActive", None).ok()?.child_value(0).get::<bool>()
}

/// Mark every shortcut of a component present again; how many. KDE does not tell which ones were
/// present, so an action a switched-off KWin script left behind is marked too; with a key of its
/// own it holds that key until the next login.
fn repair(bus: &gio::DBusConnection, path: &str) -> Result<usize> {
    let infos = call(bus, ACCEL, path, "org.kde.kglobalaccel.Component", "allShortcutInfos", None)?.child_value(0);
    let none = Variant::array_from_iter_with_type(VariantTy::INT32, std::iter::empty::<Variant>());
    let mut n = 0;
    for s in infos.iter() {
        // (action, action's name, component, component's name, context, context's name, keys, default keys)
        let text = |i: usize| s.child_value(i).str().map(str::to_string);
        let (Some(action), Some(action_name), Some(comp), Some(comp_name)) = (text(0), text(1), text(2), text(3)) else { continue };
        let args = Variant::tuple_from_iter([vec![comp, action, comp_name, action_name].to_variant(), none.clone(), SET_PRESENT.to_variant()]);
        call(bus, ACCEL, "/kglobalaccel", "org.kde.KGlobalAccel", "setShortcut", Some(&args))?;
        n += 1;
    }
    Ok(n)
}

/// The components KDE knows, when one of them is out of use. They die together, but one shortcut
/// the other KWin did not have (a KWin script's) keeps "KWin" looking alive while Alt+Tab is dead:
/// one dead component means both need the repair.
fn dead(bus: &gio::DBusConnection) -> Vec<&'static (&'static str, &'static str)> {
    let known: Vec<_> = COMPONENTS.iter().filter_map(|c| active(bus, c.0).map(|a| (c, a))).collect();
    if known.iter().any(|(_, a)| !a) { known.into_iter().map(|(c, _)| c).collect() } else { vec![] }
}

/// Repair when a component is out of use (`all`: in any case); false = a part failed.
fn repair_dead(bus: &gio::DBusConnection, all: bool) -> bool {
    let todo = if all { COMPONENTS.iter().filter(|c| active(bus, c.0).is_some()).collect() } else { dead(bus) };
    let mut ok = true;
    for (path, name) in todo {
        match repair(bus, path) {
            Ok(n) => println!("{name}: {n} shortcuts in use"),
            Err(e) => {
                eprintln!("andalus shortcuts: {name}: {e}");
                ok = false;
            }
        }
    }
    ok
}

fn check() -> Result<()> {
    let bus = session()?;
    if active(&bus, COMPONENTS[0].0).is_none() {
        return Err("KWin's shortcuts are not there (not a Plasma session?)".into());
    }
    let dead: Vec<&str> = dead(&bus).iter().map(|c| c.1).collect();
    if dead.is_empty() {
        println!("shortcuts: working");
        Ok(())
    } else {
        Err(format!("shortcuts out of use: {} (repair: andalus shortcuts fix)", dead.join(", ")))
    }
}

fn fix() -> Result<()> {
    let bus = session()?;
    active(&bus, COMPONENTS[0].0).ok_or("KWin's shortcuts are not there (not a Plasma session?)")?;
    // left on by a settings window that closed while it was recording a key
    let _ = call(&bus, ACCEL, "/kglobalaccel", "org.kde.KGlobalAccel", "blockGlobalShortcuts", Some(&(false,).to_variant()));
    if !repair_dead(&bus, true) {
        return Err("not everything could be repaired; log out and in".into());
    }
    check()
}

/// The process behind a bus name, when it is a KWin.
fn kwin_pid(bus: &gio::DBusConnection, name: &str) -> Option<u32> {
    let pid = daemon(bus, "GetConnectionUnixProcessID", Some(&(name,).to_variant())).ok()?.child_value(0).get::<u32>()?;
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    is_kwin(comm.trim()).then_some(pid)
}

fn is_kwin(comm: &str) -> bool {
    matches!(comm, "kwin_wayland" | "kwin_x11")
}

/// The bus names of the KWins that are not this session's own.
#[derive(Default)]
struct Guard {
    others: RefCell<HashSet<String>>,
    /// a full repair is due (another KWin left), not only the dead components
    full: Cell<bool>,
    timer: Cell<bool>,
}

impl Guard {
    fn appeared(&self, bus: &gio::DBusConnection, name: &str) {
        let Some(pid) = kwin_pid(bus, name) else { return };
        // this session's KWin holds org.kde.KWin; while it is starting nobody does
        if kwin_pid(bus, "org.kde.KWin").is_some_and(|own| own != pid) {
            self.others.borrow_mut().insert(name.to_string());
        }
    }

    /// Look shortly after a program left: its goodbye to the shortcut service comes first, and a
    /// burst of programs closing is one look.
    fn left(self: &Rc<Self>, bus: &gio::DBusConnection, name: &str) {
        if self.others.borrow_mut().remove(name) {
            self.full.set(true);
        }
        if self.timer.replace(true) {
            return;
        }
        let (me, bus) = (self.clone(), bus.clone());
        glib::timeout_add_local_once(Duration::from_millis(500), move || {
            me.timer.set(false);
            me.look(&bus);
        });
    }

    fn look(&self, bus: &gio::DBusConnection) {
        if !repair_dead(bus, self.full.replace(false)) {
            // again at the next look
            self.full.set(true);
        }
    }
}

fn guard() -> Result<()> {
    let bus = session()?;
    let g = Rc::new(Guard::default());
    let me = g.clone();
    #[allow(deprecated)]
    let _sub = bus.signal_subscribe(
        Some("org.freedesktop.DBus"),
        Some("org.freedesktop.DBus"),
        Some("NameOwnerChanged"),
        Some("/org/freedesktop/DBus"),
        None,
        gio::DBusSignalFlags::NONE,
        move |bus, _, _, _, _, v| {
            let Some((name, _old, new)) = v.get::<(String, String, String)>() else { return };
            if !name.starts_with(':') {
                return;
            }
            if new.is_empty() {
                me.left(bus, &name);
            } else {
                me.appeared(bus, &name);
            }
        },
    );
    // KWins that were already there
    if let Ok(v) = daemon(&bus, "ListNames", None) {
        for n in v.child_value(0).get::<Vec<String>>().unwrap_or_default().iter().filter(|n| n.starts_with(':')) {
            g.appeared(&bus, n);
        }
    }
    // whatever happened before the guard ran cannot be seen from the outside: once in any case
    g.full.set(true);
    g.look(&bus);
    let (me, b) = (g.clone(), bus.clone());
    glib::timeout_add_seconds_local(60, move || {
        // (Andalus was updated: go on as the new one. What it knows is found again at its start)
        if crate::gamepower::outdated() && std::path::Path::new("/usr/bin/andalus").exists() {
            use std::os::unix::process::CommandExt;
            let e = std::process::Command::new("/usr/bin/andalus").args(["shortcuts", "guard"]).exec();
            eprintln!("andalus: the new version could not be started: {e}");
        }
        me.look(&b);
        glib::ControlFlow::Continue
    });
    let main = glib::MainLoop::new(None, false);
    let l = main.clone();
    bus.connect_closed(move |_, _, _| l.quit());
    main.run();
    Ok(())
}

pub fn cmd(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        None | Some("check") => check(),
        Some("fix") => fix(),
        Some("guard") => guard(),
        Some(x) => Err(format!("unknown shortcuts command '{x}' (check, fix, guard)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_kwin_counts() {
        assert!(is_kwin("kwin_wayland") && is_kwin("kwin_x11"));
        // the wrapper has no shortcuts of its own (comm is cut at 15 characters)
        assert!(!is_kwin("kwin_wayland_wr") && !is_kwin("plasmashell"));
    }
}
