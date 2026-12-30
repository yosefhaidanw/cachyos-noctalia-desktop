//! Widgets that need nothing but the clock, or what the person gave them: the day of the month, the Hijri
//! date, prayer times, the time gone by, the two clocks after Noctalia's plugins (others.rs `twin`), one's
//! own apps to start and pictures in turn. Drawn like the others (widgets.rs), with the same look (look.rs).
use crate::card::{mmss, Painter, Theme};
use crate::widgets::{self, fill_text, hijri_of, hour_text, icon, point, rgba, Act, Hit, Item, Lit, Pictures, DAYS_AR, DAYS_EN, MONTHS_AR, MONTHS_EN};
use crate::{cities, hijri, mpris, prayer};
use gtk::{gdk, gio, glib, prelude::*};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

type Fits = HashMap<String, (f64, f64)>;

const SANS: &str = "Inter Display, Noto Sans Arabic Medium";
const SEMI: &str = "Inter Display, Noto Sans Arabic SemiBold";
const BOLD: &str = "Inter Display, Noto Sans Arabic Bold";

fn day_name(ar: bool, d: &glib::DateTime) -> &'static str {
    let n = (d.day_of_week() - 1) as usize;
    if ar { DAYS_AR[n] } else { DAYS_EN[n] }
}

fn month_name(ar: bool, m: i32) -> &'static str {
    if ar { MONTHS_AR[m as usize - 1] } else { MONTHS_EN[m as usize - 1] }
}

fn hijri_month(ar: bool, m: i32) -> &'static str {
    if ar { hijri::MONTHS_AR[m as usize - 1] } else { hijri::MONTHS_EN[m as usize - 1] }
}

/// The day as a leaf of a calendar on the wall, or plain.
pub fn leaf(p: &mut Painter, fits: &mut Fits, i: &Item, th: &Theme, c: [f64; 3], now: &glib::DateTime, [x, y, w, h]: [f64; 4]) {
    let (s, ar) = (p.s, i.arabic());
    let fg = widgets::light_if_bare(i, th);
    let (year, month, day) = match hijri_of(i, now).filter(|_| i.get("era") == "hijri") {
        Some((a, m, d)) => (a, hijri_month(ar, m), d),
        None => (now.year(), month_name(ar, now.month()), now.day_of_month()),
    };
    let big = [x + 24.0 * s, y + 76.0 * s, w - 48.0 * s, 122.0 * s];
    if i.get("style") == "leaf" {
        // the coloured head, with the month
        let (m, tall) = (14.0 * s, 46.0 * s);
        p.fill(&p.rrect(x + m, y + m, w - 2.0 * m, tall, 13.0 * s), rgba(c, 0.96));
        p.text(month, SEMI, 20.0, 0.0, x + m + 6.0 * s, y + m + 10.5 * s, (w - 2.0 * m) / s - 12.0, 1, rgba(Theme::on(c), 1.0), false);
        fill_text(p, fits, &day.to_string(), BOLD, big, fg, i.get("card") == "none");
        p.text(&format!("{}  ·  {year}", day_name(ar, now)), SANS, 16.0, 0.0, x + 12.0 * s, y + h - 48.0 * s, w / s - 24.0, 1, rgba(fg, 0.78), false);
        return;
    }
    p.text(day_name(ar, now), SEMI, 21.0, 0.0, x + 12.0 * s, y + 28.0 * s, w / s - 24.0, 1, rgba(c, 1.0), false);
    fill_text(p, fits, &day.to_string(), BOLD, big, fg, i.get("card") == "none");
    p.text(&format!("{month} {year}"), SANS, 17.0, 0.0, x + 12.0 * s, y + h - 50.0 * s, w / s - 24.0, 1, rgba(fg, 0.78), false);
}

