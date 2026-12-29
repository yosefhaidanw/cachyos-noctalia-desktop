//! The slanted cards' outline without a path in every frame. GTK rasterises a filled or stroked
//! path on the CPU and uploads it again whenever it moves; with ten cards moving that was most of
//! a frame, on the CPU and on the GPU. But all cards of a view share their height and slant and
//! differ only in width, so two small pictures of the slanted ends are made once and every card is
//! three pieces: left end, plain middle, right end. Upright cards are plain rounded rectangles.
//! The soft shadow is a small blurred picture, too.
use gtk::{cairo, gdk, glib, graphene, gsk, prelude::*};

/// Room around the shape in the end pieces, in device pixels (line width, mitres, overlap).
const M: f64 = 8.0;
/// The shadow under the focused card: sigma of the blur, offset down, strength.
const SHADOW_SIGMA: f64 = 13.0;
const SHADOW_DOWN: f64 = 14.0;
const SHADOW_A: f64 = 0.55;
/// The shadow's picture is this much smaller (the blur hides it).
const SHADOW_Q: f64 = 0.2;

/// A shape: bottom-left x, bottom y, width (without the slant), height, slant (0 = upright).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub x: f64,
    pub yb: f64,
    pub w: f64,
    pub h: f64,
    pub k: f64,
}

impl Shape {
    pub fn bounds(&self) -> graphene::Rect {
        rect(self.x, self.yb - self.h, self.w + self.k, self.h)
    }

    /// Whole device pixels (sharp edges at rest).
    pub fn snapped(&self, scale: f64) -> Shape {
        let r = |v: f64| (v * scale).round() / scale;
        Shape { x: r(self.x), yb: r(self.yb), ..*self }
    }

    fn radius(&self) -> f32 {
        (self.h * 0.035).clamp(4.0, 18.0) as f32
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, w.max(0.0) as f32, h.max(0.0) as f32)
}

/// Alpha of `draw` on a picture of `w`×`h` pixels.
fn alpha(w: i32, h: i32, draw: impl FnOnce(&cairo::Context)) -> Option<(Vec<u8>, usize)> {
    let mut s = cairo::ImageSurface::create(cairo::Format::A8, w, h).ok()?;
    {
        let c = cairo::Context::new(&s).ok()?;
        draw(&c);
    }
    s.flush();
    let stride = s.stride() as usize;
    let d = s.data().ok()?.to_vec();
    Some((d, stride))
}

pub fn mask_texture(w: i32, h: i32, draw: impl FnOnce(&cairo::Context)) -> Option<gdk::Texture> {
    let (d, stride) = alpha(w, h, draw)?;
    Some(gdk::MemoryTexture::new(w, h, gdk::MemoryFormat::A8, &glib::Bytes::from_owned(d), stride).upcast())
}

fn para(c: &cairo::Context, x: f64, yb: f64, w: f64, h: f64, k: f64) {
    c.move_to(x, yb);
    c.line_to(x + w, yb);
    c.line_to(x + w + k, yb - h);
    c.line_to(x + k, yb - h);
    c.close_path();
}

/// The two ends of a shape: filled, or as a line of some width.
type Ends = [gdk::Texture; 2];

#[derive(Default)]
pub struct Art {
    /// height, slant and scale the pictures below are for
    key: [f64; 3],
    fill: Option<Ends>,
    /// by line width
    lines: Vec<(f64, Ends)>,
    shadow: Option<([i64; 3], gdk::Texture)>,
}

impl Art {
    fn fit(&mut self, s: &Shape, scale: f64) {
        let key = [s.h, s.k, scale];
        if self.key != key {
            *self = Art { key, shadow: self.shadow.take(), ..Default::default() };
        }
    }

    /// Size of an end piece in pixels: the slant and the height with `M` around them.
    fn end_px(&self) -> (i32, i32) {
        let [h, k, s] = self.key;
        ((k * s + 2.0 * M).ceil() as i32, (h * s + 2.0 * M).ceil() as i32)
    }

    fn ends(&self, line: Option<f64>) -> Option<Ends> {
        let [h, k, s] = self.key;
        let (pw, ph) = self.end_px();
        // a shape wide enough that neither picture sees the other end
        let wide = (pw as f64 + 4.0 * M) / s;
        let one = |x: f64| {
            mask_texture(pw, ph, |c| {
                c.scale(s, s);
                para(c, x, (ph as f64 - M) / s, wide, h, k);
                let _ = match line {
                    Some(lw) => {
                        c.set_line_width(lw);
                        c.stroke()
                    }
                    None => c.fill(),
                };
            })
        };
        Some([one(M / s)?, one(M / s - wide)?])
    }

