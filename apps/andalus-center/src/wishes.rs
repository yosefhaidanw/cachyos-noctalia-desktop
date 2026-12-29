//! The drawings of the wishes on "Get apps": what one could do, before the name of the app that does
//! it. Each is a small scene in the courtyard. By day things stand on a stone ledge with the same sun
//! as the page, by night a lamp is lit beside them. They are made for a wide, low picture (three to
//! one) and fill whatever width they get; what matters stays whole in the middle.
use crate::pic::Pic;
use crate::theme::rgba;
use adw::prelude::*;
use gtk::{gdk, graphene, gsk};

/// The height they are drawn for, and the width that what matters needs.
const HIGH: f64 = 120.0;
const CORE: f64 = 316.0;

/// The picture of a wish, by the app that grants it.
pub fn pic(app: &str) -> Option<Pic> {
    let draw: fn(&Hand, f64) = match app {
        "localsend" => photo_without_cable,
        "pdfarranger" => pages_in_order,
        "stellarium" => tonights_sky,
        _ => return None,
    };
    let paint = move |sn: &gtk::Snapshot, _: &gtk::Widget, w: f64, h: f64| {
        let dark = adw::StyleManager::default().is_dark();
        // (a narrow picture shows all of it, smaller, and more wall above)
        let by = (w / CORE).min(h / HIGH).min(1.0);
        sn.save();
        sn.translate(&pt(0.0, h - HIGH * by));
        sn.scale(by as f32, by as f32);
        draw(&Hand { sn, dark, up: (h / by - HIGH).max(0.0) }, w / by);
        sn.restore();
    };
    Some(Pic::free(Box::new(paint), HIGH))
}

fn pt(x: f64, y: f64) -> graphene::Point {
    graphene::Point::new(x as f32, y as f32)
}

fn area(x: f64, y: f64, w: f64, h: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, w as f32, h as f32)
}

/// What draws: a colour is one, or two from top to bottom.
struct Hand<'a> {
    sn: &'a gtk::Snapshot,
    dark: bool,
    /// how much there is above y = 0
    up: f64,
}

