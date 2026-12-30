//! Prayer times, worked out on this computer from where a city lies (`cities.rs`) and the height of the
//! sun; nothing is asked anywhere. The way is the one the calculation authorities publish: noon when the
//! sun crosses the city's meridian, sunrise and sunset at 0.833° under the horizon, Asr when a shadow is
//! as long as the thing (or twice, by the Hanafi school) beyond its shadow at noon, Fajr and Isha at the
//! angle under the horizon that the chosen authority names. The sun's place: the short formulas of the
//! Astronomical Almanac (good to a minute until 2050).
//!
//! In the far north and south the sun may not get so low: then Fajr and Isha are put at that part
//! of the night which the angle is of 60° ("angle based", as most tables do).
use crate::cities::{self, City};
use gtk::glib;

pub struct Method {
    pub id: &'static str,
    /// the sun under the horizon at Fajr
    fajr: f64,
    isha: Isha,
}

enum Isha {
    Angle(f64),
    /// minutes after sunset, and in Ramadan
    After(f64, f64),
}

pub const METHODS: &[Method] = &[
    Method { id: "makkah", fajr: 18.5, isha: Isha::After(90.0, 120.0) },
    Method { id: "mwl", fajr: 18.0, isha: Isha::Angle(17.0) },
    Method { id: "egypt", fajr: 19.5, isha: Isha::Angle(17.5) },
    Method { id: "karachi", fajr: 18.0, isha: Isha::Angle(18.0) },
    Method { id: "isna", fajr: 15.0, isha: Isha::Angle(15.0) },
    Method { id: "kuwait", fajr: 18.0, isha: Isha::Angle(17.5) },
    Method { id: "qatar", fajr: 18.0, isha: Isha::After(90.0, 90.0) },
];

pub const NAMES: [(&str, &str); 6] = [("Fajr", "الفجر"), ("Sunrise", "الشروق"), ("Dhuhr", "الظهر"), ("Asr", "العصر"), ("Maghrib", "المغرب"), ("Isha", "العشاء")];

