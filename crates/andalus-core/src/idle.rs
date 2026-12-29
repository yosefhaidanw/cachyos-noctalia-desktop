//! What the computer does when nobody uses it: when the screen dims and turns off, when it sleeps, and
//! what the power button and a laptop's lid do. KDE's power service (powerdevil) keeps all of it.
//!
//! From powerdevil 6.8.4 (`PowerDevilProfileSettings.kcfg`, `daemon/powerdevilsettingsdefaults.cpp`,
//! `daemon/powerdevilenums.h`, `kcm/ui/ProfileConfig.qml`): the file `powerdevilrc` has the groups
//! `[AC]`, `[Battery]` and `[LowBattery]`, in each `[Display]` and `[SuspendAndShutdown]`. A computer
//! without a battery always uses `[AC]`. A key that is not there is KDE's default, which depends on the
//! computer ([`usual`]). After a change KDE's own page calls `refreshStatus`; so does this.
//!
//! Brightness, charge limits and the critical battery level are not touched.
use crate::apply::UserStep;
use crate::kdebus::{self, yes};
use crate::powermode;
use crate::settings::kread_groups;
use crate::tweaks::{Action, OneOrMany};
use crate::Result;
use serde_json::Value;

pub const FILE: &str = "powerdevilrc";
const SERVICE: &str = "org.kde.Solid.PowerManagement";
const PATH: &str = "/org/kde/Solid/PowerManagement";

/// What KDE offers for each (seconds), and "never" beside them (`ProfileConfig.qml`).
pub const DIM: [u32; 6] = [30, 60, 120, 300, 600, 900];
pub const OFF: [u32; 6] = [60, 120, 300, 600, 900, 1800];
pub const SLEEP: [u32; 6] = [60, 120, 300, 600, 900, 1800];

/// `PowerButtonAction` of powerdevilenums.h.
pub mod act {
    pub const NOTHING: u32 = 0;
    pub const SLEEP: u32 = 1;
    pub const HIBERNATE: u32 = 2;
    pub const SHUT_DOWN: u32 = 8;
    pub const ASK: u32 = 16;
    pub const LOCK: u32 = 32;
    pub const SCREEN_OFF: u32 = 64;
    pub const TOGGLE_SCREEN: u32 = 128;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum On {
    Mains,
    Battery,
}

impl On {
    pub(crate) fn group(self) -> &'static str {
        match self {
            On::Mains => "AC",
            On::Battery => "Battery",
        }
    }
}

/// A time after which something happens (seconds), and whether it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct After {
    pub on: bool,
    pub secs: i64,
}

impl After {
    /// None: never. (KDE's own page writes "never" as off and -1.)
    pub fn get(self) -> Option<u32> {
        (self.on && self.secs > 0).then_some(self.secs as u32)
    }

    pub fn set(&mut self, v: Option<u32>) {
        match v {
            Some(s) => *self = After { on: true, secs: i64::from(s) },
            None => self.on = false,
        }
    }
}

/// The settings for one source of power.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rest {
    pub dim: After,
    pub off: After,
    /// what it does after `sleep_secs`; [`act::NOTHING`]: it stays on
    pub idle: u32,
    pub sleep_secs: i64,
    pub button: u32,
    pub lid: u32,
    /// the lid does nothing while another screen is plugged in
    pub lid_rests: bool,
    /// the power mode that comes with this source; None: it stays as it is
    pub mode: Option<String>,
}

/// What this computer can do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Can {
    pub dim: bool,
    pub sleep: bool,
    pub hibernate: bool,
    pub lid: bool,
    pub battery: bool,
    /// a tablet, or a laptop folded into one: KDE has shorter times then
    pub tablet: bool,
    pub virt: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Power {
    pub can: Can,
    pub mains: Rest,
    /// only where there is a battery
    pub battery: Option<Rest>,
    /// the power modes this computer offers, by the service's names
    pub modes: Vec<String>,
}

/// KDE's defaults (`ProfileDefaults`).
pub fn usual(on: On, c: Can) -> Rest {
    let mains = on == On::Mains;
    let secs = |a: i64, b: i64| After { on: true, secs: if mains { a } else { b } };
    let sleeps = c.sleep && !c.virt;
    Rest {
        dim: if c.tablet { secs(300, 60) } else { secs(300, 120) },
        off: if c.tablet { secs(600, 120) } else { secs(600, 300) },
        idle: if sleeps { act::SLEEP } else { act::NOTHING },
        sleep_secs: match (mains, c.tablet) {
            (true, _) => 900,
            (_, false) => 600,
            _ => 300,
        },
        button: if c.tablet { act::TOGGLE_SCREEN } else { act::ASK },
        lid: if c.virt { act::NOTHING } else if c.sleep { act::SLEEP } else { act::SCREEN_OFF },
        lid_rests: true,
        mode: None,
    }
}

