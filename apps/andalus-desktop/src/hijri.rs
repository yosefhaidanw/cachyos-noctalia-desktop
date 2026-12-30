//! The Hijri day by the calendar of Umm al-Qura, as Saudi Arabia prints it: which months have 30 days is
//! a table (there is no formula for it), taken from ICU 78, whose own source is the calendar of the
//! King Abdulaziz City for Science and Technology. It is a calculation: where the month begins with the
//! crescent that was seen, the day may be another one, so every widget can be moved by a day or two.

/// The first year of the table, and the day it begins (counted from 1 January 1970).
const FROM: i32 = 1356;
const START: i64 = -11981;

/// For each year, a bit for each month that has 30 days (the lowest: Muharram).
const LONG: [u16; 145] = [
    0xeaa, 0xe94, 0xd2a, 0xc56, 0x4ae, 0xa6d, 0x56a, 0xd55, 0xd4a, 0xa93, 0x52b, 0xa5b, 0x53a, 0x6b5, 0xea9, 0xd52,
    0xd29, 0xa55, 0x4ad, 0x56d, 0xaea, 0x6e4, 0xed1, 0xda2, 0xaaa, 0x95a, 0x2da, 0x5b9, 0xbb2, 0x764, 0x6c9, 0x555,
    0x2ab, 0x4db, 0xaba, 0x5b4, 0xda9, 0xd52, 0xaa5, 0x92d, 0x26d, 0x8ed, 0x2da, 0xad5, 0xaa5, 0xa4b, 0x497, 0x937,
    0x2b6, 0x975, 0xd69, 0xd52, 0xc95, 0x92b, 0x25b, 0x4db, 0x9d5, 0x5d2, 0xda5, 0xd4a, 0xa95, 0x54d, 0xaad, 0x3aa,
    0xbd2, 0xbc4, 0xb89, 0xa95, 0x52d, 0x5ad, 0xb6a, 0x6d4, 0xdc9, 0xd92, 0xaa6, 0x956, 0x2ae, 0x56d, 0x36a, 0xb55,
    0xaaa, 0x94d, 0x49d, 0x95d, 0x2ba, 0x5b5, 0x5aa, 0xd55, 0xa9a, 0x92e, 0x26e, 0x55d, 0xada, 0x6d4, 0x6a5, 0xb27,
    0xa4d, 0x4ad, 0x56d, 0xb5a, 0x754, 0xf49, 0xe92, 0xd26, 0xa56, 0x356, 0x6b5, 0xbaa, 0xb92, 0xb25, 0x68b, 0xa9b,
    0x55a, 0xada, 0x5b4, 0xda9, 0xb52, 0xa9a, 0x536, 0x276, 0x575, 0xaf2, 0x6d4, 0x6a9, 0x555, 0x2ad, 0x4bd, 0x9ba,
    0x574, 0xb69, 0xb52, 0xa95, 0x52d, 0xa5d, 0x4da, 0xad9, 0x6b2, 0xe95, 0xe2a, 0xc96, 0x92e, 0xaad, 0x56a, 0xd65,
    0xd4a,
];

pub const MONTHS_AR: [&str; 12] = ["محرم", "صفر", "ربيع الأول", "ربيع الآخر", "جمادى الأولى", "جمادى الآخرة", "رجب", "شعبان", "رمضان", "شوال", "ذو القعدة", "ذو الحجة"];
pub const MONTHS_EN: [&str; 12] = ["Muharram", "Safar", "Rabi al-Awwal", "Rabi al-Akhir", "Jumada al-Ula", "Jumada al-Akhirah", "Rajab", "Shaban", "Ramadan", "Shawwal", "Dhu al-Qadah", "Dhu al-Hijjah"];

/// (year, month, day) of a day counted from 1 January 1970; None: outside of the table (1937 to 2077).
pub fn of(day: i64) -> Option<(i32, i32, i32)> {
    let mut left = day - START;
    if left < 0 {
        return None;
    }
    for (n, long) in LONG.iter().enumerate() {
        for m in 0..12 {
            let has = 29 + i64::from(long >> m & 1);
            if left < has {
                return Some((FROM + n as i32, m + 1, left as i32 + 1));
            }
            left -= has;
        }
    }
    None
}

/// The number of a day, from its date of ours.
pub fn day_number(d: &gtk::glib::DateTime) -> i64 {
    (d.to_unix() + d.utc_offset().as_seconds()).div_euclid(86_400)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_days() {
        let of = |y, m, d| of(day_number(&gtk::glib::DateTime::from_utc(y, m, d, 12, 0, 0.0).unwrap()));
        // the new year of 1446, Ramadan of 1446 and 1447, the day of Arafah 1445, the ends of the table
        assert_eq!(of(2024, 7, 7), Some((1446, 1, 1)));
        assert_eq!(of(2025, 3, 1), Some((1446, 9, 1)));
        assert_eq!(of(2026, 2, 18), Some((1447, 9, 1)));
        assert_eq!(of(2024, 6, 15), Some((1445, 12, 9)));
        assert_eq!(of(2026, 12, 30), Some((1448, 7, 21)));
        assert_eq!(of(1937, 3, 14), Some((1356, 1, 1)));
        assert_eq!((of(1937, 3, 13), of(2077, 11, 17)), (None, None));
        assert!(LONG.iter().all(|l| (354..=355).contains(&(348 + l.count_ones()))), "a year has 354 or 355 days");
    }
}
