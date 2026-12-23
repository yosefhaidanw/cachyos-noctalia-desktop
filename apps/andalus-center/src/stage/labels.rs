//! Where the machine, the lamp and the labels stand, for any size of the stage. Labels never cover
//! each other: they move along their side, then drop what matters least; on a very narrow stage they
//! stand in rows above and below the machine.
use super::list::{Machine, Spot};
use super::paint::{hull, Place};
use super::{Tag, Tone};
use andalus_core::shape::Part;
use gtk::{gsk, pango};

/// What a text is painted with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ink {
    Name,
    Value,
    Sub,
    Alarm,
}

pub struct Text {
    pub layout: pango::Layout,
    pub x: f64,
    pub y: f64,
    pub ink: Ink,
}

pub struct Label {
    pub part: Part,
    pub quiet: bool,
    pub alarm: bool,
    pub line: gsk::Path,
    pub dot: (f64, f64),
    pub texts: Vec<Text>,
    /// left, top, length, how much of it is full
    pub bar: Option<(f64, f64, f64, f64)>,
    /// x, y, width, height of the whole label
    pub frame: [f64; 4],
    pub right: bool,
}

#[derive(Default)]
pub struct Scene {
    pub place: Place,
    pub labels: Vec<Label>,
    /// small dots, lines and marks
    pub small: bool,
}

/// The room there is: the whole widget, the bar that lies over its top, the band kept free below.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub w: f64,
    pub h: f64,
    pub top: f64,
    pub bottom: f64,
}

/// Below this width the labels leave the sides of the machine.
const NARROW: f64 = 470.0;

struct Font {
    name: f64,
    value: f64,
    word: f64,
    sub: f64,
    /// heights of the lines
    name_h: f64,
    value_h: f64,
    sub_h: f64,
    /// from the line of the label down to its small print
    under: f64,
}