pub fn hijri(p: &mut Painter, fits: &mut Fits, i: &Item, th: &Theme, c: [f64; 3], now: &glib::DateTime, [x, y, w, h]: [f64; 4]) {
    let (s, ar) = (p.s, i.arabic());
    let fg = widgets::light_if_bare(i, th);
    let line = |p: &mut Painter, t: &str, y: f64, col: gdk::RGBA| {
        p.text(t, SANS, 18.0, 0.0, x + 20.0 * s, y, w / s - 40.0, 1, col, false);
    };
    let below = i.get("under") != "none";
    let (year, month, day) = match hijri_of(i, now) {
        Some((a, m, d)) => (a.to_string(), hijri_month(ar, m), d.to_string()),
        // (the table ends in 2077)
        None => return line(p, p.tr("Not known for this year", "غير معروف لهذه السنة"), y + h / 2.0 - 12.0 * s, rgba(fg, 0.7)),
    };
    let down = if below { 0.0 } else { 14.0 * s };
    line(p, day_name(ar, now), y + 26.0 * s + down, rgba(c, 1.0));
    fill_text(p, fits, &format!("{day} {month} {year}"), if ar { "Noto Naskh Arabic, Amiri Bold" } else { "Inter Display SemiBold" }, [x + 26.0 * s, y + 60.0 * s + down, w - 52.0 * s, 66.0 * s], fg, i.get("card") == "none");
    if below {
        let greg = format!("{} {} {}", now.day_of_month(), month_name(ar, now.month()), now.year());
        line(p, &greg, y + h - 52.0 * s, rgba(fg, 0.70));
    }
}

/// "1 h 20 min", as it is until the next prayer.
fn until(minutes: i64, ar: bool) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    let (a, b) = if ar { ("س", "د") } else { ("h", "min") };
    match (h, m) {
        (0, m) => format!("{m} {b}"),
        (h, 0) => format!("{h} {a}"),
        (h, m) => format!("{h} {a} {m} {b}"),
    }
}

pub fn prayer(p: &mut Painter, i: &Item, th: &Theme, c: [f64; 3], now: &glib::DateTime, [x, y, w, h]: [f64; 4]) {
    let (s, ar) = (p.s, i.arabic());
    let fg = widgets::light_if_bare(i, th);
    let Some(city) = cities::find(i.get("city")) else {
        // (never another city's times instead)
        p.text(p.tr("Choose a city in its options", "اختر مدينة من خياراته"), SANS, 16.0, 0.0, x + 16.0 * s, y + h / 2.0 - 10.0 * s, w / s - 32.0, 1, rgba(fg, 0.7), false);
        return;
    };
    let Some(t) = prayer::today(city, now, i.get("method"), i.get("asr") == "hanafi") else {
        p.text(p.tr("This computer does not know the city's clock", "لا يعرف هذا الجهاز توقيت المدينة"), SANS, 16.0, 0.0, x + 16.0 * s, y + h / 2.0 - 10.0 * s, w / s - 32.0, 1, rgba(fg, 0.7), false);
        return;
    };
    let name = |k: usize| if ar { prayer::NAMES[k].1 } else { prayer::NAMES[k].0 };
    let clock = |m: Option<i64>| match m {
        Some(m) => {
            let m = m.rem_euclid(1440) as i32;
            glib::DateTime::from_utc(2026, 1, 1, m / 60, m % 60, 0.0).map(|d| hour_text(i, &d, true)).unwrap_or_default()
        }
        None => "–".into(),
    };
    let place = if ar { city.3 } else { city.2 };
    // (tomorrow's Fajr is a minute or so from today's: its own time is said)
    let here = cities::time_in(city, now).map_or(0, |d| i64::from(d.hour() * 60 + d.minute()));
    let next = t.next.map(|(k, left)| (k, left, clock(Some(here + left))));
    let left = |l: i64| if ar { format!("بعد {}", until(l, true)) } else { format!("in {}", until(l, false)) };
    match i.get("style") {
        "next" => {
            let pad = 28.0 * s;
            let iw = w - 2.0 * pad;
            let (start, end) = if ar { (2u8, 0u8) } else { (0, 2) };
            p.text(place, SANS, 15.0, 0.0, x + pad, y + 26.0 * s, iw / s, end, rgba(fg, 0.64), false);
            let Some((k, l, at)) = next else { return };
            p.text(name(k), SEMI, 22.0, 0.0, if ar { x + pad + iw * 0.4 } else { x + pad }, y + 22.0 * s, iw / s * 0.6, start, rgba(c, 1.0), false);
            p.text(&at, SEMI, 54.0, 0.0, x + pad, y + 60.0 * s, iw / s * 0.62, 0, rgba(fg, 0.98), true);
            p.text(&left(l), SANS, 17.0, 0.0, x + pad + iw * 0.5, y + 96.0 * s, iw / s * 0.5, 2, rgba(fg, 0.78), false);
        }
        "row" => {
            let pad = 18.0 * s;
            let cw = (w - 2.0 * pad) / 6.0;
            for (k, at_k) in t.at.iter().enumerate() {
                let cx = x + pad + cw * (if ar { 5 - k } else { k }) as f64;
                let on = next.as_ref().is_some_and(|n| n.0 == k);
                if on {
                    p.fill(&p.rrect(cx + 3.0 * s, y + 16.0 * s, cw - 6.0 * s, h - 32.0 * s, 18.0 * s), rgba(c, 0.95));
                }
                let ink = if on { Theme::on(c) } else { fg };
                let faint = if k == 1 { 0.62 } else { 1.0 };
                p.text(name(k), SANS, 16.0, 0.0, cx + 6.0 * s, y + 30.0 * s, cw / s - 12.0, 1, rgba(ink, 0.82 * faint), false);
                p.text(&if on { next.as_ref().map(|n| n.2.clone()).unwrap_or_default() } else { clock(*at_k) }, SEMI, 25.0, 0.0, cx + 6.0 * s, y + 60.0 * s, cw / s - 12.0, 1, rgba(ink, 0.98 * faint), true);
            }
        }
        _ => {
            let pad = 26.0 * s;
            let iw = w - 2.0 * pad;
            let at = |from: f64, width: f64| if ar { x + w - pad - from - width } else { x + pad + from };
            let (start, end) = if ar { (2u8, 0u8) } else { (0, 2) };
            p.text(place, SEMI, 20.0, 0.0, at(0.0, iw * 0.5), y + 22.0 * s, iw * 0.5 / s, start, rgba(fg, 0.97), false);
            if let Some((_, l, _)) = &next {
                p.text(&left(*l), SANS, 15.0, 0.0, at(iw * 0.5, iw * 0.5), y + 26.0 * s, iw * 0.5 / s, end, rgba(fg, 0.70), false);
            }
            let top = y + 66.0 * s;
            let row = (h - 66.0 * s - 16.0 * s) / 6.0;
            for (k, at_k) in t.at.iter().enumerate() {
                let ry = top + row * k as f64;
                let on = next.as_ref().is_some_and(|n| n.0 == k);
                if on {
                    p.fill(&p.rrect(x + 14.0 * s, ry + 3.0 * s, w - 28.0 * s, row - 6.0 * s, 15.0 * s), rgba(c, 0.95));
                }
                let ink = if on { Theme::on(c) } else { fg };
                // (sunrise is no prayer: it is the end of Fajr's time)
                let faint = if k == 1 { 0.62 } else { 1.0 };
                let my = ry + row / 2.0;
                p.text(name(k), SANS, 18.0, 0.0, at(4.0 * s, iw * 0.55), my - 12.5 * s, iw * 0.55 / s, start, rgba(ink, 0.95 * faint), false);
                p.text(&if on { next.as_ref().map(|n| n.2.clone()).unwrap_or_default() } else { clock(*at_k) }, SEMI, 20.0, 0.0, at(iw * 0.55, iw * 0.45 - 4.0 * s), my - 13.0 * s, iw * 0.45 / s - 4.0, end, rgba(ink, 0.98 * faint), true);
            }
        }
    }
}

