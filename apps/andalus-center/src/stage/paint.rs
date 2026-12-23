//! Draws the picture of the stage: the machine and its shadow on the floor.
//!
//! It is drawn with cairo in a worker thread, once per size, look and shape; the widget shows the
//! finished picture (every GTK renderer draws paths with cairo as well, so nothing is lost, and the
//! window never waits).
use super::colors::{Colors, Rgba};
use super::list::{segments, Machine, Seg, Q};
use super::Build;
use andalus_core::shape::Part;
use gtk::cairo::{self, Context, Error, Filter, Format, ImageSurface, LinearGradient, Matrix, RadialGradient};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// A flat face with four corners.
type Quad = [(f64, f64); 4];

/// Where things stand on the stage, in pixels of the widget.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    pub w: f64,
    pub h: f64,
    /// the origin of the machine and its scale
    pub x: f64,
    pub y: f64,
    pub k: f64,
    /// the size of the stage against the design's (1.0 = 880×848)
    pub size: f64,
}

/// Everything the picture depends on.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub build: Build,
    pub dark: bool,
    pub place: Place,
    pub scale: f64,
    pub hot: Vec<Part>,
    /// the graphics card sleeps or gives no reading: drawn without the colour of life
    pub asleep: bool,
    /// charge of the battery in twentieths
    pub charge: u8,
}

pub struct Pixels {
    pub width: i32,
    pub height: i32,
    pub stride: usize,
    pub data: cairo::ImageSurfaceDataOwned,
}

type Res<T = ()> = Result<T, Error>;
/// (position, colour, opacity)
type Stops = Vec<(f64, Rgba, f64)>;

fn stops(g: &cairo::Gradient, l: &[(f64, Rgba, f64)]) {
    for (o, c, a) in l {
        g.add_color_stop_rgba(*o, c[0], c[1], c[2], c[3] * a);
    }
}

fn source(cr: &Context, c: Rgba, a: f64) {
    cr.set_source_rgba(c[0], c[1], c[2], c[3] * a);
}

fn trace(cr: &Context, segs: &[Seg]) {
    for s in segs {
        match *s {
            Seg::Move(x, y) => cr.move_to(x, y),
            Seg::Line(x, y) => cr.line_to(x, y),
            Seg::Curve(a, b, c, d, x, y) => cr.curve_to(a, b, c, d, x, y),
            Seg::Close => cr.close_path(),
        }
    }
}

fn poly(cr: &Context, pts: &[(f64, f64)]) {
    for (i, p) in pts.iter().enumerate() {
        if i == 0 { cr.move_to(p.0, p.1) } else { cr.line_to(p.0, p.1) }
    }
}

fn matrix(s: &str) -> Option<Matrix> {
    let v: Vec<f64> = s.split(',').filter_map(|n| n.parse().ok()).collect();
    let [a, b, c, d, e, f] = v[..] else { return None };
    ((a * d - b * c).abs() > 1e-9).then(|| Matrix::new(a, b, c, d, e, f))
}

/// The outline around some points.
pub fn hull(mut p: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let half = |l: &mut dyn Iterator<Item = &(f64, f64)>| {
        let mut r: Vec<(f64, f64)> = vec![];
        for &c in l {
            while let [.., o, q] = r[..] {
                if (q.0 - o.0) * (c.1 - o.1) - (q.1 - o.1) * (c.0 - o.0) > 0.0 {
                    break;
                }
                r.pop();
            }
            r.push(c);
        }
        r.pop();
        r
    };
    let mut a = half(&mut p.iter());
    a.extend(half(&mut p.iter().rev()));
    a
}