impl Hand<'_> {
    fn by(&self, day: &'static str, night: &'static str) -> &'static str {
        if self.dark { night } else { day }
    }

    fn fill(&self, d: &str, c: &str) {
        if let Ok(p) = gsk::Path::parse(d) {
            self.sn.append_fill(&p, gsk::FillRule::Winding, &rgba(c));
        }
    }

    /// From one colour at `y0` to another at `y1`.
    fn fade(&self, d: &str, (y0, c0): (f64, &str), (y1, c1): (f64, &str)) {
        let Ok(p) = gsk::Path::parse(d) else { return };
        let Some(b) = p.bounds() else { return };
        self.sn.push_fill(&p, gsk::FillRule::Winding);
        self.sn.append_linear_gradient(&b, &pt(0.0, y0), &pt(0.0, y1), &[gsk::ColorStop::new(0.0, rgba(c0)), gsk::ColorStop::new(1.0, rgba(c1))]);
        self.sn.pop();
    }

    fn line(&self, d: &str, width: f64, c: &str) {
        if let Ok(p) = gsk::Path::parse(d) {
            let s = gsk::Stroke::new(width as f32);
            s.set_line_cap(gsk::LineCap::Round);
            s.set_line_join(gsk::LineJoin::Round);
            self.sn.append_stroke(&p, &s, &rgba(c));
        }
    }

    fn dots(&self, d: &str, width: f64, apart: f64, c: &str) {
        if let Ok(p) = gsk::Path::parse(d) {
            let s = gsk::Stroke::new(width as f32);
            s.set_line_cap(gsk::LineCap::Round);
            s.set_dash(&[0.01, apart as f32]);
            self.sn.append_stroke(&p, &s, &rgba(c));
        }
    }

    fn rect(&self, x: f64, y: f64, w: f64, h: f64, r: f64, c: &str) {
        self.sn.push_rounded_clip(&gsk::RoundedRect::from_rect(area(x, y, w, h), r as f32));
        self.sn.append_color(&rgba(c), &area(x, y, w, h));
        self.sn.pop();
    }

    fn dot(&self, x: f64, y: f64, r: f64, c: &str) {
        self.rect(x - r, y - r, 2.0 * r, 2.0 * r, r, c);
    }

    /// The soft shadow of a rounded box, away from the light. (Not a box shadow: those leave seams
    /// when what throws them is turned.)
    fn shadow(&self, (x, y, w, h, r): (f64, f64, f64, f64, f64), away: (f64, f64), blur: f64, dark: f32) {
        let c = gdk::RGBA::new(0.11, 0.06, 0.03, if self.dark { dark * 1.5 } else { dark });
        self.sn.push_blur(blur);
        self.rect(x + away.0, y + away.1, w, h, r, &c.to_str());
        self.sn.pop();
    }

    /// A light that grows weak towards its rim.
    fn glow(&self, x: f64, y: f64, rx: f64, ry: f64, c: &str, strong: f32) {
        let (a, mut b) = (rgba(c), rgba(c));
        let mut a = a;
        a.set_alpha(strong);
        b.set_alpha(0.0);
        self.sn.append_radial_gradient(&area(x - rx, y - ry, 2.0 * rx, 2.0 * ry), &pt(x, y), rx as f32, ry as f32, 0.0, 1.0, &[gsk::ColorStop::new(0.0, a), gsk::ColorStop::new(1.0, b)]);
    }

    /// Draw turned (degrees) around a point.
    fn turned(&self, x: f64, y: f64, by: f64, what: impl FnOnce()) {
        self.sn.save();
        self.sn.translate(&pt(x, y));
        self.sn.rotate(by as f32);
        self.sn.translate(&pt(-x, -y));
        what();
        self.sn.restore();
    }

    fn faint(&self, how: f64, what: impl FnOnce()) {
        self.sn.push_opacity(how);
        what();
        self.sn.pop();
    }

    /// A plastered wall with the light on it, and the stone ledge things stand on (its top is at
    /// y = 96).
    fn ledge(&self, w: f64) {
        let top = -self.up;
        let all = format!("M0 {top}H{w}V120H0Z");
        if self.dark {
            self.fade(&all, (top, "#20170f"), (96.0, "#3f2c1b"));
            self.glow(w * 0.5, 70.0, w * 0.52, 88.0, "#f0ad62", 0.3);
        } else {
            self.fade(&all, (top, "#ceb39b"), (96.0, "#e2ccb7"));
            // the sun comes in from the left, over the wall
            let x = w * 0.5 - 120.0;
            let lean = |y: f64| (y - top) * 0.62;
            for (from, wide, strong) in [(0.0, 104.0, 0.62), (122.0, 26.0, 0.42)] {
                let mut c = rgba("#fff4df");
                c.set_alpha(strong);
                self.fill(&format!("M{} {top}h{wide}l{} {}h-{wide}Z", x + from, lean(97.0), 97.0 - top), &c.to_str());
            }
        }
        self.fade(&format!("M0 96H{w}V120H0Z"), (96.0, self.by("#fbeedb", "#7a5836")), (120.0, self.by("#e6cfb5", "#4c351f")));
        self.fill(&format!("M0 96H{w}v1.200H0Z"), self.by("#fffaf0", "#b98a57"));
    }
}

/// A small photograph: evening over the hills.
fn photo(s: &Hand, x: f64, y: f64, w: f64, h: f64, r: f64) {
    s.sn.push_rounded_clip(&gsk::RoundedRect::from_rect(area(x, y, w, h), r as f32));
    s.fade(&format!("M{x} {y}h{w}v{h}h-{w}Z"), (y, "#2d8791"), (y + h * 0.72, "#ffd9a0"));
    s.dot(x + w * 0.66, y + h * 0.44, h * 0.15, "#fff6de");
    s.fill(&format!("M{x} {}q{} {} {} {}t{} {}V{}H{x}Z", y + h * 0.62, w * 0.26, -h * 0.22, w * 0.54, h * 0.02, w * 0.46, h * 0.02, y + h), "#c8683c");
    s.fill(&format!("M{x} {}q{} {} {} {}T{} {}V{}H{x}Z", y + h * 0.86, w * 0.3, -h * 0.2, w * 0.6, -h * 0.04, x + w, y + h * 0.74, y + h), "#7d3219");
    s.sn.pop();
}