/// How much of a day, week, month or year is over, and in how many parts it is counted (and how many of
/// them are begun).
pub fn gone(what: &str, first: i32, d: &glib::DateTime) -> (f64, usize, usize) {
    let day = (d.hour() * 60 + d.minute()) as f64 / 1440.0;
    let long = |days: i32, done: i32| ((done as f64 + day) / days as f64, days as usize, done as usize + 1);
    let leap = d.year() % 4 == 0 && (d.year() % 100 != 0 || d.year() % 400 == 0);
    match what {
        "week" => long(7, (d.day_of_week() - first).rem_euclid(7)),
        "month" => {
            let (y, m) = widgets::months_on(d.year(), d.month(), 1);
            let days = glib::DateTime::from_utc(y, m, 1, 0, 0, 0.0).and_then(|n| n.add_days(-1)).map_or(30, |l| l.day_of_month());
            long(days, d.day_of_month() - 1)
        }
        "year" => long(if leap { 366 } else { 365 }, d.day_of_year() - 1),
        _ => (day, 24, d.hour() as usize + 1),
    }
}

pub fn progress(p: &mut Painter, i: &Item, th: &Theme, c: [f64; 3], now: &glib::DateTime, [x, y, w, h]: [f64; 4]) {
    let (s, ar) = (p.s, i.arabic());
    let fg = widgets::light_if_bare(i, th);
    let first: i32 = i.get("first").parse().unwrap_or(7);
    let pad = 28.0 * s;
    let iw = w - 2.0 * pad;
    let at = |from: f64, width: f64| if ar { x + w - pad - from - width } else { x + pad + from };
    let (start, end) = if ar { (2u8, 0u8) } else { (0, 2) };
    let dots = i.get("style") == "dots";
    let name = |what: &str| match what {
        "day" => day_name(ar, now).to_string(),
        "week" => if ar { "الأسبوع" } else { "Week" }.into(),
        "month" => month_name(ar, now.month()).into(),
        _ => now.year().to_string(),
    };
    let percent = |v: f64| format!("{:.0}%", (v * 100.0).floor());
    let bar = |p: &Painter, by: f64, tall: f64, v: f64| {
        p.fill(&p.rrect(x + pad, by, iw, tall, tall / 2.0), rgba(fg, 0.14));
        let fw = (iw * v).max(tall);
        p.fill(&p.rrect(at(0.0, fw), by, fw, tall, tall / 2.0), rgba(c, 0.98));
    };
    // so many dots in rows, those that are over filled
    let grid = |p: &Painter, top: f64, tall: f64, n: usize, done: usize, cols: usize| {
        let rows = n.div_ceil(cols);
        let pitch = (iw / cols as f64).min(tall / rows as f64);
        let q = pitch * 0.68;
        let ty = top + (tall - pitch * rows as f64) / 2.0;
        for k in 0..n {
            let (cx, cy) = (at((k % cols) as f64 * iw / cols as f64, iw / cols as f64), ty + (k / cols) as f64 * pitch);
            let r = p.rrect(cx + (iw / cols as f64 - q) / 2.0, cy + (pitch - q) / 2.0, q, q, q / 2.0);
            // (the one that is now is lighter than those that are over)
            p.fill(&r, if k + 1 < done { rgba(c, 0.95) } else if k + 1 == done { rgba(c, 0.55) } else { rgba(fg, 0.15) });
        }
    };
    let what = i.get("what");
    if what == "all" {
        let row = (h - 32.0 * s) / 4.0;
        for (k, what) in ["day", "week", "month", "year"].into_iter().enumerate() {
            let (v, ..) = gone(what, first, now);
            let ry = y + 16.0 * s + row * k as f64;
            p.text(&name(what), SANS, 16.0, 0.0, at(0.0, iw * 0.7), ry + 5.0 * s, iw * 0.7 / s, start, rgba(fg, 0.92), false);
            p.text(&percent(v), SEMI, 15.0, 0.0, at(iw * 0.7, iw * 0.3), ry + 6.0 * s, iw * 0.3 / s, end, rgba(fg, 0.80), true);
            if dots { grid(p, ry + 30.0 * s, 14.0 * s, 25, (v * 25.0) as usize + 1, 25) } else { bar(p, ry + 34.0 * s, 7.0 * s, v) }
        }
        return;
    }
    let (v, n, done) = gone(what, first, now);
    p.text(&name(what), SEMI, 20.0, 0.0, at(0.0, iw * 0.62), y + 26.0 * s, iw * 0.62 / s, start, rgba(fg, 0.95), false);
    if dots {
        p.text(&percent(v), SEMI, 20.0, 0.0, at(iw * 0.62, iw * 0.38), y + 26.0 * s, iw * 0.38 / s, end, rgba(c, 1.0), true);
        let cols = match n {
            7 => 7,
            24 => 12,
            n if n > 100 => 31,
            _ => 10,
        };
        grid(p, y + 66.0 * s, h - 66.0 * s - 20.0 * s, n, done, cols);
        return;
    }
    p.text(&percent(v), SEMI, 66.0, 0.0, at(0.0, iw), y + 68.0 * s, iw / s, start, rgba(c, 1.0), true);
    let over = match (what, ar) {
        ("day", false) => format!("{} h left", 24 - now.hour() - 1),
        ("day", true) => format!("بقي \u{2066}{}\u{2069} س", 24 - now.hour() - 1),
        (_, false) => format!("{} {} left", n - done, widgets::days_text((n - done) as i64, false)),
        // (two is a word of its own: no number before it)
        (_, true) if n - done == 2 => "بقي يومان".into(),
        (_, true) => format!("بقي {} {}", n - done, widgets::days_text((n - done) as i64, true)),
    };
    p.text(&over, SANS, 16.0, 0.0, at(iw * 0.5, iw * 0.5), y + 116.0 * s, iw * 0.5 / s, end, rgba(fg, 0.74), false);
    bar(p, y + h - 54.0 * s, 12.0 * s, v);
}