/// Gaussian blur of a picture with four channels.
fn blur(s: &mut ImageSurface, sigma: f64) -> Res {
    if sigma < 0.05 {
        return Ok(());
    }
    s.flush();
    let (w, h, stride) = (s.width() as usize, s.height() as usize, s.stride() as usize);
    let r = (sigma * 2.8).ceil() as usize;
    let mut kern: Vec<f32> = (0..=2 * r).map(|i| (-((i as f64 - r as f64) / sigma).powi(2) / 2.0).exp() as f32).collect();
    let sum: f32 = kern.iter().sum();
    kern.iter_mut().for_each(|k| *k /= sum);
    let Ok(mut data) = s.data() else { return Err(Error::SurfaceFinished) };
    // one line at a time: across, then down (a row of columns at once, kind to the cache)
    let mut tmp = vec![0f32; w * h * 4];
    let mut line = vec![0f32; (w + 2 * r) * 4];
    for y in 0..h {
        let row = &data[y * stride..y * stride + w * 4];
        if row.iter().all(|b| *b == 0) {
            continue;
        }
        for (l, b) in line[r * 4..(r + w) * 4].iter_mut().zip(row) {
            *l = *b as f32;
        }
        let out = &mut tmp[y * w * 4..(y + 1) * w * 4];
        for (i, k) in kern.iter().enumerate() {
            for (o, l) in out.iter_mut().zip(&line[i * 4..]) {
                *o += k * l;
            }
        }
    }
    let mut acc = vec![0f32; w * 4];
    for y in 0..h {
        acc.fill(0.0);
        for (i, k) in kern.iter().enumerate() {
            let Some(sy) = (y + i).checked_sub(r).filter(|v| *v < h) else { continue };
            for (a, t) in acc.iter_mut().zip(&tmp[sy * w * 4..(sy + 1) * w * 4]) {
                *a += k * t;
            }
        }
        for (d, a) in data[y * stride..y * stride + w * 4].iter_mut().zip(&acc) {
            *d = (a + 0.5) as u8;
        }
    }
    Ok(())
}

struct Painter<'a> {
    cr: Context,
    spec: &'a Spec,
    m: &'a Machine,
    c: Colors,
    stop: &'a AtomicBool,
}