/// The sun's declination (degrees) and the equation of time (hours) at a moment (days since J2000).
fn sun(d: f64) -> (f64, f64) {
    let g = (357.529 + 0.98560028 * d).to_radians();
    let q = 280.459 + 0.98564736 * d;
    let l = (q + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians();
    let e = (23.439 - 0.00000036 * d).to_radians();
    let ra = (e.cos() * l.sin()).atan2(l.cos()).to_degrees() / 15.0;
    let eq = (q / 15.0 - ra + 12.0).rem_euclid(24.0) - 12.0;
    ((e.sin() * l.sin()).asin().to_degrees(), eq)
}

/// Minutes after midnight on the city's clocks (`east`: their minutes ahead of UTC), in the order of
/// `NAMES`; None where the sun does not rise or set. `day`: counted from 1 January 1970.
pub fn times(lat: f64, lon: f64, day: i64, east: f64, m: &Method, hanafi: bool, ramadan: bool) -> [Option<f64>; 6] {
    let d0 = day as f64 - 10_957.5 - lon / 360.0;
    let noon = |t: f64| 12.0 - sun(d0 + t / 24.0).1;
    // when the sun is `low` degrees under the horizon, before or after noon, near the hour `t`
    let at = |low: f64, t: f64, before: bool| {
        let (decl, _) = sun(d0 + t / 24.0);
        let (a, b) = (decl.to_radians(), lat.to_radians());
        let c = (-low.to_radians().sin() - a.sin() * b.sin()) / (a.cos() * b.cos());
        let h = (-1.0..=1.0).contains(&c).then(|| c.acos().to_degrees() / 15.0)?;
        Some(noon(t) + if before { -h } else { h })
    };
    // (a second look from where the first one led)
    let near = |low: f64, t: f64, before: bool| at(low, t, before).and_then(|t| at(low, t, before));
    let (rise, set) = (near(0.833, 6.0, true), near(0.833, 18.0, false));
    let asr = |t: f64| {
        let (decl, _) = sun(d0 + t / 24.0);
        let shadow = if hanafi { 2.0 } else { 1.0 } + (lat - decl).abs().to_radians().tan();
        at(-(1.0 / shadow).atan().to_degrees(), t, false)
    };
    let night = rise.zip(set).map(|(r, s)| 24.0 - (s - r));
    // not further from the sun than the angle's part of the night
    let within = |t: Option<f64>, from: Option<f64>, angle: f64, before: bool| {
        let (from, most) = (from?, night? * angle / 60.0);
        let far = t.map(|t| if before { from - t } else { t - from }).filter(|f| *f <= most).unwrap_or(most);
        Some(if before { from - far } else { from + far })
    };
    let fajr = within(near(m.fajr, 5.0, true), rise, m.fajr, true);
    let isha = match m.isha {
        Isha::Angle(a) => within(near(a, 18.0, false), set, a, false),
        Isha::After(usual, fasting) => set.map(|s| s + if ramadan { fasting } else { usual } / 60.0),
    };
    // (Dhuhr: a minute after the crossing is what tables print when they round up; here it is the crossing)
    [fajr, rise, Some(noon(12.0)), asr(15.0).and_then(asr).filter(|_| set.is_some()), set, isha].map(|t| t.map(|t| (t - lon / 15.0) * 60.0 + east))
}

/// Today's in a city, as its clocks show them; `now`: any place's.
pub struct Today {
    /// whole minutes after its midnight
    pub at: [Option<i64>; 6],
    /// the next prayer (not sunrise), and the minutes until it
    pub next: Option<(usize, i64)>,
}

pub fn today(city: &City, now: &glib::DateTime, method: &str, hanafi: bool) -> Option<Today> {
    let here = cities::time_in(city, now)?;
    let m = METHODS.iter().find(|m| m.id == method).unwrap_or(&METHODS[0]);
    let of = |d: &glib::DateTime| {
        let day = crate::hijri::day_number(d);
        let ramadan = crate::hijri::of(day).is_some_and(|h| h.1 == 9);
        // (the clocks at noon: they are changed in the night)
        let east = glib::DateTime::new(&glib::TimeZone::new(Some(city.1)), d.year(), d.month(), d.day_of_month(), 12, 0, 0.0).map_or(0.0, |n| n.utc_offset().as_seconds() as f64 / 60.0);
        times(city.4, city.5, day, east, m, hanafi, ramadan).map(|t| t.map(|t| t.round() as i64))
    };
    let at = of(&here);
    let mut minute = i64::from(here.hour() * 60 + here.minute());
    // (after midnight, and the Isha of yesterday is still to come: a summer night in the north)
    if let Some(late) = here.add_days(-1).ok().and_then(|y| of(&y)[5]).map(|t| t - 1440).filter(|t| *t > minute) {
        return Some(Today { at, next: Some((5, late - minute)) });
    }
    let prayers = [0usize, 2, 3, 4, 5];
    let mut next = prayers.iter().filter_map(|k| Some((*k, at[*k]?))).find(|(_, t)| *t > minute);
    if next.is_none() {
        minute -= 1440;
        next = here.add_days(1).ok().and_then(|d| of(&d)[0]).map(|t| (0, t));
    }
    Some(Today { at, next: next.map(|(k, t)| (k, t - minute)) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against the times aladhan.com gives for the same place, day, method and rule for high latitudes
    /// (read on 30 December 2026).
    #[test]
    fn as_the_tables_have_them() {
        let t = |h: i64, m: i64| h * 60 + m;
        #[allow(clippy::type_complexity)]
        let known: &[(&str, (i32, i32, i32), f64, [(i64, i64); 6])] = &[
            ("makkah 21.42 39.83", (2026, 12, 31), 180.0, [(5, 37), (6, 58), (12, 24), (15, 28), (17, 49), (19, 19)]),
            ("egypt 30.04 31.24", (2027, 6, 30), 180.0, [(4, 11), (5, 57), (12, 59), (16, 35), (20, 0), (21, 33)]),
            ("mwl 51.51 -0.13", (2027, 3, 20), 0.0, [(4, 11), (6, 4), (12, 8), (15, 23), (18, 13), (20, 0)]),
            ("karachi 24.86 67.01", (2027, 8, 15), 300.0, [(4, 45), (6, 6), (12, 37), (16, 6), (19, 7), (20, 28)]),
            // (the sun does not get 18° low there in June)
            ("mwl 59.33 18.07", (2027, 6, 21), 120.0, [(1, 54), (3, 31), (12, 49), (17, 30), (22, 8), (23, 40)]),
            ("isna 40.71 -74.01", (2026, 11, 1), -300.0, [(5, 10), (6, 26), (11, 40), (14, 30), (16, 52), (18, 9)]),
        ];
        for (what, (y, m, d), east, want) in known {
            let w: Vec<&str> = what.split(' ').collect();
            let (lat, lon): (f64, f64) = (w[1].parse().unwrap(), w[2].parse().unwrap());
            let day = crate::hijri::day_number(&glib::DateTime::from_utc(*y, *m, *d, 0, 0, 0.0).unwrap());
            let got = times(lat, lon, day, *east, METHODS.iter().find(|m| m.id == w[0]).unwrap(), false, false);
            for k in 0..6 {
                let off = got[k].unwrap() - t(want[k].0, want[k].1) as f64;
                // (its Asr runs a day or two behind the sun's height near the equinoxes: on 20 March the sun
                // stands as high as it has to at 15:25 in London, not at 15:23)
                assert!(off.abs() <= if k == 3 { 2.5 } else { 1.5 }, "{what} {}: {off:.1} minutes off", NAMES[k].0);
            }
        }
    }

    #[test]
    fn the_next_one() {
        let c = cities::find("makkah").unwrap();
        let at = |h, m| today(c, &glib::DateTime::from_utc(2026, 12, 31, h - 3, m, 0.0).unwrap(), "makkah", false).unwrap();
        assert_eq!(at(10, 0).next.unwrap().0, 2);
        // sunrise is no prayer; after Isha it is tomorrow's Fajr
        assert_eq!(at(6, 0).next.unwrap().0, 2);
        let n = at(23, 0).next.unwrap();
        assert!(n.0 == 0 && (390..=400).contains(&n.1), "{n:?}");
        // Isha is later in Ramadan; Asr later by the Hanafi school; no day without a night
        let day = 20_000;
        let of = |lat: f64, hanafi, ramadan| times(lat, 39.8, day, 180.0, &METHODS[0], hanafi, ramadan);
        assert!((of(21.4, false, true)[5].unwrap() - of(21.4, false, false)[5].unwrap() - 30.0).abs() < 0.01);
        assert!(of(21.4, true, false)[3].unwrap() > of(21.4, false, false)[3].unwrap() + 30.0);
        assert_eq!(times(78.0, 15.0, 20_620, 120.0, &METHODS[1], false, false).iter().filter(|t| t.is_some()).count(), 1);
        for c in cities::CITIES {
            let t = today(c, &glib::DateTime::from_utc(2027, 6, 21, 12, 0, 0.0).unwrap(), "mwl", false).unwrap();
            let v: Vec<i64> = t.at.iter().flatten().copied().collect();
            assert!(v.windows(2).all(|w| w[0] < w[1]) && t.next.is_some(), "{} {v:?}", c.0);
        }
    }
}