// ───────────────────────────── the two clocks after plugins

pub fn spaced(p: &mut Painter, fits: &mut Fits, i: &Item, th: &Theme, c: [f64; 3], now: &glib::DateTime, [x, y, w, h]: [f64; 4]) {
    let ar = i.arabic();
    let small = small_ink(i, th, c);
    let part = |a: f64, b: f64| [x, y + h * a, w, h * (b - a)];
    // (Arabic letters hold hands: they are not drawn apart)
    let spaced: String = if ar { day_name(true, now).into() } else { day_name(false, now).to_uppercase().chars().flat_map(|c| [c, ' ']).collect() };
    fill_text(p, fits, spaced.trim_end(), "Inter Display, Noto Sans Arabic Light", part(0.12, 0.50), c, true);
    p.own = Default::default();
    let date = format!("{} {} {}", now.day_of_month(), month_name(ar, now.month()), now.year());
    fill_text(p, fits, &date.to_uppercase(), "Inter Display, Noto Sans Arabic", part(0.60, 0.70), small, true);
    fill_text(p, fits, &format!("- {} -", hour_text(i, now, true)), "Inter Display", part(0.78, 0.86), small, true);
}

pub fn clear(p: &mut Painter, fits: &mut Fits, i: &Item, th: &Theme, c: [f64; 3], now: &glib::DateTime, [x, y, w, h]: [f64; 4]) {
    let ar = i.arabic();
    let part = |a: f64, b: f64| [x, y + h * a, w, h * (b - a)];
    fill_text(p, fits, &hour_text(i, now, true), "Inter Display Bold", part(0.08, 0.72), c, true);
    p.own = crate::fonts::Own::of(i.get("date_font"), "");
    let date = format!("{}{} {} {}", day_name(ar, now), if ar { "،" } else { "," }, now.day_of_month(), month_name(ar, now.month()));
    fill_text(p, fits, &date, SANS, part(0.79, 0.90), small_ink(i, th, c), true);
}

