//! The drawings: display lists made from the design by `tools/pack.py` (data/<machine>.txt).
//!
//! A line of a list is `variants|command`; an empty `variants` = all of them, else a hexadecimal bit
//! mask. Commands: `K path` clip, `k` end of clip, `G alpha` group, `g` end of group and
//! `E fill fill-opacity stroke stroke-width stroke-opacity extras path`. Extras, separated by `;`:
//! `e` even-odd, `r` round caps, `j` round joins, `d on,off` dashes, `b matrix` the box of the
//! element as a matrix from the unit square (gradients, battery charge), `l dx,dy` the outline pulled
//! along that way (the walls of a body), `m matrix` path and stroke are in their own plane.
//! Paths are relative whole numbers (`m l c z`), `Q` to the unit.
use super::Build;
use andalus_core::shape::{Part, Shape};

/// Path units per unit of the drawing.
pub const Q: f64 = 50.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Move(f64, f64),
    Line(f64, f64),
    Curve(f64, f64, f64, f64, f64, f64),
    Close,
}

/// Where a part's label stands and what its line points at, in units of the drawing.
#[derive(Debug, Clone, Copy)]
pub struct Spot {
    pub part: Part,
    pub right: bool,
    pub at: (f64, f64),
    pub y: f64,
    /// where the line bends, when the design says so
    pub bend: Option<f64>,
}

/// The outline of a part.
#[derive(Debug, Clone, Copy)]
pub struct Area {
    pub part: Part,
    /// only what is seen through the side of the case
    pub clipped: bool,
    pub path: &'static str,
}

/// One variant of a machine: its place on the stage, its floor, its parts.
#[derive(Debug, Clone, Default)]
pub struct Machine {
    data: &'static str,
    bit: u32,
    /// place and scale in the design's stage of 880×848
    pub x: f64,
    pub y: f64,
    pub off: f64,
    pub k: f64,
    /// the scale the light was tuned for
    pub k0: f64,
    /// sine of the height it is seen from
    pub s: f64,
    /// height of the line where it stands
    pub f0: f64,
    pub reach: f64,
    /// seen from above: a flat machine
    pub flat: bool,
    pub aio: bool,
    /// the line where it stands: left end, near corner, right end; and the middle of its footprint
    pub floor: [(f64, f64); 4],
    pub solids: Vec<Vec<[f64; 3]>>,
    pub foot: &'static str,
    /// the opening in the side of the case
    pub window: Option<&'static str>,
    pub spots: Vec<Spot>,
    pub areas: Vec<Area>,
    /// more of a part, seen only on its own page (the fans inside the case)
    pub inside: Vec<Area>,
    pub marks: Vec<(Part, (f64, f64))>,
}

fn data(s: Shape) -> &'static str {
    match s {
        Shape::Tower => include_str!("data/tower.txt"),
        Shape::Laptop => include_str!("data/laptop.txt"),
        Shape::Mini => include_str!("data/mini.txt"),
        Shape::Handheld => include_str!("data/handheld.txt"),
        Shape::AllInOne => include_str!("data/aio.txt"),
        Shape::Neutral => include_str!("data/neutral.txt"),
    }
}

/// The variant to look for: (separate graphics, its fans, case fans, graphics awake).
fn wanted(b: Build, awake: bool) -> [u8; 4] {
    match b.shape {
        // a card that does not tell its fans is drawn as one of middle length
        Shape::Tower => [b.gpu as u8, if !b.gpu { 0 } else if b.gpu_fans == 0 { 2 } else { b.gpu_fans.min(3) }, b.case_fans.min(3), 0],
        Shape::Laptop => [b.gpu as u8, 0, b.case_fans.min(2), (awake && b.gpu) as u8],
        Shape::Neutral => [b.gpu as u8, 0, 1, 0],
        _ => [0, 0, 1, 0],
    }
}

fn nums(s: &str) -> Vec<f64> {
    s.split(' ').filter_map(|n| n.parse().ok()).collect()
}

impl Machine {
    pub fn new(b: Build, awake: bool) -> Machine {
        let mut m = Machine { data: data(b.shape), aio: b.shape == Shape::AllInOne, ..Default::default() };
        let want = wanted(b, awake);
        let mut here = false;
        for l in m.data.lines() {
            let (c, rest) = l.split_once(' ').unwrap_or((l, ""));
            if c == "V" {
                let mut v = rest.split(' ');
                let bit: u32 = v.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                let got: Vec<u8> = v.filter_map(|p| p.split_once('=').and_then(|(_, n)| n.parse().ok())).collect();
                here = got == want;
                if here {
                    m.bit = 1 << bit;
                }
            } else if c == "=" {
                break;
            } else if here {
                m.read(c, rest);
            }
        }
        m
    }