/// What can be chosen for each, in KDE's order; only what this computer can do.
pub fn choices(c: Can) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    let able = |v: &[u32]| v.iter().copied().filter(|a| (*a != act::SLEEP || c.sleep) && (*a != act::HIBERNATE || c.hibernate)).collect::<Vec<_>>();
    (
        able(&[act::NOTHING, act::SLEEP, act::HIBERNATE, act::SHUT_DOWN]),
        able(&[act::ASK, act::SLEEP, act::HIBERNATE, act::SHUT_DOWN, act::LOCK, act::SCREEN_OFF, act::NOTHING]),
        able(&[act::SLEEP, act::HIBERNATE, act::SHUT_DOWN, act::LOCK, act::SCREEN_OFF, act::NOTHING]),
    )
}

fn groups(on: On, part: &str) -> Vec<String> {
    vec![on.group().into(), part.into()]
}

const SCREEN: &str = "Display";
const SUSPEND: &str = "SuspendAndShutdown";

fn rest(on: On, c: Can) -> Rest {
    let u = usual(on, c);
    let key = |part: &str, k: &str| kread_groups(FILE, &groups(on, part), k).map(|v| v.trim().to_string());
    let flag = |part: &str, k: &str, d: bool| key(part, k).map_or(d, |v| matches!(v.as_str(), "true" | "1" | "on" | "yes"));
    let int = |part: &str, k: &str, d: i64| key(part, k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let action = |k: &str, d: u32| u32::try_from(int(SUSPEND, k, i64::from(d))).unwrap_or(d);
    Rest {
        dim: After { on: flag(SCREEN, "DimDisplayWhenIdle", u.dim.on), secs: int(SCREEN, "DimDisplayIdleTimeoutSec", u.dim.secs) },
        off: After { on: flag(SCREEN, "TurnOffDisplayWhenIdle", u.off.on), secs: int(SCREEN, "TurnOffDisplayIdleTimeoutSec", u.off.secs) },
        idle: action("AutoSuspendAction", u.idle),
        sleep_secs: int(SUSPEND, "AutoSuspendIdleTimeoutSec", u.sleep_secs),
        button: action("PowerButtonAction", u.button),
        lid: action("LidAction", u.lid),
        lid_rests: flag(SUSPEND, "InhibitLidActionWhenExternalMonitorPresent", u.lid_rests),
        mode: powermode::chosen(on),
    }
}

impl Power {
    /// None: KDE's power service does not run.
    pub fn read() -> Option<Power> {
        let can = can()?;
        Some(Power { can, mains: rest(On::Mains, can), battery: can.battery.then(|| rest(On::Battery, can)), modes: if can.battery { powermode::offered() } else { vec![] } })
    }

    pub fn of(&self, on: On) -> &Rest {
        match on {
            On::Battery => self.battery.as_ref().unwrap_or(&self.mains),
            On::Mains => &self.mains,
        }
    }

    pub fn of_mut(&mut self, on: On) -> &mut Rest {
        match (on, &mut self.battery) {
            (On::Battery, Some(b)) => b,
            _ => &mut self.mains,
        }
    }

    pub fn steps(&self, was: &Power) -> Vec<UserStep> {
        let mut v = vec![];
        for on in [On::Mains, On::Battery] {
            if on == On::Battery && self.battery.is_none() {
                continue;
            }
            let (n, w) = (self.of(on), was.of(on));
            let mut set = |part: &str, key: &str, value: String| {
                v.push(UserStep { tweak: "keyboard".into(), action: Action::Kconfig { file: FILE.into(), group: OneOrMany::Many(groups(on, part)), key: key.into(), value }, notify: vec![] });
            };
            for (now, before, flag, secs) in [(n.dim, w.dim, "DimDisplayWhenIdle", "DimDisplayIdleTimeoutSec"), (n.off, w.off, "TurnOffDisplayWhenIdle", "TurnOffDisplayIdleTimeoutSec")] {
                if now.secs != before.secs {
                    set(SCREEN, secs, now.secs.to_string());
                }
                if now.on != before.on {
                    set(SCREEN, flag, now.on.to_string());
                }
            }
            if n.sleep_secs != w.sleep_secs {
                set(SUSPEND, "AutoSuspendIdleTimeoutSec", n.sleep_secs.to_string());
            }
            for (now, before, key) in [(n.idle, w.idle, "AutoSuspendAction"), (n.button, w.button, "PowerButtonAction"), (n.lid, w.lid, "LidAction")] {
                if now != before {
                    set(SUSPEND, key, now.to_string());
                }
            }
            if n.lid_rests != w.lid_rests {
                set(SUSPEND, "InhibitLidActionWhenExternalMonitorPresent", n.lid_rests.to_string());
            }
            if n.mode != w.mode {
                let (file, group, key) = (FILE.to_string(), OneOrMany::Many(groups(on, powermode::PART)), powermode::KEY.to_string());
                let action = match &n.mode {
                    Some(m) => Action::Kconfig { file, group, key, value: m.clone() },
                    None => Action::KconfigUnset { file, group, key },
                };
                v.push(UserStep { tweak: "keyboard".into(), action, notify: vec![] });
            }
        }
        v
    }
}

fn can() -> Option<Can> {
    if let Some(f) = kdebus::fake("power") {
        let f = f?;
        let m = f.as_object()?;
        return Some(Can { dim: yes(m, "dim"), sleep: yes(m, "sleep"), hibernate: yes(m, "hibernate"), lid: yes(m, "lid"), battery: yes(m, "battery"), tablet: yes(m, "tablet"), virt: yes(m, "virt") });
    }
    let is = |v: Option<Value>| v.and_then(|v| v.as_bool());
    let freedesktop = |method: &str| is(kdebus::call("org.freedesktop.PowerManagement", "/org/freedesktop/PowerManagement", "org.freedesktop.PowerManagement", method, &[])).unwrap_or(false);
    // (the first question tells whether the service is there at all)
    let lid = is(kdebus::call(SERVICE, PATH, SERVICE, "isLidPresent", &[]))?;
    Some(Can {
        lid,
        dim: is(kdebus::call(SERVICE, PATH, SERVICE, "isActionSupported", &["s", "DimDisplay"])).unwrap_or(false),
        sleep: freedesktop("CanSuspend"),
        hibernate: freedesktop("CanHibernate"),
        battery: !crate::shape::batteries(&crate::live::root()).is_empty(),
        tablet: kdebus::properties("org.kde.KWin", "/org/kde/KWin", "org.kde.KWin.TabletModeManager").is_some_and(|m| yes(&m, "tabletMode")),
        // `PowerManagement::isVirtualMachine`
        virt: kdebus::system_property("org.freedesktop.systemd1", "/org/freedesktop/systemd1", "org.freedesktop.systemd1.Manager", "Virtualization").and_then(|v| v.as_str().map(|s| !s.is_empty())).unwrap_or(false),
    })
}

/// A program that keeps the computer awake now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Awake {
    /// as it named itself: "brave", "/usr/bin/x", "org.mozilla.firefox"
    pub who: String,
    /// the screen stays on as well; else only the sleep waits
    pub screen: bool,
}

