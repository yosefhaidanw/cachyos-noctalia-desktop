//! A power mode for each source of power, kept by KDE's power service: `PowerProfile` in the groups
//! `[AC][Performance]` and `[Battery][Performance]` of `powerdevilrc`; no key: the mode is left as it
//! is. Tried in a VM with powerdevil 6.8.4.
//!
//! That service sets the mode of the present source at every change of source, and also each time it
//! is told to read its file again (`refreshStatus`), whatever is running by then. So a change of
//! another setting (when the screen dims) would throw away a mode chosen by hand, and end the hold a
//! game has on it. [`read_again`] sees to both.
use crate::idle::{On, FILE};
use crate::kdebus;
use crate::settings::kread_groups;
use serde_json::Value;
use std::sync::Mutex;
use std::time::Duration;

const NAME: &str = "org.freedesktop.UPower.PowerProfiles";
const PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
pub(crate) const KEY: &str = "PowerProfile";
pub(crate) const PART: &str = "Performance";

/// What is set for a source; None: left as it is.
pub fn chosen(on: On) -> Option<String> {
    of_group(on.group())
}

fn of_group(g: &str) -> Option<String> {
    kread_groups(FILE, &[g.to_string(), PART.to_string()], KEY).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// The person's file, to be told when it changes.
pub fn file() -> std::path::PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map_or_else(|| crate::data::home().join(".config"), Into::into).join(FILE)
}

/// The modes the PC offers, by the service's names.
pub(crate) fn offered() -> Vec<String> {
    if let Some(f) = kdebus::fake("power") {
        return f.and_then(|f| serde_json::from_value(f.get("modes")?.clone()).ok()).unwrap_or_default();
    }
    kdebus::system_property(NAME, PATH, NAME, "Profiles").map(|v| names(&v)).unwrap_or_default()
}

fn names(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|p| p.get("Profile")?.get("data")?.as_str().map(str::to_string)).collect()
}

/// What [`read_again`] speaks to; made up in the tests.
trait Services {
    fn source(&self) -> On;
    fn chosen(&self, on: On) -> Option<String>;
    fn active(&self) -> Option<String>;
    fn held(&self) -> bool;
    fn set(&self, mode: &str);
    /// powerdevil reads its file and sets the mode of the present source, a moment later
    fn refresh(&self);
    fn wait(&self);
}

struct Real;

impl Services for Real {
    fn source(&self) -> On {
        let battery = kdebus::system_property("org.freedesktop.UPower", "/org/freedesktop/UPower", "org.freedesktop.UPower", "OnBattery").and_then(|v| v.as_bool());
        if battery == Some(true) { On::Battery } else { On::Mains }
    }

    fn chosen(&self, on: On) -> Option<String> {
        // (an almost empty battery has a group of its own)
        chosen(on).or_else(|| if on == On::Battery { of_group("LowBattery") } else { None })
    }

    fn active(&self) -> Option<String> {
        kdebus::system_property(NAME, PATH, NAME, "ActiveProfile").and_then(|v| v.as_str().map(str::to_string)).filter(|v| !v.is_empty())
    }

