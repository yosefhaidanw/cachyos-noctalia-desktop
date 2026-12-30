//! "Liquid glass" clock for the Music layout, after the iOS 26 lock-screen glass clock and the
//! watchOS 26 Flow face: big numerals made of frosted glass that refract the wallpaper behind
//! them, with depth (an extruded side and a contact shadow), lit inner edges, a light sweep, a
//! slow 3D tilt that follows the bass, and digits that change with a physical motion (the old one
//! lifts away and fades, the new one rises into place), the way Fliqlo's flips make each minute an
//! event. A spaced date sits above it, Mond style.
//!
//! Everything is drawn with GSK: the glyphs are used as a mask (`push_mask`) for the glass body,
//! the bevel and the sweep; shadows and depth are offset, blurred copies of the glyphs.
use gtk::{gdk, graphene, gsk, pango, prelude::*};
use std::collections::HashMap;

const CHANGE_US: i64 = 560_000;

#[derive(Default)]
pub struct GlassClock {
    cur: String,
    prev: String,
    changed_at: i64,
    layouts: HashMap<String, pango::Layout>,
    /// blurred, screen-proportioned copy of the wallpaper (seen "through" the glass)
    pub wall: Option<gdk::Texture>,
    pub wall_key: String,
    /// the settled clock rendered once (key, texture, its rect): every frame only scales and
    /// shifts this texture. Drawing the glyphs live at a scale that follows the bass made GSK
    /// rasterise them at a new size every frame (CPU, and a glyph cache that kept growing).
    plate: Option<(String, gdk::Texture, graphene::Rect)>,
    /// hours from 1 to 12
    pub twelve: bool,
}

/// What was chosen for it beyond its font and colour (the options of "Glass clock", widgets.rs).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Set {
    pub twelve: bool,
    pub no_date: bool,
    pub arabic: bool,
    /// the date's own colour
    pub ink: Option<[f64; 3]>,
    pub weight: Option<pango::Weight>,
}

impl Set {
    pub fn of(i: &crate::widgets::Item, l: &crate::look::Look) -> Set {
        // (on a light background the date turns dark, as all words do)
        let auto = l.back.as_ref().map(|_| l.th.words([1.0; 3]));
        Set { twelve: i.get("hours") == "12", no_date: i.get("date") == "no", arabic: i.arabic(), ink: l.th.ink.or(auto), weight: crate::fonts::Own::of("", i.get("weight")).weight }
    }
}

pub struct Frame<'a> {
    pub w: f64,
    pub h: f64,
    pub s: f64,
    /// its middle
    pub cx: f64,
    pub cy: f64,
    /// so far beside it stands the middle of the date
    pub aside: f64,
    /// the person's own font ("" = the clock's)
    pub font: &'a str,
    pub set: &'a Set,
    pub color: [f64; 3],
    pub bass: f64,
    pub treble: f64,
    pub now: i64,
    pub moving: bool,
}

/// The digits' font: the person's own before the clock's.
fn face(own: &str, px: f64, weight: Option<pango::Weight>) -> String {
    let made = if own.is_empty() { format!("Inter Display Bold {px}px") } else { format!("{own},Inter Display Bold {px}px") };
    let Some(w) = weight else { return made };
    let mut fd = pango::FontDescription::from_string(&made);
    fd.set_weight(w);
    fd.to_str().to_string()
}

