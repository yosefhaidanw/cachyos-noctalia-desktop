//! The taskbar in small: the six Andalus styles (data/bars) as Noctalia draws them, at the chosen
//! edge, in the chosen size, and as it hides.
use super::{fill, glass, line, mix, on, rect, At, Desk, Node, Pen};
use crate::preview::{self, Rgb};
use gtk::cairo;
use gtk::prelude::*;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hides {
    /// as the style does it: it is there
    No,
    Smart,
    Auto,
}

/// What a taskbar is asked to be.
#[derive(Clone, Debug)]
pub struct Taskbar {
    pub style: String,
    pub edge: Option<Edge>,
    pub size: f64,
    pub hides: Hides,
}

/// What lies on a strip.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    /// search, wallpaper, load
    Tools,
    Apps,
    /// network, sound
    Signs,
    Clock,
    /// the mark at the beginning of a menu bar
    Mark,
}

/// One surface of the taskbar, with groups at its beginning, in its middle and at its end.
#[derive(Clone, Debug)]
pub struct Strip {
    pub at: At,
    pub edge: Edge,
    pub round: f64,
    pub alpha: f64,
    /// each group on a ground of its own
    pub capsules: bool,
    pub border: bool,
    pub items: Vec<(Item, f64)>,
    /// how large the signs and icons are
    pub scale: f64,
}

/// How long a group is, along the bar.
fn long(i: Item, upright: bool, k: f64) -> f64 {
    k * match i {
        Item::Tools => 52.0,
        Item::Apps => 5.0 * STEP,
        Item::Signs => 36.0,
        Item::Clock if upright => 30.0,
        Item::Clock => 42.0,
        Item::Mark => 26.0,
    }
}

const STEP: f64 = 25.0;

impl Taskbar {
    pub fn strips(&self, w: f64, h: f64) -> Vec<Strip> {
        use Item::*;
        let k = self.size;
        let home = match self.style.as_str() {
            "cupertino" | "minimal" => Edge::Top,
            "side-rail" => Edge::Left,
            _ => Edge::Bottom,
        };
        let edge = self.edge.unwrap_or(home);
        let upright = matches!(edge, Edge::Left | Edge::Right);
        let all = if upright { h } else { w };
        // (three islands on a short edge are smaller, else they would touch)
        let k = if self.style == "islands" { k.min((all - 30.0) / if upright { 316.0 } else { 341.0 }) } else { k };
        // from, long, distance to the edge, thick
        let place = |edge: Edge, from: f64, len: f64, off: f64, t: f64| -> At {
            match edge {
                Edge::Top => (from, off, len, t),
                Edge::Bottom => (from, h - off - t, len, t),
                Edge::Left => (off, from, t, len),
                Edge::Right => (w - off - t, from, t, len),
            }
        };
        let strip = |from: f64, len: f64, off: f64, t: f64, round: f64, alpha: f64, items: &[(Item, f64)]| Strip { at: place(edge, from, len, off, t * k), edge, round: round * k, alpha, capsules: false, border: true, items: items.to_vec(), scale: k };
        match self.style.as_str() {
            "islands" => {
                let (off, t, gap) = (7.0, 28.0, 9.0);
                let len = |i: &[Item]| i.iter().map(|x| long(*x, upright, k)).sum::<f64>() + 16.0 * k;
                let (a, b, c) = (len(&[Tools]), len(&[Apps]), len(&[Signs, Clock]) + 4.0 * k);
                vec![strip(gap, a, off, t, 14.0, 0.80, &[(Tools, 0.0)]), strip((all - b) / 2.0, b, off, t, 14.0, 0.80, &[(Apps, 0.5)]), strip(all - gap - c, c, off, t, 14.0, 0.80, &[(Signs, 1.0), (Clock, 1.0)])]
            }
            "centered" => vec![Strip { border: false, ..strip(0.0, all, 0.0, 30.0, 0.0, 0.85, &[(Tools, 0.0), (Apps, 0.5), (Signs, 1.0), (Clock, 1.0)]) }],
            "cupertino" => {
                // (moved down to the dock on a narrow card, its signs would lie under the dock's apps)
                let end: &[(Item, f64)] = if edge == Edge::Bottom && all < 380.0 { &[(Mark, 0.0), (Clock, 1.0)] } else { &[(Mark, 0.0), (Signs, 1.0), (Clock, 1.0)] };
                let bar = Strip { border: false, ..strip(0.0, all, 0.0, 18.0, 0.0, 0.62, end) };
                // (the dock keeps its size and its place)
                let len = 5.0 * STEP * 1.25 + 18.0;
                vec![bar, Strip { at: place(Edge::Bottom, (w - len) / 2.0, len, 7.0, 37.0), edge: Edge::Bottom, round: 13.0, alpha: 0.62, capsules: false, border: true, items: vec![(Apps, 0.5)], scale: 1.25 }]
            }
            "minimal" => vec![Strip { border: false, ..strip(0.0, all, 0.0, 18.0, 0.0, 0.92, &[(Mark, 0.0), (Clock, 0.5), (Signs, 1.0)]) }],
            "side-rail" => vec![Strip { capsules: true, ..strip(all * 0.07, all * 0.86, 7.0, 34.0, 17.0, 0.74, &[(Tools, 0.0), (Apps, 0.5), (Signs, 1.0), (Clock, 1.0)]) }],
            // glass-pill
            _ => vec![Strip { capsules: true, ..strip(all * 0.10, all * 0.80, 7.0, 32.0, 16.0, 0.74, &[(Tools, 0.0), (Apps, 0.5), (Signs, 1.0), (Clock, 1.0)]) }],
        }
    }

