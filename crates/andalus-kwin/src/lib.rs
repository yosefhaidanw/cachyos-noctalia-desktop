//! What the Andalus programs ask of KWin, the window manager, over the session bus. KWin has no call
//! that closes a window; it runs a small script that does, and the script says what it did. Nothing
//! stays loaded afterwards.
use gtk::{gio, glib, prelude::*};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

fn xml(iface: &str) -> String {
    format!(r#"<node><interface name="{iface}"><method name="Closed"><arg type="s" direction="in"/></method></interface></node>"#)
}

/// The KWin script that closes the windows of `pids` and tells `to` (a bus name) how many.
fn script(pids: &[u32], to: &str, path: &str, iface: &str) -> String {
    let list = pids.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",");
    format!(
        "const pids = [{list}];\nlet n = 0;\nfor (const w of workspace.windowList()) {{\n  if (pids.includes(w.pid) && w.closeable && !w.transient && (w.normalWindow || w.dialog)) {{ n++; w.closeWindow(); }}\n}}\ncallDBus(\"{to}\", \"{path}\", \"{iface}\", \"Closed\", String(n));\n"
    )
}

/// Close the windows of these processes as their own ✕ does; how many KWin closed. Ok(None): there is
/// no KWin. Err: it did not answer. `path` and `iface` are the caller's own names on the session bus,
/// where KWin's answer arrives.
pub async fn close_windows(pids: &[u32], path: &str, iface: &str) -> Result<Option<usize>, String> {
    let e = |e: glib::Error| e.to_string();
    let bus = gio::bus_get_future(gio::BusType::Session).await.map_err(e)?;
    let call = |at: String, of: &'static str, method: &'static str, args: Option<glib::Variant>| {
        let bus = bus.clone();
        async move { bus.call_future(Some("org.kde.KWin"), &at, of, method, args.as_ref(), None, gio::DBusCallFlags::NO_AUTO_START, 1500).await }
    };
    let there = bus
        .call_future(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", Some(&("org.kde.KWin",).to_variant()), None, gio::DBusCallFlags::NONE, 1500)
        .await
        .map_err(e)?;
    if there.get::<(bool,)>() != Some((true,)) {
        return Ok(None);
    }
    let me = bus.unique_name().ok_or("no name on the bus")?;
    let node = gio::DBusNodeInfo::for_xml(&xml(iface)).map_err(e)?;
    let known = node.lookup_interface(iface).ok_or("no interface")?;
    let said: Rc<Cell<Option<usize>>> = Rc::default();
    let s = said.clone();
    let kwin = bus.call_future(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetNameOwner", Some(&("org.kde.KWin",).to_variant()), None, gio::DBusCallFlags::NONE, 1500).await.ok().and_then(|v| v.get::<(String,)>()).map(|v| v.0);
    let reg = bus
        .register_object(path, &known)
        .method_call(move |_, from, _, _, _, args, inv| {
            // (only KWin's own word counts)
            if from.map(|f| f.to_string()) == kwin {
                s.set(args.get::<(String,)>().and_then(|a| a.0.parse().ok()));
            }
            inv.return_value(None);
        })
        .build()
        .map_err(e)?;
    let name = format!("andalus-close-{}-{}", std::process::id(), glib::monotonic_time());
    let file = glib::user_runtime_dir().join(format!("{name}.js"));
    let run = async {
        std::fs::write(&file, script(pids, me.as_str(), path, iface)).map_err(|e| e.to_string())?;
        let id = call("/Scripting".into(), "org.kde.kwin.Scripting", "loadScript", Some((file.display().to_string(), name.as_str()).to_variant())).await.map_err(e)?;
        let id = id.get::<(i32,)>().map(|i| i.0).filter(|i| *i >= 0).ok_or("KWin did not take the script")?;
        call(format!("/Scripting/Script{id}"), "org.kde.kwin.Script", "run", None).await.map_err(e)?;
        for _ in 0..60 {
            if said.get().is_some() {
                break;
            }
            glib::timeout_future(Duration::from_millis(25)).await;
        }
        Ok::<(), String>(())
    }
    .await;
    let _ = call("/Scripting".into(), "org.kde.kwin.Scripting", "unloadScript", Some((name.as_str(),).to_variant())).await;
    let _ = std::fs::remove_file(&file);
    let _ = bus.unregister_object(reg);
    run?;
    said.get().map(Some).ok_or_else(|| "KWin did not answer".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_names_only_these_processes() {
        let s = script(&[12, 345], ":1.7", "/a/b", "a.b");
        assert!(s.contains("[12,345]") && s.contains("callDBus(\":1.7\", \"/a/b\", \"a.b\", \"Closed\"") && s.contains("!w.transient"));
        assert!(gio::DBusNodeInfo::for_xml(&xml("a.b")).unwrap().lookup_interface("a.b").is_some());
    }
}