/// The small text: of its own colour, or like the large one.
fn small_ink(i: &Item, th: &Theme, c: [f64; 3]) -> [f64; 3] {
    if i.get("ink").is_empty() { c } else { th.ink.unwrap_or(c) }
}

// ───────────────────────────── a song in a line, a small dial

pub fn song(p: &mut Painter, np: &mpris::NowPlaying, pos: i64, art: Option<&gdk::Texture>, th: &Theme, fg: [f64; 3], [x, y, w, h]: [f64; 4]) {
    let s = p.s;
    let q = 84.0 * s;
    let m = (h - q) / 2.0;
    let ax = if p.ar { x + w - m - q } else { x + m };
    p.art(art, ax, y + m, q, 14.0 * s, th.accent);
    let tw = w - q - 3.0 * m - 4.0 * s;
    let tx = if p.ar { x + m + 4.0 * s } else { x + q + 2.0 * m };
    let start = if p.ar { 2u8 } else { 0 };
    p.text(&np.title, SEMI, 19.0, 0.0, tx, y + 20.0 * s, tw / s, start, rgba(fg, 0.98), false);
    p.text(&np.artist, SANS, 14.5, 0.0, tx, y + 48.0 * s, tw / s, start, rgba(fg, 0.68), false);
    if np.length_us > 0 {
        let by = y + 86.0 * s;
        let bw = tw - 52.0 * s;
        let f = (pos as f64 / np.length_us as f64).clamp(0.0, 1.0);
        let left = if p.ar { tx + 52.0 * s } else { tx };
        p.fill(&p.rrect(left, by, bw, 5.0 * s, 2.5 * s), rgba(fg, 0.14));
        let fw = (bw * f).max(5.0 * s);
        p.fill(&p.rrect(if p.ar { left + bw - fw } else { left }, by, fw, 5.0 * s, 2.5 * s), rgba(th.accent, 0.95));
        p.text(&mmss(pos), SANS, 12.5, 0.0, if p.ar { tx } else { tx + bw + 4.0 * s }, by - 5.5 * s, 48.0, if p.ar { 0 } else { 2 }, rgba(fg, 0.66), true);
    }
}

