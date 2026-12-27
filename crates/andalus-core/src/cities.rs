//! Cities with their time zone and where they lie: the world clock of the desktop and the night
//! light choose from the same list. Nothing is looked up anywhere.

/// (id, time zone, English, Arabic, latitude, longitude). The id stands in saved pages and never
/// changes; the zone's rules (summer time) are the computer's own tzdata.
pub type City = (&'static str, &'static str, &'static str, &'static str, f64, f64);

pub const CITIES: &[City] = &[
    ("makkah", "Asia/Riyadh", "Makkah", "مكة المكرمة", 21.42, 39.83),
    ("madinah", "Asia/Riyadh", "Madinah", "المدينة المنورة", 24.47, 39.61),
    ("riyadh", "Asia/Riyadh", "Riyadh", "الرياض", 24.71, 46.68),
    ("jerusalem", "Asia/Jerusalem", "Jerusalem", "القدس", 31.78, 35.23),
    ("gaza", "Asia/Gaza", "Gaza", "غزة", 31.50, 34.47),
    ("amman", "Asia/Amman", "Amman", "عمّان", 31.95, 35.93),
    ("damascus", "Asia/Damascus", "Damascus", "دمشق", 33.51, 36.29),
    ("beirut", "Asia/Beirut", "Beirut", "بيروت", 33.89, 35.50),
    ("baghdad", "Asia/Baghdad", "Baghdad", "بغداد", 33.31, 44.37),
    ("kuwait", "Asia/Kuwait", "Kuwait", "الكويت", 29.38, 47.99),
    ("manama", "Asia/Bahrain", "Manama", "المنامة", 26.23, 50.59),
    ("doha", "Asia/Qatar", "Doha", "الدوحة", 25.29, 51.53),
    ("dubai", "Asia/Dubai", "Dubai", "دبي", 25.20, 55.27),
    ("abu-dhabi", "Asia/Dubai", "Abu Dhabi", "أبوظبي", 24.45, 54.38),
    ("muscat", "Asia/Muscat", "Muscat", "مسقط", 23.59, 58.41),
    ("sanaa", "Asia/Aden", "Sanaa", "صنعاء", 15.37, 44.19),
    ("cairo", "Africa/Cairo", "Cairo", "القاهرة", 30.04, 31.24),
    ("khartoum", "Africa/Khartoum", "Khartoum", "الخرطوم", 15.50, 32.56),
    ("tripoli", "Africa/Tripoli", "Tripoli", "طرابلس", 32.89, 13.19),
    ("tunis", "Africa/Tunis", "Tunis", "تونس", 36.81, 10.18),
    ("algiers", "Africa/Algiers", "Algiers", "الجزائر", 36.75, 3.06),
    ("rabat", "Africa/Casablanca", "Rabat", "الرباط", 34.02, -6.84),
    ("casablanca", "Africa/Casablanca", "Casablanca", "الدار البيضاء", 33.57, -7.59),
    ("nouakchott", "Africa/Nouakchott", "Nouakchott", "نواكشوط", 18.08, -15.98),
    ("mogadishu", "Africa/Mogadishu", "Mogadishu", "مقديشو", 2.05, 45.32),
    ("djibouti", "Africa/Djibouti", "Djibouti", "جيبوتي", 11.59, 43.15),
    ("istanbul", "Europe/Istanbul", "Istanbul", "إسطنبول", 41.01, 28.98),
    ("tehran", "Asia/Tehran", "Tehran", "طهران", 35.69, 51.39),
    ("kabul", "Asia/Kabul", "Kabul", "كابل", 34.56, 69.21),
    ("karachi", "Asia/Karachi", "Karachi", "كراتشي", 24.86, 67.01),
    ("delhi", "Asia/Kolkata", "Delhi", "دلهي", 28.61, 77.21),
    ("dhaka", "Asia/Dhaka", "Dhaka", "دكا", 23.81, 90.41),
    ("tashkent", "Asia/Tashkent", "Tashkent", "طشقند", 41.30, 69.24),
    ("bangkok", "Asia/Bangkok", "Bangkok", "بانكوك", 13.76, 100.50),
    ("jakarta", "Asia/Jakarta", "Jakarta", "جاكرتا", -6.21, 106.85),
    ("kuala-lumpur", "Asia/Kuala_Lumpur", "Kuala Lumpur", "كوالالمبور", 3.15, 101.69),
    ("singapore", "Asia/Singapore", "Singapore", "سنغافورة", 1.35, 103.82),
    ("manila", "Asia/Manila", "Manila", "مانيلا", 14.60, 120.98),
    ("hong-kong", "Asia/Hong_Kong", "Hong Kong", "هونغ كونغ", 22.32, 114.17),
    ("beijing", "Asia/Shanghai", "Beijing", "بكين", 39.90, 116.41),
    ("shanghai", "Asia/Shanghai", "Shanghai", "شنغهاي", 31.23, 121.47),
    ("seoul", "Asia/Seoul", "Seoul", "سيول", 37.57, 126.98),
    ("tokyo", "Asia/Tokyo", "Tokyo", "طوكيو", 35.68, 139.69),
    ("sydney", "Australia/Sydney", "Sydney", "سيدني", -33.87, 151.21),
    ("melbourne", "Australia/Melbourne", "Melbourne", "ملبورن", -37.81, 144.96),
    ("auckland", "Pacific/Auckland", "Auckland", "أوكلاند", -36.85, 174.76),
    ("london", "Europe/London", "London", "لندن", 51.51, -0.13),
    ("dublin", "Europe/Dublin", "Dublin", "دبلن", 53.35, -6.26),
    ("lisbon", "Europe/Lisbon", "Lisbon", "لشبونة", 38.72, -9.14),
    ("cordoba", "Europe/Madrid", "Córdoba", "قرطبة", 37.89, -4.78),
    ("granada", "Europe/Madrid", "Granada", "غرناطة", 37.18, -3.60),
    ("madrid", "Europe/Madrid", "Madrid", "مدريد", 40.42, -3.70),
    ("paris", "Europe/Paris", "Paris", "باريس", 48.86, 2.35),
    ("brussels", "Europe/Brussels", "Brussels", "بروكسل", 50.85, 4.35),
    ("amsterdam", "Europe/Amsterdam", "Amsterdam", "أمستردام", 52.37, 4.90),
    ("berlin", "Europe/Berlin", "Berlin", "برلين", 52.52, 13.40),
    ("zurich", "Europe/Zurich", "Zurich", "زيورخ", 47.37, 8.54),
    ("rome", "Europe/Rome", "Rome", "روما", 41.90, 12.50),
    ("vienna", "Europe/Vienna", "Vienna", "فيينا", 48.21, 16.37),
    ("prague", "Europe/Prague", "Prague", "براغ", 50.08, 14.44),
    ("warsaw", "Europe/Warsaw", "Warsaw", "وارسو", 52.23, 21.01),
    ("copenhagen", "Europe/Copenhagen", "Copenhagen", "كوبنهاغن", 55.68, 12.57),
    ("stockholm", "Europe/Stockholm", "Stockholm", "ستوكهولم", 59.33, 18.07),
    ("oslo", "Europe/Oslo", "Oslo", "أوسلو", 59.91, 10.75),
    ("helsinki", "Europe/Helsinki", "Helsinki", "هلسنكي", 60.17, 24.94),
    ("sarajevo", "Europe/Sarajevo", "Sarajevo", "سراييفو", 43.86, 18.41),
    ("athens", "Europe/Athens", "Athens", "أثينا", 37.98, 23.73),
    ("kyiv", "Europe/Kyiv", "Kyiv", "كييف", 50.45, 30.52),
    ("moscow", "Europe/Moscow", "Moscow", "موسكو", 55.76, 37.62),
    ("lagos", "Africa/Lagos", "Lagos", "لاغوس", 6.52, 3.38),
    ("nairobi", "Africa/Nairobi", "Nairobi", "نيروبي", -1.29, 36.82),
    ("addis-ababa", "Africa/Addis_Ababa", "Addis Ababa", "أديس أبابا", 9.03, 38.74),
    ("johannesburg", "Africa/Johannesburg", "Johannesburg", "جوهانسبرغ", -26.20, 28.05),
    ("new-york", "America/New_York", "New York", "نيويورك", 40.71, -74.01),
    ("washington", "America/New_York", "Washington", "واشنطن", 38.91, -77.04),
    ("toronto", "America/Toronto", "Toronto", "تورنتو", 43.65, -79.38),
    ("montreal", "America/Toronto", "Montréal", "مونتريال", 45.50, -73.57),
    ("chicago", "America/Chicago", "Chicago", "شيكاغو", 41.88, -87.63),
    ("denver", "America/Denver", "Denver", "دنفر", 39.74, -104.99),
    ("los-angeles", "America/Los_Angeles", "Los Angeles", "لوس أنجلوس", 34.05, -118.24),
    ("vancouver", "America/Vancouver", "Vancouver", "فانكوفر", 49.28, -123.12),
    ("mexico-city", "America/Mexico_City", "Mexico City", "مكسيكو سيتي", 19.43, -99.13),
    ("bogota", "America/Bogota", "Bogotá", "بوغوتا", 4.71, -74.07),
    ("sao-paulo", "America/Sao_Paulo", "São Paulo", "ساو باولو", -23.55, -46.63),
    ("buenos-aires", "America/Argentina/Buenos_Aires", "Buenos Aires", "بوينس آيرس", -34.60, -58.38),
];

