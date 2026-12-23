//! Every colour of the stage, resolved from the design (data/colors.txt, made by `tools/pack.py`).
use crate::theme::Palette;
use std::collections::HashMap;

pub type Rgba = [f64; 4];

/// The colours of one look: a colour set, dark or light, lamp on or off.
pub struct Colors {
    pub dark: bool,
    scene: HashMap<&'static str, Rgba>,
    /// body, body of a flat machine, mirror image, mirror image of a flat machine
    faces: [HashMap<&'static str, Rgba>; 4],
}

fn hex(s: &str) -> Rgba {
    let v = u32::from_str_radix(s, 16).unwrap_or(0);
    let v = if s.len() == 8 { v } else { v << 8 | 0xff };
    [v >> 24, v >> 16 & 0xff, v >> 8 & 0xff, v & 0xff].map(|c| c as f64 / 255.0)
}

impl Colors {
    pub fn new(p: Palette, dark: bool, lit: bool) -> Colors {
        let col = Palette::ALL.iter().position(|x| *x == p).unwrap_or(0) * 4 + if dark { 0 } else { 2 } + usize::from(!lit);
        let mut c = Colors { dark, scene: HashMap::new(), faces: Default::default() };
        for l in include_str!("data/colors.txt").lines().filter(|l| !l.starts_with('#')) {
            let mut w = l.split(' ');
            let (Some(place), Some(name), Some(v)) = (w.next(), w.next(), w.nth(col)) else { continue };
            // a block names only what differs from the block before it
            let from = match place {
                "body" => 0,
                "flatbody" => 1,
                "mirror" => 2,
                "flatmirror" => 3,
                _ => {
                    c.scene.insert(name, hex(v));
                    continue;
                }
            };
            for f in &mut c.faces[from..] {
                f.insert(name, hex(v));
            }
        }
        c
    }

    pub fn scene(&self, name: &str) -> Rgba {
        self.scene.get(name).copied().unwrap_or([1.0, 0.0, 1.0, 1.0])
    }

    /// A colour of the machine itself.
    pub fn face(&self, name: &str, flat: bool, mirror: bool) -> Rgba {
        self.faces[flat as usize + 2 * mirror as usize].get(name).copied().unwrap_or_else(|| self.scene(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_set_has_its_own_colours() {
        for dark in [true, false] {
            for lit in [true, false] {
                let all: Vec<_> = Palette::ALL.iter().map(|p| Colors::new(*p, dark, lit).scene("acc")).collect();
                for (i, a) in all.iter().enumerate() {
                    assert!(!all[..i].contains(a), "set {i}");
                }
            }
        }
    }
}