/// A clock with hands of radius `r`, and its night side darker.
pub fn dial(p: &mut Painter, t: &glib::DateTime, cx: f64, cy: f64, r: f64, fg: [f64; 3], c: [f64; 3]) {
    let day = (6..18).contains(&t.hour());
    p.fill(&p.rrect(cx - r, cy - r, 2.0 * r, 2.0 * r, r), rgba(fg, if day { 0.10 } else { 0.24 }));
    p.snap.append_border(&p.rrect(cx - r, cy - r, 2.0 * r, 2.0 * r, r), &[(1.5 * p.s).max(1.0) as f32; 4], &[rgba(fg, 0.45); 4]);
    let hand = |angle: f64, long: f64, wide: f64, c: gdk::RGBA| {
        p.snap.save();
        p.snap.translate(&point(cx, cy));
        p.snap.rotate(angle as f32);
        p.fill(&p.rrect(-wide / 2.0, -long, wide, long + wide / 2.0, wide / 2.0), c);
        p.snap.restore();
    };
    let m = t.minute() as f64;
    hand((t.hour() % 12) as f64 * 30.0 + m / 2.0, r * 0.50, 3.4 * p.s, rgba(fg, 0.95));
    hand(m * 6.0, r * 0.76, 2.4 * p.s, rgba(c, 1.0));
}

// ───────────────────────────── one after the other

/// Which of these is shown now: all screens and every start of the computer agree on it.
pub fn in_turn<'a, T: ?Sized>(i: &Item, now: &glib::DateTime, of: &[&'a T]) -> Option<&'a T> {
    let every = i.get("every").parse::<i64>().unwrap_or(60).clamp(1, 1440);
    let minutes = hijri::day_number(now) * 1440 + i64::from(now.hour() * 60 + now.minute());
    of.get(usize::try_from((minutes / every).rem_euclid(of.len().max(1) as i64)).ok()?).copied()
}

/// What pictures are in a folder, and when that was looked at (µs); None: being read.
type Files = Option<(Rc<Vec<String>>, i64)>;
#[derive(Clone, Default)]
pub struct Folders(Rc<RefCell<HashMap<String, Files>>>, Rc<RefCell<HashMap<String, String>>>);

/// A folder is looked at again after this long (µs).
const LOOK_AGAIN: i64 = 30 * 60 * 1_000_000;

fn list(folder: PathBuf) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["jpg", "jpeg", "png", "webp"].contains(&e.to_lowercase().as_str())))
        .filter_map(|p| p.to_str().map(String::from))
        .take(5000)
        .collect();
    all.sort();
    all
}

/// The picture of "Pictures in turn" that is shown now. Of each widget one picture is kept in memory: the
/// one before stays until the next is read.
pub fn slide(pictures: &Pictures, folders: &Folders, i: &Item, now: &glib::DateTime, w: &gtk::Widget) -> Option<gdk::Texture> {
    let folder = i.get("folder").to_string();
    if folder.is_empty() {
        return None;
    }
    let old = folders.0.borrow().get(&folder).cloned();
    let stale = match &old {
        None => true,
        Some(None) => false,
        Some(Some((_, at))) => glib::monotonic_time() - at > LOOK_AGAIN,
    };
    if stale {
        if old.is_none() {
            folders.0.borrow_mut().insert(folder.clone(), None);
        } else if let Some(Some((_, at))) = folders.0.borrow_mut().get_mut(&folder) {
            *at = glib::monotonic_time();
        }
        let (to, key, w) = (Rc::downgrade(&folders.0), folder.clone(), w.downgrade());
        glib::spawn_future_local(async move {
            let of = PathBuf::from(&key);
            let Ok(all) = gio::spawn_blocking(move || list(of)).await else { return };
            if let Some(to) = to.upgrade() {
                to.borrow_mut().insert(key, Some((Rc::new(all), glib::monotonic_time())));
            }
            if let Some(w) = w.upgrade() {
                w.queue_draw();
            }
        });
    }
    let all = old.flatten()?.0;
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let file = in_turn(i, now, &refs)?;
    let new = widgets::picture_file(pictures, file, w);
    let shown = folders.1.borrow().get(&i.id).cloned();
    if new.is_none() {
        return shown.and_then(|s| pictures.borrow().get(&s).cloned().flatten());
    }
    if shown.as_deref() != Some(file) {
        folders.1.borrow_mut().insert(i.id.clone(), file.into());
        // (unless another one shows it now)
        if let Some(s) = shown.filter(|s| !folders.1.borrow().values().any(|v| v == s)) {
            pictures.borrow_mut().remove(&s);
        }
    }
    new
}

// ───────────────────────────── one's own apps

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: String,
}

/// The installed apps that menus show, by their names. (Reads hundreds of files: off the UI thread.)
pub fn apps() -> Vec<App> {
    let mut all: Vec<App> = gio::AppInfo::all()
        .into_iter()
        .filter(|a| a.should_show())
        .filter_map(|a| Some(App { id: a.id()?.to_string(), name: a.display_name().to_string(), icon: a.icon().and_then(|i| IconExt::to_string(&i)).map(|s| s.to_string()).unwrap_or_default() }))
        .collect();
    all.sort_by_key(|a| a.name.to_lowercase());
    all
}