/// "Send a photo from your phone without a cable": it flies from the phone to the PC.
fn photo_without_cable(s: &Hand, w: f64) {
    s.ledge(w);
    let x = w / 2.0;

    // the PC
    let (lx, ly) = (x - 138.0, 21.0);
    s.shadow((lx, ly, 112.0, 74.0, 6.0), (8.0, 6.0), 8.0, 0.34);
    s.rect(lx, ly, 112.0, 76.0, 6.0, s.by("#4a3428", "#1a120c"));
    s.rect(lx + 4.0, ly + 4.0, 104.0, 66.0, 2.5, "#fff6e6");
    photo(s, lx + 13.0, ly + 12.0, 86.0, 50.0, 2.5);
    s.shadow((lx - 10.0, 97.0, 132.0, 6.0, 3.0), (5.0, 4.0), 4.0, 0.4);
    s.fade(&format!("M{} 96.500h134l-5 5.500a4 4 0 0 1-3 1.500h-118a4 4 0 0 1-3-1.500Z", lx - 11.0), (96.0, s.by("#80604a", "#5a412c")), (104.0, s.by("#4a3428", "#21170f")));
    s.rect(lx + 45.0, 96.5, 22.0, 2.2, 1.1, s.by("#4a3428", "#21170f"));

    // the phone leans against the wall
    s.turned(x + 112.0, 99.0, 7.0, || {
        let (px, py) = (x + 88.0, 19.0);
        s.shadow((px, py, 44.0, 80.0, 8.0), (9.0, 5.0), 8.0, 0.4);
        s.rect(px, py, 44.0, 80.0, 8.0, s.by("#4a3428", "#1a120c"));
        s.rect(px + 3.0, py + 3.0, 38.0, 74.0, 5.5, "#fff6e6");
        s.rect(px + 16.0, py + 6.0, 12.0, 2.4, 1.2, "#4a3428");
        photo(s, px + 7.0, py + 14.0, 30.0, 25.0, 2.0);
        s.rect(px + 7.0, py + 45.0, 30.0, 11.0, 5.5, "#17707c");
        s.fill(&format!("M{} {}l7 3-7 3 1.500-3Z", px + 19.0, py + 47.5), "#ffffff");
        s.rect(px + 7.0, py + 61.0, 20.0, 2.6, 1.3, "#d8c3aa");
        s.rect(px + 7.0, py + 67.0, 26.0, 2.6, 1.3, "#d8c3aa");
    });

    // on its way
    s.dots(&format!("M{} 18C{} 5 {} 1 {} 25", x + 66.0, x + 46.0, x + 4.0, x - 19.0), 2.2, 6.5, s.by("#17707c", "#8fd8d8"));
    let print = |cx: f64, cy: f64, k: f64, turn: f64| {
        s.turned(cx, cy, turn, || {
            let (pw, ph) = (54.0 * k, 44.0 * k);
            let (px, py) = (cx - pw / 2.0, cy - ph / 2.0);
            s.shadow((px, py, pw, ph, 2.0), (9.0, 15.0), 9.0, 0.34);
            s.rect(px, py, pw, ph, 2.0, "#fffaf0");
            photo(s, px + 3.0 * k, py + 3.0 * k, pw - 6.0 * k, ph - 11.0 * k, 1.0);
        });
    };
    // (the way is not seen through what it left behind)
    s.turned(x + 64.0, 34.0, 16.0, || s.rect(x + 47.3, 20.4, 33.4, 27.2, 2.0, s.by("#ddc8b2", "#4b3520")));
    s.faint(0.45, || print(x + 64.0, 34.0, 0.62, 16.0));
    print(x + 22.0, 41.0, 1.0, -8.0);
}

