//! Every colour of the drawing of the PC (data/colors.txt, made by `tools/colors.js` from the design).
use crate::theme::Look;
use std::collections::HashMap;

pub type Rgba = [f64; 4];

/// The colours of one look.
pub struct Colors {
    /// light falls on it only from lamps
    pub dark: bool,
    scene: HashMap<&'static str, Rgba>,
    body: HashMap<&'static str, Rgba>,
}

fn hex(s: &str) -> Rgba {
    let v = u32::from_str_radix(s, 16).unwrap_or(0);
    let v = if s.len() == 8 { v } else { v << 8 | 0xff };
    [v >> 24, v >> 16 & 0xff, v >> 8 & 0xff, v & 0xff].map(|c| c as f64 / 255.0)
}

impl Colors {
    pub fn new(look: Look) -> Colors {
        let mut c = Colors { dark: look.dark(), scene: HashMap::new(), body: HashMap::new() };
        for l in include_str!("data/colors.txt").lines().filter(|l| !l.starts_with('#')) {
            let mut w = l.split(' ');
            let (Some(place), Some(name), Some(v)) = (w.next(), w.next(), w.nth(look.of([1, 0, 2, 3]))) else { continue };
            if place == "body" { &mut c.body } else { &mut c.scene }.insert(name, hex(v));
        }
        c
    }

    pub fn scene(&self, name: &str) -> Rgba {
        self.scene.get(name).copied().unwrap_or([1.0, 0.0, 1.0, 1.0])
    }

    /// A colour of the machine itself.
    pub fn face(&self, name: &str) -> Rgba {
        self.body.get(name).copied().unwrap_or_else(|| self.scene(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_names_the_same_colours() {
        let [d, n, e, p] = Look::ALL.map(Colors::new);
        assert!(n.scene.len() > 20 && n.body.len() > 10);
        assert!(n.scene.keys().all(|k| d.scene.contains_key(k)) && n.body.keys().all(|k| d.body.contains_key(k)));
        assert!(n.scene.keys().all(|k| e.scene.contains_key(k)) && n.body.keys().all(|k| e.body.contains_key(k)));
        assert_ne!(n.scene("acc"), d.scene("acc"));
        assert_ne!(n.scene("acc"), e.scene("acc"));
        assert!(n.scene.keys().all(|k| p.scene.contains_key(k)) && n.body.keys().all(|k| p.body.contains_key(k)));
        assert_ne!(e.scene("acc"), p.scene("acc"));
    }
}