/// Could this be the name of a desktop file? (it may come in a file from somebody else)
pub fn is_app(id: &str) -> bool {
    id.ends_with(".desktop") && id.len() <= 200 && !id.starts_with(['-', '.']) && id.chars().all(|c| c.is_alphanumeric() || "-_.+ ".contains(c))
}

/// So many at most.
pub const APPS: usize = 24;

pub fn chosen_apps(i: &Item) -> Vec<String> {
    i.get("apps").lines().map(str::trim).filter(|l| is_app(l)).map(String::from).take(APPS).collect()
}

thread_local! {
    /// what is installed, once it was asked for, and when (µs; 0: being read)
    static INSTALLED: RefCell<Option<(Rc<Vec<App>>, i64)>> = const { RefCell::new(None) };
}

/// Those installed; read (again) when one is asked for that is not known. None: not read yet.
fn installed(want: &[String], w: &gtk::Widget) -> Option<Rc<Vec<App>>> {
    let known = INSTALLED.with(|k| k.borrow().clone());
    let (reading, late) = match &known {
        None => (false, true),
        Some((all, at)) => (*at == 0, want.iter().any(|x| !all.iter().any(|a| a.id == *x)) && glib::monotonic_time() - at > 60_000_000),
    };
    if late && !reading {
        INSTALLED.with(|k| k.replace(Some((known.as_ref().map(|k| k.0.clone()).unwrap_or_default(), 0))));
        let w = w.downgrade();
        glib::spawn_future_local(async move {
            let all = gio::spawn_blocking(apps).await.unwrap_or_default();
            INSTALLED.with(|k| k.replace(Some((Rc::new(all), glib::monotonic_time()))));
            if let Some(w) = w.upgrade() {
                w.queue_draw();
            }
        });
    }
    known.filter(|k| k.1 != 0 || !k.0.is_empty()).map(|k| k.0)
}

pub fn launch(p: &mut Painter, icons: &mut HashMap<String, Option<gdk::Paintable>>, i: &Item, ink: [f64; 3], lit: &Lit, [x, y, w, h]: [f64; 4]) -> Vec<Hit> {
    let s = p.s;
    let want = chosen_apps(i);
    let names = i.get("names") != "no";
    let mut q = match i.get("icons") {
        "s" => 40.0,
        "l" => 80.0,
        _ => 58.0,
    } * s;
    if want.is_empty() {
        // what it is for, until some are chosen
        let n = 4;
        // (the line under them has its place, whatever the size)
        let q = q.min((w - 30.0 * s) / n as f64 - 14.0 * s).min(h - 56.0 * s).max(8.0 * s);
        let top = y + (h - q - 32.0 * s) / 2.0;
        let step = q + 18.0 * s;
        let from = x + (w - step * n as f64) / 2.0 + 9.0 * s;
        for k in 0..n {
            p.snap.append_border(&p.rrect(from + step * k as f64, top, q, q, q * 0.26), &[(2.0 * s) as f32; 4], &[rgba(ink, 0.40); 4]);
        }
        p.text(p.tr("Choose your apps in its options", "اختر تطبيقاتك من خياراته"), SANS, 15.0, 0.0, x + 10.0 * s, top + q + 10.0 * s, w / s - 20.0, 1, rgba(ink, 0.80), false);
        return vec![];
    }
    let known = installed(&want, p.w);
    // as many in a row as there is room for, all of them made smaller when they do not fit
    let n = want.len();
    let (cols, cw, ch) = loop {
        let cw = q + if names { (q * 0.62).max(30.0 * s) } else { 18.0 * s };
        let ch = q + if names { 38.0 * s } else { 18.0 * s };
        let cols = (((w - 12.0 * s) / cw).floor() as usize).clamp(1, n);
        if n.div_ceil(cols) as f64 * ch <= h - 8.0 * s && cw <= w || q < 18.0 * s {
            break (cols, cw, ch);
        }
        q *= 0.94;
    };
    let rows = n.div_ceil(cols);
    let top = y + (h - rows as f64 * ch) / 2.0;
    let mut hits = vec![];
    for (k, id) in want.iter().enumerate() {
        let (r, c) = (k / cols, k % cols);
        let here = if r + 1 == rows { n - r * cols } else { cols };
        let c = if p.ar { here - 1 - c } else { c };
        let cx = x + (w - here as f64 * cw) / 2.0 + c as f64 * cw;
        let cy = top + r as f64 * ch;
        let app = known.as_ref().and_then(|a| a.iter().find(|a| a.id == *id));
        let act = Act::Launch(id.clone());
        if lit.over == Some(&act) {
            p.fill(&p.rrect(cx + 2.0 * s, cy + 1.0 * s, cw - 4.0 * s, ch - 2.0 * s, 16.0 * s), rgba(ink, 0.14));
        }
        let (ix, iy) = (cx + (cw - q) / 2.0, cy + 8.0 * s);
        match app.and_then(|a| icon(icons, p.w, &a.icon, 96)) {
            Some(t) => widgets::cover(p.snap, &t, [ix, iy, q, q]),
            // (taken off the computer, or not read yet)
            None => p.snap.append_border(&p.rrect(ix, iy, q, q, q * 0.26), &[(2.0 * s) as f32; 4], &[rgba(ink, 0.35); 4]),
        }
        if names {
            let name = app.map_or(if known.is_some() { p.tr("Not installed", "غير مثبت") } else { "" }, |a| a.name.as_str());
            p.text(name, SANS, 13.0, 0.0, cx + 3.0 * s, iy + q + 5.0 * s, cw / s - 6.0, 1, rgba(ink, 0.94), false);
        }
        if app.is_some() {
            hits.push(Hit { rect: [cx, cy, cw, ch], item: i.id.clone(), act });
        }
    }
    hits
}