fn arabic(c: char) -> bool {
    matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

/// Numbers, units and Latin names keep their own order inside Arabic text.
pub fn isolate(s: &str) -> String {
    if s.chars().any(|c| ('\u{2066}'..='\u{2069}').contains(&c)) {
        return s.to_string();
    }
    let mut out = String::new();
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        let core = run.trim_matches(|c: char| c.is_whitespace() || "،,.:؛()«»".contains(c));
        if core.chars().any(|c| c.is_ascii_alphanumeric()) {
            let at = run.find(core).unwrap_or(0);
            out.push_str(&format!("{}\u{2066}{core}\u{2069}{}", &run[..at], &run[at + core.len()..]));
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in s.chars() {
        if arabic(c) {
            flush(&mut run, &mut out);
            out.push(c);
        } else {
            run.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// A model's name without the words that say least, for a narrow label.
fn shorter(s: &str) -> Option<String> {
    let less = ["AMD ", "Intel(R) ", "Intel ", "NVIDIA ", "GeForce ", "Core(TM) ", "(R)", "(TM)"].iter().fold(s.to_string(), |s, w| s.replace(w, ""));
    let less = less.split(" with ").next().unwrap_or("").replace(" Processor", "");
    (less != s && !less.trim().is_empty()).then_some(less)
}

struct Writer<'a> {
    new: &'a dyn Fn(&str) -> pango::Layout,
    rtl: bool,
}

impl Writer<'_> {
    fn layout(&self, s: &str, px: f64, weight: pango::Weight) -> pango::Layout {
        let text = if self.rtl { isolate(s) } else { s.to_string() };
        let l = (self.new)(&text);
        l.set_auto_dir(false);
        l.set_single_paragraph_mode(true);
        let mut f = l.context().font_description().unwrap_or_default();
        f.set_absolute_size(px * pango::SCALE as f64);
        f.set_weight(weight);
        l.set_font_description(Some(&f));
        l
    }

    fn width(l: &pango::Layout) -> f64 {
        l.extents().1.width() as f64 / pango::SCALE as f64
    }

    /// The text no wider than `w`: a model loses its maker first, then the middle is left out.
    fn fit(&self, s: &str, px: f64, weight: pango::Weight, w: f64) -> pango::Layout {
        let mut l = self.layout(s, px, weight);
        if Self::width(&l) > w {
            if let Some(s) = shorter(s) {
                l = self.layout(&s, px, weight);
            }
            if Self::width(&l) > w {
                l.set_ellipsize(pango::EllipsizeMode::Middle);
                l.set_width((w * pango::SCALE as f64) as i32);
            }
        }
        l
    }

    /// The text at a height, against the side where reading starts.
    fn put(&self, layout: pango::Layout, x: f64, w: f64, y: f64, h: f64, ink: Ink) -> Text {
        let r = layout.extents().1;
        let s = pango::SCALE as f64;
        let (rx, rw, rh) = (r.x() as f64 / s, r.width() as f64 / s, r.height() as f64 / s);
        let left = if self.rtl { x + w - rw } else { x };
        Text { layout, x: left - rx, y: y + (h - rh) / 2.0, ink }
    }
}

/// Heights along one side, kept in order and apart, as near to the wished ones as possible.
fn spread(want: &[(f64, f64, f64)], gap: f64, top: f64, bottom: f64) -> Vec<f64> {
    // every label as a distance from the first; labels that push each other move as one block
    let mut off = vec![0.0; want.len()];
    for i in 1..want.len() {
        off[i] = off[i - 1] + want[i - 1].2 + gap + want[i].1;
    }
    let mut blocks: Vec<(f64, usize)> = vec![];
    for (w, o) in want.iter().zip(&off) {
        blocks.push((w.0 - o, 1));
        while let [.., a, b] = blocks[..] {
            if a.0 <= b.0 {
                break;
            }
            blocks.truncate(blocks.len() - 2);
            blocks.push(((a.0 * a.1 as f64 + b.0 * b.1 as f64) / (a.1 + b.1) as f64, a.1 + b.1));
        }
    }
    let (Some(first), Some(last)) = (want.first(), want.last()) else { return vec![] };
    let lo = top + first.1;
    let hi = (bottom - last.2 - off[off.len() - 1]).max(lo);
    blocks.iter().flat_map(|b| std::iter::repeat_n(b.0.clamp(lo, hi), b.1)).zip(&off).map(|(z, o)| z + o).collect()
}

/// The outline of the machine on the stage.
fn outline(m: &Machine, p: &Place) -> Vec<(f64, f64)> {
    hull(m.solids.iter().flatten().map(|q| m.at(*q)).map(|(x, y)| (p.x + x * p.k, p.y + y * p.k)).collect())
}

/// How far the machine reaches to the left and right between two heights.
fn reach(o: &[(f64, f64)], y0: f64, y1: f64) -> Option<(f64, f64)> {
    let mut r: Option<(f64, f64)> = None;
    let mut add = |x: f64| r = Some(r.map_or((x, x), |(a, b)| (a.min(x), b.max(x))));
    for (i, &a) in o.iter().enumerate() {
        let b = o[(i + 1) % o.len()];
        let (a, b) = if a.1 <= b.1 { (a, b) } else { (b, a) };
        let (t0, t1) = (a.1.max(y0), b.1.min(y1));
        if t0 > t1 {
            continue;
        }
        for y in [t0, t1] {
            add(if b.1 - a.1 < 1e-6 { a.0 } else { a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1) });
        }
    }
    r
}

fn path(pts: &[(f64, f64)]) -> gsk::Path {
    let b = gsk::PathBuilder::new();
    for (i, p) in pts.iter().enumerate() {
        if i == 0 { b.move_to(p.0 as f32, p.1 as f32) } else { b.line_to(p.0 as f32, p.1 as f32) }
    }
    b.to_path()
}

/// Put everything in its place. `new` makes an empty layout in the font of the widget.
pub fn arrange(m: &Machine, room: Room, tags: &[Tag], rtl: bool, new: &dyn Fn(&str) -> pango::Layout) -> Scene {
    let wr = Writer { new, rtl };
    let mut tags: Vec<(&Tag, Spot)> = tags.iter().filter_map(|t| Some((t, *m.spots.iter().find(|s| s.part == t.part)?))).collect();
    tags.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    if room.w < NARROW { rows(m, room, &tags, &wr) } else { sides(m, room, &tags, &wr) }
}

/// The texts of one label on its line at `y`: name and value above it, small print and bar below.
fn write(wr: &Writer, f: &Font, t: &Tag, subs: &[&String], bar: bool, x: f64, w: f64, y: f64) -> (Vec<Text>, Option<(f64, f64, f64, f64)>) {
    use pango::Weight;
    let word = matches!(t.tone, Tone::Quiet | Tone::Word);
    let alarm = t.tone == Tone::Alarm;
    let (px, weight) = if word { (f.word, Weight::Semibold) } else { (f.value, Weight::Medium) };
    let mut v = wr.layout(&t.value, px, weight);
    let wide = Writer::width(&v);
    if wide > w {
        // a long value: smaller letters first
        v = wr.fit(&t.value, (px * w / wide * 0.99).max(px * 0.62), weight, w);
    }
    let base = y - 5.0;
    let mut texts = vec![
        wr.put(wr.fit(&t.name, f.name, Weight::Normal, w), x, w, base - f.value_h - 3.0 - f.name_h, f.name_h, Ink::Name),
        wr.put(v, x, w, base - f.value_h, f.value_h, if alarm { Ink::Alarm } else if word { Ink::Sub } else { Ink::Value }),
    ];
    let mut at = y + f.under + 1.0;
    for s in subs {
        texts.push(wr.put(wr.fit(s, f.sub, if alarm { Weight::Semibold } else { Weight::Normal }, w), x, w, at, f.sub_h, if alarm { Ink::Alarm } else { Ink::Sub }));
        at += f.sub_h;
    }
    let bar = t.bar.filter(|_| bar).map(|v| (x, at + 11.0, w, if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }));
    (texts, bar)
}

/// The usual stage: labels at the left and right of the machine.
fn sides(m: &Machine, room: Room, tags: &[(&Tag, Spot)], wr: &Writer) -> Scene {
    let sh = room.h - room.top;
    let kf = (room.w / 880.0).min(sh / 848.0);
    let small = kf < 0.84;
    // more height than the drawing needs: the machine stands a little lower, not in the middle
    let extra = (sh - 848.0 * kf - 60.0).max(0.0);
    let big = kf.max(1.0);
    let lamp = if m.flat { 42.0 } else { 34.0 } * if small { 0.85 } else { big } + extra * 0.12;
    let place = Place {
        w: room.w,
        h: room.h,
        x: room.w / 2.0 + m.x * kf,
        y: room.top + m.y * kf + m.off * (sh - extra) / 848.0 + extra * 0.4,
        k: m.k * kf,
        size: kf,
        lamp: (room.w / 2.0, room.top + lamp, if kf > 1.0 { 58.0 * kf } else { (63.0 * kf).clamp(34.0, 58.0) }),
        end: (room.bottom > 0.0).then_some(room.h - room.bottom),
    };
    // letters grow slower than the drawing
    let g = 1.0 + (big - 1.0) * 0.4;
    let f = if small {
        Font { name: 14.0, value: 25.0, word: 20.0, sub: 13.5, name_h: 19.6, value_h: 28.7, sub_h: 20.2, under: 4.0 }
    } else {
        Font { name: 14.0 * g, value: 31.0 * g, word: 25.0 * g, sub: 13.5 * g, name_h: 19.6 * g, value_h: 35.6 * g, sub_h: 20.2 * g, under: 7.0 }
    };
    let up = f.name_h + 3.0 + f.value_h + 5.0;
    let edge = if small { 16.0 } else { 28.0 };
    let normal = if small { 112.0 } else { 150.0 * g };
    let gap = if small { 6.0 } else { 10.0 };
    let body = outline(m, &place);
    let mut out = Scene { place, labels: vec![], small };
    for right in [false, true] {
        let mine: Vec<&(&Tag, Spot)> = tags.iter().filter(|t| t.1.right == right).collect();
        if mine.is_empty() {
            continue;
        }
        // what fits: everything, the last line of the small print only, no bar, no small print
        let (top, bottom) = (room.top + 8.0, room.h - room.bottom - 6.0);
        let subs = |t: &Tag, level: u8| -> usize {
            match level {
                0 => 0,
                1 | 2 => t.sub.len().saturating_sub(1),
                _ if t.tone == Tone::Alarm => t.sub.len().saturating_sub(1),
                _ => t.sub.len(),
            }
        };
        let below = |t: &Tag, level: u8| -> f64 {
            let n = t.sub.len() - subs(t, level);
            let print = if n > 0 { f.under + 1.0 + n as f64 * f.sub_h } else { 2.0 };
            if t.bar.is_some() && level < 2 { print.max(f.under + 1.0) + 16.0 } else { print }
        };
        let mut level = small as u8;
        while level < 3 && mine.iter().map(|t| up + below(t.0, level)).sum::<f64>() + gap * (mine.len() - 1) as f64 > bottom - top {
            level += 1;
        }
        let want: Vec<(f64, f64, f64)> = mine.iter().map(|t| (place.y + t.1.y * place.k, up, below(t.0, level))).collect();
        let ys = spread(&want, gap, top, bottom);
        // one width for the side: what the texts want, as far as the machine leaves room
        let free = ys
            .iter()
            .zip(&want)
            .filter_map(|(y, l)| reach(&body, y - l.1, y + l.2))
            .map(|(a, b)| if right { room.w - edge - 10.0 - b } else { a - edge - 10.0 })
            .fold(room.w / 2.0 - edge, f64::min);
        let wish = mine
            .iter()
            .flat_map(|(t, _)| t.sub[subs(t, level)..].iter().map(|s| Writer::width(&wr.layout(&shorter(s).unwrap_or_else(|| s.clone()), f.sub, pango::Weight::Normal))).chain([Writer::width(&wr.layout(&t.name, f.name, pango::Weight::Normal))]))
            .fold(normal, f64::max);
        let w = wish.min(free).max(78.0);
        let x = if right { room.w - edge - w } else { edge };
        for ((t, spot), (y, l)) in mine.into_iter().zip(ys.iter().zip(&want)) {
            let y = y.floor() + 0.5;
            let at = (place.x + spot.at.0 * place.k, place.y + spot.at.1 * place.k);
            // the line leaves the part at a slant and reaches the label level
            let slant = ((y - at.1).abs() * 0.66).clamp(14.0, 170.0);
            let bend = spot.bend.filter(|_| !small).map(|b| place.x + b * place.k);
            let bend = if right { bend.unwrap_or(at.0 + slant).min(x - 10.0) } else { bend.unwrap_or(at.0 - slant).max(x + w + 10.0) };
            let line = path(&[at, (bend, y), (if right { room.w - edge } else { edge }, y)]);
            let (texts, bar) = write(wr, &f, t, &t.sub[subs(t, level)..].iter().collect::<Vec<_>>(), level < 2, x, w, y);
            out.labels.push(Label { part: t.part, quiet: t.tone == Tone::Quiet, alarm: t.tone == Tone::Alarm, line, dot: at, texts, bar, frame: [x - 6.0, y - up, w + 12.0, up + l.2 + 2.0], right });
        }
    }
    out
}

/// A very narrow stage: two labels above the machine, the others in pairs below it.
fn rows(m: &Machine, room: Room, tags: &[(&Tag, Spot)], wr: &Writer) -> Scene {
    let f = Font { name: 13.0, value: 22.0, word: 18.0, sub: 13.0, name_h: 18.0, value_h: 26.0, sub_h: 19.0, under: 4.0 };
    let (edge, half) = (14.0, 24.0);
    let up = f.name_h + 3.0 + f.value_h + 5.0;
    let mid = room.w / 2.0;
    let w = mid - half - 10.0 - edge;
    let floor = room.h - room.bottom - 8.0;
    let step = up + 12.0;
    let below = tags.len().saturating_sub(2).div_ceil(2);
    let head = room.top + if tags.is_empty() { 40.0 } else { 10.0 + up };
    let (y0, y1) = (head + 12.0, floor - below as f64 * step - 10.0);
    // as large as the room between the rows allows
    let o = outline(m, &Place { k: 1.0, ..Default::default() });
    let ext = |g: fn(&(f64, f64)) -> f64| (o.iter().map(g).fold(f64::MAX, f64::min), o.iter().map(g).fold(f64::MIN, f64::max));
    let ((ox0, ox1), (oy0, oy1)) = (ext(|p| p.0), ext(|p| p.1));
    let k = ((room.w - 2.0 * edge) / (ox1 - ox0).max(1.0)).min((y1 - y0) / (oy1 - oy0).max(1.0)).max(0.1);
    let place = Place {
        w: room.w,
        h: room.h,
        x: mid - (ox0 + ox1) / 2.0 * k,
        y: y0 + (y1 - y0 - (oy1 - oy0) * k) / 2.0 - oy0 * k,
        k,
        size: k / m.k,
        lamp: (mid, room.top + 24.0, half),
        end: Some(y1 + if below > 0 { 24.0 } else { 60.0 }),
    };
    let mut out = Scene { place, labels: vec![], small: true };
    for (r, pair) in tags.chunks(2).enumerate() {
        let mut pair = pair.to_vec();
        pair.sort_by(|a, b| a.1.at.0.total_cmp(&b.1.at.0));
        for (i, (t, spot)) in pair.iter().enumerate() {
            let right = if pair.len() == 1 { spot.right } else { i == 1 };
            let y = if r == 0 { head } else { floor - 4.0 - (below - r) as f64 * step }.floor() + 0.5;
            let at = (place.x + spot.at.0 * k, place.y + spot.at.1 * k);
            let x = if right { room.w - edge - w } else { edge };
            // up through the free middle, beside the labels of the rows between
            let lane = 6.0 + 6.0 * (below - r.min(below)) as f64;
            let gx = if right { mid + lane } else { mid - lane };
            let end = if right { room.w - edge } else { edge };
            let line = if r > 0 { path(&[at, (gx, y1 + 8.0), (gx, y), (end, y)]) } else { path(&[at, (if right { x - 8.0 } else { x + w + 8.0 }, y), (end, y)]) };
            let (texts, bar) = write(wr, &f, t, &[], false, x, w, y);
            out.labels.push(Label { part: t.part, quiet: t.tone == Tone::Quiet, alarm: t.tone == Tone::Alarm, line, dot: at, texts, bar, frame: [x - 6.0, y - up, w + 12.0, up + 4.0], right });
        }
    }
    out
}