/// A page: whose it is by the colour of its heading, with something of its own on it.
fn page(s: &Hand, x: f64, y: f64, ink: &str, kind: usize, high: bool) {
    let (w, h) = (48.0, 64.0);
    s.shadow((x, y, w, h, 2.5), if high { (10.0, 14.0) } else { (2.0, 2.0) }, if high { 9.0 } else { 3.0 }, if high { 0.42 } else { 0.32 });
    s.rect(x, y, w, h, 2.5, "#fffaf0");
    s.rect(x + 6.0, y + 7.0, if kind.is_multiple_of(2) { 26.0 } else { 20.0 }, 4.2, 2.1, ink);
    let row = |n: f64, long: f64| s.rect(x + 6.0, y + n, long, 2.4, 1.2, "#cdbba4");
    match kind {
        // a picture
        0 => {
            photo(s, x + 6.0, y + 16.0, 36.0, 22.0, 1.5);
            [(43.0, 36.0), (48.5, 36.0), (54.0, 22.0)].into_iter().for_each(|(n, l)| row(n, l));
        }
        // columns that grow
        1 => {
            for (i, t) in [9.0, 15.0, 12.0, 21.0].into_iter().enumerate() {
                s.rect(x + 7.0 + 9.0 * i as f64, y + 39.0 - t, 6.5, t, 1.0, ink);
            }
            s.rect(x + 6.0, y + 39.0, 36.0, 1.4, 0.7, "#8f7760");
            [(46.0, 36.0), (51.5, 28.0)].into_iter().for_each(|(n, l)| row(n, l));
        }
        // only words
        2 => {
            [(17.0, 36.0), (22.5, 36.0), (28.0, 30.0), (37.0, 36.0), (42.5, 36.0), (48.0, 34.0), (53.5, 18.0)].into_iter().for_each(|(n, l)| row(n, l));
        }
        // a name under it
        3 => {
            [(17.0, 36.0), (22.5, 36.0), (28.0, 24.0)].into_iter().for_each(|(n, l)| row(n, l));
            s.line(&format!("M{} {}c3-9 6-9 5-2s3 5 6-1 5-2 5 1 4 2 8-1", x + 9.0, y + 49.0), 1.7, ink);
            s.rect(x + 7.0, y + 54.0, 26.0, 1.2, 0.6, "#8f7760");
        }
        _ => {
            s.dot(x + 24.0, y + 30.0, 12.0, ink);
            s.fill(&format!("M{} {}V{}A12 12 0 0 1 {} {}Z", x + 24.0, y + 30.0, y + 18.0, x + 35.4, y + 33.7), "#f0c48a");
            [(47.0, 36.0), (52.5, 24.0)].into_iter().for_each(|(n, l)| row(n, l));
        }
    }
}

/// "Join two PDFs, or take a page out": two papers in one row, and one page is lifted from it.
fn pages_in_order(s: &Hand, w: f64) {
    s.ledge(w);
    let x = w / 2.0;
    let (one, two) = ("#17707c", "#b4441d");
    let y = 31.0;
    // where it was
    s.rect(x - 24.0, y, 48.0, 64.0, 2.5, s.by("rgba(74,52,40,.13)", "rgba(0,0,0,.28)"));
    for (n, ink, kind) in [(-2, one, 2), (-1, one, 0), (1, two, 1), (2, two, 4)] {
        page(s, x - 24.0 + 52.0 * f64::from(n), y, ink, kind, false);
    }
    // one rail holds them all
    s.shadow((x - 136.0, 95.0, 272.0, 8.0, 3.0), (4.0, 4.0), 5.0, 0.4);
    s.fade(&format!("M{} 94h272v5a4 4 0 0 1-4 4H{}a4 4 0 0 1-4-4Z", x - 136.0, x - 132.0), (94.0, s.by("#d2b28f", "#9b7146")), (103.0, s.by("#a98662", "#5f4327")));
    s.rect(x - 136.0, 94.0, 272.0, 1.2, 0.6, s.by("#f3dfc4", "#d3a26c"));
    // the one that is taken out
    s.turned(x, 36.0, 8.0, || page(s, x - 22.0, 4.0, one, 3, true));
}