    /// The room windows leave to it: top, right, bottom, left.
    pub fn room(&self, w: f64, h: f64) -> [f64; 4] {
        let mut r = [0.0f64; 4];
        for s in self.strips(w, h) {
            let (x, y, sw, sh) = s.at;
            match s.edge {
                Edge::Top => r[0] = r[0].max(y + sh),
                Edge::Right => r[1] = r[1].max(w - x),
                Edge::Bottom => r[2] = r[2].max(h - y),
                Edge::Left => r[3] = r[3].max(x + sw),
            }
        }
        r
    }
}

impl Strip {
    fn upright(&self) -> bool {
        matches!(self.edge, Edge::Left | Edge::Right)
    }

    /// How many apps are open on it: a short one has room for fewer.
    fn apps(&self) -> usize {
        let all = if self.upright() { self.at.3 } else { self.at.2 };
        if self.items.len() > 1 && all < 290.0 * self.scale { 3 } else { 5 }
    }

    fn long(&self, i: Item) -> f64 {
        if i == Item::Apps { self.apps() as f64 * STEP * self.scale } else { long(i, self.upright(), self.scale) }
    }

    /// Where its groups lie: each with its place. What has no room beside the apps is left out,
    /// the signs before the clock.
    pub fn groups(&self) -> Vec<(Item, At)> {
        let (x, y, w, h) = self.at;
        let upright = self.upright();
        let (all, pad, gap) = (if upright { h } else { w }, if self.round > 0.0 { 8.0 } else { 7.0 } * self.scale, if self.capsules { 7.0 } else { 2.0 } * self.scale);
        let len = |i: Item| self.long(i);
        let middle: f64 = self.items.iter().filter(|(_, a)| *a == 0.5).map(|(i, _)| len(*i)).sum();
        let room = (all - 2.0 * pad - middle) / 2.0 - if middle > 0.0 { gap } else { 0.0 };
        let mut out = vec![];
        for side in [0.0, 0.5, 1.0] {
            let mut its: Vec<Item> = self.items.iter().filter(|(_, a)| *a == side).map(|(i, _)| *i).collect();
            let sum = |its: &[Item]| its.iter().map(|i| len(*i)).sum::<f64>() + gap * its.len().saturating_sub(1) as f64;
            while side != 0.5 && middle > 0.0 && !its.is_empty() && sum(&its) > room {
                its.remove(0);
            }
            let sum = sum(&its);
            let mut p = pad + (all - 2.0 * pad - sum) * side;
            for i in its {
                out.push((i, if upright { (x, y + p, w, len(i)) } else { (x + p, y, len(i), h) }));
                p += len(i) + gap;
            }
        }
        out
    }
}