    fn read(&mut self, c: &str, rest: &'static str) {
        match c {
            "N" => {
                if let [x, y, off, k, k0, s, f0, reach, up] = nums(rest)[..] {
                    (self.x, self.y, self.off, self.k, self.k0, self.s, self.f0, self.reach, self.flat) = (x, y, off, k, k0, s, f0, reach, up > 0.0);
                }
            }
            "G" => {
                for (p, n) in self.floor.iter_mut().zip(nums(rest).as_chunks::<2>().0) {
                    *p = (n[0] / Q, n[1] / Q);
                }
            }
            "S" => self.solids.push(nums(rest).as_chunks::<3>().0.to_vec()),
            "O" => self.foot = rest,
            "I" => self.window = Some(rest),
            "T" | "A" | "B" | "M" => {
                let (id, rest) = rest.split_once(' ').unwrap_or((rest, ""));
                let Some(part) = Part::from_id(id) else { return };
                match c {
                    "T" => {
                        if let [x, y, line, bend] = nums(rest)[..] {
                            self.spots.push(Spot { part, right: rest.starts_with('r'), at: (x / Q, y / Q), y: line / Q, bend: (bend != 0.0).then_some(bend / Q) });
                        }
                    }
                    "M" => {
                        if let [x, y] = nums(rest)[..] {
                            self.marks.push((part, (x / Q, y / Q)));
                        }
                    }
                    _ => {
                        let Some((clipped, path)) = rest.split_once(' ') else { return };
                        let a = Area { part, clipped: clipped == "1", path };
                        if c == "A" { self.areas.push(a) } else { self.inside.push(a) }
                    }
                }
            }
            _ => {}
        }
    }

    /// The commands of one of the lists: "body", "mirror" or "lights".
    pub fn list(&self, name: &str) -> impl Iterator<Item = &'static str> {
        let bit = self.bit;
        let head = format!("= {name}");
        self.data.lines().skip_while(move |l| *l != head).skip(1).take_while(|l| !l.starts_with('=')).filter_map(move |l| {
            let (v, c) = l.split_once('|')?;
            (v.is_empty() || u32::from_str_radix(v, 16).is_ok_and(|v| v & bit != 0)).then_some(c)
        })
    }

    /// A point of the machine (millimetres: along, up, across) on the drawing plane.
    pub fn at(&self, [u, v, w]: [f64; 3]) -> (f64, f64) {
        let (s, c) = 31f64.to_radians().sin_cos();
        (u * c - w * s, -v * (1.0 - self.s * self.s).sqrt() + (u * s + w * c) * self.s)
    }
}

/// The steps of a path, in units of the drawing.
pub fn segments(path: &str) -> Vec<Seg> {
    let b = path.as_bytes();
    let (mut i, mut out) = (0, Vec::with_capacity(path.len() / 8));
    let (mut x, mut y, mut sx, mut sy) = (0i32, 0i32, 0i32, 0i32);
    let num = |i: &mut usize| {
        while b.get(*i) == Some(&b' ') {
            *i += 1;
        }
        let neg = b.get(*i) == Some(&b'-');
        *i += neg as usize;
        let mut n = 0i32;
        while let Some(d) = b.get(*i).filter(|d| d.is_ascii_digit()) {
            n = n.wrapping_mul(10).wrapping_add((d - b'0') as i32);
            *i += 1;
        }
        if neg { -n } else { n }
    };
    let f = |n: i32| n as f64 / Q;
    while i < b.len() {
        let c = b[i];
        i += 1;
        match c {
            b'm' | b'l' => {
                x += num(&mut i);
                y += num(&mut i);
                if c == b'm' {
                    (sx, sy) = (x, y);
                    out.push(Seg::Move(f(x), f(y)));
                } else {
                    out.push(Seg::Line(f(x), f(y)));
                }
            }
            b'c' => {
                let mut p = [0i32; 6];
                for (k, v) in p.iter_mut().enumerate() {
                    *v = num(&mut i) + if k % 2 == 0 { x } else { y };
                }
                (x, y) = (p[4], p[5]);
                out.push(Seg::Curve(f(p[0]), f(p[1]), f(p[2]), f(p[3]), f(p[4]), f(p[5])));
            }
            b'z' => {
                (x, y) = (sx, sy);
                out.push(Seg::Close);
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_machine_has_a_drawing() {
        for shape in Shape::ALL {
            for n in 0..64u8 {
                let b = Build { shape, gpu: n & 1 > 0, gpu_fans: (n >> 1) & 3, case_fans: (n >> 3) & 3 };
                let m = Machine::new(b, n & 32 > 0);
                assert!(m.k > 0.0 && !m.solids.is_empty(), "{b:?}");
                for l in ["body", "mirror"] {
                    assert!(m.list(l).count() > 5, "{b:?} {l}");
                }
                for p in [Part::Cpu, Part::Ram, Part::Disk] {
                    assert!(m.spots.iter().any(|s| s.part == p) && m.areas.iter().any(|a| a.part == p), "{b:?} {p:?}");
                }
                assert!(m.areas.iter().chain(&m.inside).all(|a| segments(a.path).len() > 2), "{b:?}");
            }
        }
    }
}