impl Painter<'_> {
    /// The surface matrix of the stage: pixels of the widget.
    fn base(&self) -> Matrix {
        let s = self.spec.scale;
        Matrix::new(s, 0.0, 0.0, s, 0.0, 0.0)
    }

    /// From units of the drawing to the surface.
    fn plane(&self, base: Matrix) -> Matrix {
        let p = &self.spec.place;
        Matrix::multiply(&Matrix::new(p.k, 0.0, 0.0, p.k, p.x, p.y), &base)
    }

    fn at(&self, p: (f64, f64)) -> (f64, f64) {
        let l = &self.spec.place;
        (l.x + p.0 * l.k, l.y + p.1 * l.k)
    }

    /// Draw something on a layer of its own, blurred; `area` = x, y, width, height it may touch.
    /// Wide blurs are done on a smaller picture: nobody can tell, and it is many times faster.
    fn soft(&self, sigma: f64, alpha: f64, area: [f64; 4], draw: impl FnOnce(&Context) -> Res) -> Res {
        let s = self.spec.scale;
        let (mut l, at, z) = self.layer(sigma, area)?;
        {
            let cr = Context::new(&l)?;
            cr.set_matrix(Matrix::new(z, 0.0, 0.0, z, -at.0 * z, -at.1 * z));
            draw(&cr)?;
        }
        blur(&mut l, sigma * z)?;
        self.put(&l, at, z / s, alpha)
    }

    /// An empty layer for a blur: the picture, where it lies and its pixels per pixel of the widget.
    fn layer(&self, sigma: f64, [x, y, w, h]: [f64; 4]) -> Res<(ImageSurface, (f64, f64), f64)> {
        let (s, p) = (self.spec.scale, &self.spec.place);
        let less = (sigma * s / 3.0).floor().clamp(1.0, 12.0);
        let z = s / less;
        let m = sigma * 3.0;
        // whole pixels of the picture, or the layer would be smeared when it is put back
        let snap = |v: f64| (v * z).floor() / z;
        let (x0, y0) = (snap((x - m).max(-m)), snap((y - m).max(-m)));
        let (x1, y1) = ((x + w + m).min(p.w + m), (y + h + m).min(p.h + m));
        let l = ImageSurface::create(Format::ARgb32, ((x1 - x0) * z).ceil().max(1.0) as i32, ((y1 - y0) * z).ceil().max(1.0) as i32)?;
        Ok((l, (x0, y0), z))
    }

    fn put(&self, l: &ImageSurface, at: (f64, f64), z: f64, alpha: f64) -> Res {
        let (cr, s) = (&self.cr, self.spec.scale);
        cr.save()?;
        cr.identity_matrix();
        cr.translate(at.0 * s, at.1 * s);
        cr.scale(1.0 / z, 1.0 / z);
        cr.set_source_surface(l, 0.0, 0.0)?;
        cr.source().set_filter(if z == 1.0 { Filter::Nearest } else { Filter::Bilinear });
        cr.paint_with_alpha(alpha)?;
        cr.restore()
    }

    /// The name of a colour of a part: alive, hot, or without any sign of life.
    fn alive(&self, name: &'static str) -> (String, bool) {
        let Some(i) = name.find('H') else { return (name.to_string(), false) };
        let (head, id) = (&name[..i], &name[i + 1..]);
        let (part, face) = match id.get(..3) {
            Some("cpu") => (Part::Cpu, &id[3..]),
            Some("gpu") => (Part::Gpu, &id[3..]),
            Some("ram") => (Part::Ram, &id[3..]),
            _ => (Part::Disk, id.get(3..).unwrap_or("")),
        };
        if self.spec.hot.contains(&part) {
            return (format!("{head}hot{face}"), true);
        }
        if part == Part::Gpu && self.spec.asleep {
            let plain = match (head, face) {
                ("#", "t") => "fTop",
                ("#", "f") => "fFront",
                ("#", _) => "fSide",
                ("pipe", _) => "pipe",
                _ => "line",
            };
            return (plain.to_string(), false);
        }
        (format!("{head}live{face}"), false)
    }

    /// Set the paint `name`; `unit` = the box of the element, for gradients.
    fn ink(&self, cr: &Context, name: &str, alpha: f64, unit: Option<Matrix>, base: Matrix) -> Res<bool> {
        let Some(g) = name.strip_prefix('#') else {
            source(cr, self.c.face(name), alpha);
            return Ok(true);
        };
        let Some(unit) = unit else { return Ok(false) };
        let d = self.c.dark;
        let (lamp, umbra) = (self.c.scene("dLamp"), self.c.scene("dUmb"));
        let two = |a: f64, b: f64| -> Stops { vec![(a, self.c.scene(&format!("{name}0")), alpha), (b, self.c.scene(&format!("{name}1")), alpha)] };
        // a pattern keeps the matrix that is in force when it is set
        cr.set_matrix(Matrix::multiply(&unit, &self.plane(base)));
        if g == "fc" || g == "eg" {
            let r = RadialGradient::new(0.5, 0.5, 0.0, 0.5, 0.5, 0.5);
            let (a, b) = match (g, d) {
                ("fc", true) => (if self.m.flat { 0.36 } else { 0.5 }, 0.04),
                ("fc", false) => (0.9, 0.0),
                (_, true) => (0.95, 0.14),
                _ => (0.0, 0.0),
            };
            stops(&r, &[(0.0, lamp, a * alpha), (1.0, lamp, b * alpha)]);
            cr.set_source(&r)?;
        } else {
            let (x, y, l): (f64, f64, Stops) = match g {
                "fl" => (0.0, 1.0, vec![(0.0, lamp, if d { 0.15 } else { 0.35 } * alpha), (0.3, lamp, 0.0), (0.3, umbra, 0.0), (1.0, umbra, if d { 0.38 } else { 0.12 } * alpha)]),
                "shell" => (1.0, 0.0, two(0.45, 1.0)),
                "scr" => (1.0, 1.0, two(0.0, 0.7)),
                "tray" => (1.0, 1.0, two(0.0, 1.0)),
                _ => (if g.ends_with(['t', 'f']) && g != "hot" { 0.0 } else { 1.0 }, 1.0, two(0.0, 1.0)),
            };
            let r = LinearGradient::new(0.0, 0.0, x, y);
            stops(&r, &l);
            cr.set_source(&r)?;
        }
        cr.set_matrix(base);
        Ok(true)
    }

    /// Draw one of the machine's lists on `cr`, whose matrix is `base` (pixels of the widget).
    fn list(&self, cr: &Context, name: &str, base: Matrix) -> Res {
        let plane = self.plane(base);
        let cells = self.m.list(name).filter(|l| l.starts_with("E charge ")).count() as f64;
        let mut cell = 0.0;
        let mut groups = vec![];
        for l in self.m.list(name) {
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
            let (cmd, rest) = l.split_once(' ').unwrap_or((l, ""));
            match cmd {
                "K" => {
                    cr.save()?;
                    cr.set_matrix(plane);
                    trace(cr, &segments(rest));
                    cr.clip();
                    cr.set_matrix(base);
                }
                "k" => cr.restore()?,
                "G" => {
                    cr.push_group();
                    groups.push(rest.parse().unwrap_or(1.0));
                }
                "g" => {
                    if let Some(a) = groups.pop() {
                        cr.pop_group_to_source()?;
                        cr.paint_with_alpha(a)?;
                    }
                }
                "E" => {
                    let mut f = rest.splitn(7, ' ');
                    let mut next = || f.next().unwrap_or("");
                    let (fill, fo, stroke, sw, so, extra, path) = (next(), next(), next(), next(), next(), next(), next());
                    let n = |s: &str| s.parse::<f64>().unwrap_or(0.0);
                    let part = if fill == "charge" {
                        cell += 1.0;
                        // the cells fill one after the other
                        (self.spec.charge as f64 / 20.0 * cells - (cell - 1.0)).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    if part > 0.0 {
                        self.element(cr, base, plane, part, (fill, n(fo)), (stroke, n(sw), n(so)), extra, path)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn element(&self, cr: &Context, base: Matrix, plane: Matrix, part: f64, (fill, fo): (&'static str, f64), (stroke, sw, so): (&'static str, f64, f64), extra: &str, path: &str) -> Res {
        let (mut unit, mut local, mut pull, mut dash) = (None, None, None, None);
        cr.set_fill_rule(cairo::FillRule::Winding);
        cr.set_line_cap(cairo::LineCap::Butt);
        cr.set_line_join(cairo::LineJoin::Miter);
        for e in extra.split(';') {
            let two = || e[1..].split_once(',').and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?)));
            match e.as_bytes().first() {
                Some(b'e') => cr.set_fill_rule(cairo::FillRule::EvenOdd),
                Some(b'r') => cr.set_line_cap(cairo::LineCap::Round),
                Some(b'j') => cr.set_line_join(cairo::LineJoin::Round),
                Some(b'b') => unit = matrix(&e[1..]),
                Some(b'm') => local = matrix(&e[1..]),
                Some(b'l') => pull = two().map(|(x, y)| (x / Q, y / Q)),
                Some(b'd') => dash = two(),
                _ => {}
            }
        }
        let segs = segments(path);
        cr.new_path();
        if let (Some(m), true) = (local, stroke != "-") {
            // a line with a real thickness: it lies in its own plane and grows with the drawing
            let own = Matrix::multiply(&m, &plane);
            cr.set_matrix(own);
            trace(cr, &segs);
            self.ink(cr, &self.alive(stroke).0, so, unit, base)?;
            cr.set_matrix(own);
            cr.set_line_width(sw);
            cr.stroke()?;
            cr.set_matrix(base);
            return Ok(());
        }
        cr.set_matrix(plane);
        trace(cr, &segs);
        cr.set_matrix(base);
        if fill != "-" {
            self.ink(cr, &self.alive(fill).0, fo, unit, base)?;
            if part < 1.0 {
                let keep = cr.copy_path()?;
                cr.save()?;
                if let Some(u) = unit {
                    cr.new_path();
                    cr.set_matrix(Matrix::multiply(&u, &plane));
                    cr.rectangle(0.0, 0.0, part, 1.0);
                    cr.set_matrix(base);
                    cr.clip();
                }
                cr.append_path(&keep);
                cr.fill()?;
                cr.restore()?;
                return Ok(());
            }
            if stroke != "-" { cr.fill_preserve()? } else { cr.fill()? }
        }
        if stroke != "-" {
            let (mut name, hot) = self.alive(stroke);
            let (mut w, mut a) = (sw, so);
            if hot && sw == 1.3 {
                // the edges of a part that is too hot
                (name, w, a) = ("ink".into(), 2.0, 1.0);
            }
            self.ink(cr, &name, a, unit, base)?;
            cr.set_line_width(w);
            if let Some((on, off)) = dash {
                cr.set_dash(&[on, off], 0.0);
            }
            cr.stroke()?;
            cr.set_dash(&[], 0.0);
        }
        if let Some((dx, dy)) = pull {
            // the walls: the outline in many thin layers, drawn as one shape
            let n = ((dx.hypot(dy) * self.spec.place.k * self.spec.scale) / 1.2).ceil().clamp(1.0, 200.0);
            for i in 1..=n as i32 {
                let t = i as f64 / n;
                cr.set_matrix(Matrix::multiply(&Matrix::new(1.0, 0.0, 0.0, 1.0, dx * t, dy * t), &plane));
                trace(cr, &segs);
            }
            cr.set_matrix(base);
            let unit = unit.map(|u| Matrix::multiply(&u, &Matrix::new(1.0, 0.0, 0.0, 1.0, dx, dy)));
            self.ink(cr, &self.alive(fill).0, fo, unit, base)?;
            cr.fill()?;
        }
        Ok(())
    }

    fn all(&self) -> Res {
        let (spec, m, c, cr) = (self.spec, self.m, &self.c, &self.cr);
        let (p, d) = (&spec.place, c.dark);
        let z = p.k / m.k0;
        let u = p.size.max(0.4);
        let [a, corner, e, mid] = m.floor.map(|f| self.at(f));
        let half = (e.0 - a.0) / 2.0;
        let base = self.base();
        cr.set_matrix(base);
        cr.set_miter_limit(4.0);

        // the soft shadow on the floor: the light comes from above, a little from the front
        let umbra = c.scene("dUmb");
        let all: Vec<[f64; 3]> = m.solids.iter().flatten().copied().collect();
        let middle = |i: usize| {
            let v = all.iter().map(|q| q[i]);
            (v.clone().fold(f64::MAX, f64::min) + v.fold(f64::MIN, f64::max)) / 2.0
        };
        let high = 1400.0 / (p.k / p.size.max(0.01));
        let from = [middle(0) + high * 0.18, m.f0 + high, middle(2) + high * 0.41];
        self.soft(14.0 * u, if d { 0.5 } else { 0.26 }, [0.0, 0.0, p.w, p.h], |cr| {
            for solid in &m.solids {
                let pts = solid.iter().map(|q| {
                    let t = high / (from[1] - q[1]).max(1.0);
                    self.at(m.at([from[0] + (q[0] - from[0]) * t, m.f0, from[2] + (q[2] - from[2]) * t]))
                });
                poly(cr, &hull(pts.collect()));
                cr.close_path();
            }
            source(cr, umbra, 1.0);
            cr.fill()
        })?;

        // where it touches the floor
        let near = [a.0 - 10.0, a.1.min(e.1).min(mid.1) - half, e.0 - a.0 + 20.0, corner.1 - a.1.min(e.1).min(mid.1) + half + 20.0];
        self.soft(2.6 * u, if d { 0.8 } else { 0.4 }, near, |cr| {
            let b = cr.matrix();
            cr.set_matrix(self.plane(b));
            trace(cr, &segments(m.foot));
            cr.set_matrix(b);
            source(cr, umbra, 1.0);
            cr.fill_preserve()?;
            cr.set_line_width(6.0 * z);
            cr.stroke()
        })?;

        self.list(cr, "body", base)
    }
}

/// Held while a picture is drawn: the program must not end in the middle of it (cairo's own memory
/// is gone then), so a stage that closes waits here for a moment.
static DRAWING: Mutex<()> = Mutex::new(());

pub fn wait() {
    drop(DRAWING.lock().unwrap_or_else(PoisonError::into_inner));
}

/// The finished picture, with nothing behind it. `stop` ends the work early.
pub fn picture(spec: &Spec, stop: &AtomicBool) -> Option<Pixels> {
    let _held = DRAWING.lock().unwrap_or_else(PoisonError::into_inner);
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let (w, h) = ((spec.place.w * spec.scale).ceil(), (spec.place.h * spec.scale).ceil());
    let s = ImageSurface::create(Format::ARgb32, w.clamp(1.0, 16000.0) as i32, h.clamp(1.0, 16000.0) as i32).ok()?;
    let m = Machine::new(spec.build, !spec.asleep);
    {
        let p = Painter { cr: Context::new(&s).ok()?, spec, m: &m, c: Colors::new(spec.dark), stop };
        if let Err(e) = p.all() {
            eprintln!("andalus-center: the drawing of the PC: {e}");
        }
    }
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    s.flush();
    Some(Pixels { width: s.width(), height: s.height(), stride: s.stride() as usize, data: s.take_data().ok()? })
}
