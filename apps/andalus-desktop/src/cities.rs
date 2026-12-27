//! The clocks of the world: the cities are the core's list, which the night light shares.
pub use andalus_core::cities::{find, City, CITIES};
use gtk::glib;

/// What the clock there shows now; None: the computer does not know the zone.
pub fn time_in(c: &City, now: &glib::DateTime) -> Option<glib::DateTime> {
    // (an unknown one becomes UTC, and says so)
    let z = glib::TimeZone::new(Some(c.1));
    (z.identifier() == c.1).then(|| now.to_timezone(&z).ok())?
}

/// How far it is from here: days (-1, 0, 1) and minutes.
pub fn apart(here: &glib::DateTime, there: &glib::DateTime) -> (i32, i64) {
    let day = |d: &glib::DateTime| (d.year(), d.day_of_year());
    let days = match day(there).cmp(&day(here)) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    };
    (days, (there.utc_offset().as_seconds() - here.utc_offset().as_seconds()) / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_zone_is_known() {
        let now = glib::DateTime::from_utc(2026, 12, 27, 22, 30, 0.0).unwrap();
        let mut ids: Vec<&str> = CITIES.iter().map(|c| c.0).collect();
        for c in CITIES {
            assert!(time_in(c, &now).is_some(), "{}", c.1);
            assert!(c.3.chars().any(|x| ('\u{600}'..='\u{6ff}').contains(&x)), "{}", c.0);
        }
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), CITIES.len());
    }

    #[test]
    fn days_and_hours_apart() {
        let at = |id: &str, m: i32| time_in(find(id).unwrap(), &glib::DateTime::from_utc(2026, m, 27, 22, 30, 0.0).unwrap()).unwrap();
        let hm = |d: &glib::DateTime| (d.hour(), d.minute());
        assert_eq!((hm(&at("makkah", 12)), hm(&at("london", 12)), hm(&at("london", 7)), hm(&at("delhi", 12))), ((1, 30), (22, 30), (23, 30), (4, 0)));
        assert_eq!(apart(&at("london", 12), &at("delhi", 12)), (1, 330));
        assert_eq!(apart(&at("makkah", 12), &at("new-york", 12)), (-1, -480));
        // over the turn of the year
        let ny = glib::DateTime::from_utc(2026, 12, 31, 22, 0, 0.0).unwrap();
        assert_eq!(apart(&time_in(find("london").unwrap(), &ny).unwrap(), &time_in(find("dubai").unwrap(), &ny).unwrap()), (1, 240));
    }
}