impl Desk {
    /// The taskbar over the desk; returns the middle of the first app's button, where a window goes.
    pub(super) fn taskbar(&self, pen: &Pen, sn: &gtk::Snapshot, back: Option<&Node>, bar: &Taskbar, w: f64, h: f64) -> (f64, f64) {
        let k = &self.front;
        let mut to = None;
        for s in bar.strips(w, h) {
            let at = s.at;
            glass(sn, back, at, s.round, self.blur, k.win, s.alpha);
            let cr = sn.append_cairo(&rect(at.0, at.1, at.2, at.3));
            if s.border {
                preview::rounded(&cr, at.0 + 0.5, at.1 + 0.5, at.2 - 1.0, at.3 - 1.0, s.round);
                line(&cr, k.ink, 0.20);
            }
            let z = s.scale;
            for (item, (x, y, gw, gh)) in s.groups() {
                let upright = matches!(s.edge, Edge::Left | Edge::Right);
                if s.capsules && item != Item::Apps {
                    let i = 5.0 * z;
                    let c = if upright { (x + i, y, gw - 2.0 * i, gh) } else { (x, y + i, gw, gh - 2.0 * i) };
                    preview::rounded(&cr, c.0, c.1, c.2, c.3, c.2.min(c.3) / 2.0);
                    fill(&cr, k.ink, 0.10);
                }
                // the signs of a group, one after the other
                let each = |n: usize, f: &mut dyn FnMut(usize, f64, f64)| {
                    for i in 0..n {
                        let t = (i as f64 + 0.5) / n as f64;
                        let (cx, cy) = if upright { (x + gw / 2.0, y + 5.0 * z + (gh - 10.0 * z) * t) } else { (x + 5.0 * z + (gw - 10.0 * z) * t, y + gh / 2.0) };
                        f(i, cx, cy);
                    }
                };
                match item {
                    Item::Tools => each(3, &mut |i, cx, cy| tool(&cr, i, cx, cy, 4.6 * z, k.ink)),
                    Item::Signs => each(2, &mut |i, cx, cy| tool(&cr, i + 3, cx, cy, 4.6 * z, k.ink)),
                    Item::Mark => {
                        preview::rounded(&cr, x + 3.0, y + gh / 2.0 - 4.0, 8.0, 8.0, 2.5);
                        fill(&cr, k.accent, 1.0);
                        to.get_or_insert((x + 7.0, y + gh / 2.0));
                    }
                    Item::Apps => {
                        let step = STEP * z;
                        for i in 0..s.apps() {
                            let d = step * (i as f64 + 0.5);
                            let (cx, cy) = if upright { (x + gw / 2.0, y + d) } else { (x + d, y + gh / 2.0) };
                            if i == 0 {
                                to = Some((cx, cy));
                                // the open one
                                preview::rounded(&cr, cx - step / 2.0 + 1.0, cy - step / 2.0 + 1.0, step - 2.0, step - 2.0, 7.0 * z);
                                fill(&cr, k.ink, 0.13);
                            }
                            if i < 2 {
                                let (dx, dy) = if upright { (if s.edge == Edge::Left { -0.5 } else { 0.5 } * step, 0.0) } else { (0.0, if s.edge == Edge::Top { -0.5 } else { 0.5 } * step) };
                                cr.arc(cx + dx, cy + dy, 1.5 * z, 0.0, TAU);
                                fill(&cr, k.ink, 0.9);
                            }
                        }
                    }
                    Item::Clock => {}
                }
            }
            drop(cr);
            // what is not a line drawing lies over it
            for (item, (x, y, gw, gh)) in s.groups() {
                let upright = matches!(s.edge, Edge::Left | Edge::Right);
                match item {
                    Item::Apps => {
                        let (step, size) = (STEP * z, 19.0 * z);
                        for (i, icon) in [11, 4, 3, 6, 5].into_iter().take(s.apps()).enumerate() {
                            let d = step * (i as f64 + 0.5);
                            let (cx, cy) = if upright { (x + gw / 2.0, y + d) } else { (x + d, y + gh / 2.0) };
                            self.icons.draw(sn, icon, cx - size / 2.0, cy - size / 2.0, size);
                        }
                    }
                    Item::Clock => {
                        let px = (if gh < 20.0 { 10.5 } else { 11.5 }) * z;
                        if upright {
                            for (i, t) in ["10", "08"].into_iter().enumerate() {
                                pen.fit(sn, &pen.text(t, px, true), x, y + gh * (0.30 + 0.40 * i as f64), gw, 0.5, k.ink);
                            }
                        } else {
                            pen.fit(sn, &pen.text("10:08", px, true), x, y + gh / 2.0, gw, 0.5, k.ink);
                        }
                    }
                    _ => {}
                }
            }
        }
        to.unwrap_or((w / 2.0, h))
    }
}

