//! The drawing of the keyboard: the letters of the languages in use on their keys (from KWin's keymap),
//! what the changed keys are now, the light behind them, and the key that is held down.
use crate::pic::desk;
use crate::theme::rgba;
use adw::prelude::*;
use andalus_core::keyboard::{Family, Keyboard};
use gtk::{gdk, graphene, gsk, pango};
use std::collections::HashSet;

/// (evdev code, width in quarters of a key, what is printed on it), row by row. 0: a gap.
const ROWS: [&[(u16, u8, &str)]; 6] = [
    &[(1, 4, "Esc"), (0, 4, ""), (59, 4, "F1"), (60, 4, "F2"), (61, 4, "F3"), (62, 4, "F4"), (0, 2, ""), (63, 4, "F5"), (64, 4, "F6"), (65, 4, "F7"), (66, 4, "F8"), (0, 2, ""), (67, 4, "F9"), (68, 4, "F10"), (87, 4, "F11"), (88, 4, "F12")],
    &[(41, 4, ""), (2, 4, ""), (3, 4, ""), (4, 4, ""), (5, 4, ""), (6, 4, ""), (7, 4, ""), (8, 4, ""), (9, 4, ""), (10, 4, ""), (11, 4, ""), (12, 4, ""), (13, 4, ""), (14, 8, "⌫")],
    &[(15, 6, "Tab"), (16, 4, ""), (17, 4, ""), (18, 4, ""), (19, 4, ""), (20, 4, ""), (21, 4, ""), (22, 4, ""), (23, 4, ""), (24, 4, ""), (25, 4, ""), (26, 4, ""), (27, 4, ""), (43, 6, "")],
    &[(CAPS, 7, "Caps"), (30, 4, ""), (31, 4, ""), (32, 4, ""), (33, 4, ""), (34, 4, ""), (35, 4, ""), (36, 4, ""), (37, 4, ""), (38, 4, ""), (39, 4, ""), (40, 4, ""), (28, 9, "Enter")],
    &[(LSHIFT, 9, "Shift"), (44, 4, ""), (45, 4, ""), (46, 4, ""), (47, 4, ""), (48, 4, ""), (49, 4, ""), (50, 4, ""), (51, 4, ""), (52, 4, ""), (53, 4, ""), (RSHIFT, 11, "Shift")],
    &[(LCTRL, 6, "Ctrl"), (LWIN, 5, "Win"), (LALT, 5, "Alt"), (SPACE, 24, ""), (RALT, 5, "Alt"), (RWIN, 5, "Win"), (MENU, 4, "☰"), (RCTRL, 6, "Ctrl")],
];
const CAPS: u16 = 58;
const LSHIFT: u16 = 42;
const RSHIFT: u16 = 54;
const LCTRL: u16 = 29;
const RCTRL: u16 = 97;
const LALT: u16 = 56;
const RALT: u16 = 100;
const LWIN: u16 = 125;
const RWIN: u16 = 126;
const MENU: u16 = 127;
const SPACE: u16 = 57;

/// What the changed keys are now.
fn renamed(k: &Keyboard, code: u16) -> Option<&'static str> {
    let caps = k.chosen(Family::Caps);
    let win = k.chosen(Family::AltWin);
    match code {
        CAPS if k.options.iter().any(|o| o == "grp:caps_toggle") => Some("A/ع"),
        CAPS => match caps {
            "ctrl:nocaps" | "ctrl:swapcaps" => Some("Ctrl"),
            "caps:escape" => Some("Esc"),
            "caps:backspace" => Some("⌫"),
            "caps:none" => Some("–"),
            _ => None,
        },
        LCTRL if caps == "ctrl:swapcaps" => Some("Caps"),
        LALT if win == "altwin:swap_alt_win" || win == "altwin:swap_lalt_lwin" => Some("Win"),
        LWIN if win == "altwin:swap_alt_win" || win == "altwin:swap_lalt_lwin" => Some("Alt"),
        RALT if k.chosen(Family::Compose) == "compose:ralt" => Some("´e"),
        RALT if win == "altwin:swap_alt_win" => Some("Win"),
        RWIN if win == "altwin:swap_alt_win" => Some("Alt"),
        MENU if k.chosen(Family::Compose) == "compose:menu" => Some("´e"),
        RCTRL if k.chosen(Family::Compose) == "compose:rctrl" => Some("´e"),
        _ => None,
    }
}

/// The keys that switch the language.
fn switchers(k: &Keyboard) -> Vec<u16> {
    let mut v = vec![];
    for (o, keys) in [("grp:alt_shift_toggle", &[LALT, LSHIFT][..]), ("grp:win_space_toggle", &[LWIN, SPACE]), ("grp:ctrl_shift_toggle", &[LCTRL, LSHIFT]), ("grp:rctrl_toggle", &[RCTRL]), ("grp:caps_toggle", &[CAPS])] {
        if k.switches(o) {
            v.extend(keys);
        }
    }
    v
}

/// Which keys are lit on the drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    None,
    /// those that switch the language
    Switching,
    /// those that do something else than what is printed on them
    Changed,
}

/// What the drawing shows.
#[derive(Default)]
pub struct Board {
    /// code, x and width in quarters, row, words on it, the second language's letter, lit
    keys: Vec<(u16, f64, f64, usize, String, String, bool)>,
    /// the light behind the keys: its colour and how bright (0 to 1)
    pub glow: Option<(gdk::RGBA, f32)>,
    /// held down now, in the field to try it
    pub down: HashSet<u16>,
}