/// Start it, in a scope of its own: it goes on when the Studio is updated or restarted.
pub fn start(id: &str) {
    if !is_app(id) {
        return;
    }
    let id = id.to_string();
    std::thread::spawn(move || {
        let run = |c: &mut std::process::Command| c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
        let scope = ["--user", "--scope", "--quiet", "--collect", "--slice=app.slice", "--", "gtk4-launch"];
        if !run(std::process::Command::new("systemd-run").args(scope).arg(&id)) && !run(std::process::Command::new("gtk4-launch").arg(&id)) {
            eprintln!("andalus-desktop: {id} could not be started");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, mo: i32, d: i32, h: i32, m: i32) -> glib::DateTime {
        glib::DateTime::from_utc(y, mo, d, h, m, 0.0).unwrap()
    }

    #[test]
    fn what_is_over() {
        assert_eq!(gone("day", 7, &at(2026, 12, 30, 12, 0)), (0.5, 24, 13));
        // a Wednesday: the fourth day of a week that starts on Sunday, the third from Monday
        assert_eq!((gone("week", 7, &at(2026, 12, 30, 0, 0)).2, gone("week", 1, &at(2026, 12, 30, 0, 0)).2, gone("week", 6, &at(2026, 12, 30, 0, 0)).2), (4, 3, 5));
        assert_eq!((gone("month", 7, &at(2028, 2, 29, 0, 0)).1, gone("month", 7, &at(2026, 12, 31, 0, 0)).1), (29, 31));
        assert_eq!((gone("year", 7, &at(2026, 12, 31, 0, 0)).1, gone("year", 7, &at(2028, 1, 1, 0, 0))), (365, (0.0, 366, 1)));
    }

    #[test]
    fn one_after_the_other() {
        let mut i = widgets::def("andalus:words").unwrap().item("w".into(), 0.0, 0.0);
        let of = ["a", "b", "c"];
        let now = |h, m| in_turn(&i, &at(2026, 12, 30, h, m), &of);
        assert_eq!(now(10, 0), now(10, 59));
        assert_ne!(now(10, 0), now(11, 0));
        assert_eq!(now(10, 0), now(13, 0));
        i.settings.insert("every".into(), "1440".into());
        assert_eq!(in_turn(&i, &at(2026, 12, 30, 0, 0), &of), in_turn(&i, &at(2026, 12, 30, 23, 59), &of));
        assert_eq!(in_turn::<str>(&i, &at(2026, 12, 30, 0, 0), &[]), None);
    }

    #[test]
    fn only_desktop_files_are_started() {
        assert!(is_app("org.kde.dolphin.desktop") && is_app("My App.desktop"));
        assert!(!is_app("--help.desktop") && !is_app("../x.desktop") && !is_app("a/b.desktop") && !is_app("x; rm.desktop") && !is_app("dolphin"));
    }

    #[test]
    fn until_the_next() {
        assert_eq!([until(5, false), until(60, false), until(80, true)], ["5 min", "1 h", "1 س 20 د"]);
    }
}
