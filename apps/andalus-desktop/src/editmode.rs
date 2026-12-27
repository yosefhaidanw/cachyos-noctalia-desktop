//! Plasma's Edit Mode (right click on the desktop → Enter Edit Mode) opens Andalus's arranging
//! screen; a list in it goes over to Plasma's own mode, and one in Plasma's mode comes back. The
//! last choice is kept (settings.rs, `edit_mode`).
//!
//! Plasma has no such setting, so our copy of its desktop asks here (tweak desktop-refresh,
//! data/appearance/templates/desktop-edit-mode.qml), over the session bus, as the mode begins:
//!
//!   org.andalus.Desktop /org/andalus/Desktop/EditMode org.andalus.Desktop.EditMode
//!     Enter(s screen, b active) → s   JSON: `Sight`; with `andalus` our screen is opening
//!     Use(s which, s screen)   "andalus": from now on, and now
//!
//! While Plasma edits its desktop, KWin shows nothing else, and any window that opens ends the
//! mode: our widgets and Noctalia's would be gone. So Plasma's desktop shows their picture itself.
//!
//! Without the Studio, or without that copy, Plasma's mode is as it always was.
use crate::i18n::{is_arabic, t};
use crate::layouts::{self, Layout};
use crate::widgets::Item;
use crate::{arrange, desk, noctalia, page, screens, settings, visual};
use gtk::{gdk, gio, glib, graphene, gsk, prelude::*};
use serde::Serialize;
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Duration;

const PATH: &str = "/org/andalus/Desktop/EditMode";
const IFACE: &str = "org.andalus.Desktop.EditMode";
const XML: &str = r#"<node><interface name="org.andalus.Desktop.EditMode">
<method name="Enter"><arg name="screen" type="s" direction="in"/><arg name="active" type="b" direction="in"/><arg name="sight" type="s" direction="out"/></method>
<method name="Use"><arg name="which" type="s" direction="in"/><arg name="screen" type="s" direction="in"/></method>
</interface></node>"#;

/// What Plasma's desktop is told as its Edit Mode begins.
#[derive(Serialize, Debug, PartialEq, Default)]
struct Sight {
    /// our screen opens: leave the mode
    andalus: bool,
    /// the widgets, see-through elsewhere, as large as the screen ("" = none)
    picture: String,
    /// the list that goes over to us: its name and its entries, Plasma first
    label: &'static str,
    names: [&'static str; 2],
    rtl: bool,
}

/// The list's name.
pub fn label() -> &'static str {
    t("Interface", "الواجهة")
}

/// The two of the list.
pub fn names() -> [&'static str; 2] {
    [t("Andalus", "أندلس"), t("Plasma", "بلازما")]
}

fn plasma_chosen() -> bool {
    settings::load().edit_mode == "plasma"
}

fn choose(which: &str) {
    let v = if which == "plasma" { "plasma" } else { "" };
    if let Err(e) = settings::edit(|s| s.edit_mode = v.into()) {
        eprintln!("andalus-desktop: edit mode: {e}");
    }
}

fn dir() -> PathBuf {
    glib::user_runtime_dir().join("andalus-desktop")
}

/// A file name for a connector ("DP-1"); it comes from the bus.
fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect()
}

/// The picture of the widgets on a screen.
fn picture(connector: &str) -> Option<String> {
    let all = screens::list();
    let s = all.iter().find(|s| s.connector == connector).or(screens::main_of(&all))?;
    let doc = layouts::load().ok()?;
    let st = screens::load();
    // (as visual::sync: a screen named in layouts.toml is the only one with a layout)
    let pinned = doc.output.as_ref().filter(|o| all.iter().any(|s| s.connector == **o));
    if pinned.is_some_and(|o| *o != s.connector) && st.layout.own(s).is_none() {
        return None;
    }
    let l = doc.find(&layouts::shown_on(&st, s, &layouts::current()))?;
    // (of a ready layout as its copy on one's own page would be: the plain clocks and gauges that
    // Noctalia draws have a widget of ours that looks like them)
    let items = if page::is_own(&l.id) { page::items(Some(&toml::Value::Array(page::on_screen(l, &s.connector)))) } else { crate::others::copy_of(l) };
    let live = page::visual(l, &s.connector).is_some();
    if items.is_empty() && !live {
        return None;
    }
    draw(&s.connector, l, &items, live, (s.w as f64, s.h as f64), s.scale)
}

/// Our widgets with their readings, as the desktop has them; those Noctalia draws as the arranging
/// screen shows them.
fn draw(connector: &str, l: &Layout, items: &[Item], live: bool, (w, h): (f64, f64), scale: f64) -> Option<String> {
    let snap = gtk::Snapshot::new();
    // (as sharp as the screen, within reason)
    let k = scale.clamp(1.0, 2.0);
    snap.scale(k as f32, k as f32);
    let full = graphene::Rect::new(0.0, 0.0, (w * k) as f32, (h * k) as f32);
    if live {
        visual::sight(&snap, connector, (w, h));
    }
    let still: Vec<Item> = items.iter().filter(|i| !i.live()).cloned().collect();
    desk::sight(&snap, connector, &l.id, &still, (w, h));
    let node = snap.to_node()?;
    let r = gsk::CairoRenderer::new();
    r.realize_for_display(&gdk::Display::default()?).ok()?;
    let tex = r.render_texture(node, Some(&full));
    r.unrealize();
    let name = plain(connector);
    let d = dir();
    std::fs::create_dir_all(&d).ok()?;
    // a name of its own each time: Plasma keeps pictures by their name
    if let Ok(rd) = std::fs::read_dir(&d) {
        for e in rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&format!("edit.{name}."))) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let out = d.join(format!("edit.{name}.{}.png", glib::monotonic_time()));
    tex.save_to_png(&out).ok()?;
    Some(gio::File::for_path(out).uri().to_string())
}

