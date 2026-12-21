//! The side card of the Horizon and Resonance layouts, drawn by Andalus Studio on the layout's
//! visual surface (visual.rs), in the slot where a media-player widget used to show whatever
//! played (a YouTube video included).
//!
//! - **System** (`card = "system"`): the machine at a glance: CPU, GPU and memory load, the CPU
//!   and GPU temperature and the uptime (sysstat.rs; read-only, every 2 s).
//! - **Music** (`card = "music"`): the track, artist, album art and progress, but only while
//!   *music* plays (a music player, or a music site in the browser: mpris.rs
//!   `looks_like_music`); a video or nothing playing shows the system card. The two cross-fade.
//!
//! Two looks, after the layouts they sit in:
//! - **calm** (Horizon): a glass card like Noctalia's calendar on the other side: the theme's
//!   surface colour at 45 %, radius 24, Inter Display, thin rounded meters in the accent colour.
//! - **eq** (Resonance): no frame; the meters stand up like spectrum bars in the album colour,
//!   with the serif italic title of the Resonance clock.
use crate::{mpris, sysstat};
use gtk::{gdk, graphene, gsk, pango, prelude::*};
use std::collections::HashMap;

#[derive(Default)]
pub struct CardSt {
    pub np: Option<mpris::NowPlaying>,
    /// monotonic time (µs) of `np`'s position
    pub np_at: i64,
    pub stats: sysstat::Stats,
    /// album art (key, texture)
    pub art: Option<(String, gdk::Texture)>,
    /// 0 = the system card, 1 = the music card
    pub music_mix: f64,
    /// the settings' choice ("" = the layout's own)
    pub choice: String,
    pub theme: Option<Theme>,
    pub layouts: HashMap<String, pango::Layout>,
}

impl CardSt {
    /// Show the music card now?
    pub fn music_wanted(&self, mode: &str) -> bool {
        mode == "music" && self.np.as_ref().is_some_and(|n| n.playing && n.music && !n.title.is_empty())
    }
}

