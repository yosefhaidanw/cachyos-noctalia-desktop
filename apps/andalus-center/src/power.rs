//! The PC's own power modes (power-profiles-daemon, or tuned's stand-in for it): quiet, balanced,
//! performance. The desktop's battery menu sets the same thing. Only the modes the service offers
//! are shown; when it does not run, none are, and it is never started or replaced from here.
use crate::i18n::tr;
use crate::studio::Studio;
use adw::prelude::*;
use andalus_core::idle::On;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const NAME: &str = "org.freedesktop.UPower.PowerProfiles";
const PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
/// Whether the PC runs on its battery is told by another service.
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";

/// The service's names, from quiet to fast.
pub(crate) const MODES: [(&str, &str); 3] = [("power-saver", "mode.quiet"), ("balanced", "mode.balanced"), ("performance", "mode.fast")];

/// Who keeps the mode where it is for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// a game: through GameMode, or our own "full power while a game runs"
    Game,
    /// another app (a video call, a system update)
    App,
}

/// Why the PC runs slower than the mode allows, in the service's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Lap,
    Hot,
    Other,
}

fn limit_of(why: &str) -> Option<Limit> {
    match why {
        "" => None,
        "lap-detected" => Some(Limit::Lap),
        "high-operating-temperature" => Some(Limit::Hot),
        _ => Some(Limit::Other),
    }
}

/// `who`: the names the holders gave themselves.
fn hold_of(who: &[String]) -> Option<Hold> {
    let game = |w: &String| ["gamemode", "game", "steam"].iter().any(|g| w.to_lowercase().contains(g));
    (!who.is_empty()).then(|| if who.iter().any(game) { Hold::Game } else { Hold::App })
}

/// Told about every change; false = what it shows is gone, forget it.
type Changed = Box<dyn Fn(&Power) -> bool>;

/// What the service says now; one for the whole window.
pub struct Power {
    proxy: RefCell<Option<gio::DBusProxy>>,
    offered: RefCell<Vec<&'static str>>,
    active: RefCell<String>,
    held: Cell<Option<Hold>>,
    limited: Cell<Option<Limit>>,
    battery: Cell<bool>,
    source: RefCell<Option<gio::DBusProxy>>,
    /// what KDE sets with each source of power: plugged in, on battery
    with: RefCell<[Option<String>; 2]>,
    file: RefCell<Option<gio::FileMonitor>>,
    fake: bool,
    watchers: RefCell<Vec<Changed>>,
}

