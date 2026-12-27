//! KDE's night light: when the screen turns warm, and how warm.
//!
//! From KWin 6.8.4 (`src/plugins/nightlight/`, `nightlightsettings.kcfg`) and knighttime 6.8.4
//! (`nighttimesettings.kcfg`, `src/daemon/kdarklightmanager.cpp`):
//! - `kwinrc [NightColor]`: `Active` (off), `Mode` (`DarkLight`, or `Constant`: all day),
//!   `NightTemperature` (4500 K; 1000 to 6500).
//! - `knighttimerc`: `[General] Source` (`Location`, or `Times`); `[Location] Automatic` (**on**: asks
//!   the location service, which asks the network), `Latitude`, `Longitude`; `[Times] SunsetStart`,
//!   `SunriseStart` (`HH:mm:ss`), `TransitionDuration` (1800 s). KDE's switch between its light and
//!   dark theme follows the same times.
//! - Both are watched through KConfig's own signal ([`crate::settings::notify`]).
//!
//! Andalus never makes KDE look the place up: with the sun's times it writes the city that was picked,
//! or the one of the computer's own time zone, and `Automatic=false`. Who has chosen "automatic" in
//! KDE keeps it until they pick a city.
use crate::apply::UserStep;
use crate::kdebus::{self, number, yes};
use crate::keyboard::kconfig;
use crate::settings::kread_opt;
use crate::Result;
use serde_json::{Map, Value};
use std::time::{Duration, Instant};

pub const GROUP: &str = "NightColor";
pub const TIMES: &str = "knighttimerc";
/// What KWin takes, warmest first.
pub const WARMTH: (u32, u32) = (1000, 6500);
pub const USUAL: u32 = 4500;
const DBUS: (&str, &str, &str) = ("org.kde.KWin", "/org/kde/KWin/NightLight", "org.kde.KWin.NightLight");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Off,
    /// from sunset to sunrise
    Sun,
    /// at the same times every day
    Times,
    /// day and night
    Always,
}

/// Where the sun sets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// nothing is chosen yet
    Unset,
    /// KDE finds it by itself
    Kde,
    At(f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Night {
    pub on: bool,
    pub always: bool,
    pub by_times: bool,
    pub place: Place,
    /// minutes after midnight at which it begins to turn warm, and to turn back
    pub evening: u32,
    pub morning: u32,
    pub warmth: u32,
    /// KDE switches its light and dark theme at the same times
    pub theme_follows: bool,
}

/// What KWin says of it now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Now {
    /// the graphics card can do it
    pub available: bool,
    pub on: bool,
    /// paused, by the person (KDE's panel) or by an app
    pub paused: bool,
    /// what the screen has now
    pub warmth: u32,
    /// by day: when it begins to turn warm; by night: when it begins to turn back (seconds since 1970)
    pub next: Option<i64>,
    pub day: bool,
}