/// The card shown for a layout's `card` and the user's choice in the settings.
pub fn mode(layout: &str, choice: &str) -> String {
    if layout.is_empty() {
        return String::new();
    }
    match choice {
        "system" | "music" => choice.to_string(),
        "none" => String::new(),
        _ => layout.to_string(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub surface: [f64; 3],
    pub fg: [f64; 3],
    pub accent: [f64; 3],
}

impl Theme {
    /// Noctalia's colours (its GTK theme file), as its own desktop widgets use them.
    pub fn current() -> Theme {
        let c = |n: &str, d: [f64; 3]| crate::app::theme_color(n).map(|c| [c.red() as f64, c.green() as f64, c.blue() as f64]).unwrap_or(d);
        Theme { surface: c("window_bg_color", [0.09, 0.09, 0.11]), fg: c("window_fg_color", [0.95, 0.95, 0.96]), accent: c("accent_color", [0.64, 0.6, 0.7]) }
    }
}

fn rgba(c: [f64; 3], a: f64) -> gdk::RGBA {
    gdk::RGBA::new(c[0] as f32, c[1] as f32, c[2] as f32, a.clamp(0.0, 1.0) as f32)
}

fn mmss(us: i64) -> String {
    let s = (us.max(0) / 1_000_000) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

struct Painter<'a> {
    w: &'a gtk::Widget,
    snap: &'a gtk::Snapshot,
    cache: &'a mut HashMap<String, pango::Layout>,
    s: f64,
}

impl Painter<'_> {
    /// Text at (x, y) = top-left (align 0), top-centre (1) or top-right (2) of its line.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, t: &str, font: &str, px: f64, spacing: f64, x: f64, y: f64, width: f64, align: u8, col: gdk::RGBA, tnum: bool) -> f64 {
        if t.is_empty() || col.alpha() <= 0.002 {
            return 0.0;
        }
        let size = (px * self.s).round().max(7.0);
        let key = format!("{font}|{size}|{spacing}|{width:.0}|{align}|{tnum}|{t}");
        if !self.cache.contains_key(&key) {
            if self.cache.len() > 48 {
                self.cache.clear();
            }
            let lay = self.w.create_pango_layout(Some(t));
            lay.set_font_description(Some(&pango::FontDescription::from_string(&format!("{font} {size}px"))));
            let attrs = pango::AttrList::new();
            attrs.insert(pango::AttrInt::new_letter_spacing((spacing * self.s * pango::SCALE as f64) as i32));
            if tnum {
                attrs.insert(pango::AttrFontFeatures::new("tnum 1"));
            }
            lay.set_attributes(Some(&attrs));
            lay.set_width((width * self.s) as i32 * pango::SCALE);
            lay.set_ellipsize(pango::EllipsizeMode::End);
            lay.set_alignment(match align {
                1 => pango::Alignment::Center,
                2 => pango::Alignment::Right,
                _ => pango::Alignment::Left,
            });
            lay.set_auto_dir(false);
            self.cache.insert(key.clone(), lay);
        }
        let lay = self.cache[&key].clone();
        let (_, lr) = lay.pixel_extents();
        self.snap.save();
        self.snap.translate(&graphene::Point::new(x as f32, y as f32));
        self.snap.append_layout(&lay, &col);
        self.snap.restore();
        lr.height() as f64
    }

    fn rrect(&self, x: f64, y: f64, w: f64, h: f64, r: f64) -> gsk::RoundedRect {
        gsk::RoundedRect::from_rect(graphene::Rect::new(x as f32, y as f32, w.max(0.0) as f32, h.max(0.0) as f32), r.min(w / 2.0).min(h / 2.0).max(0.0) as f32)
    }

    fn fill(&self, r: &gsk::RoundedRect, col: gdk::RGBA) {
        self.snap.push_rounded_clip(r);
        self.snap.append_color(&col, r.bounds());
        self.snap.pop();
    }

    fn art(&self, tex: Option<&gdk::Texture>, x: f64, y: f64, size: f64, radius: f64, tint: [f64; 3]) {
        let r = self.rrect(x, y, size, size, radius);
        // soft shadow
        self.snap.push_blur(14.0 * self.s);
        self.fill(&self.rrect(x + 2.0 * self.s, y + 8.0 * self.s, size, size, radius), rgba([0.0; 3], 0.45));
        self.snap.pop();
        self.snap.push_rounded_clip(&r);
        match tex {
            Some(t) => self.snap.append_scaled_texture(t, gsk::ScalingFilter::Trilinear, r.bounds()),
            None => {
                // no local art (a streaming app): a gradient in the album colour
                self.snap.append_linear_gradient(
                    r.bounds(),
                    &graphene::Point::new(x as f32, y as f32),
                    &graphene::Point::new((x + size) as f32, (y + size) as f32),
                    &[gsk::ColorStop::new(0.0, rgba(tint, 0.95)), gsk::ColorStop::new(1.0, rgba([tint[0] * 0.35, tint[1] * 0.35, tint[2] * 0.35], 0.95))],
                );
            }
        }
        self.snap.pop();
    }
}

/// Everything the card needs from the visual for one frame.
pub struct Frame<'a> {
    pub widget: &'a gtk::Widget,
    pub st: &'a mut CardSt,
    pub mode: &'a str,
    pub style: &'a str,
    /// the box in screen pixels: x, y, w, h; `s` = screen px per design unit
    pub rect: [f64; 4],
    pub s: f64,
    /// the album colour (Resonance's lines)
    pub color: [f64; 3],
    pub now: i64,
    /// the 48 spectrum bands (eq style: a small live spectrum under the title)
    pub bands: &'a [f64],
}

