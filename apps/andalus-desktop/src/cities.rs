//! The cities of the world clock: (id, time zone, English, Arabic). The id stands in the page and
//! never changes; the zone's rules (summer time) are the computer's own tzdata.
use gtk::glib;

pub type City = (&'static str, &'static str, &'static str, &'static str);

pub const CITIES: &[City] = &[
    ("makkah", "Asia/Riyadh", "Makkah", "مكة المكرمة"),
    ("madinah", "Asia/Riyadh", "Madinah", "المدينة المنورة"),
    ("riyadh", "Asia/Riyadh", "Riyadh", "الرياض"),
    ("jerusalem", "Asia/Jerusalem", "Jerusalem", "القدس"),
    ("gaza", "Asia/Gaza", "Gaza", "غزة"),
    ("amman", "Asia/Amman", "Amman", "عمّان"),
    ("damascus", "Asia/Damascus", "Damascus", "دمشق"),
    ("beirut", "Asia/Beirut", "Beirut", "بيروت"),
    ("baghdad", "Asia/Baghdad", "Baghdad", "بغداد"),
    ("kuwait", "Asia/Kuwait", "Kuwait", "الكويت"),
    ("manama", "Asia/Bahrain", "Manama", "المنامة"),
    ("doha", "Asia/Qatar", "Doha", "الدوحة"),
    ("dubai", "Asia/Dubai", "Dubai", "دبي"),
    ("abu-dhabi", "Asia/Dubai", "Abu Dhabi", "أبوظبي"),
    ("muscat", "Asia/Muscat", "Muscat", "مسقط"),
    ("sanaa", "Asia/Aden", "Sanaa", "صنعاء"),
    ("cairo", "Africa/Cairo", "Cairo", "القاهرة"),
    ("khartoum", "Africa/Khartoum", "Khartoum", "الخرطوم"),
    ("tripoli", "Africa/Tripoli", "Tripoli", "طرابلس"),
    ("tunis", "Africa/Tunis", "Tunis", "تونس"),
    ("algiers", "Africa/Algiers", "Algiers", "الجزائر"),
    ("rabat", "Africa/Casablanca", "Rabat", "الرباط"),
    ("casablanca", "Africa/Casablanca", "Casablanca", "الدار البيضاء"),
    ("nouakchott", "Africa/Nouakchott", "Nouakchott", "نواكشوط"),
    ("mogadishu", "Africa/Mogadishu", "Mogadishu", "مقديشو"),
    ("djibouti", "Africa/Djibouti", "Djibouti", "جيبوتي"),
    ("istanbul", "Europe/Istanbul", "Istanbul", "إسطنبول"),
    ("tehran", "Asia/Tehran", "Tehran", "طهران"),
    ("kabul", "Asia/Kabul", "Kabul", "كابل"),
    ("karachi", "Asia/Karachi", "Karachi", "كراتشي"),
    ("delhi", "Asia/Kolkata", "Delhi", "دلهي"),
    ("dhaka", "Asia/Dhaka", "Dhaka", "دكا"),
    ("tashkent", "Asia/Tashkent", "Tashkent", "طشقند"),
    ("bangkok", "Asia/Bangkok", "Bangkok", "بانكوك"),
    ("jakarta", "Asia/Jakarta", "Jakarta", "جاكرتا"),
    ("kuala-lumpur", "Asia/Kuala_Lumpur", "Kuala Lumpur", "كوالالمبور"),
    ("singapore", "Asia/Singapore", "Singapore", "سنغافورة"),
    ("manila", "Asia/Manila", "Manila", "مانيلا"),
    ("hong-kong", "Asia/Hong_Kong", "Hong Kong", "هونغ كونغ"),
    ("beijing", "Asia/Shanghai", "Beijing", "بكين"),
    ("shanghai", "Asia/Shanghai", "Shanghai", "شنغهاي"),
    ("seoul", "Asia/Seoul", "Seoul", "سيول"),
    ("tokyo", "Asia/Tokyo", "Tokyo", "طوكيو"),
    ("sydney", "Australia/Sydney", "Sydney", "سيدني"),
    ("melbourne", "Australia/Melbourne", "Melbourne", "ملبورن"),
    ("auckland", "Pacific/Auckland", "Auckland", "أوكلاند"),
    ("london", "Europe/London", "London", "لندن"),
    ("dublin", "Europe/Dublin", "Dublin", "دبلن"),
    ("lisbon", "Europe/Lisbon", "Lisbon", "لشبونة"),
    ("cordoba", "Europe/Madrid", "Córdoba", "قرطبة"),
    ("granada", "Europe/Madrid", "Granada", "غرناطة"),
    ("madrid", "Europe/Madrid", "Madrid", "مدريد"),
    ("paris", "Europe/Paris", "Paris", "باريس"),
    ("brussels", "Europe/Brussels", "Brussels", "بروكسل"),
    ("amsterdam", "Europe/Amsterdam", "Amsterdam", "أمستردام"),
    ("berlin", "Europe/Berlin", "Berlin", "برلين"),
    ("zurich", "Europe/Zurich", "Zurich", "زيورخ"),
    ("rome", "Europe/Rome", "Rome", "روما"),
    ("vienna", "Europe/Vienna", "Vienna", "فيينا"),
    ("prague", "Europe/Prague", "Prague", "براغ"),
    ("warsaw", "Europe/Warsaw", "Warsaw", "وارسو"),
    ("copenhagen", "Europe/Copenhagen", "Copenhagen", "كوبنهاغن"),
    ("stockholm", "Europe/Stockholm", "Stockholm", "ستوكهولم"),
    ("oslo", "Europe/Oslo", "Oslo", "أوسلو"),
    ("helsinki", "Europe/Helsinki", "Helsinki", "هلسنكي"),
    ("sarajevo", "Europe/Sarajevo", "Sarajevo", "سراييفو"),
    ("athens", "Europe/Athens", "Athens", "أثينا"),
    ("kyiv", "Europe/Kyiv", "Kyiv", "كييف"),
    ("moscow", "Europe/Moscow", "Moscow", "موسكو"),
    ("lagos", "Africa/Lagos", "Lagos", "لاغوس"),
    ("nairobi", "Africa/Nairobi", "Nairobi", "نيروبي"),
    ("addis-ababa", "Africa/Addis_Ababa", "Addis Ababa", "أديس أبابا"),
    ("johannesburg", "Africa/Johannesburg", "Johannesburg", "جوهانسبرغ"),
    ("new-york", "America/New_York", "New York", "نيويورك"),
    ("washington", "America/New_York", "Washington", "واشنطن"),
    ("toronto", "America/Toronto", "Toronto", "تورنتو"),
    ("montreal", "America/Toronto", "Montréal", "مونتريال"),
    ("chicago", "America/Chicago", "Chicago", "شيكاغو"),
    ("denver", "America/Denver", "Denver", "دنفر"),
    ("los-angeles", "America/Los_Angeles", "Los Angeles", "لوس أنجلوس"),
    ("vancouver", "America/Vancouver", "Vancouver", "فانكوفر"),
    ("mexico-city", "America/Mexico_City", "Mexico City", "مكسيكو سيتي"),
    ("bogota", "America/Bogota", "Bogotá", "بوغوتا"),
    ("sao-paulo", "America/Sao_Paulo", "São Paulo", "ساو باولو"),
    ("buenos-aires", "America/Argentina/Buenos_Aires", "Buenos Aires", "بوينس آيرس"),
];

pub fn find(id: &str) -> Option<&'static City> {
    CITIES.iter().find(|c| c.0 == id)
}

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