pub fn find(id: &str) -> Option<&'static City> {
    CITIES.iter().find(|c| c.0 == id)
}

/// The city at this place, or the nearest one within about 30 km.
pub fn at(lat: f64, lon: f64) -> Option<&'static City> {
    let far = |c: &City| (c.4 - lat).hypot((c.5 - lon) * lat.to_radians().cos());
    CITIES.iter().min_by(|a, b| far(a).total_cmp(&far(b))).filter(|c| far(c) < 0.3)
}

/// The first city of the computer's own time zone (`/etc/localtime`).
pub fn here() -> Option<&'static City> {
    let zone = std::env::var("TZ").ok().map(|z| z.trim_start_matches(':').to_string()).filter(|z| z.contains('/')).or_else(|| {
        let to = std::fs::read_link(crate::live::root().join("etc/localtime")).ok()?;
        to.to_str()?.split_once("zoneinfo/").map(|z| z.1.to_string())
    })?;
    of_zone(&zone)
}

fn of_zone(zone: &str) -> Option<&'static City> {
    // (the list begins with the holy cities; a clock in Riyadh's zone most likely stands in Riyadh)
    let last = zone.rsplit('/').next().unwrap_or("").replace('_', " ");
    CITIES.iter().find(|c| c.1 == zone && c.2 == last).or_else(|| CITIES.iter().find(|c| c.1 == zone))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_has_its_city() {
        assert_eq!(at(24.7, 46.7).map(|c| c.0), Some("riyadh"));
        assert_eq!(at(0.0, 0.0), None);
        assert_eq!((of_zone("Asia/Riyadh").map(|c| c.0), of_zone("America/New_York").map(|c| c.0), of_zone("Asia/Kolkata").map(|c| c.0)), (Some("riyadh"), Some("new-york"), Some("delhi")));
        assert_eq!(of_zone("Etc/UTC"), None);
        for c in CITIES {
            assert_eq!(at(c.4, c.5).map(|f| f.0), Some(c.0));
        }
    }
}