    /// Where the end pieces of `s` go.
    fn places(&self, s: &Shape) -> [graphene::Rect; 2] {
        let sc = self.key[2];
        let (pw, ph) = self.end_px();
        let (w, h, m) = (pw as f64 / sc, ph as f64 / sc, M / sc);
        [rect(s.x - m, s.yb + m - h, w, h), rect(s.x + s.w - m, s.yb + m - h, w, h)]
    }

    /// `content` cut to the shape. It must be opaque inside it: the pieces overlap.
    pub fn fill(&mut self, snap: &gtk::Snapshot, s: &Shape, scale: f64, content: impl Fn(&gtk::Snapshot)) {
        if s.k == 0.0 {
            snap.push_rounded_clip(&gsk::RoundedRect::from_rect(s.bounds(), s.radius()));
            content(snap);
            snap.pop();
            return;
        }
        self.fit(s, scale);
        if self.fill.is_none() {
            self.fill = self.ends(None);
        }
        if let Some(ends) = &self.fill {
            for (t, r) in ends.iter().zip(self.places(s)) {
                snap.push_mask(gsk::MaskMode::Alpha);
                snap.append_scaled_texture(t, gsk::ScalingFilter::Linear, &r);
                snap.pop();
                snap.push_clip(&r);
                content(snap);
                snap.pop();
                snap.pop();
            }
        }
        snap.push_clip(&rect(s.x + s.k, s.yb - s.h, s.w - s.k, s.h));
        content(snap);
        snap.pop();
    }

    /// The shape's outline, `lw` wide.
    pub fn stroke(&mut self, snap: &gtk::Snapshot, s: &Shape, scale: f64, lw: f64, color: &gdk::RGBA) {
        if s.k == 0.0 {
            let (o, l) = (lw / 2.0, lw as f32);
            let out = rect(s.x - o, s.yb - s.h - o, s.w + lw, s.h + lw);
            snap.append_border(&gsk::RoundedRect::from_rect(out, s.radius() + o as f32), &[l; 4], &[*color; 4]);
            return;
        }
        self.fit(s, scale);
        if !self.lines.iter().any(|l| l.0 == lw) {
            let Some(e) = self.ends(Some(lw)) else { return };
            self.lines.push((lw, e));
        }
        let places = self.places(s);
        if let Some((_, ends)) = self.lines.iter().find(|l| l.0 == lw) {
            for (t, r) in ends.iter().zip(&places) {
                snap.push_mask(gsk::MaskMode::Alpha);
                snap.append_scaled_texture(t, gsk::ScalingFilter::Linear, r);
                snap.pop();
                snap.append_color(color, r);
                snap.pop();
            }
        }
        // the straight lines between the ends
        let a = (places[0].x() + places[0].width()) as f64;
        let len = places[1].x() as f64 - a;
        if len > 0.0 {
            for y in [s.yb - s.h, s.yb] {
                snap.append_color(color, &rect(a, y - lw / 2.0, len, lw));
            }
        }
    }

    /// The soft shadow under the shape, `strength` 0..1.
    pub fn shadow(&mut self, snap: &gtk::Snapshot, s: &Shape, strength: f64) {
        self.shadow_as(snap, s, s, strength);
    }

    /// The shadow of `of`, stretched under `s`.
    pub fn shadow_as(&mut self, snap: &gtk::Snapshot, of: &Shape, s: &Shape, strength: f64) {
        let q = |v: f64| (v * 4.0).round() as i64;
        let key = [q(of.w), q(of.h), q(of.k)];
        if self.shadow.as_ref().map(|x| x.0) != Some(key) {
            self.shadow = shadow_texture(of).map(|t| (key, t));
        }
        let Some((_, t)) = &self.shadow else { return };
        let (mx, my) = (SHADOW_SIGMA * 3.0 * (s.w + s.k) / (of.w + of.k), SHADOW_SIGMA * 3.0 * s.h / of.h);
        let r = rect(s.x - mx, s.yb - s.h - my + SHADOW_DOWN, s.w + s.k + 2.0 * mx, s.h + 2.0 * my);
        if strength < 1.0 {
            snap.push_opacity(strength);
        }
        snap.append_scaled_texture(t, gsk::ScalingFilter::Linear, &r);
        if strength < 1.0 {
            snap.pop();
        }
    }
}