/// Where a star stands, seen to the north: (right ascension in hours, declination in degrees), as
/// steps from the pole. The hour is that of a late summer evening: the Plough stands left of the
/// pole, Cassiopeia right of it.
fn star((ra, dec): (f64, f64)) -> (f64, f64) {
    let far = 2.0 * ((90.0 - dec).to_radians() / 2.0).tan();
    let turn = ((ra - 18.4) * 15.0).to_radians();
    (far * turn.sin(), -far * turn.cos())
}

/// The Plough, from its handle to the bowl and round it.
const PLOUGH: [(f64, f64); 7] = [(13.792, 49.31), (13.399, 54.93), (12.900, 55.96), (12.257, 57.03), (11.897, 53.69), (11.031, 56.38), (11.062, 61.75)];
/// The Little Bear, from the pole star.
const LITTLE: [(f64, f64); 7] = [(2.530, 89.26), (17.537, 86.59), (16.766, 82.04), (15.734, 77.79), (16.292, 75.76), (15.345, 71.83), (14.845, 74.16)];
const CASSIOPEIA: [(f64, f64); 5] = [(1.907, 63.67), (1.430, 60.24), (0.945, 60.72), (0.675, 56.54), (0.153, 59.15)];

/// "Look at tonight's sky": the stars as they are, over the roofs.
fn tonights_sky(s: &Hand, w: f64) {
    let (x, top) = (w / 2.0, -s.up);
    s.fade(&format!("M0 {top}H{w}V120H0Z"), (top, s.by("#0d2a47", "#081a30")), (112.0, s.by("#3a7f8c", "#28626f")));
    s.glow(x + 30.0, 118.0, w * 0.6, 40.0, "#ffbd7c", if s.dark { 0.42 } else { 0.6 });
    // the band of the Milky Way
    s.turned(x + 20.0, 40.0, -24.0, || {
        s.glow(x + 20.0, 40.0, w * 0.55, 21.0, "#bfe3ea", 0.13);
        s.glow(x - 10.0, 42.0, w * 0.3, 9.0, "#f4efe0", 0.07);
    });
    // far stars: always the same ones
    let mut n = 7u32;
    let mut next = || {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(n >> 12) / f64::from(1u32 << 20)
    };
    for _ in 0..170 {
        // (as thick on a wide picture as on a small one)
        let (sx, sy, big) = (x + (next() - 0.5) * 980.0, top + next() * (92.0 - top), next());
        if sx > 0.0 && sx < w {
            s.dot(sx, sy, 0.35 + big * big * 0.55, if big > 0.5 { "rgba(255,255,255,.75)" } else { "rgba(214,238,245,.5)" });
        }
    }
    let at = |p: (f64, f64)| {
        let (a, b) = star(p);
        (x + 12.0 + a * 146.0, 50.0 + b * 146.0)
    };
    let path = |l: &[(f64, f64)]| l.iter().enumerate().map(|(i, p)| (i, at(*p))).map(|(i, (a, b))| format!("{}{a:.2} {b:.2}", if i == 0 { "M" } else { "L" })).collect::<String>();
    let thin = "rgba(158,226,228,.62)";
    let bowl = |l: &[(f64, f64)]| format!("{}L{:.2} {:.2}", path(l), at(l[3]).0, at(l[3]).1);
    s.line(&bowl(&PLOUGH), 1.1, thin);
    s.line(&bowl(&LITTLE), 0.9, "rgba(158,226,228,.4)");
    s.line(&path(&CASSIOPEIA), 1.1, thin);
    let shine = |p: (f64, f64), r: f64| {
        let (a, b) = at(p);
        s.glow(a, b, r * 4.2, r * 4.2, "#dff6ff", 0.38);
        s.dot(a, b, r, "#fffdf4");
    };
    PLOUGH.iter().for_each(|p| shine(*p, 1.9));
    CASSIOPEIA.iter().for_each(|p| shine(*p, 1.7));
    LITTLE[1..].iter().for_each(|p| shine(*p, 1.0));
    // the pole star, that the two at the end of the bowl point to
    let (px, py) = at(LITTLE[0]);
    let (dx, dy) = at(PLOUGH[6]);
    s.dots(&format!("M{dx} {dy}L{px} {py}"), 1.1, 4.5, "rgba(255,226,170,.55)");
    s.glow(px, py, 13.0, 13.0, "#ffe9bd", 0.55);
    s.fill(&format!("M{px} {}l1.500 4.500 4.500 1.500-4.500 1.500-1.500 4.500-1.500-4.500-4.500-1.500 4.500-1.500Z", py - 6.0), "#fff6dc");

    roofs(s, w, x);
}

