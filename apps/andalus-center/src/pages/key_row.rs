//! A few keys of a layout, drawn as they are on the desk, to compare with one's own keyboard
//! ("Which keyboard do you have?"). What stands on them is the compiled layout ([`crate::keymap`]).
use super::canvas::Canvas;
use crate::keymap;
use crate::pic::{desk, Scene};
use adw::prelude::*;

/// A key, in rem.
const KEY: f64 = 1.55;
const GAP: f64 = 0.22;
/// Between the row of digits and that of letters.
const PART: f64 = 0.75;

/// The key left of 1, then 1 2 3, then the first letters. Never mirrored: it is a keyboard.
pub fn build(code: &str, variant: &str) -> Canvas {
    let keys = keymap::row(code, variant, &keymap::COMPARE);
    let words = keys.iter().filter(|k| !k.is_empty()).cloned().collect::<Vec<_>>().join(" ");
    let n = keys.len() as f64;
    let c = Canvas::new(n * KEY + (n - 2.0) * GAP + PART, KEY + 0.2, move |sn, of, w, _| {
        let (s, k) = (Scene::on(sn, of), desk());
        let u = w / (n * KEY + (n - 2.0) * GAP + PART);
        let mut x = 0.0;
        for (i, t) in keys.iter().enumerate() {
            x += match i {
                0 => 0.0,
                4 => PART * u,
                _ => GAP * u,
            };
            let a = KEY * u;
            // (the one that tells them apart)
            let (top, side, ink) = if i == 0 { (k.lit, k.lit_side, k.lit_ink) } else { (k.key, k.key_side, k.key_ink) };
            s.rect(x, 0.16 * u, a, a, 0.3 * u, side);
            s.rect(x, 0.0, a, a, 0.3 * u, top);
            // (a single stroke of tatweel is a dot at this size)
            let t = if t == "ـ" { "ـــ" } else { t };
            s.text(x + a / 2.0, a / 2.0, t, "IBM Plex Sans, IBM Plex Sans Arabic", 0.92 * u, ink);
            x += a;
        }
    });
    c.set_direction(gtk::TextDirection::Ltr);
    c.set_halign(gtk::Align::Start);
    c.set_valign(gtk::Align::Center);
    c.say(&words);
    c
}