/// Who asked KDE's power service to wait, each program once.
pub fn awake() -> Vec<Awake> {
    let v = match kdebus::fake("power") {
        Some(f) => f.and_then(|f| f.get("awake").cloned()),
        None => kdebus::properties("org.kde.Solid.PowerManagement.PolicyAgent", "/org/kde/Solid/PowerManagement/PolicyAgent", "org.kde.Solid.PowerManagement.PolicyAgent").and_then(|m| m.get("ActiveInhibitions").cloned()),
    };
    v.as_ref().map(awake_of).unwrap_or_default()
}

/// `a(ssssu)`: what waits ("sleep", "idle", with ":" between several), who, why, how, flags.
fn awake_of(v: &Value) -> Vec<Awake> {
    let mut out: Vec<Awake> = vec![];
    for i in v.as_array().into_iter().flatten() {
        let at = |n: usize| i.get(n).and_then(Value::as_str).unwrap_or_default();
        let (what, who) = (at(0), at(1));
        let (screen, sleep) = (what.split(':').any(|w| w == "idle"), what.split(':').any(|w| w == "sleep"));
        if who.is_empty() || !(screen || sleep) {
            continue;
        }
        match out.iter_mut().find(|a| a.who == who) {
            Some(a) => a.screen |= screen,
            None => out.push(Awake { who: who.into(), screen }),
        }
    }
    out
}