fn letter(d: &gdk::Display, code: u16, group: i32) -> String {
    d.map_keycode(u32::from(code) + 8)
        .and_then(|v| v.into_iter().find(|(k, _)| k.group() == group && k.level() == 0).map(|x| x.1))
        .and_then(|k| k.to_unicode())
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

impl Board {
    /// `mark`: which keys are lit.
    pub fn set(&mut self, d: &gdk::Display, k: &Keyboard, mark: Mark) {
        let lit = if mark == Mark::Switching { switchers(k) } else { vec![] };
        self.keys.clear();
        for (y, row) in ROWS.iter().enumerate() {
            let mut x = 0.0;
            for &(code, w, printed) in *row {
                if code != 0 {
                    let new = renamed(k, code);
                    let text = new.map(String::from).unwrap_or_else(|| if printed.is_empty() { letter(d, code, 0) } else { printed.into() });
                    let second = if printed.is_empty() && k.layouts.len() > 1 { letter(d, code, 1) } else { String::new() };
                    let second = if second == text { String::new() } else { second };
                    self.keys.push((code, x, f64::from(w), y, text, second, lit.contains(&code) || (mark == Mark::Changed && new.is_some())));
                }
                x += f64::from(w);
            }
        }
    }

    /// In a room of this size, in the middle of it.
    pub fn paint(&self, sn: &gtk::Snapshot, of: &gtk::Widget, w: f64, h: f64) {
        const Q: f64 = 6.0;
        const ROW: f64 = 23.0;
        const TOP: f64 = 16.0;
        const EDGE: f64 = 7.0;
        let k = desk();
        let (bw, bh) = (60.0 * Q + 2.0 * EDGE, TOP + 5.0 * ROW + 2.0 * EDGE);
        let by = ((w - 16.0) / bw).min((h - 12.0) / bh).max(0.05);
        let rect = |x: f64, y: f64, w: f64, h: f64, r: f64, c: &gdk::RGBA| {
            let p = gsk::PathBuilder::new();
            p.add_rounded_rect(&gsk::RoundedRect::from_rect(graphene::Rect::new(x as f32, y as f32, w as f32, h as f32), r as f32));
            sn.append_fill(&p.to_path(), gsk::FillRule::Winding, c);
        };
        let text = |x: f64, y: f64, t: &str, size: f64, most: f64, c: &gdk::RGBA| {
            let l = of.create_pango_layout(Some(t));
            let mut f = pango::FontDescription::new();
            f.set_family("IBM Plex Sans, IBM Plex Sans Arabic");
            f.set_weight(pango::Weight::Semibold);
            f.set_absolute_size(size * f64::from(pango::SCALE));
            l.set_font_description(Some(&f));
            let (tw, th) = l.pixel_size();
            let less = (most / f64::from(tw.max(1))).min(1.0);
            sn.save();
            sn.translate(&graphene::Point::new((x - f64::from(tw) * less / 2.0) as f32, (y - f64::from(th) * less / 2.0) as f32));
            sn.scale(less as f32, less as f32);
            sn.append_layout(&l, c);
            sn.restore();
        };
        sn.save();
        sn.translate(&graphene::Point::new(((w - bw * by) / 2.0) as f32, ((h - bh * by) / 2.0) as f32));
        sn.scale(by as f32, by as f32);
        // the case; the light shows between the keys
        rect(0.0, 3.0, bw, bh, 9.0, &rgba("rgba(20,30,34,.28)"));
        rect(0.0, 0.0, bw, bh, 9.0, &rgba("#2a2f33"));
        if let Some((c, part)) = &self.glow {
            rect(3.0, 3.0, bw - 6.0, bh - 6.0, 7.0, &c.with_alpha(part * 0.9));
        }
        let ink = rgba(k.key_ink);
        for (code, x, kw, row, t, second, lit) in &self.keys {
            let down = self.down.contains(code);
            let (y, h) = if *row == 0 { (EDGE, TOP - 3.0) } else { (EDGE + TOP + (*row as f64 - 1.0) * ROW, ROW - 3.0) };
            let (y, lit) = (y + f64::from(u8::from(down)) * 1.3, &(*lit || down));
            let (x, w) = (EDGE + x * Q + 1.2, kw * Q - 2.4);
            let (top, side, c) = if *lit { (rgba(k.lit), rgba(k.lit_side), rgba(k.lit_ink)) } else { (rgba(k.key), rgba(k.key_side), ink) };
            rect(x, y + 1.6, w, h - 1.0, 3.6, &side);
            rect(x, y, w, h - 1.0, 3.6, &top);
            let mid = y + (h - 1.0) / 2.0;
            let word = t.chars().count() > 1;
            if second.is_empty() {
                text(x + w / 2.0, mid, t, if *row == 0 { 7.0 } else if word { 8.5 } else { 10.0 }, w - 3.0, &c);
            } else {
                text(x + w * 0.33, mid - 2.5, t, 9.0, w * 0.5, &c);
                text(x + w * 0.7, mid + 3.0, second, 9.0, w * 0.5, &rgba(if *lit { k.lit_ink } else { "#17707c" }));
            }
        }
        sn.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_are_as_wide_as_each_other() {
        let mut seen = HashSet::new();
        for r in ROWS {
            assert_eq!(r.iter().map(|k| u32::from(k.1)).sum::<u32>(), 60);
            assert!(r.iter().filter(|k| k.0 != 0).all(|k| seen.insert(k.0)));
        }
        // every key a change can touch is drawn
        assert!([CAPS, LSHIFT, RSHIFT, LCTRL, RCTRL, LALT, RALT, LWIN, RWIN, MENU, SPACE].iter().all(|c| seen.contains(c)));
    }
}
