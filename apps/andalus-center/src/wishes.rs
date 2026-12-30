//! The drawings of the wishes on "Get apps": what one could do, before the name of the app that does
//! it. Each is a small scene in the courtyard. By day things stand on a stone ledge with the same sun
//! as the page, by night a lamp is lit beside them. They are made for a wide, low picture (three to
//! one) and fill whatever width they get; what matters stays whole in the middle.
use crate::pic::Pic;
use crate::theme;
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
        "gcompris" => child_with_blocks,
        "qtscrcpy" => phone_on_the_screen,
        "blanket" => rain_at_the_window,
        "upscayl" => small_and_large,
        "keepassxc" => one_key,
        "speech-note" => spoken_and_written,
        "foliate" => book_under_a_lamp,
        "czkawka" => twice_on_the_line,
        "anki" => cards_that_stay,
        "kooha" => screen_filmed,
        "losslesscut" => best_minute,
        _ => return None,
    };
    let paint = move |sn: &gtk::Snapshot, _: &gtk::Widget, w: f64, h: f64| {
        let dark = theme::look().dark();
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

/// (a third look sees every colour of these scenes its own way)
fn rgba(c: &str) -> gdk::RGBA {
    theme::seen(theme::rgba(c))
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

/// The grounds: besides the ledge there are the garden and the room (and nights of their own), so
/// that three wishes side by side never look alike (`guides/wishes.toml` has the order).
impl Hand<'_> {
    /// A horseshoe arch: its middle, the radius of its round, where it stands, and the middle of the
    /// round.
    fn arch(x: f64, r: f64, base: f64, round: f64) -> String {
        let (leg, at) = (r * 0.88, round + r * 0.475);
        format!("M{} {base}V{at}A{r} {r} 0 1 1 {} {at}V{base}Z", x - leg, x + leg)
    }

    /// The garden: an arcade, a hedge, a lawn (things stand at y = 100), the sun at the left.
    fn garden(&self, w: f64) {
        let (x, top) = (w / 2.0, -self.up);
        self.fade(&format!("M0 {top}H{w}V80H0Z"), (top, self.by("#86c0c4", "#0c2036")), (70.0, self.by("#fdeccb", "#2d606b")));
        self.glow(x - 150.0, 6.0, 150.0, 90.0, self.by("#fff3cf", "#d8ecf0"), if self.dark { 0.22 } else { 0.85 });
        let (wall, shade) = (self.by("#ecd3b4", "#33404a"), self.by("#c79c76", "#1a2a35"));
        self.fill(&format!("M0 46H{w}V92H0Z"), wall);
        self.fill(&format!("M0 43H{w}v3.500H0Z"), self.by("#f8e6cc", "#465661"));
        self.fill(&format!("M0 46.500H{w}v1.500H0Z"), self.by("#cfae8b", "#243440"));
        let mut a = x.rem_euclid(33.0) - 33.0;
        while a < w + 20.0 {
            self.fill(&Hand::arch(a, 11.5, 92.0, 65.0), shade);
            a += 33.0;
        }
        let (leaf, light) = (self.by("#4f8058", "#17382f"), self.by("#74a269", "#24503f"));
        let mut a = x.rem_euclid(15.0) - 15.0;
        while a < w + 15.0 {
            self.dot(a, 89.0, 8.5, leaf);
            self.dot(a - 2.0, 86.5, 5.0, light);
            a += 15.0;
        }
        self.fade(&format!("M0 90H{w}V120H0Z"), (90.0, self.by("#9dbb74", "#28503f")), (120.0, self.by("#7a9c5c", "#173428")));
        // orange trees, beside what matters
        for a in [x - 196.0, x + 196.0, x - 268.0, x + 268.0, x - 340.0, x + 340.0] {
            self.orange_tree(a);
        }
    }

    fn orange_tree(&self, x: f64) {
        self.rect(x - 2.2, 62.0, 4.4, 41.0, 1.5, self.by("#7a5236", "#2c2018"));
        let (leaf, light) = (self.by("#477a50", "#1b4236"), self.by("#6b9c60", "#2b5b46"));
        for (a, b, r) in [(0.0, 42.0, 19.0), (-13.0, 52.0, 13.0), (13.0, 52.0, 13.0)] {
            self.dot(x + a, b, r, leaf);
        }
        self.dot(x - 6.0, 36.0, 11.0, light);
        for (a, b) in [(-11.0, 50.0), (3.0, 40.0), (12.0, 53.0), (-3.0, 56.0), (9.0, 33.0)] {
            self.dot(x + a, b, 3.1, self.by("#f08a34", "#d9803a"));
            self.dot(x + a - 1.0, b - 1.0, 1.0, "rgba(255,240,210,.7)");
        }
    }

    /// The room: a pale wall with the window's light on it, tiles below, a table of dark wood (its
    /// top is at y = 96).
    fn room(&self, w: f64) {
        let (x, top) = (w / 2.0, -self.up);
        self.fade(&format!("M0 {top}H{w}V96H0Z"), (top, self.by("#b4d0ca", "#0d2831")), (72.0, self.by("#dfe8da", "#1f5059")));
        if self.dark {
            self.glow(x, 58.0, w * 0.46, 72.0, "#ffc27c", 0.26);
        } else {
            // the same sun as over the ledge, through three bars of a window
            let lean = (68.0 - top) * 0.62;
            for (from, wide) in [(-128.0, 40.0), (-80.0, 40.0), (-32.0, 40.0), (92.0, 26.0)] {
                self.fill(&format!("M{} {top}h{wide}l{lean} {}h-{wide}Z", x + from, 68.0 - top), "rgba(255,247,224,.55)");
            }
        }
        self.fade(&format!("M0 70H{w}V96H0Z"), (70.0, self.by("#1f7e88", "#14525c")), (96.0, self.by("#17656f", "#0d3a43")));
        self.fill(&format!("M0 68H{w}v2.200H0Z"), self.by("#fbf0da", "#7fb3b0"));
        let mut a = x.rem_euclid(20.0) - 20.0;
        let star = self.by("#f3dcb4", "#6fa5a2");
        while a < w + 20.0 {
            // two squares, one on its corner: the star of eight
            self.fill(&format!("M{} 78.500h9v9h-9Z", a - 4.5), star);
            self.fill(&format!("M{a} 76.600l6.400 6.400-6.400 6.400-6.400-6.400Z"), star);
            self.dot(a, 83.0, 2.4, self.by("#c8683c", "#a5552f"));
            self.fill(&format!("M{} 83l2-2 2 2-2 2Z", a + 8.0), star);
            a += 20.0;
        }
        self.fade(&format!("M0 96H{w}V120H0Z"), (96.0, self.by("#b0714a", "#6b4128")), (120.0, self.by("#84492b", "#3b2214")));
        self.fill(&format!("M0 96H{w}v1.200H0Z"), self.by("#dba27a", "#a56c44"));
    }

    /// A screen on its foot, with nothing on it yet; its picture is at (x + 4, y + 4), 8 smaller.
    fn screen(&self, x: f64, y: f64, w: f64, h: f64) {
        let c = self.by("#4a3428", "#1a120c");
        let m = x + w / 2.0;
        self.shadow((m - 26.0, 96.0, 52.0, 5.0, 2.5), (6.0, 3.0), 4.0, 0.4);
        self.fill(&format!("M{} {}h16l3 {}h-22Z", m - 8.0, y + h - 2.0, 100.0 - y - h), c);
        self.rect(m - 25.0, 97.0, 50.0, 4.5, 2.2, c);
        self.shadow((x, y, w, h, 6.0), (8.0, 6.0), 8.0, 0.34);
        self.rect(x, y, w, h, 6.0, c);
        self.rect(x + 4.0, y + 4.0, w - 8.0, h - 8.0, 2.5, "#fff6e6");
    }

    /// A crescent, open to the right and up.
    fn crescent(&self, x: f64, y: f64, r: f64, c: &str) {
        self.turned(x, y, -28.0, || self.fill(&format!("M{} {}A{r} {r} 0 1 0 {} {}A{} {} 0 1 1 {} {}Z", x + r * 0.42, y - r * 0.9, x + r * 0.42, y + r * 0.9, r * 0.92, r * 0.92, x + r * 0.42, y - r * 0.9), c));
    }

    /// The arrow of a mouse.
    fn pointer(&self, x: f64, y: f64, k: f64) {
        let d = format!("M{x} {y}l{} {}l{} {}l{} {}l{} {}l{} {}l{} {}Z", 0.0, 17.0 * k, 4.0 * k, -3.6 * k, 3.0 * k, 6.6 * k, 3.4 * k, -1.6 * k, -3.0 * k, -6.4 * k, 5.4 * k, -0.4 * k);
        self.line(&d, 2.4 * k, "#fffaf0");
        self.fill(&d, "#2b1d12");
    }
}

/// Pictures of different things, for where one must be told from another.
fn motif(s: &Hand, x: f64, y: f64, w: f64, h: f64, kind: usize) {
    if kind == 0 {
        return photo(s, x, y, w, h, 1.5);
    }
    s.sn.push_rounded_clip(&gsk::RoundedRect::from_rect(area(x, y, w, h), 1.5));
    let all = format!("M{x} {y}h{w}v{h}h-{w}Z");
    match kind {
        // a boat
        1 => {
            s.fade(&all, (y, "#a9d6dc"), (y + h * 0.62, "#f7efdc"));
            s.fade(&format!("M{x} {}h{w}v{h}h-{w}Z", y + h * 0.62), (y + h * 0.62, "#2f8c98"), (y + h, "#125763"));
            let (m, b) = (x + w * 0.5, y + h * 0.7);
            s.fill(&format!("M{m} {}v{}h{}Z", b - h * 0.52, h * 0.46, w * 0.24), "#fffaf0");
            s.fill(&format!("M{} {}v{}h-{}Z", m - w * 0.03, b - h * 0.4, h * 0.34, w * 0.16), "#f0c48a");
            s.fill(&format!("M{} {b}h{}l-{} {}h-{}Z", m - w * 0.24, w * 0.5, w * 0.08, h * 0.12, w * 0.33), "#7d3219");
        }
        // a palm
        2 => {
            s.fade(&all, (y, "#ffe3ad"), (y + h, "#f3b777"));
            s.fill(&format!("M{x} {}q{} {} {w} 0v{h}h-{w}Z", y + h * 0.82, w * 0.5, -h * 0.14), "#b4683a");
            let (m, t) = (x + w * 0.5, y + h * 0.32);
            s.line(&format!("M{m} {t}q{} {} {} {}", w * 0.05, h * 0.25, -w * 0.02, h * 0.48), w * 0.05, "#7a4a2a");
            for (a, b) in [(-0.36, 0.1), (-0.26, -0.13), (0.26, -0.13), (0.36, 0.1), (-0.15, 0.24), (0.17, 0.24)] {
                s.line(&format!("M{m} {t}q{} {} {} {}", w * a * 0.5, h * (b * 0.3 - 0.1), w * a, h * b), w * 0.055, "#2f7d5c");
            }
        }
        // the moon
        _ => {
            s.fade(&all, (y, "#122f4c"), (y + h, "#3d7f8b"));
            s.crescent(x + w * 0.6, y + h.min(w * 1.3) * 0.32, w.min(h) * 0.2, "#fff3d2");
            s.fill(&format!("M{x} {}l{} {}l{} {}l{} {}l{} {}V{}H{x}Z", y + h * 0.86, w * 0.26, -h * 0.26, w * 0.2, h * 0.17, w * 0.24, -h * 0.24, w * 0.3, h * 0.26, y + h), "#0a2430");
        }
    }
    s.sn.pop();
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

/// "Games a child learns from": a child in the garden, with blocks of every shape.
fn child_with_blocks(s: &Hand, w: f64) {
    s.garden(w);
    let x = w / 2.0;
    let block = |bx: f64, by: f64, c: &str, side: &str| {
        s.shadow((bx, by, 31.0, 31.0, 3.0), (7.0, 4.0), 4.0, 0.3);
        s.rect(bx, by, 31.0, 31.0, 3.0, side);
        s.rect(bx, by, 28.5, 28.5, 3.0, c);
    };
    let cream = "#fff6e2";
    block(x - 108.0, 76.0, "#1b8290", "#0f5560");
    s.dot(x - 93.7, 90.3, 8.2, cream);
    block(x - 74.0, 76.0, "#e0a23c", "#a87220");
    s.fill(&format!("M{} 81l9.500 16.500h-19Z", x - 59.8), cream);
    block(x - 40.0, 76.0, "#c4532a", "#8a3315");
    s.rect(x - 33.2, 82.8, 15.0, 15.0, 1.5, cream);
    block(x - 91.0, 44.5, "#c4532a", "#8a3315");
    s.fill(&format!("M{} 50l2.900 5.900 6.500.9-4.700 4.600 1.100 6.400-5.800-3-5.800 3 1.100-6.400-4.700-4.600 6.500-.9Z", x - 76.8), cream);
    block(x - 57.0, 44.5, "#1b8290", "#0f5560");
    s.fill(&format!("M{} 67.500c-14-9-8.500-17 0-10.500 8.500-6.500 14 1.500 0 10.500Z", x - 42.8), cream);
    // the child kneels and brings the last one
    let c = x + 34.0;
    let (skin, hair) = ("#d99a6c", "#3b2417");
    s.shadow((c - 6.0, 101.0, 48.0, 6.0, 3.0), (6.0, 2.0), 4.0, 0.34);
    s.fill(&format!("M{} 105c-3-9 6-15 17-15 13 0 20 6 20 11 0 3-2 4-5 4Z", c - 2.0), "#2f5d7c");
    s.rect(c + 27.0, 100.0, 15.0, 6.0, 3.0, "#8a3315");
    s.fill(&format!("M{} 95c-3-14 1-25 13-25 11 0 15 10 14 25Z", c + 6.0), "#e8a13a");
    s.line(&format!("M{} 76c-8 2-17 1-26-5", c + 13.0), 6.4, "#cf8a26");
    s.dot(c - 14.5, 70.5, 3.5, skin);
    s.dot(c + 17.0, 57.5, 13.2, skin);
    s.fill(&format!("M{} 56c-2-17 27-19 28-1 .5 7-2 12-6 14 1-6-1-10-4-13-6 1-12 1-18 0Z", c + 4.0), hair);
    s.dot(c + 9.5, 59.5, 1.4, hair);
    s.line(&format!("M{} 64.500c2 2 4 2 5.500.5", c + 7.0), 1.3, "#8a4a2c");
    s.turned(c - 21.0, 56.0, -12.0, || {
        block(c - 38.0, 40.0, "#e0a23c", "#a87220");
        s.dot(c - 23.8, 54.2, 8.4, cream);
        s.dot(c - 23.8, 54.2, 4.0, "#e0a23c");
    });
    // a kite, up in the wind
    s.line(&format!("M{} 27c-5 14-13 14-9 28s-9 20-5 47", x + 114.0), 1.1, s.by("#7a5236", "#c9b18f"));
    s.turned(x + 118.0, 18.0, 18.0, || {
        s.fill(&format!("M{} 2l11 14-11 17-11-17Z", x + 118.0), "#c4532a");
        s.fill(&format!("M{} 2v31l-11-17Z", x + 118.0), "#f0b04c");
        s.fill(&format!("M{} 16h11l-11 17Z", x + 118.0), "#1b8290");
    });
}

/// What a phone shows: signs in rows over a picture. The same twice, so that one sees it is one.
fn phone_home(s: &Hand, x: f64, y: f64, w: f64, h: f64) {
    motif(s, x, y, w, h, 3);
    let (gap, a) = (w * 0.12, w * 0.168);
    for (n, c) in ["#f0b04c", "#fffaf0", "#e0673a", "#8fd8d8", "#fffaf0", "#7fb86a", "#fffaf0", "#f0b04c"].into_iter().enumerate() {
        let (col, row) = ((n % 4) as f64, (n / 4) as f64);
        s.rect(x + gap * 0.9 + col * (a + gap * 0.45), y + h * 0.5 + row * (a + gap * 0.7), a, a, a * 0.3, c);
    }
    s.rect(x + w * 0.1, y + h * 0.86, w * 0.8, h * 0.08, h * 0.04, "rgba(255,250,240,.4)");
}

/// "See your Android phone on this screen": the phone, and the same phone large, under the mouse.
fn phone_on_the_screen(s: &Hand, w: f64) {
    s.room(w);
    let x = w / 2.0;
    s.screen(x - 124.0, 8.0, 142.0, 83.0);
    s.fade(&format!("M{} 12h134v75h-134Z", x - 120.0), (12.0, "#f7e6cc"), (87.0, "#e2c29b"));
    // there: the phone, as high as the screen
    let c = x - 53.0;
    s.shadow((c - 19.0, 14.0, 38.0, 71.0, 5.0), (4.0, 3.0), 5.0, 0.36);
    s.rect(c - 19.0, 14.0, 38.0, 71.0, 5.0, "#2b1d12");
    phone_home(s, c - 16.5, 16.5, 33.0, 66.0);
    s.pointer(c + 8.0, 54.0, 0.95);
    // here: the phone itself, on its wire
    s.line(&format!("M{} 98c-14 11-46 11-60 1", x + 82.0), 2.4, s.by("#2b1d12", "#0d0805"));
    s.turned(x + 92.0, 98.0, 6.0, || {
        let p = x + 72.0;
        s.shadow((p, 26.0, 41.0, 73.0, 7.5), (9.0, 5.0), 8.0, 0.4);
        s.rect(p, 26.0, 41.0, 73.0, 7.5, s.by("#4a3428", "#1a120c"));
        phone_home(s, p + 3.0, 29.0, 35.0, 67.0);
    });
}

/// "Rain while you work": rain behind an arched window, warm light before it.
fn rain_at_the_window(s: &Hand, w: f64) {
    let (x, top) = (w / 2.0, -s.up);
    s.fade(&format!("M0 {top}H{w}V120H0Z"), (top, s.by("#2a3a52", "#121c2c")), (100.0, s.by("#4d5a6e", "#26344a")));
    // three windows, one rain
    let panes: String = [(x - 96.0, 34.0), (x, 40.0), (x + 96.0, 34.0), (x - 184.0, 34.0), (x + 184.0, 34.0), (x - 272.0, 34.0), (x + 272.0, 34.0)].map(|(a, r)| Hand::arch(a, r, 97.0, 44.0)).concat();
    s.line(&panes, 7.0, s.by("#6d7788", "#33425a"));
    if let Ok(p) = gsk::Path::parse(&panes) {
        s.sn.push_fill(&p, gsk::FillRule::Winding);
        s.fade(&format!("M0 {top}H{w}V97H0Z"), (0.0, "#0d2a42"), (97.0, "#3e7f8e"));
        s.fill(&format!("M0 88Q{} 70 {} 84T{w} 78V97H0Z", w * 0.25, w * 0.5), "#17424e");
        for a in [x - 118.0, x - 88.0, x + 22.0, x + 104.0] {
            s.fill(&format!("M{a} 97C{} 80 {} 66 {a} 48C{} 66 {} 80 {a} 97Z", a + 9.0, a + 7.0, a - 7.0, a - 9.0), "#0f323d");
        }
        let mut n = 0.0;
        while n * 9.0 < w + 60.0 {
            for (k, y) in [6.0, 31.0, 55.0, 78.0].into_iter().enumerate() {
                let (a, b) = (n * 9.0 + (k as f64) * 4.1, y + (n * 13.7) % 21.0);
                s.line(&format!("M{a:.1} {b:.1}l-4 12"), if n as i64 % 3 == 0 { 1.5 } else { 0.9 }, if n as i64 % 3 == 0 { "rgba(214,240,246,.7)" } else { "rgba(190,226,236,.42)" });
            }
            n += 1.0;
        }
        s.sn.pop();
    }
    // the desk, with someone's work and tea on it
    s.fade(&format!("M0 97H{w}V120H0Z"), (97.0, s.by("#a8683f", "#7a4a2c")), (120.0, s.by("#6e3f24", "#40240f")));
    s.fill(&format!("M0 97H{w}v1.200H0Z"), s.by("#e0a678", "#b87c4e"));
    s.glow(x - 6.0, 82.0, 105.0, 50.0, "#ffbe70", 0.5);
    s.shadow((x - 60.0, 99.0, 100.0, 6.0, 3.0), (7.0, 4.0), 5.0, 0.5);
    s.rect(x - 48.0, 49.0, 76.0, 51.0, 4.5, "#2b1d12");
    s.rect(x - 45.0, 52.0, 70.0, 44.0, 2.0, "#fff3da");
    for (n, (a, l, c)) in [(0.0, 26.0, "#17707c"), (0.0, 48.0, "#d0b795"), (0.0, 42.0, "#d0b795"), (0.0, 50.0, "#d0b795"), (0.0, 30.0, "#d0b795")].into_iter().enumerate() {
        s.rect(x - 38.0 + a, 58.0 + 7.0 * n as f64, l, 3.0, 1.5, c);
    }
    s.fill(&format!("M{} 99h92l-4 5h-84Z", x - 56.0), "#5a4030");
    let t = x + 66.0;
    s.shadow((t - 9.0, 86.0, 22.0, 17.0, 5.0), (7.0, 3.0), 5.0, 0.5);
    s.line(&format!("M{} 88c9-3 9 10-1 9", t + 11.0), 3.0, "#f3e2c8");
    s.fill(&format!("M{} 82h24v11a10 10 0 0 1-10 10h-4a10 10 0 0 1-10-10Z", t - 12.0), "#fbeed8");
    s.fill(&format!("M{} 87h24v4.500h-24Z", t - 12.0), "#c4532a");
    for (a, k) in [(-5.0, 0.55), (3.0, 0.4)] {
        s.faint(k, || s.line(&format!("M{} 77c-5-6 5-9 0-16s4-8 1-13", t + a), 2.6, "#fff6e6"));
    }
}

/// A flower for "small and large": the colour at a place (both from -1 to 1).
fn flower(u: f64, v: f64) -> &'static str {
    let (r, t) = (u.hypot(v), v.atan2(u));
    let petal = 0.70 + 0.16 * (t * 8.0).cos();
    if r < 0.24 {
        "#f3b443"
    } else if r < 0.34 {
        "#8a2f14"
    } else if r < petal {
        if r < 0.52 { "#d9582c" } else { "#ee8350" }
    } else if v > 0.25 - u * 0.3 {
        "#2f7d6b"
    } else {
        "#7cc0b8"
    }
}

/// "Make a small picture large and clear": the same flower, small and coarse, large and fine.
fn small_and_large(s: &Hand, w: f64) {
    s.garden(w);
    let x = w / 2.0;
    let (a, b, big) = (x + 6.0, 7.0, 88.0);
    let (c, d, small) = (x - 112.0, 52.0, 40.0);
    // from the one to the other
    let light = s.by("rgba(255,248,226,.5)", "rgba(160,224,224,.2)");
    s.fill(&format!("M{} {d}L{a} {b}V{}L{} {}Z", c + small, b + big, c + small, d + small), light);
    // the large one, on an easel
    let wood = s.by("#7a5236", "#4d331f");
    s.shadow((a + 8.0, 104.0, 84.0, 5.0, 2.5), (8.0, 2.0), 5.0, 0.36);
    s.line(&format!("M{} 90l-9 19M{} 90l9 19", a + 18.0, a + big - 18.0), 4.0, wood);
    s.shadow((a, b, big, big, 2.0), (9.0, 7.0), 8.0, 0.36);
    s.rect(a - 4.0, b - 4.0, big + 8.0, big + 8.0, 2.5, s.by("#b98250", "#8d6138"));
    s.rect(a - 1.2, b - 1.2, big + 2.4, big + 2.4, 1.0, "#fffaf0");
    s.sn.push_clip(&area(a, b, big, big));
    s.fill(&format!("M{a} {b}h{big}v{big}h-{big}Z"), "#7cc0b8");
    let (mx, my, k) = (a + big / 2.0, b + big / 2.0, big / 2.0);
    s.fill(&format!("M{a} {}L{} {}V{}H{a}Z", my + k * 0.55, a + big, my - k * 0.05, b + big), "#2f7d6b");
    for n in 0..8 {
        s.turned(mx, my, 45.0 * f64::from(n), || {
            s.fill(&format!("M{mx} {my}C{} {} {} {} {} {my}C{} {} {} {} {mx} {my}Z", mx + k * 0.3, my - k * 0.42, mx + k * 0.74, my - k * 0.36, mx + k * 0.86, mx + k * 0.74, my + k * 0.36, mx + k * 0.3, my + k * 0.42), "#ee8350");
            s.fill(&format!("M{mx} {my}C{} {} {} {} {} {my}C{} {} {} {} {mx} {my}Z", mx + k * 0.25, my - k * 0.2, mx + k * 0.5, my - k * 0.18, mx + k * 0.66, mx + k * 0.5, my + k * 0.18, mx + k * 0.25, my + k * 0.2), "#d9582c");
        });
    }
    s.dot(mx, my, k * 0.31, "#8a2f14");
    s.dot(mx, my, k * 0.24, "#f3b443");
    for n in 0..9 {
        let t = f64::from(n) * 2.4;
        let r = k * 0.065 * f64::from(n).sqrt();
        s.dot(mx + r * t.cos(), my + r * t.sin(), 1.3, "#b9741c");
    }
    s.sn.pop();
    // the small one
    s.shadow((c, d, small, small, 1.0), (7.0, 6.0), 6.0, 0.36);
    s.line(&format!("M{} {}v18", c + small / 2.0, d + small), 4.0, wood);
    s.rect(c - 3.0, d - 3.0, small + 6.0, small + 6.0, 1.5, "#fffaf0");
    let n = 11;
    let step = small / f64::from(n);
    for i in 0..n {
        for j in 0..n {
            let (u, v) = ((f64::from(i) + 0.5) * 2.0 / f64::from(n) - 1.0, (f64::from(j) + 0.5) * 2.0 / f64::from(n) - 1.0);
            // (a hair wider, or the seams show)
            s.sn.append_color(&rgba(flower(u, v)), &area(c + f64::from(i) * step, d + f64::from(j) * step, step + 0.5, step + 0.5));
        }
    }
}

/// "Remember one password instead of fifty": all the slips are in one chest, and there is one key.
fn one_key(s: &Hand, w: f64) {
    s.ledge(w);
    let x = w / 2.0;
    let slip = |a: f64, b: f64, turn: f64, dots: i32, c: &str| {
        s.turned(a + 17.0, b + 14.0, turn, || {
            s.shadow((a, b, 34.0, 27.0, 1.5), (3.0, 3.0), 4.0, 0.3);
            s.rect(a, b, 34.0, 27.0, 1.5, c);
            for n in 0..dots {
                s.dot(a + 6.0 + 5.4 * f64::from(n), b + 8.5, 1.8, "#4a3428");
            }
            s.rect(a + 4.5, b + 14.5, 22.0, 2.0, 1.0, "rgba(74,52,40,.35)");
        });
    };
    // the lid, open
    let c = x - 128.0;
    s.shadow((c, 58.0, 112.0, 42.0, 4.0), (9.0, 5.0), 8.0, 0.38);
    s.fade(&format!("M{} 60l7-31a5 5 0 0 1 5-4h84a5 5 0 0 1 5 4l7 31Z", c + 2.0), (25.0, s.by("#8a5230", "#5e371f")), (60.0, s.by("#5c3319", "#38200f")));
    slip(c + 10.0, 27.0, -16.0, 5, "#fff3d6");
    slip(c + 66.0, 28.0, 15.0, 4, "#cfe8e2");
    slip(c + 26.0, 15.0, -5.0, 4, "#ffd9bd");
    slip(c + 50.0, 17.0, 8.0, 5, "#fffaf0");
    slip(c + 38.0, 30.0, 2.0, 5, "#f7e2a8");
    // the chest
    s.fade(&format!("M{c} 56h112v40a5 5 0 0 1-5 5h-102a5 5 0 0 1-5-5Z"), (56.0, s.by("#a8683f", "#7a4a2c")), (101.0, s.by("#7c4526", "#4b2a15")));
    let brass = s.by("#e2b25a", "#d29a48");
    s.rect(c, 56.0, 112.0, 4.5, 1.0, brass);
    for a in [14.0, 92.0] {
        s.rect(c + a, 60.0, 6.0, 41.0, 0.0, brass);
        for b in [66.0, 80.0, 94.0] {
            s.dot(c + a + 3.0, b, 1.4, "#8a5a1e");
        }
    }
    s.fill(&format!("M{} 60h26v17a13 13 0 0 1-26 0Z", c + 43.0), brass);
    s.dot(c + 56.0, 71.0, 3.8, "#3b2010");
    s.fill(&format!("M{} 71h3l2 11h-7Z", c + 54.5), "#3b2010");
    // the key leans beside it
    let key = |dx: f64, dy: f64, c: &str, hole: Option<&str>| {
        let (a, b) = (x + 92.0 + dx, 33.0 + dy);
        let star: String = (0..8).map(|n| {
            let t = f64::from(n) * std::f64::consts::FRAC_PI_4;
            format!("M{:.2} {:.2}a7.500 7.500 0 1 0 15 0a7.500 7.500 0 1 0-15 0Z", a - 7.5 + 13.0 * t.cos(), b + 13.0 * t.sin())
        }).collect();
        s.fill(&star, c);
        s.dot(a, b, 15.0, c);
        s.rect(a - 4.2, b + 14.0, 8.4, 60.0, 3.0, c);
        s.rect(a - 7.5, b + 21.0, 15.0, 4.5, 2.0, c);
        s.fill(&format!("M{a} {}h17v7h-6v4h6v7h-17Z", b + 53.0), c);
        if let Some(h) = hole {
            s.dot(a, b, 8.5, h);
        }
    };
    s.turned(x + 92.0, 104.0, 16.0, || {
        s.sn.push_blur(7.0);
        s.faint(if s.dark { 0.6 } else { 0.4 }, || key(9.0, 3.0, "#1c0f08", None));
        s.sn.pop();
        key(1.3, 1.3, "#9c6a20", None);
        key(0.0, 0.0, brass, Some(s.by("#d9c0a8", "#4a3420")));
        s.line(&format!("M{} 60v42M{} 27c2-6 7-8 12-8", x + 90.0, x + 80.0), 1.6, "rgba(255,246,214,.75)");
    });
}

/// "Talk, and it writes": the sound goes in at the left and comes out as lines.
fn spoken_and_written(s: &Hand, w: f64) {
    s.room(w);
    let x = w / 2.0;
    // the microphone
    let m = x - 108.0;
    let metal = s.by("#3e2c22", "#17100b");
    s.shadow((m - 20.0, 98.0, 40.0, 5.0, 2.5), (7.0, 3.0), 4.0, 0.42);
    s.shadow((m - 13.0, 14.0, 26.0, 48.0, 13.0), (9.0, 6.0), 8.0, 0.36);
    s.line(&format!("M{} 44v3a21 21 0 0 0 42 0v-3M{m} 68v30", m - 21.0), 4.4, metal);
    s.rect(m - 19.0, 96.5, 38.0, 5.0, 2.5, metal);
    s.rect(m - 13.0, 12.0, 26.0, 48.0, 13.0, "#c4532a");
    s.rect(m - 10.0, 17.0, 4.0, 23.0, 2.0, "rgba(255,226,190,.38)");
    for b in [24.0, 30.0, 36.0] {
        s.line(&format!("M{} {b}h14", m - 7.0), 2.2, "rgba(60,20,8,.5)");
    }
    s.rect(m - 13.0, 43.0, 26.0, 4.0, 0.0, "#f3dcb4");
    // the sheet
    let p = x + 28.0;
    s.shadow((p, 9.0, 98.0, 90.0, 3.0), (9.0, 6.0), 8.0, 0.38);
    s.rect(p, 9.0, 98.0, 90.0, 3.0, "#fffaf0");
    let teal = "#17707c";
    for (n, l) in [74.0, 80.0, 62.0, 78.0].into_iter().enumerate() {
        s.rect(p + 9.0, 21.0 + 12.5 * n as f64, l, 4.4, 2.2, if n == 3 { teal } else { "#c9b59c" });
    }
    s.rect(p + 9.0, 71.0, 30.0, 4.4, 2.2, teal);
    s.rect(p + 43.0, 67.0, 2.4, 12.0, 1.2, "#c4532a");
    // what is said: louder in the middle, and lines at the end
    for (n, h) in [9.0, 20.0, 34.0, 22.0, 44.0, 30.0, 16.0, 26.0, 11.0, 5.0].into_iter().enumerate() {
        s.rect(x - 76.0 + 9.4 * n as f64, 38.0 - h / 2.0, 4.8, h, 2.4, s.by("#fffaf0", "#f3e2c0"));
        s.rect(x - 76.0 + 9.4 * n as f64, 38.0 - h / 2.0, 4.8, h, 2.4, s.by("rgba(23,112,124,.86)", "rgba(143,216,216,.8)"));
    }
}

/// "Read a book in peace": an open book under a lamp, the night in the window.
fn book_under_a_lamp(s: &Hand, w: f64) {
    let (x, top) = (w / 2.0, -s.up);
    s.fade(&format!("M0 {top}H{w}V120H0Z"), (top, s.by("#4b2b26", "#241513")), (100.0, s.by("#7d4633", "#46281c")));
    s.glow(x - 74.0, 40.0, 190.0, 92.0, "#ffb964", 0.62);
    // the window
    let n = x + 104.0;
    s.line(&Hand::arch(n, 27.0, 84.0, 36.0), 7.0, s.by("#c08a62", "#7d5338"));
    s.fade(&Hand::arch(n, 27.0, 84.0, 36.0), (6.0, "#0b2039"), (84.0, "#2f6a79"));
    s.crescent(n + 3.0, 31.0, 10.0, "#fff1cc");
    for (a, b, r) in [(-14.0, 24.0, 1.0), (-9.0, 44.0, 0.8), (13.0, 50.0, 1.1), (-15.0, 60.0, 0.7), (-2.0, 15.0, 0.8), (17.0, 36.0, 0.7)] {
        s.dot(n + a, b, r, "#eef8f6");
    }
    s.fill(&format!("M{} 84v-7q12-8 23-3t24-3v13Z", n - 23.5), "#0a2430");
    // the table
    s.fade(&format!("M0 92H{w}V120H0Z"), (92.0, s.by("#a8623a", "#6f4025")), (120.0, s.by("#6a371c", "#36200f")));
    s.fill(&format!("M0 92H{w}v1.200H0Z"), s.by("#eab07c", "#b87c4e"));
    s.glow(x - 60.0, 104.0, 130.0, 22.0, "#ffd08a", 0.5);
    // the lamp hangs from above
    let l = x - 100.0;
    s.line(&format!("M{l} {top}V18"), 1.8, "#2b170e");
    s.glow(l, 40.0, 46.0, 46.0, "#fff0c0", 0.75);
    s.fill(&format!("M{l} 12l5 7h-10ZM{} 27c2-7 7-8 11-8s9 1 11 8Z", l - 11.0), "#3b2010");
    s.fade(&format!("M{} 27h28l-4 27h-20Z", l - 14.0), (27.0, "#ffe9ad"), (54.0, "#ffb54a"));
    s.line(&format!("M{} 27l4 27M{} 27l-4 27M{} 27l1.500 27M{} 27l-1.500 27M{} 40h24", l - 14.0, l + 14.0, l - 4.5, l + 4.5, l - 12.0), 1.7, "#3b2010");
    s.fill(&format!("M{} 27h32v-2.500h-32ZM{} 54h24l-5 6h-14Z", l - 16.0, l - 12.0), "#3b2010");
    // the book
    let b = x - 6.0;
    s.shadow((b - 66.0, 92.0, 132.0, 13.0, 5.0), (8.0, 5.0), 7.0, 0.55);
    s.fill(&format!("M{} 60l6-3h120l6 3v43h-58q-8 0-8 3-0-3-8-3h-58Z", b - 66.0), "#17606b");
    for (k, c) in [(3.0, "#d9c3a0"), (1.5, "#eedcbf"), (0.0, "#fff6e2")] {
        s.fill(&format!("M{b} {}C{} {} {} {} {} {}V{}C{} {} {} {} {b} {}C{} {} {} {} {} {}V{}C{} {} {} {} {b} {}Z",
            61.0 + k, b - 14.0, 50.0 + k, b - 42.0, 50.0 + k, b - 61.0, 55.0 + k, 97.0 + k, b - 42.0, 92.0 + k, b - 14.0, 92.0 + k, 102.0 + k,
            b + 14.0, 92.0 + k, b + 42.0, 92.0 + k, b + 61.0, 97.0 + k, 55.0 + k, b + 42.0, 50.0 + k, b + 14.0, 50.0 + k, 61.0 + k), c);
    }
    s.line(&format!("M{b} 63v37"), 2.2, "rgba(120,80,40,.38)");
    for n in 0..5 {
        let y = 60.0 + 7.0 * f64::from(n);
        let end = if n == 4 { 40.0 } else { 52.0 };
        s.line(&format!("M{} {}C{} {} {} {} {} {y}", b - 10.0, y + 1.5, b - 22.0, y - 3.5, b - end + 12.0, y - 3.0, b - end), 2.0, "#cbb18c");
        if n > 1 {
            s.line(&format!("M{} {}C{} {} {} {} {} {y}", b + 10.0, y + 1.5, b + 22.0, y - 3.5, b + 40.0, y - 3.0, b + 52.0), 2.0, "#cbb18c");
        }
    }
    s.fill(&format!("M{} 57c8-3 18-3 30-1v11c-12-2-22-2-30 1Z", b + 18.0), "#e39a5a");
    s.fill(&format!("M{} 57.500h7v39l-3.500-5-3.500 5Z", b + 48.0), "#c4532a");
}

/// "Find the photos you have twice": photos on a line in the garden, two of them the same.
fn twice_on_the_line(s: &Hand, w: f64) {
    s.garden(w);
    let x = w / 2.0;
    let string = s.by("#7a5236", "#c9b18f");
    let sag = |a: f64| 15.0 + 9.0 * (1.0 - ((a - x) / 190.0).powi(2)).max(-3.0);
    s.line(&format!("M{} {}Q{x} {} {} {}", x - 190.0, 15.0, 33.0, x + 190.0, 15.0), 1.5, string);
    s.line(&format!("M{} 15L0 6M{} 15L{w} 6", x - 190.0, x + 190.0), 1.5, string);
    let (pw, ph) = (47.0, 55.0);
    for (n, kind, turn) in [(0, 0, -3.0), (1, 1, 2.0), (2, 2, -2.0), (3, 0, 3.0), (4, 3, -2.0)] {
        let m = x + 57.0 * (f64::from(n) - 2.0);
        let y = sag(m) + 1.0;
        let same = kind == 0;
        s.turned(m, y, turn, || {
            let a = m - pw / 2.0;
            if same {
                s.rect(a - 5.0, y - 5.0, pw + 10.0, ph + 10.0, 5.0, s.by("#c4532a", "#ffab6b"));
            }
            s.shadow((a, y, pw, ph, 1.5), (9.0, 9.0), 7.0, 0.34);
            if same {
                s.rect(a - 4.0, y - 4.0, pw + 8.0, ph + 8.0, 4.5, s.by("#c4532a", "#ffab6b"));
            }
            s.rect(a, y, pw, ph, 1.5, "#fffaf0");
            motif(s, a + 3.5, y + 5.0, pw - 7.0, ph - 16.0, kind as usize);
            // the peg
            s.rect(m - 2.4, y - 7.0, 4.8, 13.0, 1.4, s.by("#b98250", "#a87848"));
            s.rect(m - 2.4, y - 1.5, 4.8, 1.5, 0.0, "#7a5236");
        });
    }
    // the two belong together
    let (a, b) = (x - 114.0, x + 57.0);
    s.line(&format!("M{a} 87C{a} 114 {b} 114 {b} 87"), 5.4, s.by("#fff6e2", "#143028"));
    s.line(&format!("M{a} 87C{a} 114 {b} 114 {b} 87"), 3.0, s.by("#c4532a", "#ffab6b"));
}

/// "Learn words so that they stay": cards to look at and turn over, and one that is known.
fn cards_that_stay(s: &Hand, w: f64) {
    s.ledge(w);
    let x = w / 2.0;
    let card = |a: f64, b: f64, turn: f64, what: &dyn Fn(f64, f64)| {
        s.turned(a, b + 74.0, turn, || {
            let l = a - 27.0;
            s.shadow((l, b, 54.0, 74.0, 5.0), (8.0, 6.0), 7.0, 0.36);
            s.rect(l, b, 54.0, 74.0, 5.0, "#fffaf0");
            what(l, b);
        });
    };
    let word = |l: f64, b: f64, long: f64, c: &str| s.rect(l + 27.0 - long / 2.0, b + 58.0, long, 5.0, 2.5, c);
    let teal = "#17707c";
    card(x - 104.0, 24.0, -11.0, &|l, b| {
        motif(s, l + 6.0, b + 7.0, 42.0, 42.0, 1);
        word(l, b, 26.0, teal);
    });
    card(x - 50.0, 20.0, -5.0, &|l, b| {
        motif(s, l + 6.0, b + 7.0, 42.0, 42.0, 2);
        word(l, b, 34.0, teal);
    });
    // the backs, with a star of eight: not yet
    for (a, b, t) in [(x + 108.0, 24.0, 12.0), (x + 60.0, 21.0, 6.0)] {
        card(a, b, t, &|l, b| {
            s.rect(l + 4.0, b + 4.0, 46.0, 66.0, 3.0, "#1b7883");
            let (m, n) = (l + 27.0, b + 37.0);
            s.fill(&format!("M{} {}h20v20h-20ZM{m} {}l14.200 14.200-14.200 14.200-14.200-14.200Z", m - 10.0, n - 10.0, n - 14.2), "#f3dcb4");
            s.dot(m, n, 6.0, "#c4532a");
            for (e, f) in [(-17.0, -27.0), (17.0, -27.0), (-17.0, 27.0), (17.0, 27.0)] {
                s.dot(m + e, n + f, 2.6, "#f3dcb4");
            }
        });
    }
    // the one that is known: an orange
    card(x + 4.0, 12.0, 0.0, &|l, b| {
        s.rect(l + 5.0, b + 6.0, 44.0, 45.0, 3.0, "#cfe6df");
        let (m, n) = (l + 27.0, b + 31.0);
        s.dot(m + 1.5, n + 1.5, 14.0, "#c9641c");
        s.dot(m, n, 14.0, "#f08a34");
        s.dot(m - 5.0, n - 5.0, 3.6, "rgba(255,240,205,.75)");
        s.fill(&format!("M{m} {}c1-8 9-10 15-8-2 7-9 10-15 8Z", n - 13.0), "#3f8a5c");
        s.line(&format!("M{m} {}v-4", n - 12.0), 2.0, "#6b4020");
        word(l, b, 30.0, teal);
    });
    s.shadow((x + 18.0, 71.0, 26.0, 26.0, 13.0), (4.0, 4.0), 5.0, 0.4);
    s.dot(x + 31.0, 84.0, 13.5, "#fffaf0");
    s.dot(x + 31.0, 84.0, 11.5, "#2f8a55");
    s.line(&format!("M{} 84.500l4 4.500 7.500-9", x + 25.2), 3.2, "#ffffff");
}

/// "Record your screen": the screen between the corners of a finder, and the red light is on.
fn screen_filmed(s: &Hand, w: f64) {
    s.room(w);
    let x = w / 2.0;
    s.screen(x - 74.0, 12.0, 148.0, 80.0);
    motif(s, x - 70.0, 16.0, 140.0, 72.0, 0);
    // a window on it, and the mouse at work
    s.shadow((x - 54.0, 27.0, 66.0, 46.0, 3.0), (4.0, 4.0), 5.0, 0.4);
    s.rect(x - 54.0, 27.0, 66.0, 46.0, 3.0, "#fffaf0");
    s.fill(&format!("M{} 35v-5a3 3 0 0 1 3-3h60a3 3 0 0 1 3 3v5Z", x - 54.0), "#e6d0b2");
    for (n, c) in ["#c4532a", "#e0a23c", "#2f8a55"].into_iter().enumerate() {
        s.dot(x - 49.0 + 5.5 * n as f64, 31.0, 1.7, c);
    }
    for (b, l) in [(42.0, 40.0), (49.0, 52.0), (56.0, 34.0), (63.0, 46.0)] {
        s.rect(x - 48.0, b, l, 3.2, 1.6, if b < 43.0 { "#17707c" } else { "#d0b795" });
    }
    s.pointer(x - 6.0, 52.0, 1.1);
    // the finder
    let c = s.by("#fffaf0", "#fbe8c4");
    let (l, r, t, b) = (x - 92.0, x + 92.0, 3.5, 103.0);
    let corners = format!("M{l} {}V{t}H{}M{} {t}H{r}V{}M{r} {}V{b}H{}M{} {b}H{l}V{}", t + 17.0, l + 17.0, r - 17.0, t + 17.0, b - 17.0, r - 17.0, l + 17.0, b - 17.0);
    s.line(&corners, 6.4, "rgba(43,29,18,.35)");
    s.line(&corners, 4.2, c);
    // the light
    let (a, b) = (x + 118.0, 32.0);
    s.glow(a, b, 34.0, 34.0, "#ff5a36", if s.dark { 0.6 } else { 0.42 });
    s.shadow((a - 15.0, b - 15.0, 30.0, 30.0, 15.0), (5.0, 5.0), 6.0, 0.36);
    s.dot(a, b, 16.0, "#fffaf0");
    s.dot(a, b, 11.5, "#d3321a");
    s.dot(a - 3.6, b - 3.8, 2.8, "rgba(255,220,205,.8)");
}

/// "Cut the best minute out of a long video": a long film, and one bright piece lifted out of it.
fn best_minute(s: &Hand, w: f64) {
    s.garden(w);
    let x = w / 2.0;
    let (fw, fh) = (47.0, 50.0);
    let film = |a: f64, y: f64, kind: usize, high: bool| {
        s.shadow((a, y, fw, fh, 0.5), if high { (9.0, 13.0) } else { (4.0, 6.0) }, if high { 9.0 } else { 5.0 }, 0.36);
        s.rect(a, y, fw + 0.3, fh, 0.0, "#2b1d14");
        motif(s, a + 2.5, y + 9.0, fw - 5.0, fh - 18.0, kind);
        for n in 0..5 {
            for b in [2.6, fh - 6.4] {
                s.rect(a + 2.8 + 9.4 * f64::from(n), y + b, 4.6, 3.8, 1.0, if high { "#ffe2b0" } else { "#d9c6ab" });
            }
        }
    };
    // the film goes on at both sides
    let y = 50.0;
    let side = |from: f64, step: f64, count: i32| {
        for n in 0..count {
            film(from + step * f64::from(n), y, [2, 1, 3, 2, 1, 3, 2, 1][n as usize % 8], false);
        }
    };
    let more = ((w / 2.0 - 60.0) / fw).ceil().max(1.0) as i32;
    side(x - 64.0 - fw, -fw, more);
    side(x + 64.0, fw, more);
    // (what is not wanted is dull)
    let dull = s.by("rgba(222,205,178,.34)", "rgba(14,34,38,.42)");
    s.fill(&format!("M0 {y}H{}v{fh}H0ZM{} {y}H{w}v{fh}H{}Z", x - 64.0, x + 64.0, x + 64.0), dull);
    s.glow(x, 36.0, 84.0, 44.0, "#fff0c4", if s.dark { 0.32 } else { 0.8 });
    s.turned(x, 34.0, -4.0, || {
        film(x - fw, 9.0, 0, true);
        film(x, 9.0, 0, true);
        s.line(&format!("M{} 9h{}v{fh}h-{}Z", x - fw, 2.0 * fw, 2.0 * fw), 2.4, "#f0a23a");
    });
    // the scissors
    s.turned(x + 64.0, 80.0, 0.0, || {
        let (a, b) = (x + 64.0, 82.0);
        let steel = s.by("#f4f1ea", "#d5dcdc");
        s.sn.push_blur(4.0);
        s.line(&format!("M{} {}L{} 54M{} {}L{} 54", a + 3.0, b + 6.0, a + 15.0, a + 9.0, b + 6.0, a - 1.0), 5.0, "rgba(20,12,6,.4)");
        s.sn.pop();
        s.fill(&format!("M{} {}L{} 49c4 6 3 15-1 22L{} {}Z", a - 4.0, b + 4.0, a + 8.0, a + 1.0, b + 7.0), "#b9c2c2");
        s.fill(&format!("M{} {}L{} 49c-4 6-3 15 1 22L{} {}Z", a + 4.0, b + 4.0, a - 8.0, a - 1.0, b + 7.0), steel);
        for m in [-9.0, 9.0] {
            s.dot(a + m, b + 18.0, 9.0, "#c4532a");
            s.dot(a + m, b + 18.0, 4.8, s.by("#86a666", "#1e4031"));
        }
        s.line(&format!("M{} {}l-5 9M{} {}l5 9", a, b + 3.0, a, b + 3.0), 4.4, "#c4532a");
        s.dot(a, b + 1.0, 2.0, "#6d5a4a");
    });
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
    fn every_wish_has_a_drawing() {
        let w = andalus_core::wishes::load().unwrap();
        assert_eq!(w.len(), 14);
        for x in &w {
            assert!(include_str!("wishes.rs").contains(&format!("\"{}\" =>", x.app)), "{}", x.app);
        }
    }

    #[test]
    fn every_path_can_be_read() {
        // (with 1 for each number that is worked out)
        let text = include_str!("wishes.rs");
        let end = text.find("#[cfg(test)]").unwrap();
        let mut n = 0;
        for d in text[..end].split('"').skip(1).step_by(2).filter(|d| d.starts_with('M') && d.len() > 2 && d[1..].starts_with(|c: char| c == '{' || c.is_ascii_digit())) {
            let mut plain = String::new();
            let mut inside = false;
            for c in d.chars() {
                match c {
                    '{' => (inside, plain) = (true, plain + "1"),
                    '}' => inside = false,
                    c if !inside => plain.push(c),
                    _ => {}
                }
            }
            assert!(gsk::Path::parse(&plain).is_ok(), "{d}");
            n += 1;
        }
        assert!(n > 60, "{n}");
    }
}