/// "18:30:00" in minutes.
fn minutes(t: &str) -> Option<u32> {
    let mut p = t.trim().split(':').map(|x| x.parse::<u32>().ok());
    let (h, m) = (p.next()??, p.next()??);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn clock(m: u32) -> String {
    format!("{:02}:{:02}:00", m / 60 % 24, m % 60)
}

impl Night {
    pub fn read() -> Night {
        let night = |k: &str| kread_opt("kwinrc", GROUP, k);
        let yes = |v: Option<String>| v.map(|v| matches!(v.as_str(), "true" | "1" | "on" | "yes"));
        let at = |k: &str| kread_opt(TIMES, "Location", k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
        let (on, always) = (yes(night("Active")).unwrap_or(false), night("Mode").as_deref() == Some("Constant"));
        let by_times = kread_opt(TIMES, "General", "Source").as_deref() == Some("Times");
        let place = match (yes(kread_opt(TIMES, "Location", "Automatic")), at("Latitude"), at("Longitude")) {
            (Some(false), Some(a), Some(b)) => Place::At(a, b),
            (Some(false), ..) => Place::Unset,
            (Some(true), ..) => Place::Kde,
            // KDE's default is "automatic": so it is once the light follows the sun
            (None, ..) if on && !always && !by_times => Place::Kde,
            (None, ..) => Place::Unset,
        };
        let time = |k: &str, usual: u32| kread_opt(TIMES, "Times", k).and_then(|v| minutes(&v)).unwrap_or(usual);
        Night {
            on,
            always,
            by_times,
            place,
            evening: time("SunsetStart", 18 * 60),
            morning: time("SunriseStart", 6 * 60),
            warmth: night("NightTemperature").and_then(|v| v.parse().ok()).unwrap_or(USUAL).clamp(WARMTH.0, WARMTH.1),
            theme_follows: yes(kread_opt("kdeglobals", "KDE", "AutomaticLookAndFeel")).unwrap_or(false),
        }
    }

    pub fn when(&self) -> When {
        match (self.on, self.always, self.by_times) {
            (false, ..) => When::Off,
            (_, true, _) => When::Always,
            (_, _, true) => When::Times,
            _ => When::Sun,
        }
    }

    /// `home`: where the computer most likely is, for the sun when no place is chosen.
    pub fn choose(&mut self, w: When, home: (f64, f64)) {
        self.on = w != When::Off;
        if w != When::Off {
            self.always = w == When::Always;
        }
        if matches!(w, When::Sun | When::Times) {
            self.by_times = w == When::Times;
        }
        if w == When::Sun && self.place == Place::Unset {
            self.place = Place::At(home.0, home.1);
        }
    }

    /// The keys that turn `was` into this: the times first, so that the light comes on with them.
    pub fn steps(&self, was: &Night) -> Vec<UserStep> {
        let mut v = vec![];
        let mut set = |file: &str, group: &str, key: &str, value: String| v.push(kconfig(file, group, key, value));
        if self.place != was.place {
            match self.place {
                Place::At(a, b) => {
                    set(TIMES, "Location", "Latitude", format!("{a}"));
                    set(TIMES, "Location", "Longitude", format!("{b}"));
                    set(TIMES, "Location", "Automatic", "false".into());
                }
                Place::Kde => set(TIMES, "Location", "Automatic", "true".into()),
                Place::Unset => {}
            }
        }
        if self.evening != was.evening {
            set(TIMES, "Times", "SunsetStart", clock(self.evening));
        }
        if self.morning != was.morning {
            set(TIMES, "Times", "SunriseStart", clock(self.morning));
        }
        if self.by_times != was.by_times {
            set(TIMES, "General", "Source", if self.by_times { "Times" } else { "Location" }.into());
        }
        if self.warmth != was.warmth {
            set("kwinrc", GROUP, "NightTemperature", self.warmth.to_string());
        }
        if self.always != was.always {
            set("kwinrc", GROUP, "Mode", if self.always { "Constant" } else { "DarkLight" }.into());
        }
        if self.on != was.on {
            set("kwinrc", GROUP, "Active", self.on.to_string());
        }
        v
    }
}

/// When the sun rises and sets at a place, in minutes after midnight UTC (to a few minutes; for a
/// picture, KDE computes its own). None: it does not on that day. `day`: of the year.
pub fn sun(lat: f64, lon: f64, day: i32) -> Option<(f64, f64)> {
    // the usual short formulas for the sun's height and the equation of time (Spencer's series)
    let g = std::f64::consts::TAU / 365.0 * f64::from(day - 1);
    let decl = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin() - 0.006758 * (2.0 * g).cos() + 0.000907 * (2.0 * g).sin();
    let eq = 229.18 * (0.000075 + 0.001868 * g.cos() - 0.032077 * g.sin() - 0.014615 * (2.0 * g).cos() - 0.040849 * (2.0 * g).sin());
    let lat = lat.to_radians();
    let c = 90.833_f64.to_radians().cos() / (lat.cos() * decl.cos()) - lat.tan() * decl.tan();
    if !(-1.0..=1.0).contains(&c) {
        return None;
    }
    let half = c.acos().to_degrees() * 4.0;
    let noon = 720.0 - 4.0 * lon - eq;
    Some(((noon - half).rem_euclid(1440.0), (noon + half).rem_euclid(1440.0)))
}

/// None: no KWin to ask.
pub fn now() -> Option<Now> {
    let m = match kdebus::fake("night") {
        Some(f) => {
            let mut m = f?.as_object()?.clone();
            m.insert("enabled".into(), Night::read().on.into());
            m
        }
        None => kdebus::properties(DBUS.0, DBUS.1, DBUS.2)?,
    };
    Some(said(&m))
}

fn said(m: &Map<String, Value>) -> Now {
    Now {
        available: yes(m, "available"),
        on: yes(m, "enabled"),
        paused: yes(m, "inhibited"),
        warmth: number(m, "currentTemperature").unwrap_or(0.0) as u32,
        next: number(m, "scheduledTransitionDateTime").map(|t| t as i64).filter(|t| *t > 0),
        day: yes(m, "daylight"),
    }
}

/// Set `now` where it differs from `was`, and see that KWin took it; else everything is put back.
pub fn change(new: &Night, was: &Night) -> Result<Option<String>> {
    let steps = new.steps(was);
    if steps.is_empty() {
        return Ok(None);
    }
    let run = crate::keyboard::change_by("night-light", &steps)?;
    let end = Instant::now() + Duration::from_millis(2000);
    while let Some(n) = now().filter(|n| n.available) {
        if n.on == new.on {
            break;
        }
        if Instant::now() > end {
            crate::keyboard::undo(&run)?;
            return Err("KWin did not take it".into());
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    Ok(Some(run))
}

/// Show this warmth for a moment (KWin ends it by itself after 15 seconds). Nothing is saved.
pub fn preview(warmth: u32) -> bool {
    kdebus::fake("night").is_some() || kdebus::tell(DBUS.0, DBUS.1, DBUS.2, "preview", &["u", &warmth.clamp(WARMTH.0, WARMTH.1).to_string()])
}

pub fn stop_preview() {
    if kdebus::fake("night").is_none() {
        kdebus::tell(DBUS.0, DBUS.1, DBUS.2, "stopPreview", &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tweaks::Action;

    fn plain() -> Night {
        Night { on: false, always: false, by_times: false, place: Place::Unset, evening: 1080, morning: 360, warmth: 4500, theme_follows: false }
    }

    fn keys(v: &[UserStep]) -> Vec<String> {
        v.iter()
            .map(|s| match &s.action {
                Action::Kconfig { key, value, .. } => format!("{key}={value}"),
                _ => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn the_sun_never_asks_the_network() {
        let was = plain();
        let mut n = was.clone();
        n.choose(When::Sun, (24.71, 46.68));
        assert_eq!(keys(&n.steps(&was)), ["Latitude=24.71", "Longitude=46.68", "Automatic=false", "Active=true"]);
        // a place that is chosen stays, KDE's own way too
        for place in [Place::Kde, Place::At(1.0, 2.0)] {
            let was = Night { place, ..plain() };
            let mut n = was.clone();
            n.choose(When::Sun, (24.71, 46.68));
            assert_eq!(keys(&n.steps(&was)), ["Active=true"]);
        }
    }

    #[test]
    fn the_sun_over_riyadh_and_the_north() {
        // KWin 6.8.4 began to turn back at 06:31 there on 27 December 2026
        let (up, down) = sun(24.71, 46.68, 361).unwrap();
        let local = |m: f64| (m + 180.0).rem_euclid(1440.0);
        assert!((local(up) - 392.0).abs() < 8.0 && (local(down) - 1034.0).abs() < 8.0, "{} {}", local(up), local(down));
        assert_eq!(sun(78.2, 15.6, 361), None);
    }

    #[test]
    fn times_and_off() {
        let was = plain();
        let mut n = was.clone();
        n.choose(When::Times, (0.0, 0.0));
        n.evening = 19 * 60 + 5;
        assert_eq!(keys(&n.steps(&was)), ["SunsetStart=19:05:00", "Source=Times", "Active=true"]);
        let mut off = n.clone();
        off.choose(When::Off, (0.0, 0.0));
        assert_eq!((keys(&off.steps(&n)), off.when()), (vec!["Active=false".to_string()], When::Off));
        assert_eq!((minutes("06:00:00"), minutes("23:59"), minutes("24:00:00"), minutes("x")), (Some(360), Some(1439), None, None));
    }
}