impl Power {
    pub fn new() -> Rc<Power> {
        // screenshots: ANDALUS_CENTER_POWER=<mode> stands in for the service
        // (<mode>:game or <mode>:app: held by one; <mode>:lap-detected: the PC limits itself;
        // <mode>:battery: it runs on its battery)
        let fake = std::env::var("ANDALUS_CENTER_POWER").ok().filter(|v| !v.is_empty());
        let limited = fake.as_deref().and_then(|f| f.split_once(':')).map_or("", |x| x.1);
        let limited = if matches!(limited, "lap-detected" | "high-operating-temperature") { limit_of(limited) } else { None };
        let battery = fake.as_deref().is_some_and(|f| f.ends_with(":battery"));
        let (fake, held) = match fake.as_deref().and_then(|f| f.split_once(':')) {
            Some((m, w)) if limited.is_some() || w == "battery" => (Some(m.to_string()), None),
            Some((m, who)) => (Some(m.to_string()), hold_of(&[who.to_string()])),
            None => (fake, None),
        };
        let p = Rc::new(Power {
            proxy: RefCell::new(None),
            offered: RefCell::new(if fake.is_some() { MODES.iter().map(|m| m.0).collect() } else { vec![] }),
            active: RefCell::new(fake.clone().unwrap_or_default()),
            held: Cell::new(held),
            limited: Cell::new(limited),
            battery: Cell::new(battery),
            source: RefCell::new(None),
            with: RefCell::default(),
            file: RefCell::new(None),
            fake: fake.is_some(),
            watchers: RefCell::new(vec![]),
        });
        // (a desktop PC never changes its source, whatever an old file says)
        if !andalus_core::shape::batteries(&andalus_core::live::root()).is_empty() {
            p.read_file();
            let file = gio::File::for_path(andalus_core::powermode::file());
            if let Ok(m) = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) {
                let w = Rc::downgrade(&p);
                m.connect_changed(move |_, _, _, _| {
                    if let Some(p) = w.upgrade() {
                        p.read_file();
                    }
                });
                p.file.replace(Some(m));
            }
        }
        if !p.fake {
            let w = Rc::downgrade(&p);
            glib::spawn_future_local(async move {
                // the "do not start it" flag: a service somebody switched off stays off
                let r = gio::DBusProxy::for_bus_future(gio::BusType::System, gio::DBusProxyFlags::DO_NOT_AUTO_START, None, NAME, PATH, NAME).await;
                if let (Some(p), Ok(proxy)) = (w.upgrade(), r) {
                    for signal in ["g-properties-changed", "notify::g-name-owner"] {
                        let w = Rc::downgrade(&p);
                        proxy.connect_local(signal, false, move |_| {
                            if let Some(p) = w.upgrade() {
                                p.read();
                            }
                            None
                        });
                    }
                    p.proxy.replace(Some(proxy));
                    p.read();
                }
            });
            let w = Rc::downgrade(&p);
            glib::spawn_future_local(async move {
                let r = gio::DBusProxy::for_bus_future(gio::BusType::System, gio::DBusProxyFlags::DO_NOT_AUTO_START, None, UPOWER, UPOWER_PATH, UPOWER).await;
                let (Some(p), Ok(proxy)) = (w.upgrade(), r) else { return };
                let on = |x: &gio::DBusProxy| x.cached_property("OnBattery").and_then(|v| v.get::<bool>()).unwrap_or(false);
                p.battery.set(on(&proxy));
                let w = Rc::downgrade(&p);
                proxy.connect_local("g-properties-changed", false, move |v| {
                    let (p, x) = (w.upgrade()?, v[0].get::<gio::DBusProxy>().ok()?);
                    if p.battery.replace(on(&x)) != p.battery.get() {
                        p.tell();
                    }
                    None
                });
                p.source.replace(Some(proxy));
                p.tell();
            });
        }
        p
    }

    fn read_file(&self) {
        let now = [On::Mains, On::Battery].map(andalus_core::powermode::chosen);
        if self.with.replace(now.clone()) != now {
            self.tell();
        }
    }

    fn read(&self) {
        {
            let proxy = self.proxy.borrow();
            let Some(p) = proxy.as_ref() else { return };
            let alive = p.g_name_owner().is_some();
            let listed: Vec<String> = p
                .cached_property("Profiles")
                .map(|v| v.iter().filter_map(|d| glib::VariantDict::new(Some(&d)).lookup::<String>("Profile").ok().flatten()).collect())
                .unwrap_or_default();
            self.offered.replace(if alive { MODES.iter().map(|m| m.0).filter(|m| listed.iter().any(|l| l == m)).collect() } else { vec![] });
            self.active.replace(p.cached_property("ActiveProfile").and_then(|v| v.get::<String>()).unwrap_or_default());
            let who = p.cached_property("ActiveProfileHolds").map_or_else(Vec::new, |v| v.iter().map(|h| glib::VariantDict::new(Some(&h)).lookup::<String>("ApplicationId").ok().flatten().unwrap_or_default()).collect::<Vec<_>>());
            self.held.set(hold_of(&who));
            self.limited.set(p.cached_property("PerformanceDegraded").and_then(|v| v.get::<String>()).and_then(|w| limit_of(&w)).filter(|_| alive));
        }
        self.tell();
    }

    fn tell(&self) {
        let mut v = self.watchers.take();
        v.retain(|f| f(self));
        // (one of them may have added another meanwhile)
        v.append(&mut self.watchers.borrow_mut());
        self.watchers.replace(v);
    }

    /// Call `f` now and after every change, as long as it returns true. It must hold its widgets
    /// weakly.
    pub fn watch(&self, f: impl Fn(&Power) -> bool + 'static) {
        self.watchers.borrow_mut().push(Box::new(f));
        self.tell();
    }

    pub fn active(&self) -> String {
        self.active.borrow().clone()
    }

    /// The mode in words; empty while there is nothing to choose from.
    pub fn name(&self) -> &'static str {
        let active = self.active.borrow();
        MODES.iter().find(|m| m.0 == active.as_str() && self.offered.borrow().len() > 1).map_or("", |m| tr(m.1))
    }

    /// Somebody holds the mode; choosing one ends that.
    pub fn hold(&self) -> Option<Hold> {
        self.held.get()
    }

    /// The PC limits itself now, whatever the mode is.
    pub fn limited(&self) -> Option<Limit> {
        self.limited.get()
    }

    /// It runs on its battery now.
    pub fn on_battery(&self) -> bool {
        self.battery.get()
    }

    /// The mode that KDE sets when the source of power changes, where it is another than now.
    pub fn next(&self) -> Option<String> {
        let other = self.with.borrow()[usize::from(!self.on_battery())].clone()?;
        (other != self.active() && self.offers(&other)).then_some(other)
    }

    /// Something holds the mode, and KDE would set its own when it reads its settings again: that waits.
    pub fn waits(&self) -> bool {
        self.held.get().is_some() && self.with.borrow()[usize::from(self.on_battery())].is_some()
    }

    pub fn offers(&self, mode: &str) -> bool {
        self.offered.borrow().contains(&mode)
    }

    /// Ask for a mode; what the service then reports is what the window shows.
    pub fn set(self: &Rc<Self>, st: &Rc<Studio>, mode: &'static str) {
        if self.fake {
            self.active.replace(mode.to_string());
            self.held.set(None);
            self.tell();
            return;
        }
        let Some(p) = self.proxy.borrow().clone() else { return };
        if !self.offers(mode) || *self.active.borrow() == mode {
            return;
        }
        let (st, me) = (st.clone(), self.clone());
        glib::spawn_future_local(async move {
            // (interface, property, the value in a variant)
            let args = glib::Variant::tuple_from_iter([NAME.to_variant(), "ActiveProfile".to_variant(), glib::Variant::from_variant(&mode.to_variant())]);
            if let Err(e) = p.call_future("org.freedesktop.DBus.Properties.Set", Some(&args), gio::DBusCallFlags::NO_AUTO_START, 5000).await {
                eprintln!("andalus-center: power mode: {e}");
                st.toast(tr("mode.failed"));
                me.tell();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_is_told_from_other_apps() {
        let of = |w: &[&str]| hold_of(&w.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&[]), None);
        assert_eq!(of(&["com.feralinteractive.GameMode"]), Some(Hold::Game));
        assert_eq!(of(&["org.example.Calls"]), Some(Hold::App));
        assert_eq!(of(&["org.example.Calls", "gamemoded"]), Some(Hold::Game));
        assert_eq!(of(&[""]), Some(Hold::App), "somebody without a name");
    }
}