/// The shape blurred, black with `SHADOW_A`, with room for the blur around it.
fn shadow_texture(s: &Shape) -> Option<gdk::Texture> {
    let m = SHADOW_SIGMA * 3.0;
    let (fw, fh) = (s.w + s.k + 2.0 * m, s.h + 2.0 * m);
    let (pw, ph) = ((fw * SHADOW_Q).ceil().max(1.0) as i32, (fh * SHADOW_Q).ceil().max(1.0) as i32);
    let (a, stride) = alpha(pw, ph, |c| {
        c.scale(pw as f64 / fw, ph as f64 / fh);
        if s.k == 0.0 {
            c.rectangle(m, m, s.w, s.h); // (the rounding is lost in the blur)
        } else {
            para(c, m, m + s.h, s.w, s.h, s.k);
        }
        let _ = c.fill();
    })?;
    let g = image::GrayImage::from_fn(pw as u32, ph as u32, |x, y| image::Luma([a[y as usize * stride + x as usize]]));
    let g = image::imageops::blur(&g, (SHADOW_SIGMA * SHADOW_Q) as f32);
    let px: Vec<u8> = g.pixels().flat_map(|p| [0, 0, 0, (p[0] as f64 * SHADOW_A).round() as u8]).collect();
    Some(gdk::MemoryTexture::new(pw, ph, gdk::MemoryFormat::R8g8b8a8Premultiplied, &glib::Bytes::from_owned(px), pw as usize * 4).upcast())
}

/// Ends for a shape that changes its height and slant all the time (the card growing to the whole
/// screen): one pair without room around it, stretched to the ends' boxes.
pub struct Stretch(Option<Ends>);

impl Stretch {
    pub fn new(h: f64, k: f64) -> Stretch {
        let (pw, ph) = (k.ceil().max(1.0) as i32, h.ceil().max(1.0) as i32);
        let one = |left: bool| {
            mask_texture(pw, ph, |c| {
                let (w, h) = (pw as f64, ph as f64);
                c.move_to(0.0, h);
                c.line_to(w, 0.0);
                if left { c.line_to(w, h) } else { c.line_to(0.0, 0.0) }
                c.close_path();
                let _ = c.fill();
            })
        };
        Stretch((k > 0.0).then(|| Some([one(true)?, one(false)?])).flatten())
    }

    /// `content` (opaque inside the shape) cut to the shape.
    pub fn fill(&self, snap: &gtk::Snapshot, s: &Shape, content: impl Fn(&gtk::Snapshot)) {
        if s.k >= 0.5 {
            if let Some(ends) = &self.0 {
                // (a pixel into the middle, so no gap shows between the pieces)
                for (t, x) in ends.iter().zip([s.x, s.x + s.w]) {
                    let r = rect(x, s.yb - s.h, s.k, s.h);
                    snap.push_mask(gsk::MaskMode::Alpha);
                    snap.append_scaled_texture(t, gsk::ScalingFilter::Trilinear, &r);
                    snap.pop();
                    snap.push_clip(&r);
                    content(snap);
                    snap.pop();
                    snap.pop();
                }
            }
        }
        // the middle, up to the ends' boxes; it runs a pixel over them, where they are full anyway
        snap.push_clip(&rect(s.x + s.k - 0.5, s.yb - s.h, s.w - s.k + 1.0, s.h));
        content(snap);
        snap.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(f: impl Fn(&cairo::Context)) -> Vec<u8> {
        let (d, st) = alpha(300, 120, f).unwrap();
        (0..120).flat_map(|y| d[y * st..y * st + 300].to_vec()).collect()
    }

    /// The three pieces put together are the shape itself, pixel by pixel.
    #[test]
    fn the_pieces_are_the_whole_shape() {
        for (scale, line) in [(1.0, None), (1.0, Some(3.0)), (1.5, None), (1.5, Some(1.0))] {
            let s = Shape { x: 20.0, yb: 100.0 / scale, w: 200.0 / scale, h: 80.5 / scale, k: 30.0 / scale };
            let mut art = Art::default();
            art.fit(&s, scale);
            let whole = render(|c| {
                c.scale(scale, scale);
                para(c, s.x, s.yb, s.w, s.h, s.k);
                let _ = match line {
                    Some(l) => {
                        c.set_line_width(l);
                        c.stroke()
                    }
                    None => c.fill(),
                };
            });
            let (pw, ph) = art.end_px();
            for (t, r) in art.ends(line).unwrap().iter().zip(art.places(&s)) {
                let mut px = vec![0u8; (pw * ph * 4) as usize];
                t.download(&mut px, pw as usize * 4);
                let (x0, y0) = ((r.x() as f64 * scale).round() as i32, (r.y() as f64 * scale).round() as i32);
                for y in 0..ph {
                    for x in 0..pw {
                        let (gx, gy) = (x + x0, y + y0);
                        if (0..300).contains(&gx) && (0..120).contains(&gy) {
                            let want = whole[(gy * 300 + gx) as usize] as i32;
                            let got = px[((y * pw + x) * 4 + 3) as usize] as i32;
                            assert!((want - got).abs() <= 3, "scale {scale} line {line:?} at {gx},{gy}: {got}, not {want}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn positions_snap_to_device_pixels() {
        let s = Shape { x: 10.3, yb: 20.45, w: 5.0, h: 4.0, k: 1.0 }.snapped(1.25);
        assert_eq!((s.x * 1.25).fract(), 0.0);
        assert_eq!((s.yb * 1.25).fract(), 0.0);
    }
}
