//! Every colour of the drawing of the PC (data/colors.txt, made by `tools/colors.js` from the design).
use std::collections::HashMap;

pub type Rgba = [f64; 4];

/// The colours of one look, by night or by day.
pub struct Colors {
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
    pub fn new(dark: bool) -> Colors {
        let mut c = Colors { dark, scene: HashMap::new(), body: HashMap::new() };
        for l in include_str!("data/colors.txt").lines().filter(|l| !l.starts_with('#')) {
            let mut w = l.split(' ');
            let (Some(place), Some(name), Some(v)) = (w.next(), w.next(), w.nth(usize::from(!dark))) else { continue };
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
    fn night_and_day_name_the_same_colours() {
        let (n, d) = (Colors::new(true), Colors::new(false));
        assert!(n.scene.len() > 20 && n.body.len() > 10);
        assert!(n.scene.keys().all(|k| d.scene.contains_key(k)) && n.body.keys().all(|k| d.body.contains_key(k)));
        assert_ne!(n.scene("acc"), d.scene("acc"));
    }
}