pub fn draw(snap: &gtk::Snapshot, f: Frame) {
    if f.mode.is_empty() {
        return;
    }
    let m = f.st.music_mix.clamp(0.0, 1.0);
    let m = m * m * (3.0 - 2.0 * m);
    let ar = crate::i18n::is_arabic();
    let [x, y, w, h] = f.rect;
    let s = f.s;
    let calm = f.style != "eq";
    let theme = f.st.theme.get_or_insert_with(Theme::current).clone();
    let th = &theme;
    let mut p = Painter { w: f.widget, snap, cache: &mut f.st.layouts, s };
    if calm {
        // the glass card (as Noctalia's calendar on the other side)
        // (a little denser than the calendar's 45 %: small text must stay readable on bright
        // wallpapers, and Noctalia's own widgets get a compositor blur behind them)
        let r = p.rrect(x, y, w, h, 24.0 * s);
        snap.push_blur(18.0 * s);
        p.fill(&p.rrect(x, y + 6.0 * s, w, h, 24.0 * s), rgba([0.0; 3], 0.22));
        snap.pop();
        p.fill(&r, rgba(th.surface, 0.58));
        snap.append_border(&r, &[1.0; 4], &[rgba([1.0; 3], 0.07); 4]);
    } else {
        // smoked glass, darker at the bottom (Resonance's aura rises from there)
        let r = p.rrect(x, y, w, h, 30.0 * s);
        snap.push_blur(24.0 * s);
        p.fill(&p.rrect(x, y + 8.0 * s, w, h, 30.0 * s), rgba([0.0; 3], 0.25));
        snap.pop();
        snap.push_rounded_clip(&r);
        snap.append_linear_gradient(
            r.bounds(),
            &graphene::Point::new(0.0, y as f32),
            &graphene::Point::new(0.0, (y + h) as f32),
            &[gsk::ColorStop::new(0.0, rgba([0.04, 0.04, 0.06], 0.40)), gsk::ColorStop::new(1.0, rgba([0.02, 0.02, 0.03], 0.55))],
        );
        snap.pop();
        snap.append_border(&r, &[1.0; 4], &[rgba([1.0; 3], 0.09); 4]);
    }
    let stats = f.st.stats.clone();
    let np = f.st.np.clone();
    let art = f.st.art.clone();
    if m < 0.999 {
        snap.push_opacity(1.0 - m);
        if calm {
            system_calm(&mut p, &stats, th, [x, y, w, h], ar);
        } else {
            system_eq(&mut p, &stats, th, f.color, [x, y, w, h], ar);
        }
        snap.pop();
    }
    if m > 0.001 {
        if let Some(np) = np.as_ref() {
            let pos = if np.playing && np.position_us > 0 { np.position_us + (f.now - f.st.np_at).max(0) } else { np.position_us };
            let art_tex = art.as_ref().filter(|(k, _)| *k == np.art_url).map(|(_, t)| t.clone());
            snap.push_opacity(m);
            if calm {
                music_calm(&mut p, np, pos, art_tex.as_ref(), th, f.color, [x, y, w, h]);
            } else {
                music_eq(&mut p, np, pos, art_tex.as_ref(), f.color, f.bands, [x, y, w, h]);
            }
            snap.pop();
        }
    }
}

fn pct(v: f64) -> String {
    format!("{:.0} %", (v * 100.0).round())
}

fn system_calm(p: &mut Painter, st: &sysstat::Stats, th: &Theme, [x, y, w, _h]: [f64; 4], ar: bool) {
    let s = p.s;
    let pad = 28.0 * s;
    let inner = w / s - 56.0;
    let dim = rgba(th.fg, 0.62);
    p.text(if ar { "النظام" } else { "SYSTEM" }, "Inter Display Medium", 13.0, 4.0, x + pad, y + 26.0 * s, inner, 0, dim, false);
    let up = format!("{} {}", if ar { "يعمل منذ" } else { "up" }, sysstat::uptime_text(st.uptime_s, ar));
    p.text(&up, "Inter Display", 13.0, 0.5, x + pad, y + 26.0 * s, inner, 2, dim, true);
    let mut rows: Vec<(&str, f64, String)> = vec![("CPU", st.cpu, pct(st.cpu))];
    if let Some(g) = st.gpu {
        rows.push(("GPU", g, pct(g)));
    }
    rows.push((if ar { "الذاكرة" } else { "RAM" }, st.ram, format!("{:.1} / {:.0} GB", st.ram_used_gib, st.ram_total_gib)));
    let top = y + 70.0 * s;
    let step = if rows.len() == 3 { 64.0 } else { 88.0 } * s;
    for (i, (label, v, val)) in rows.iter().enumerate() {
        let ry = top + i as f64 * step;
        p.text(label, "Inter Display Medium", 15.0, 1.0, x + pad, ry, inner, 0, rgba(th.fg, 0.88), false);
        p.text(val, "Inter Display SemiBold", 15.0, 0.0, x + pad, ry, inner, 2, rgba(th.fg, 0.96), true);
        let by = ry + 28.0 * s;
        let bw = w - 2.0 * pad;
        let bh = 6.0 * s;
        p.fill(&p.rrect(x + pad, by, bw, bh, bh / 2.0), rgba(th.fg, 0.13));
        let fw = (bw * v.clamp(0.0, 1.0)).max(bh);
        p.fill(&p.rrect(x + pad, by, fw, bh, bh / 2.0), rgba(th.accent, 0.95));
    }
    let temps: Vec<String> = [("CPU", st.cpu_temp), ("GPU", st.gpu_temp)]
        .iter()
        .filter_map(|(n, t)| t.map(|t| format!("{n}  {t:.0}°")))
        .collect();
    if !temps.is_empty() {
        p.text(&temps.join("     "), "Inter Display", 13.0, 0.5, x + pad, y + 290.0 * s, inner, 0, dim, true);
    }
}