fn ease_out_back(t: f64) -> f64 {
    let c1 = 1.25;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

fn ease_in_out(t: f64) -> f64 {
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

/// "MONDAY   ·   21 DECEMBER": always English (the session's LC_TIME would give other names).
fn date_text(set: &Set) -> String {
    let Ok(d) = gtk::glib::DateTime::now_local() else { return String::new() };
    match (set.no_date, set.arabic) {
        (true, _) => String::new(),
        (_, true) => format!("{}   ·   {} {}", crate::widgets::DAYS_AR[(d.day_of_week() - 1) as usize], d.day_of_month(), crate::widgets::MONTHS_AR[(d.month() - 1) as usize]),
        _ => en_date(d.day_of_week(), d.day_of_month(), d.month()),
    }
}

/// The date line from ISO weekday (1 = Monday), day and month (1 = January), in English.
fn en_date(weekday: i32, day: i32, month: i32) -> String {
    const DAYS: [&str; 7] = ["MONDAY", "TUESDAY", "WEDNESDAY", "THURSDAY", "FRIDAY", "SATURDAY", "SUNDAY"];
    const MONTHS: [&str; 12] =
        ["JANUARY", "FEBRUARY", "MARCH", "APRIL", "MAY", "JUNE", "JULY", "AUGUST", "SEPTEMBER", "OCTOBER", "NOVEMBER", "DECEMBER"];
    let wd = DAYS[((weekday - 1).clamp(0, 6)) as usize];
    let mo = MONTHS[((month - 1).clamp(0, 11)) as usize];
    format!("{wd}   ·   {day:02} {mo}")
}

fn rgba(c: [f64; 3], a: f64) -> gdk::RGBA {
    gdk::RGBA::new(c[0] as f32, c[1] as f32, c[2] as f32, a.clamp(0.0, 1.0) as f32)
}

impl GlassClock {
    /// Call about once a second; true when the minute changed (an animation should run).
    pub fn tick_time(&mut self, now: i64) -> bool {
        // Western digits whatever the locale
        let mut t = gtk::glib::DateTime::now_local().ok().map(|d| if self.twelve { format!("{:>2}:{:02}", (d.hour() + 11) % 12 + 1, d.minute()) } else { format!("{:02}:{:02}", d.hour(), d.minute()) }).unwrap_or_default();
        if std::env::var_os("ANDALUS_VISUAL_DEMO").is_some() {
            // test: a "minute" every 4 s, so the change animation can be watched
            let n = (gtk::glib::monotonic_time() / 4_000_000) % 60;
            t = format!("{}{:02}", &t[..3.min(t.len())], n);
        }
        if t == self.cur {
            return false;
        }
        let first = self.cur.is_empty();
        self.prev = std::mem::replace(&mut self.cur, t);
        self.changed_at = if first { 0 } else { now };
        !first
    }

    pub fn animating(&self, now: i64) -> bool {
        now - self.changed_at < CHANGE_US + 50_000
    }

    fn layout(&mut self, widget: &gtk::Widget, key: &str, text: &str, font: &str, spacing: f64, tnum: bool) -> pango::Layout {
        if let Some(l) = self.layouts.get(key) {
            return l.clone();
        }
        if self.layouts.len() > 64 {
            self.layouts.clear();
        }
        let lay = widget.create_pango_layout(Some(text));
        lay.set_font_description(Some(&pango::FontDescription::from_string(font)));
        let attrs = pango::AttrList::new();
        if spacing != 0.0 {
            attrs.insert(pango::AttrInt::new_letter_spacing((spacing * pango::SCALE as f64) as i32));
        }
        if tnum {
            attrs.insert(pango::AttrFontFeatures::new("tnum 1"));
        }
        lay.set_attributes(Some(&attrs));
        self.layouts.insert(key.to_string(), lay.clone());
        lay
    }

    pub fn draw(&mut self, widget: &gtk::Widget, snap: &gtk::Snapshot, f: &Frame) {
        if self.cur.is_empty() || self.twelve != f.set.twelve {
            // (another way to tell the time is no new minute: nothing moves)
            self.twelve = f.set.twelve;
            self.cur.clear();
            self.tick_time(f.now);
        }
        // one digit less: the rest stands in the middle
        let shifted = if self.cur.starts_with(' ') { self.shift(widget, f) } else { 0.0 };
        let f = &Frame { cx: f.cx - shifted, aside: shifted, ..*f };
        let secs = gtk::glib::monotonic_time() as f64 / 1e6;
        let p = ((f.now - self.changed_at) as f64 / CHANGE_US as f64).clamp(0.0, 1.0);
        if p < 1.0 {
            // the digit change (half a second a minute): drawn live, without breathe/sway
            self.draw_live(widget, snap, f, 1.0, 0.0, 0.85);
            return;
        }
        let date = date_text(f.set);
        let q = |x: f64| (x * 48.0).round() as i32;
        let key = format!(
            "{}|{}|{:?}|{}x{}|{},{}|{}|{},{},{}|{}|{:p}",
            self.cur, f.font, f.set, f.w, f.h, f.cx, f.cy, f.s, q(f.color[0]), q(f.color[1]), q(f.color[2]), date,
            self.wall.as_ref().map_or(std::ptr::null(), |t| t.as_ptr() as *const ())
        );
        if self.plate.as_ref().is_none_or(|pl| pl.0 != key) {
            self.plate = self.render_plate(widget, f).map(|(t, r)| (key, t, r));
        }
        let Some((_, tex, rect)) = &self.plate else {
            self.draw_live(widget, snap, f, 1.0, 0.0, 0.85);
            return;
        };
        // live and cheap: breathe with the bass (a texture scale), a slow sway, the colon's beat
        // and a little extra accent glow
        let s = f.s;
        let sway = if f.moving { (secs * 0.06 * std::f64::consts::TAU).sin() } else { 0.0 };
        let breathe = 1.0 + 0.012 * f.bass;
        let (cx, cy) = (f.cx, f.cy);
        if f.bass > 0.01 {
            let glow_r = (rect.width() as f64 / 2.0 - 24.0 * s) as f32;
            snap.append_radial_gradient(
                &graphene::Rect::new(cx as f32 - glow_r, cy as f32 - glow_r * 0.6, glow_r * 2.0, glow_r * 1.2),
                &graphene::Point::new(cx as f32, cy as f32),
                glow_r,
                glow_r * 0.55,
                0.0,
                1.0,
                &[gsk::ColorStop::new(0.0, rgba(f.color, 0.08 * f.bass)), gsk::ColorStop::new(1.0, rgba(f.color, 0.0))],
            );
        }
        snap.save();
        snap.translate(&graphene::Point::new((cx - 5.0 * sway * s) as f32, cy as f32));
        snap.scale(breathe as f32, breathe as f32);
        snap.translate(&graphene::Point::new(-cx as f32, -cy as f32));
        snap.append_scaled_texture(tex, gsk::ScalingFilter::Linear, rect);
        if f.moving {
            // the colon beats each second: a light pulse over the two discs
            let beat = (-(secs.fract()) / 0.6).exp();
            let px = (330.0 * s).round();
            let dot = 0.092 * px;
            for (dx, dy) in [(cx, cy - 0.17 * px), (cx, cy + 0.13 * px)] {
                let r = graphene::Rect::new((dx - dot / 2.0) as f32, (dy - dot / 2.0) as f32, dot as f32, dot as f32);
                snap.push_rounded_clip(&gsk::RoundedRect::from_rect(r, (dot / 2.0) as f32));
                snap.append_color(&rgba([1.0, 1.0, 1.0], 0.35 * beat), &r);
                snap.pop();
            }
        }
        snap.restore();
    }

    /// Half a digit's width.
    fn shift(&mut self, widget: &gtk::Widget, f: &Frame) -> f64 {
        let px = (330.0 * f.s).round();
        let font = face(f.font, px, f.set.weight);
        self.layout(widget, &format!("g|0|{font}"), "0", &font, -0.03 * px, true).pixel_extents().1.width() as f64 / 2.0
    }

    /// Render the settled clock (no motion) into a texture covering its glow, date and shadows.
    fn render_plate(&mut self, widget: &gtk::Widget, f: &Frame) -> Option<(gdk::Texture, graphene::Rect)> {
        let native = widget.native()?;
        let renderer = native.renderer()?;
        let sc = native.surface().map_or(1.0, |s| s.scale()).max(1.0);
        let still = Frame { w: f.w, h: f.h, s: f.s, cx: f.cx, cy: f.cy, aside: f.aside, font: f.font, set: f.set, color: f.color, bass: 0.0, treble: 0.0, now: f.now, moving: false };
        let s = f.s;
        let px = (330.0 * s).round();
        let font = face(f.font, px, f.set.weight);
        let (_, lr) = self.layout(widget, &format!("g|0|{font}"), "0", &font, -0.03 * px, true).pixel_extents();
        let (adv, lh) = (lr.width() as f64, lr.height() as f64);
        let total = 4.0 * adv + 0.42 * px;
        let top = f.cy - lh / 2.0;
        // everything the clock draws: the accent glow (an ellipse of 0.62 x 0.372 total), the date
        // above and the soft shadow below, plus a margin
        let m = 24.0 * s;
        let x0 = f.cx - 0.62 * total - m;
        let y0 = (f.cy - 0.372 * total).min(top - 0.02 * px - 60.0 * s) - m;
        let y1 = (f.cy + 0.372 * total).max(top + lh + 110.0 * s) + m;
        let rect = graphene::Rect::new(x0 as f32, y0 as f32, (2.0 * (f.cx - x0)) as f32, (y1 - y0) as f32);
        let snap = gtk::Snapshot::new();
        snap.scale(sc as f32, sc as f32);
        snap.translate(&graphene::Point::new(-rect.x(), -rect.y()));
        self.draw_live(widget, &snap, &still, 1.0, 0.0, 0.85);
        let node = snap.to_node()?;
        let vp = graphene::Rect::new(0.0, 0.0, (rect.width() as f64 * sc).ceil() as f32, (rect.height() as f64 * sc).ceil() as f32);
        Some((renderer.render_texture(&node, Some(&vp)), rect))
    }

    /// The whole clock drawn from glyphs. `breathe` scales around the centre, `sway` moves the
    /// light (extrusion and shadow), `colon` is the colon's alpha.
    fn draw_live(&mut self, widget: &gtk::Widget, snap: &gtk::Snapshot, f: &Frame, breathe: f64, sway: f64, colon: f64) {
        let s = f.s;
        let px = (330.0 * s).round();
        let font = face(f.font, px, f.set.weight);
        // ── glyph placement: H H : M M, tabular digits, our own colon
        let zero = self.layout(widget, &format!("g|0|{font}"), "0", &font, -0.03 * px, true);
        let (_, lr) = zero.pixel_extents();
        let adv = lr.width() as f64;
        let lh = lr.height() as f64;
        let colon_w = 0.42 * px;
        let total = 4.0 * adv + colon_w;
        let x0 = f.cx - total / 2.0;
        let top = f.cy - lh / 2.0;
        let slot_x = |i: usize| -> f64 {
            match i {
                0 => x0,
                1 => x0 + adv,
                3 => x0 + 2.0 * adv + colon_w,
                _ => x0 + 3.0 * adv + colon_w,
            }
        };
        // digits with their change animation: (char, x, dy, alpha)
        let p = ((f.now - self.changed_at) as f64 / CHANGE_US as f64).clamp(0.0, 1.0);
        let lift = 0.30 * px;
        let mut glyphs: Vec<(char, f64, f64, f64)> = vec![];
        let cur: Vec<char> = self.cur.chars().collect();
        let prev: Vec<char> = self.prev.chars().collect();
        for i in [0usize, 1, 3, 4] {
            let c = *cur.get(i).unwrap_or(&'0');
            let o = prev.get(i).copied();
            if p < 1.0 && o.is_some() && o != Some(c) {
                let po = (p / 0.68).min(1.0);
                glyphs.push((o.unwrap_or(c), slot_x(i), -lift * ease_in_out(po), 1.0 - ease_in_out(po)));
                let pn = ((p - 0.18) / 0.82).clamp(0.0, 1.0);
                glyphs.push((c, slot_x(i), lift * (1.0 - ease_out_back(pn)), ease_in_out(pn)));
            } else {
                glyphs.push((c, slot_x(i), 0.0, 1.0));
            }
        }
        let mut lays: Vec<(pango::Layout, f64, f64, f64)> = vec![];
        for (c, x, dy, a) in glyphs {
            if a <= 0.003 {
                continue;
            }
            let l = self.layout(widget, &format!("g|{c}|{font}"), &c.to_string(), &font, -0.03 * px, true);
            lays.push((l, x, top + dy, a));
        }
        // colon: two discs, a soft beat each second while moving, steady otherwise
        let beat = colon;
        let dot = 0.092 * px;
        let ccx = x0 + 2.0 * adv + colon_w / 2.0;
        let dots = [(ccx, f.cy - 0.17 * px), (ccx, f.cy + 0.13 * px)];
        // draw the whole glyph set in one colour, offset by (dx, dy), alpha scaled
        let glyph_set = |snap: &gtk::Snapshot, color: [f64; 3], alpha: f64, dx: f64, dy: f64| {
            for (l, x, y, a) in &lays {
                snap.save();
                snap.translate(&graphene::Point::new((x + dx) as f32, (y + dy) as f32));
                snap.append_layout(l, &rgba(color, alpha * a));
                snap.restore();
            }
            for (cx, cy) in dots {
                let r = graphene::Rect::new((cx + dx - dot / 2.0) as f32, (cy + dy - dot / 2.0) as f32, dot as f32, dot as f32);
                snap.push_rounded_clip(&gsk::RoundedRect::from_rect(r, (dot / 2.0) as f32));
                snap.append_color(&rgba(color, alpha * beat), &r);
                snap.pop();
            }
        };
        // fills under the glyph masks cover more than the screen: an edge of a fill rectangle
        // inside the view showed as a hairline once the 3D transform resampled it
        let bounds = graphene::Rect::new((-0.25 * f.w) as f32, (-0.25 * f.h) as f32, (1.5 * f.w) as f32, (1.5 * f.h) as f32);
        let white = [1.0, 1.0, 1.0];
        let black = [0.0, 0.0, 0.0];
        let accent = f.color;
        let dark = [accent[0] * 0.30, accent[1] * 0.30, accent[2] * 0.34];

        // ── date above (Mond style: spaced capitals)
        let date = date_text(f.set);
        let dpx = (if f.set.arabic { 27.0 } else { 22.0 } * s).round();
        // (Arabic letters hold hands: no room between them)
        let dl = self.layout(widget, &format!("d|{date}|{dpx}"), &date, &format!("Inter Display, Noto Sans Arabic Medium {dpx}px"), if f.set.arabic { 0.0 } else { 0.42 * dpx }, false);
        let ink = f.set.ink.unwrap_or(white);
        let (_, dr) = dl.pixel_extents();
        let dy = top - 0.02 * px - dr.height() as f64;
        for (blur, a, oy) in [(6.0 * s, 0.55, 2.0 * s), (0.0, 0.70, 0.0)] {
            snap.save();
            snap.translate(&graphene::Point::new((f.cx + f.aside - dr.width() as f64 / 2.0) as f32, (dy + oy) as f32));
            if blur > 0.0 {
                snap.push_blur(blur);
                snap.append_layout(&dl, &rgba(crate::card::halo(rgba(ink, 1.0)), a));
                snap.pop();
            } else {
                snap.append_layout(&dl, &rgba(ink, if f.set.ink.is_some() { 0.92 } else { a }));
            }
            snap.restore();
        }

        // ── depth motion: the light (and so the extruded side and the shadow) sways slowly while
        //    music plays, and the numerals breathe a little with the bass. (A real perspective
        //    transform left resampling hairlines at offscreen edges, so the depth is drawn.)
        snap.save();
        snap.translate(&graphene::Point::new(f.cx as f32, f.cy as f32));
        snap.scale(breathe as f32, breathe as f32);
        snap.translate(&graphene::Point::new(-f.cx as f32, -f.cy as f32));

        // 1. ambient glow of the accent behind the numerals
        let glow_r = (total * 0.62) as f32;
        snap.append_radial_gradient(
            &graphene::Rect::new(f.cx as f32 - glow_r, f.cy as f32 - glow_r * 0.6, glow_r * 2.0, glow_r * 1.2),
            &graphene::Point::new(f.cx as f32, f.cy as f32),
            glow_r,
            glow_r * 0.55,
            0.0,
            1.0,
            &[gsk::ColorStop::new(0.0, rgba(accent, 0.10 + 0.08 * f.bass)), gsk::ColorStop::new(1.0, rgba(accent, 0.0))],
        );
        // 2. contact shadows (far and soft, near and tight)
        snap.push_blur(28.0 * s);
        glyph_set(snap, black, 0.32, -14.0 * sway * s, 22.0 * s);
        snap.pop();
        snap.push_blur(4.0 * s);
        glyph_set(snap, black, 0.22, 0.0, 3.0 * s);
        snap.pop();
        // 3. extrusion: the glass's side, back to front
        let depth = 10;
        let (ex, ey) = (-0.55 * sway, 1.35);
        for k in (1..=depth).rev() {
            let t = k as f64 / depth as f64;
            let c = [dark[0] * (1.0 - 0.5 * t), dark[1] * (1.0 - 0.5 * t), dark[2] * (1.0 - 0.5 * t)];
            glyph_set(snap, c, 0.88, ex * k as f64 * s, ey * k as f64 * s);
        }
        // 4. glass body: blurred wallpaper "refracted" (scaled 1.07 around the clock), frost, light
        snap.push_mask(gsk::MaskMode::Alpha);
        glyph_set(snap, white, 1.0, 0.0, 0.0);
        snap.pop();
        if let Some(wall) = &self.wall {
            let k = 1.07 + 0.07 * (if p < 1.0 { (p * std::f64::consts::PI).sin() } else { 0.0 });
            let (cx, cy) = (f.cx, f.cy);
            snap.append_scaled_texture(
                wall,
                gsk::ScalingFilter::Linear,
                &graphene::Rect::new((cx - cx * k) as f32, (cy - cy * k) as f32, (f.w * k) as f32, (f.h * k) as f32),
            );
            snap.append_color(&rgba(accent, 0.12), &bounds);
            snap.append_color(&rgba(white, 0.06), &bounds);
        } else {
            snap.append_color(&rgba(accent, 0.55), &bounds);
        }
        snap.append_linear_gradient(
            &bounds,
            &graphene::Point::new(0.0, top as f32),
            &graphene::Point::new(0.0, (top + lh) as f32),
            &[
                gsk::ColorStop::new(0.15, rgba(white, 0.16)),
                gsk::ColorStop::new(0.55, rgba(white, 0.0)),
                gsk::ColorStop::new(0.9, rgba(black, 0.14)),
            ],
        );
        // 6. light sweep: crosses the numerals when the minute changes, rests at the left otherwise
        let sweep = if p < 1.0 { -0.2 + 1.4 * ease_in_out(p) } else { 0.12 };
        let band = 0.16;
        let sx0 = x0 + total * (sweep - band);
        let sx1 = x0 + total * (sweep + band);
        let shine = 0.20 + 0.04 * f.treble;
        snap.append_linear_gradient(
            &bounds,
            &graphene::Point::new(sx0 as f32, top as f32),
            &graphene::Point::new(sx1 as f32, (top + lh * 0.35) as f32),
            &[
                gsk::ColorStop::new(0.0, rgba(white, 0.0)),
                gsk::ColorStop::new(0.5, rgba(white, shine)),
                gsk::ColorStop::new(1.0, rgba(white, 0.0)),
            ],
        );
        snap.pop(); // glass mask
        // 5. bevel: a lit top-left inner edge and a shaded bottom-right one. Mask = the glyphs in
        //    white minus a shifted copy in black (luminance), softened; one mask level only.
        for (dx, dy, c, a, blur) in [(3.0, 4.0, white, 0.55 + 0.12 * f.bass, 2.0), (-3.0, -5.0, black, 0.30, 3.0)] {
            snap.push_mask(gsk::MaskMode::Luminance);
            snap.push_blur(blur * s);
            glyph_set(snap, white, 1.0, 0.0, 0.0);
            glyph_set(snap, black, 1.0, dx * s, dy * s);
            snap.pop();
            snap.pop();
            snap.append_color(&rgba(c, a), &bounds);
            snap.pop();
        }
        snap.restore();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_date_is_english() {
        assert_eq!(super::en_date(1, 21, 12), "MONDAY   ·   21 DECEMBER");
        assert_eq!(super::en_date(7, 3, 1), "SUNDAY   ·   03 JANUARY");
    }
}