/// The running service reads its file again. `mode`: the power mode for this source was changed.
pub(crate) fn read_again(mode: Option<On>) {
    if kdebus::fake("power").is_none() {
        powermode::read_again(mode);
    }
}

pub(crate) fn tell_to_read() {
    kdebus::tell(SERVICE, PATH, SERVICE, "refreshStatus", &[]);
}

/// Set `now` where it differs from `was`.
pub fn change(now: &Power, was: &Power) -> Result<Option<String>> {
    let steps = now.steps(was);
    if steps.is_empty() { Ok(None) } else { crate::keyboard::change_by("power", &steps).map(Some) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: Can = Can { dim: true, sleep: true, hibernate: false, lid: true, battery: true, tablet: false, virt: false };

    fn keys(v: &[UserStep]) -> Vec<String> {
        v.iter()
            .map(|s| match &s.action {
                Action::Kconfig { group, key, value, .. } => format!("{}/{key}={value}", group.list().join("/")),
                Action::KconfigUnset { group, key, .. } => format!("{}/{key} gone", group.list().join("/")),
                _ => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn as_kde_begins() {
        let (m, b) = (usual(On::Mains, LAPTOP), usual(On::Battery, LAPTOP));
        assert_eq!((m.dim.get(), m.off.get(), m.idle, m.sleep_secs, m.button, m.lid), (Some(300), Some(600), 1, 900, 16, 1));
        assert_eq!((b.dim.get(), b.off.get(), b.idle, b.sleep_secs), (Some(120), Some(300), 1, 600));
        let vm = usual(On::Mains, Can { virt: true, ..LAPTOP });
        assert_eq!((vm.idle, vm.lid), (0, 0));
        assert_eq!(usual(On::Mains, Can { sleep: false, ..LAPTOP }).lid, 64);
    }

    #[test]
    fn never_and_back() {
        let was = Power { can: LAPTOP, mains: usual(On::Mains, LAPTOP), battery: Some(usual(On::Battery, LAPTOP)), modes: vec![] };
        let mut n = was.clone();
        n.of_mut(On::Battery).off.set(None);
        n.of_mut(On::Mains).lid = act::NOTHING;
        assert_eq!(keys(&n.steps(&was)), ["AC/SuspendAndShutdown/LidAction=0", "Battery/Display/TurnOffDisplayWhenIdle=false"]);
        // "never" as KDE writes it
        let mut kde = was.clone();
        kde.mains.dim = After { on: false, secs: -1 };
        assert_eq!(kde.mains.dim.get(), None);
        let mut n = kde.clone();
        n.mains.dim.set(Some(300));
        assert_eq!(keys(&n.steps(&kde)), ["AC/Display/DimDisplayIdleTimeoutSec=300", "AC/Display/DimDisplayWhenIdle=true"]);
    }

    #[test]
    fn a_mode_for_each_source() {
        let was = Power { can: LAPTOP, mains: usual(On::Mains, LAPTOP), battery: Some(usual(On::Battery, LAPTOP)), modes: vec![] };
        let mut n = was.clone();
        n.of_mut(On::Battery).mode = Some("power-saver".into());
        assert_eq!(keys(&n.steps(&was)), ["Battery/Performance/PowerProfile=power-saver"]);
        assert_eq!(keys(&was.steps(&n)), ["Battery/Performance/PowerProfile gone"]);
    }

    #[test]
    fn who_keeps_it_awake() {
        let v = serde_json::json!([["sleep", "brave", "Playing audio", "block", 3], ["idle", "brave", "Playing video", "block", 3], ["handle-lid-switch", "x", "", "block", 0], ["sleep", "/usr/bin/y", "", "block", 0]]);
        assert_eq!(awake_of(&v), [Awake { who: "brave".into(), screen: true }, Awake { who: "/usr/bin/y".into(), screen: false }]);
        assert_eq!(awake_of(&Value::Null), []);
    }

    #[test]
    fn only_what_it_can_do_is_offered() {
        assert!(!choices(LAPTOP).0.contains(&act::HIBERNATE) && choices(LAPTOP).0.contains(&act::SLEEP));
        assert_eq!(choices(Can::default()).0, [act::NOTHING, act::SHUT_DOWN]);
    }
}