// The screens whose desktop has asked, until one of them is opened: each screen's desktop asks as
// the mode begins, and the one that was clicked is the active one.
thread_local!(static ASKED: RefCell<Vec<(String, bool)>> = const { RefCell::new(vec![]) });

fn clicked(asked: &[(String, bool)]) -> Option<String> {
    asked.iter().find(|a| a.1).or(asked.first()).map(|a| a.0.clone())
}

fn open_soon(app: &gtk::Application, connector: String, active: bool) {
    let first = ASKED.with(|a| {
        let mut a = a.borrow_mut();
        a.push((connector, active));
        a.len() == 1
    });
    if first {
        let app = app.clone();
        glib::timeout_add_local_once(Duration::from_millis(30), move || {
            let on = clicked(&ASKED.take()).filter(|c| screens::list().iter().any(|s| s.connector == *c));
            if !arrange::is_open() {
                arrange::toggle(&app, on, None);
            }
        });
    }
}

fn enter(app: &gtk::Application, connector: String, active: bool) -> Sight {
    let can = noctalia::available();
    if can && !plasma_chosen() {
        open_soon(app, connector, active);
        return Sight { andalus: true, ..Default::default() };
    }
    let [andalus, plasma] = names();
    Sight {
        andalus: false,
        picture: picture(&connector).unwrap_or_default(),
        label: if can { label() } else { "" },
        names: [plasma, andalus],
        rtl: is_arabic(),
    }
}

/// Is Plasma's desktop there to go over to?
pub fn plasma_there() -> bool {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else { return false };
    bus.call_sync(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", Some(&("org.kde.plasmashell",).to_variant()), None, gio::DBusCallFlags::NONE, 300, None::<&gio::Cancellable>)
        .ok()
        .and_then(|v| v.get::<(bool,)>())
        .is_some_and(|v| v.0)
}

/// From our screen to Plasma's Edit Mode, now and from now on.
pub fn to_plasma() {
    choose("plasma");
    // (once our window is gone: one that is there ends the mode)
    glib::timeout_add_local_once(Duration::from_millis(200), || {
        let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else { return };
        let args = ("org.kde.PlasmaShell", "editMode", true.to_variant()).to_variant();
        bus.call(Some("org.kde.plasmashell"), "/PlasmaShell", "org.freedesktop.DBus.Properties", "Set", Some(&args), None, gio::DBusCallFlags::NO_AUTO_START, 2000, None::<&gio::Cancellable>, |r| {
            if let Err(e) = r {
                eprintln!("andalus-desktop: edit mode: {e}");
            }
        });
    });
}

/// Answer Plasma's desktop (once, in the resident instance).
pub fn serve(app: &gtk::Application) {
    let Some(bus) = app.dbus_connection() else { return };
    let Some(iface) = gio::DBusNodeInfo::for_xml(XML).ok().and_then(|n| n.lookup_interface(IFACE)) else { return };
    let app = app.clone();
    let done = bus
        .register_object(PATH, &iface)
        .method_call(move |_, _, _, _, method, args, call| match method {
            "Enter" => {
                let (on, active) = args.get::<(String, bool)>().unwrap_or_default();
                let s = serde_json::to_string(&enter(&app, on, active)).unwrap_or_default();
                call.return_value(Some(&(s,).to_variant()));
            }
            "Use" => {
                let (which, on) = args.get::<(String, String)>().unwrap_or_default();
                choose(&which);
                call.return_value(None);
                if which == "andalus" {
                    open_soon(&app, on, true);
                }
            }
            _ => call.return_error(gio::DBusError::UnknownMethod, "no such method"),
        })
        .build();
    if let Err(e) = done {
        eprintln!("andalus-desktop: edit mode: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_that_was_clicked_is_opened() {
        let a = |v: &[(&str, bool)]| clicked(&v.iter().map(|(s, b)| (s.to_string(), *b)).collect::<Vec<_>>());
        assert_eq!(a(&[("DP-1", false), ("DP-2", true)]).as_deref(), Some("DP-2"));
        assert_eq!(a(&[("DP-1", false), ("DP-2", false)]).as_deref(), Some("DP-1"));
        assert_eq!(a(&[]), None);
    }

    #[test]
    fn names_from_the_bus_stay_in_the_folder() {
        assert_eq!(plain("DP-1"), "DP-1");
        assert_eq!(plain("../../x/HDMI-A-1"), "xHDMI-A-1");
    }

    #[test]
    fn the_interface_is_well_formed() {
        let n = gio::DBusNodeInfo::for_xml(XML).unwrap();
        let i = n.lookup_interface(IFACE).unwrap();
        assert!(i.lookup_method("Enter").is_some() && i.lookup_method("Use").is_some());
    }
}
