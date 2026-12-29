//! The screen of another PC of one's own, through RustDesk, without typing an address.
//!
//! `rustdesk --connect <address>` hands the address to the RustDesk that runs, over the session's bus.
//! When none runs, it opens an empty window and the address is lost. So: start it first, wait until it
//! is on the bus, then hand the address over. The address is only ever one of Tailscale's
//! ([`andalus_core::tailscale::is_address`]), made from numbers and not from text; no password is
//! passed on (RustDesk asks for it itself).
use gtk::{gio, glib, prelude::*};
use std::net::Ipv4Addr;
use std::time::Duration;

/// RustDesk's own name on the session's bus, while its window is there.
const NAME: &str = "org.rustdesk.rustdesk";
const PROGRAM: &str = "rustdesk";
/// It needs a second or two to start; after this the person pastes the address.
const PATIENCE: Duration = Duration::from_secs(12);
/// It is on the bus a moment before its window listens, and says yes to what it then loses.
const SETTLE: Duration = Duration::from_millis(1000);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Went {
    /// RustDesk has the address
    Over,
    /// its window opens (or not), and the address has to be pasted: say how
    ByHand,
    /// it is not installed, or this is no address for it
    Not,
}

pub fn here() -> bool {
    glib::find_program_in_path(PROGRAM).is_some()
}

async fn up(bus: &gio::DBusConnection) -> bool {
    let r = bus.call_future(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", Some(&(NAME,).to_variant()), None, gio::DBusCallFlags::NONE, 2000).await;
    r.ok().and_then(|r| r.get::<(bool,)>()).is_some_and(|r| r.0)
}

/// Start it and let it go its own way.
fn start(args: &[&str]) -> bool {
    let Ok(mut c) = std::process::Command::new(PROGRAM).args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() else { return false };
    std::thread::spawn(move || c.wait());
    true
}

/// Show the screen of the PC at `to`. The caller has copied the address already, and keeps its button
/// quiet until this is through.
pub async fn show(to: Ipv4Addr) -> Went {
    if !here() || !andalus_core::tailscale::is_address(to) {
        return Went::Not;
    }
    let Ok(bus) = gio::bus_get_future(gio::BusType::Session).await else {
        start(&[]);
        return Went::ByHand;
    };
    if !up(&bus).await {
        if !start(&[]) {
            return Went::ByHand;
        }
        let since = std::time::Instant::now();
        while !up(&bus).await {
            if since.elapsed() > PATIENCE {
                return Went::ByHand;
            }
            glib::timeout_future(Duration::from_millis(250)).await;
        }
        glib::timeout_future(SETTLE).await;
        // (closed again meanwhile: then a second window would open empty)
        if !up(&bus).await {
            return Went::ByHand;
        }
    }
    if start(&["--connect", &to.to_string()]) { Went::Over } else { Went::ByHand }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With a stand-in for RustDesk first in the PATH, on a bus of its own (pages7/network/fakes).
    #[test]
    #[ignore = "needs a stand-in for RustDesk on a private bus"]
    fn on_a_stand_in() {
        let bus = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
        assert!(std::env::var_os("FAKE_LOG").is_some() && !bus.is_empty() && !bus.contains("/run/user"), "never on the real bus");
        let to = std::env::var("ANDALUS_RD_TO").unwrap().parse().unwrap();
        glib::MainContext::default().block_on(async {
            let t = std::time::Instant::now();
            println!("SAID {:?} after {} s", show(to).await, t.elapsed().as_secs());
            glib::timeout_future(Duration::from_millis(400)).await;
        });
    }
}