/// A wall with stepped merlons, a tower with a lit window, two cypresses, and someone who looks up.
fn roofs(s: &Hand, w: f64, x: f64) {
    let far = s.by("#1b4650", "#123038");
    s.fill(&format!("M0 104Q{} 92 {} 101T{w} 97V120H0Z", w * 0.2, w * 0.5), far);
    let wall = s.by("#0d2830", "#07171d");
    let mut d = String::from("M0 120V109");
    let mut at = x.rem_euclid(17.0) - 17.0;
    while at < w {
        // one merlon: two steps up, two down
        d.push_str(&format!("L{at:.2} 109h2v-3h2.500v-3h5v3h2.500v3h2"));
        at += 17.0;
    }
    d.push_str(&format!("L{w} 109V120Z"));
    s.fill(&d, wall);
    // the tower, at the right
    let t = x + 112.0;
    s.fill(&format!("M{t} 120V82h-2v-4h2v-3h3v3h3v-3h3v3h4v-3h3v3h3v-3h3v3h2v4h-2V120Z"), wall);
    s.glow(t + 11.0, 93.0, 13.0, 13.0, "#ffb45e", 0.5);
    s.fill(&format!("M{} 99v-6.500a4 4 0 1 1 5 0V99Z", t + 8.5), "#ffd08a");
    for (cx, high) in [(x - 141.0, 40.0), (x - 130.0, 29.0)] {
        let y = 112.0 - high;
        s.fill(&format!("M{cx} {y}C{} {} {} {} {cx} 114C{} {} {} {} {cx} {y}Z", cx + 6.5, y + high * 0.45, cx + 6.0, y + high * 0.9, cx - 6.0, y + high * 0.9, cx - 6.5, y + high * 0.45), wall);
    }
    // someone at a telescope
    let p = x - 62.0;
    s.dot(p, 90.0, 3.2, wall);
    s.fill(&format!("M{} 109l1.500-12.500a3.500 3.500 0 0 1 6.500-.5l1.500 13Z", p - 5.0), wall);
    s.line(&format!("M{} 98l7-3.500", p + 1.0), 2.2, wall);
    s.line(&format!("M{} 95.500l15-11", p + 5.0), 3.4, wall);
    s.line(&format!("M{} 92l-4 17M{} 92l4.500 17M{} 92v17", p + 11.0, p + 11.0, p + 11.0), 1.3, wall);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stars_stand_right() {
        // the two at the end of the bowl point to the pole star, five times their distance away
        let (merak, dubhe, pole) = (star(PLOUGH[5]), star(PLOUGH[6]), star(LITTLE[0]));
        let (ax, ay) = (dubhe.0 - merak.0, dubhe.1 - merak.1);
        let (bx, by) = (pole.0 - dubhe.0, pole.1 - dubhe.1);
        let (a, b) = (ax.hypot(ay), bx.hypot(by));
        let off = ((ax * by - ay * bx) / (a * b)).asin().to_degrees().abs();
        assert!(off < 8.0, "{off}°");
        assert!((4.0..6.5).contains(&(b / a)), "{}", b / a);
        // and Cassiopeia is on the other side
        assert!(star(CASSIOPEIA[2]).0 > 0.3 && star(PLOUGH[3]).0 < -0.3);
    }

    #[test]
    fn only_what_is_drawn_has_a_picture() {
        assert!(pic_names().iter().all(|n| include_str!("wishes.rs").contains(&format!("\"{n}\" =>"))));
        let c = andalus_core::catalog::Catalog::load().unwrap();
        assert!(pic_names().iter().all(|n| c.app(n).is_some()), "the app of a wish is in the catalogue");
    }

    fn pic_names() -> [&'static str; 3] {
        ["localsend", "pdfarranger", "stellarium"]
    }
}
