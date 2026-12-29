//! Points in time as other programs write them, in seconds since 1970: feeds ("Thu, 24 Dec 2026
//! 19:10:55 +0000"), logs and settings ("2026-12-24T19:10:55+0100", "2026,12,24,19,10,55.2,UTC").

/// Days since 1970-01-01 of a date in the calendar in use.
pub(crate) fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// None for what is no date (month 13).
fn unix(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> Option<i64> {
    ((1970..=9999).contains(&y) && (1..=12).contains(&mo) && (1..=31).contains(&d) && (0..24).contains(&h) && (0..60).contains(&mi) && (0..=60).contains(&s))
        .then(|| days(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s)
}

/// "Z", "+0100", "+01:00" → seconds east of Greenwich.
fn zone(z: &str) -> Option<i64> {
    if ["Z", "UTC", "GMT", "UT", "z"].contains(&z) {
        return Some(0);
    }
    let sign = match z.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let n: String = z[1..].chars().filter(|c| *c != ':').collect();
    if n.len() != 4 || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(sign * (n[..2].parse::<i64>().ok()? * 3600 + n[2..].parse::<i64>().ok()? * 60))
}

/// "2026-12-24T19:10:55.123+01:00" (also with a blank for the T). Without a zone: None, it is the
/// local time of whoever wrote it.
pub fn iso(s: &str) -> Option<i64> {
    let s = s.trim();
    let (date, rest) = (s.get(..10)?, s.get(11..)?);
    if !matches!(s.as_bytes()[10], b'T' | b' ') {
        return None;
    }
    let time = rest.get(..8)?;
    let tail = rest[8..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit()).trim();
    let n = |t: &str, sep| t.split(sep).map(|x| x.parse::<i64>().ok()).collect::<Option<Vec<_>>>();
    let ([y, mo, d], [h, mi, s]) = (n(date, '-')?.try_into().ok()?, n(time, ':')?.try_into().ok()?);
    Some(unix(y, mo, d, h, mi, s)? - zone(tail)?)
}

/// "Thu, 24 Dec 2026 19:10:55 +0000" (RFC 822, as in RSS).
pub fn rfc822(s: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let s = s.split_once(',').map_or(s, |(_, r)| r);
    let f: Vec<&str> = s.split_whitespace().collect();
    let [d, m, y, t, z] = f.as_slice() else { return None };
    let mo = MONTHS.iter().position(|x| x == m)? as i64 + 1;
    let t: Vec<i64> = t.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    Some(unix(y.parse().ok()?, mo, d.parse().ok()?, *t.first()?, *t.get(1)?, t.get(2).copied().unwrap_or(0))? - zone(z)?)
}

/// KConfig's list form of a time, "2026,12,24,19,10,55.123,UTC". Only with a zone that says itself
/// what it is.
pub fn kconfig(s: &str) -> Option<i64> {
    let f: Vec<&str> = s.trim().split(',').collect();
    let [y, mo, d, h, mi, sec, z] = f.as_slice() else { return None };
    let n = |x: &str| x.parse::<i64>().ok();
    let z = z.strip_prefix("UTC").filter(|r| !r.is_empty()).unwrap_or(z);
    Some(unix(n(y)?, n(mo)?, n(d)?, n(h)?, n(mi)?, sec.parse::<f64>().ok()? as i64)? - zone(z)?)
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_of_others() {
        assert_eq!(rfc822("Thu, 24 Dec 2026 19:10:55 +0000"), Some(1_798_139_455));
        assert_eq!(rfc822("Wed, 23 Dec 2026 07:54:13 GMT"), Some(1_798_012_453));
        assert_eq!(iso("2026-12-24T19:10:55Z"), Some(1_798_139_455));
        assert_eq!(iso("2026-12-24T20:10:55.123456789+01:00"), Some(1_798_139_455));
        assert_eq!(iso("2026-12-24T20:10:55+0100"), Some(1_798_139_455));
        assert_eq!(kconfig("2026,12,24,19,10,55.25,UTC"), Some(1_798_139_455));
        assert_eq!(kconfig("2026,12,24,20,10,55,UTC+01:00"), Some(1_798_139_455));
        assert_eq!(iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(iso("2028-02-29 00:00:00Z"), Some(1_835_395_200));
    }

    #[test]
    fn what_is_no_time_is_none() {
        for s in ["", "2026-12-24", "2026-12-24T19:10:55", "2026-13-24T19:10:55Z", "xxxx-xx-xxTxx:xx:xxZ", "éééééééééééééééé", "2026-12-24T19:10:55 Mars"] {
            assert_eq!(iso(s), None, "{s}");
        }
        for s in ["", "Thu", "Thu, 24 Foo 2026 19:10:55 +0000", "24 Dec 99999999999999999999 1:1:1 GMT", "24 Dec 2026 : GMT"] {
            assert_eq!(rfc822(s), None, "{s}");
        }
        assert_eq!(kconfig("2026,12,24,19,10,55"), None);
        assert_eq!(kconfig("2026,12,24,19,10,55,Europe/Paris"), None);
    }
}