    fn held(&self) -> bool {
        kdebus::system_property(NAME, PATH, NAME, "ActiveProfileHolds").is_some_and(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    }

    fn set(&self, mode: &str) {
        let _ = crate::system::output_c("busctl", &["--system", "--auto-start=no", "--timeout=3", "set-property", NAME, PATH, NAME, "ActiveProfile", "s", mode], 5);
    }

    fn refresh(&self) {
        crate::idle::tell_to_read();
    }

    fn wait(&self) {
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// The mode that ran before one of ours was set, and ours: Undo brings the first back (KDE's service
/// leaves the mode alone when the key goes).
type Before = Option<(String, String)>;

/// `changed`: the mode for this source is what was changed; None: something else. False: a program
/// holds the mode, nothing was done.
fn refresh(s: &impl Services, changed: Option<On>, last: &mut Before) -> bool {
    let on = s.source();
    let (set, before) = (s.chosen(on), s.active());
    if set.is_some() && s.held() {
        return false;
    }
    let ours = changed == Some(on);
    s.refresh();
    let Some(before) = before else { return true };
    match set {
        Some(set) if ours => {
            if before != set {
                let first = last.take().filter(|l| l.1 == before).map_or(before, |l| l.0);
                *last = Some((first, set));
            }
        }
        None if ours => {
            if let Some((first, _)) = last.take().filter(|l| l.1 == before) {
                s.set(&first);
            }
        }
        // a mode chosen by hand stays: the service's own comes a moment later
        Some(set) if set != before => {
            for _ in 0..10 {
                s.wait();
                if s.active().is_some_and(|a| a == set) {
                    s.set(&before);
                    break;
                }
            }
        }
        _ => {}
    }
    true
}

static LAST: Mutex<Before> = Mutex::new(None);
/// What waits until the hold on the mode ends: the changes since. Some: somebody waits already.
static LATER: Mutex<Option<Vec<Option<On>>>> = Mutex::new(None);

/// KDE's power service reads its file again. While a game or another program holds the mode, that
/// waits until it lets go (or until the next login, if this program ends before).
pub(crate) fn read_again(changed: Option<On>) {
    let once = |c: Option<On>| refresh(&Real, c, &mut LAST.lock().unwrap_or_else(|e| e.into_inner()));
    if once(changed) {
        return;
    }
    let mut later = LATER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = later.as_mut() {
        if !l.contains(&changed) {
            l.push(changed);
        }
        return;
    }
    *later = Some(vec![changed]);
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(3));
        if Real.held() {
            continue;
        }
        // (the mode that is set may take a moment to come back)
        let all = LATER.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
        for c in all {
            once(c);
        }
        break;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A PC on its mains, with a service that sets the mode two looks after it was told.
    #[derive(Default)]
    struct Pc {
        ac: RefCell<Option<&'static str>>,
        active: RefCell<String>,
        held: Cell<bool>,
        soon: Cell<Option<u8>>,
        told: Cell<usize>,
    }

    impl Services for Pc {
        fn source(&self) -> On {
            On::Mains
        }
        fn chosen(&self, on: On) -> Option<String> {
            if on == On::Mains { self.ac.borrow().map(str::to_string) } else { Some("power-saver".into()) }
        }
        fn active(&self) -> Option<String> {
            Some(self.active.borrow().clone())
        }
        fn held(&self) -> bool {
            self.held.get()
        }
        fn set(&self, m: &str) {
            self.active.replace(m.into());
        }
        fn refresh(&self) {
            self.told.set(self.told.get() + 1);
            self.soon.set(Some(2));
        }
        fn wait(&self) {
            match self.soon.get() {
                Some(0) => {
                    self.soon.set(None);
                    if let Some(m) = *self.ac.borrow() {
                        self.active.replace(m.into());
                    }
                }
                n => self.soon.set(n.map(|n| n - 1)),
            }
        }
    }

    impl Pc {
        fn new(ac: Option<&'static str>, active: &str) -> Pc {
            Pc { ac: RefCell::new(ac), active: RefCell::new(active.into()), ..Pc::default() }
        }
        /// the change, and the time after it
        fn tell(&self, changed: Option<On>, last: &mut Before) -> String {
            refresh(self, changed, last);
            (0..5).for_each(|_| self.wait());
            self.active.borrow().clone()
        }
    }

    #[test]
    fn a_mode_chosen_by_hand_survives_other_settings() {
        let (pc, mut last) = (Pc::new(Some("balanced"), "performance"), None);
        assert_eq!(pc.tell(None, &mut last), "performance");
        assert_eq!(pc.tell(Some(On::Battery), &mut last), "performance", "the other source was meant");
        assert_eq!((pc.told.get(), &last), (2, &None));
    }

    #[test]
    fn the_mode_for_this_source_comes_at_once_and_undo_brings_the_old_one() {
        let (pc, mut last) = (Pc::new(None, "balanced"), None);
        pc.ac.replace(Some("performance"));
        assert_eq!(pc.tell(Some(On::Mains), &mut last), "performance");
        pc.ac.replace(Some("power-saver"));
        assert_eq!(pc.tell(Some(On::Mains), &mut last), "power-saver");
        pc.ac.replace(None);
        assert_eq!(pc.tell(Some(On::Mains), &mut last), "balanced", "what ran before the first");
        // one chosen by hand meanwhile is not touched
        pc.ac.replace(Some("performance"));
        pc.tell(Some(On::Mains), &mut last);
        pc.set("power-saver");
        pc.ac.replace(None);
        assert_eq!(pc.tell(Some(On::Mains), &mut last), "power-saver");
    }

    #[test]
    fn a_game_keeps_its_mode() {
        let (pc, mut last) = (Pc::new(Some("balanced"), "performance"), None);
        pc.held.set(true);
        assert!(!refresh(&pc, None, &mut last) && !refresh(&pc, Some(On::Mains), &mut last));
        assert_eq!(pc.told.get(), 0);
        // nothing is set for this source: the service leaves the mode alone
        pc.ac.replace(None);
        assert!(refresh(&pc, None, &mut last));
        assert_eq!(pc.told.get(), 1);
    }

    #[test]
    fn modes_as_the_service_lists_them() {
        let v = serde_json::json!([{"Driver": {"type": "s", "data": "x"}, "Profile": {"type": "s", "data": "power-saver"}}, {"Profile": {"type": "s", "data": "balanced"}}]);
        assert_eq!(names(&v), ["power-saver", "balanced"]);
        assert!(names(&Value::Null).is_empty());
    }
}