fn system_eq(p: &mut Painter, st: &sysstat::Stats, th: &Theme, color: [f64; 3], [x, y, w, h]: [f64; 4], ar: bool) {
    let s = p.s;
    let light = rgba([0.965, 0.945, 0.92], 0.92);
    let dim = rgba([0.965, 0.945, 0.92], 0.6);
    let mut cols: Vec<(&str, f64, String)> = vec![("CPU", st.cpu, format!("{:.0}", st.cpu * 100.0))];
    if let Some(g) = st.gpu {
        cols.push(("GPU", g, format!("{:.0}", g * 100.0)));
    }
    cols.push((if ar { "ذاكرة" } else { "RAM" }, st.ram, format!("{:.0}", st.ram * 100.0)));
    if let Some(t) = st.cpu_temp {
        cols.push(("°C", (t / 100.0).clamp(0.0, 1.0), format!("{t:.0}")));
    }
    let up = format!("{}  ·  {}", if ar { "النظام" } else { "SYSTEM" }, sysstat::uptime_text(st.uptime_s, ar));
    p.text(&up.to_uppercase(), "Inter Display Medium", 13.0, 5.0, x, y + 26.0 * s, w / s, 1, dim, false);
    let n = cols.len() as f64;
    let pitch = (w - 60.0 * s) / n;
    let bar_w = 22.0 * s;
    let bar_h = 150.0 * s;
    let base = y + 66.0 * s + bar_h;
    let _ = th;
    for (i, (label, v, val)) in cols.iter().enumerate() {
        let cx = x + 30.0 * s + pitch * (i as f64 + 0.5);
        let bx = cx - bar_w / 2.0;
        p.fill(&p.rrect(bx, base - bar_h, bar_w, bar_h, bar_w / 2.0), rgba([1.0; 3], 0.10));
        let fh = (bar_h * v.clamp(0.0, 1.0)).max(bar_w);
        let r = p.rrect(bx, base - fh, bar_w, fh, bar_w / 2.0);
        p.snap.push_rounded_clip(&r);
        p.snap.append_linear_gradient(
            r.bounds(),
            &graphene::Point::new(0.0, (base - bar_h) as f32),
            &graphene::Point::new(0.0, base as f32),
            &[gsk::ColorStop::new(0.0, rgba(color, 0.98)), gsk::ColorStop::new(1.0, rgba(color, 0.55))],
        );
        p.snap.pop();
        p.text(val, "Inter Display SemiBold", 24.0, 0.0, cx - 50.0 * s, base + 12.0 * s, 100.0, 1, light, true);
        p.text(label, "Inter Display Medium", 12.0, 3.0, cx - 50.0 * s, base + 46.0 * s, 100.0, 1, dim, false);
    }
    let _ = h;
}

#[allow(clippy::too_many_arguments)]
fn music_calm(p: &mut Painter, np: &mpris::NowPlaying, pos: i64, art: Option<&gdk::Texture>, th: &Theme, color: [f64; 3], [x, y, w, _h]: [f64; 4]) {
    let s = p.s;
    let pad = 28.0 * s;
    let inner = w / s - 56.0;
    let size = 150.0 * s;
    p.art(art, x + (w - size) / 2.0, y + 26.0 * s, size, 18.0 * s, color);
    p.text(&np.title, "Inter Display SemiBold", 19.0, 0.0, x + pad, y + 196.0 * s, inner, 1, rgba(th.fg, 0.97), false);
    p.text(&np.artist, "Inter Display", 14.0, 0.5, x + pad, y + 226.0 * s, inner, 1, rgba(th.fg, 0.65), false);
    if np.length_us > 0 {
        let by = y + 272.0 * s;
        let bw = w - 2.0 * pad;
        let bh = 4.0 * s;
        let f = (pos as f64 / np.length_us as f64).clamp(0.0, 1.0);
        p.fill(&p.rrect(x + pad, by, bw, bh, bh / 2.0), rgba(th.fg, 0.14));
        p.fill(&p.rrect(x + pad, by, (bw * f).max(bh), bh, bh / 2.0), rgba(th.accent, 0.95));
        let dim = rgba(th.fg, 0.55);
        p.text(&mmss(pos), "Inter Display", 12.0, 0.5, x + pad, by + 12.0 * s, inner, 0, dim, true);
        p.text(&mmss(np.length_us), "Inter Display", 12.0, 0.5, x + pad, by + 12.0 * s, inner, 2, dim, true);
    }
}