/// A sign: search, picture, load, network, sound.
fn tool(cr: &cairo::Context, which: usize, x: f64, y: f64, r: f64, ink: Rgb) {
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.92);
    cr.set_line_width(r * 0.32);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.new_path();
    match which {
        0 => {
            cr.arc(x - r * 0.15, y - r * 0.15, r * 0.68, 0.0, TAU);
            cr.move_to(x + r * 0.38, y + r * 0.38);
            cr.line_to(x + r * 0.95, y + r * 0.95);
        }
        1 => {
            preview::rounded(cr, x - r * 0.9, y - r * 0.75, r * 1.8, r * 1.5, r * 0.35);
            cr.move_to(x - r * 0.7, y + r * 0.5);
            cr.line_to(x - r * 0.1, y - r * 0.1);
            cr.line_to(x + r * 0.6, y + r * 0.6);
        }
        2 => {
            cr.arc(x, y + r * 0.25, r * 0.9, PI, TAU);
            cr.move_to(x, y + r * 0.25);
            cr.line_to(x + r * 0.45, y - r * 0.25);
        }
        3 => {
            for a in [0.45, 0.9, 1.35] {
                cr.new_sub_path();
                cr.arc(x, y + r * 0.7, r * a, PI * 1.25, PI * 1.75);
            }
        }
        _ => {
            cr.move_to(x - r * 0.9, y - r * 0.3);
            cr.line_to(x - r * 0.45, y - r * 0.3);
            cr.line_to(x, y - r * 0.75);
            cr.line_to(x, y + r * 0.75);
            cr.line_to(x - r * 0.45, y + r * 0.3);
            cr.line_to(x - r * 0.9, y + r * 0.3);
            cr.close_path();
            cr.new_sub_path();
            cr.arc(x + r * 0.1, y, r * 0.75, -0.8, 0.8);
        }
    }
    let _ = cr.stroke();
}

