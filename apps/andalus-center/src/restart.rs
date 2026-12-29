//! Restarting: nothing here restarts by itself, Plasma's own question does it.
use crate::studio::Studio;
use gtk::gio;
use std::rc::Rc;

/// The part of Plasma that asks before it restarts (its own screen, with "Cancel").
const PROMPT: &str = "org.kde.LogoutPrompt";

/// Is it there? (Only in a session of KDE: elsewhere its screen would be a stranger's.)
pub fn possible() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|x| x == "KDE")) && std::path::Path::new("/usr/share/dbus-1/services/org.kde.LogoutPrompt.service").exists()
}

async fn prompt() -> Result<(), gtk::glib::Error> {
    let bus = gio::bus_get_future(gio::BusType::Session).await?;
    bus.call_future(Some(PROMPT), "/LogoutPrompt", PROMPT, "promptReboot", None, None, gio::DBusCallFlags::NONE, 10_000).await.map(drop)
}

/// Show Plasma's question. The person answers it.
pub fn ask(st: &Rc<Studio>) {
    let w = Rc::downgrade(st);
    st.spawn(async move {
        if let (Err(e), Some(st)) = (prompt().await, w.upgrade()) {
            st.toast(e.message());
        }
    });
}