fn music_eq(p: &mut Painter, np: &mpris::NowPlaying, pos: i64, art: Option<&gdk::Texture>, color: [f64; 3], bands: &[f64], [x, y, w, _h]: [f64; 4]) {
    let s = p.s;
    let light = rgba([0.965, 0.945, 0.92], 0.94);
    let dim = rgba([0.965, 0.945, 0.92], 0.62);
    let size = 150.0 * s;
    let ay = y + 34.0 * s;
    p.art(art, x + 30.0 * s, ay, size, 16.0 * s, color);
    let tx = x + 30.0 * s + size + 26.0 * s;
    let tw = (x + w - tx) / s - 10.0;
    p.text(&np.title, "Noto Serif Display Light Italic", 30.0, 0.0, tx, ay + 6.0 * s, tw, 0, light, false);
    p.text(&np.artist.to_uppercase(), "Inter Display Medium", 12.0, 4.0, tx, ay + 56.0 * s, tw, 0, dim, false);
    // a small live spectrum under the names
    let n = 16usize;
    let nb = bands.len();
    if nb >= n {
        let pitch = (tw * s).min(240.0 * s) / n as f64;
        let bw = pitch * 0.55;
        let base = ay + size - 8.0 * s;
        let amp = 44.0 * s;
        let pb = gsk::PathBuilder::new();
        for i in 0..n {
            let (a, b) = (i * nb / n, ((i + 1) * nb / n).max(i * nb / n + 1));
            let v = bands[a..b].iter().sum::<f64>() / (b - a) as f64;
            let hh = (amp * v).max(3.0 * s);
            pb.add_rounded_rect(&p.rrect(tx + i as f64 * pitch, base - hh, bw, hh, bw / 2.0));
        }
        let area = graphene::Rect::new(tx as f32, (base - amp) as f32, (pitch * n as f64) as f32, amp as f32);
        p.snap.push_fill(&pb.to_path(), gsk::FillRule::Winding);
        p.snap.append_linear_gradient(
            &area,
            &graphene::Point::new(0.0, (base - amp) as f32),
            &graphene::Point::new(0.0, base as f32),
            &[gsk::ColorStop::new(0.0, rgba(color, 0.95)), gsk::ColorStop::new(1.0, rgba(color, 0.5))],
        );
        p.snap.pop();
    }
    if np.length_us > 0 {
        let by = ay + size + 30.0 * s;
        let bw = w - 60.0 * s;
        let bh = 3.0 * s;
        let f = (pos as f64 / np.length_us as f64).clamp(0.0, 1.0);
        p.fill(&p.rrect(x + 30.0 * s, by, bw, bh, bh / 2.0), rgba([1.0; 3], 0.16));
        p.fill(&p.rrect(x + 30.0 * s, by, (bw * f).max(bh), bh, bh / 2.0), rgba(color, 0.95));
        p.text(&mmss(pos), "Inter Display", 12.0, 0.5, x + 30.0 * s, by + 12.0 * s, w / s - 60.0, 0, dim, true);
        p.text(&mmss(np.length_us), "Inter Display", 12.0, 0.5, x + 30.0 * s, by + 12.0 * s, w / s - 60.0, 2, dim, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_choice_applies_only_to_layouts_with_a_card() {
        assert_eq!(mode("", "music"), "");
        assert_eq!(mode("system", ""), "system");
        assert_eq!(mode("system", "music"), "music");
        assert_eq!(mode("music", "none"), "");
        let mut st = CardSt::default();
        assert!(!st.music_wanted("music"));
        st.np = Some(mpris::NowPlaying { title: "Talk".into(), playing: true, music: false, ..Default::default() });
        assert!(!st.music_wanted("music"), "a video is not shown");
        st.np = Some(mpris::NowPlaying { title: "Song".into(), playing: true, music: true, ..Default::default() });
        assert!(st.music_wanted("music"));
        assert!(!st.music_wanted("system"));
        assert_eq!(mmss(83_000_000), "1:23");
    }
}