impl Desk {
    /// What an option of the taskbar changes, alone: the desk with the bar, and for its hiding the
    /// window that stands in its way.
    pub(super) fn bar_only(&self, pen: &Pen, sn: &gtk::Snapshot, back: Option<&Node>, w: f64, h: f64, near: &str) {
        let Some(bar) = &self.shell else {
            self.panel(pen, sn, back, w, h, self.panel_h());
            return;
        };
        let k = &self.front;
        let window = |sn: &gtk::Snapshot, (x, y, ww, wh): At| {
            let cr = sn.append_cairo(&rect(x, y, ww, wh));
            preview::draw_window(&cr, &self.bar, (x, y, ww, wh), None, (self.palette[0], self.palette[1], self.palette[4]));
        };
        if near != "taskbar-visibility" {
            self.taskbar(pen, sn, back, bar, w, h);
            return;
        }
        let r = bar.room(w, h);
        match bar.hides {
            // the window stops where the bar begins
            Hides::No => {
                window(sn, (r[3], r[0], w - r[1] - r[3], h - r[0] - r[2]));
                self.taskbar(pen, sn, back, bar, w, h);
            }
            // a window that leaves its place alone: it stays; it goes when one comes
            Hides::Smart => {
                window(sn, (r[3] + w * 0.16, r[0] + h * 0.08, w * 0.62, h - r[0] - r[2] - h * 0.14));
                self.taskbar(pen, sn, back, bar, w, h);
            }
            // the window has the whole screen, the bar comes to the pointer
            Hides::Auto => {
                window(sn, (0.0, 0.0, w, h));
                let edge = bar.strips(w, h).first().map_or(Edge::Bottom, |s| s.edge);
                let (dx, dy) = match edge {
                    Edge::Top => (0.0, -r[0] * 0.62),
                    Edge::Bottom => (0.0, r[2] * 0.62),
                    Edge::Left => (-r[3] * 0.62, 0.0),
                    Edge::Right => (r[1] * 0.62, 0.0),
                };
                sn.save();
                sn.translate(&super::point(dx, dy));
                self.taskbar(pen, sn, None, bar, w, h);
                sn.restore();
                let (px, py) = match edge {
                    Edge::Top => (w * 0.5, 4.0),
                    Edge::Bottom => (w * 0.5, h - 24.0),
                    Edge::Left => (4.0, h * 0.5),
                    Edge::Right => (w - 24.0, h * 0.5),
                };
                if let Some((t, s)) = &self.pointer {
                    let s = s * 1.4;
                    let q = s / f64::from(t.height()).max(1.0);
                    sn.append_scaled_texture(t, gtk::gsk::ScalingFilter::Trilinear, &rect(px, py, f64::from(t.width()) * q, s));
                } else {
                    let cr = sn.append_cairo(&rect(px, py, 20.0, 24.0));
                    cr.arc(px + 9.0, py + 10.0, 6.0, 0.0, TAU);
                    fill(&cr, mix(k.accent, on(k.win), 0.2), 1.0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every style at every edge in every size: on the screen, and no group on another.
    #[test]
    fn nothing_overlaps_and_nothing_leaves_the_screen() {
        for (w, h) in [(400.0, 350.0), (542.0, 350.0), (720.0, 350.0), (323.0, 195.0), (420.0, 195.0), (352.0, 227.0)] {
            for style in andalus_core::shell::STYLES {
                for edge in [None, Some(Edge::Top), Some(Edge::Bottom), Some(Edge::Left), Some(Edge::Right)] {
                    for size in [0.88, 1.0, 1.15] {
                        let b = Taskbar { style: style.0.into(), edge, size, hides: Hides::No };
                        let what = format!("{b:?} on {w}x{h}");
                        let mut all: Vec<At> = vec![];
                        for s in b.strips(w, h) {
                            let (x, y, sw, sh) = s.at;
                            assert!(x >= 0.0 && y >= 0.0 && x + sw <= w + 0.01 && y + sh <= h + 0.01, "{what}: {s:?}");
                            for (i, g) in s.groups() {
                                assert!(g.0 >= x - 0.01 && g.1 >= y - 0.01 && g.0 + g.2 <= x + sw + 0.01 && g.1 + g.3 <= y + sh + 0.01, "{what}: {i:?} leaves its strip");
                                for o in &all {
                                    // (a menu bar moved down lies under the dock, as it really does)
                                    let apart = g.0 + g.2 <= o.0 + 0.01 || o.0 + o.2 <= g.0 + 0.01 || g.1 + g.3 <= o.1 + 0.01 || o.1 + o.3 <= g.1 + 0.01;
                                    assert!(apart, "{what}: {i:?} lies on another group");
                                }
                                all.push(g);
                            }
                        }
                    }
                }
            }
        }
    }
}
