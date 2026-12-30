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
//!
//! A **second card** (`card2` in a layout's `visual`; `draw2`), in the same glass, mirrors the first
//! one or the calendar:
//! - **sound** (Resonance, right): the default output (name, USB/Bluetooth/HDMI, the format the
//!   device runs at), a volume wedge in the album colour, the volume and the microphone (sound.rs).
//! - **storage** (Vantage, left, opposite the calendar): the drives with used / size and a meter
//!   (warm above 90 %), and the network the PC is on with its rate (sysstat.rs).
//! - **day** (Script, under the clock; frameless): the weekday and the part of the day hand-written
//!   in the layout's colour ("Tuesday evening"; ClearClock's own weekday, across the digits, is off),
//!   the day as a line from midnight to midnight with the hours gone inked in and a dot at now, the
//!   week and day of the year and what is left of today.
//!
//! Always English, left to right, with Western digits, whatever the language of Andalus Center or
//! the session: the desktop's own text (the clocks, Noctalia's calendar) is English too.
use crate::look::Shade;
use crate::visual::{pills, Paint};
use crate::{mpris, sound, sysstat};
use gtk::{gdk, glib, graphene, gsk, pango, prelude::*};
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
    /// the second card's data (Resonance: sound; Vantage: storage and network)
    pub sound: Option<sound::Output>,
    pub disks: Vec<sysstat::Disk>,
    pub net: sysstat::Net,
    /// the settings' choice for the second card ("" = the layout's own, "none")
    pub choice2: String,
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

/// The second card shown for a layout's `card2` and the user's choice in the settings.
pub fn mode2(layout: &str, choice: &str) -> String {
    if choice == "none" {
        String::new()
    } else {
        layout.to_string()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub surface: [f64; 3],
    pub fg: [f64; 3],
    pub accent: [f64; 3],
    /// a widget's own colour of the words, and what they lie on (look.rs)
    pub ink: Option<[f64; 3]>,
    pub ground: Option<crate::look::Ground>,
}

impl Theme {
    /// Noctalia's colours (its GTK theme file), as its own desktop widgets use them.
    pub fn current() -> Theme {
        let c = |n: &str, d: [f64; 3]| crate::app::theme_color(n).map(|c| [c.red() as f64, c.green() as f64, c.blue() as f64]).unwrap_or(d);
        Theme { surface: c("window_bg_color", [0.09, 0.09, 0.11]), fg: c("window_fg_color", [0.95, 0.95, 0.96]), accent: c("accent_color", [0.64, 0.6, 0.7]), ink: None, ground: None }
    }
}

pub(crate) fn rgba(c: [f64; 3], a: f64) -> gdk::RGBA {
    gdk::RGBA::new(c[0] as f32, c[1] as f32, c[2] as f32, a.clamp(0.0, 1.0) as f32)
}

pub fn mmss(us: i64) -> String {
    let s = (us.max(0) / 1_000_000) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub(crate) struct Painter<'a> {
    pub w: &'a gtk::Widget,
    pub snap: &'a gtk::Snapshot,
    pub cache: &'a mut HashMap<String, pango::Layout>,
    pub s: f64,
    /// labels in Arabic (the person's own widgets; the presets are English)
    pub ar: bool,
    /// the sides are swapped: what stood on the left stands on the right
    pub flip: bool,
    /// the person's own font
    pub own: crate::fonts::Own,
    /// the letters larger or smaller than they are designed (they keep their line)
    pub grow: f64,
    pub shade: Shade,
    /// 0 … 1: how much fainter words are helped, on a ground of a middling colour
    pub lift: f64,
    /// ١٢٣ for 123
    pub east: bool,
    /// a line that fills its box: how much of it, and at which side (0 left, 1 middle, 2 right)
    pub part: f64,
    pub side: u8,
}

pub(crate) fn is_arabic(t: &str) -> bool {
    t.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c))
}

/// 123 → ١٢٣
pub(crate) fn eastern(t: &str) -> String {
    t.chars().map(|c| c.to_digit(10).filter(|_| c.is_ascii_digit()).and_then(|d| char::from_u32(0x660 + d)).unwrap_or(c)).collect()
}

/// The shadow that sets words of this colour off.
pub(crate) fn halo(col: gdk::RGBA) -> [f64; 3] {
    if col.red() + col.green() + col.blue() > 0.9 { [0.0; 3] } else { [1.0; 3] }
}

impl<'a> Painter<'a> {
    pub fn plain(w: &'a gtk::Widget, snap: &'a gtk::Snapshot, cache: &'a mut HashMap<String, pango::Layout>, s: f64) -> Painter<'a> {
        Painter { w, snap, cache, s, ar: false, flip: false, own: Default::default(), grow: 1.0, shade: Shade::Usual, lift: 0.0, east: false, part: 1.0, side: 1 }
    }
}

impl Painter<'_> {
    /// Text at (x, y) = top-left (align 0), top-centre (1) or top-right (2) of its line.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, t: &str, font: &str, px: f64, spacing: f64, x: f64, y: f64, width: f64, align: u8, col: gdk::RGBA, tnum: bool) -> f64 {
        if t.is_empty() || col.alpha() <= 0.002 {
            return 0.0;
        }
        let turned = self.east.then(|| eastern(t));
        let t = turned.as_deref().unwrap_or(t);
        let size = (px * self.grow * self.s).round().max(7.0);
        // (as it was designed, a text too long for its place is cut; made wider by the person, it is made
        // smaller first)
        let own = self.grow != 1.0 || self.own != Default::default();
        // Arabic letters are joined (no space between them), sit on another line than the Latin
        // ones of the same size, and are read from the right
        let arabic = is_arabic(t);
        let align = if self.flip && align != 1 { 2 - align } else { align };
        let spacing = if arabic { 0.0 } else { spacing };
        // (in pixels: two sizes of a widget may both be at the smallest letters)
        let key = format!("{}|{font}|{size}|{:.1}|{}|{align}|{tnum}|{t}", self.own.key(), spacing * self.s, (width * self.s) as i32);
        if !self.cache.contains_key(&key) {
            if self.cache.len() > 200 {
                self.cache.clear();
            }
            let lay = self.w.create_pango_layout(Some(t));
            lay.set_font_description(Some(&self.own.over(&format!("{font} {size}px"))));
            let attrs = pango::AttrList::new();
            attrs.insert(pango::AttrInt::new_letter_spacing((spacing * self.s * pango::SCALE as f64) as i32));
            if tnum {
                attrs.insert(pango::AttrFontFeatures::new("tnum 1"));
            }
            lay.set_attributes(Some(&attrs));
            lay.set_width((width * self.s) as i32 * pango::SCALE);
            lay.set_ellipsize(pango::EllipsizeMode::End);
            // (Pango swaps the sides of a text that runs from the right)
            lay.set_alignment(match align {
                1 => pango::Alignment::Center,
                a if (a == 2) != arabic => pango::Alignment::Right,
                _ => pango::Alignment::Left,
            });
            lay.set_auto_dir(false);
            if arabic {
                lay.set_auto_dir(true);
                lay.set_text(&format!("\u{200f}{t}"));
            }
            let mut k = size;
            while own && lay.is_ellipsized() && k > (size * 0.62).max(7.0) {
                k = (k * 0.93).floor();
                lay.set_font_description(Some(&self.own.over(&format!("{font} {k}px"))));
            }
            self.cache.insert(key.clone(), lay);
        }
        let lay = self.cache[&key].clone();
        let (_, lr) = lay.pixel_extents();
        let is = if own { lay.font_description().map_or(size, |f| f.size() as f64 / pango::SCALE as f64) } else { size };
        let up = if arabic { lay.baseline() as f64 / pango::SCALE as f64 - is * 0.97 } else { 0.0 };
        // (another size keeps its middle)
        let up = if own { up + (is - (px * self.s).round().max(7.0)) * 0.6 } else { up };
        let mut col = col;
        if self.lift > 0.0 {
            col.set_alpha(col.alpha() + (1.0 - col.alpha()) * self.lift as f32);
        }
        self.snap.save();
        self.snap.translate(&graphene::Point::new(x as f32, (y - up) as f32));
        self.snap.append_layout(&lay, &col);
        self.snap.restore();
        lr.height() as f64
    }

    pub fn tr(&self, en: &'static str, ar: &'static str) -> &'static str {
        if self.ar { ar } else { en }
    }

    pub fn rrect(&self, x: f64, y: f64, w: f64, h: f64, r: f64) -> gsk::RoundedRect {
        gsk::RoundedRect::from_rect(graphene::Rect::new(x as f32, y as f32, w.max(0.0) as f32, h.max(0.0) as f32), r.min(w / 2.0).min(h / 2.0).max(0.0) as f32)
    }

    pub fn fill(&self, r: &gsk::RoundedRect, col: gdk::RGBA) {
        self.snap.push_rounded_clip(r);
        self.snap.append_color(&col, r.bounds());
        self.snap.pop();
    }

    pub fn art(&self, tex: Option<&gdk::Texture>, x: f64, y: f64, size: f64, radius: f64, tint: [f64; 3]) {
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
    let [x, y, w, h] = f.rect;
    let s = f.s;
    let calm = f.style != "eq";
    let theme = f.st.theme.get_or_insert_with(Theme::current).clone();
    let th = &theme;
    let mut p = Painter::plain(f.widget, snap, &mut f.st.layouts, s);
    frame(&p, calm, th, [x, y, w, h]);
    let stats = f.st.stats.clone();
    let np = f.st.np.clone();
    let art = f.st.art.clone();
    if m < 0.999 {
        snap.push_opacity(1.0 - m);
        if calm {
            system_calm(&mut p, &stats, th, [x, y, w, h]);
        } else {
            system_eq(&mut p, &stats, th, f.color, [x, y, w, h]);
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

/// The card's glass: calm = like Noctalia's calendar; eq = smoked glass, darker at the bottom.
pub(crate) fn frame(p: &Painter, calm: bool, th: &Theme, [x, y, w, h]: [f64; 4]) {
    let (s, snap) = (p.s, p.snap);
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
            &[gsk::ColorStop::new(0.0, rgba([0.04, 0.04, 0.06], 0.50)), gsk::ColorStop::new(1.0, rgba([0.02, 0.02, 0.03], 0.62))],
        );
        snap.pop();
        snap.append_border(&r, &[1.0; 4], &[rgba([1.0; 3], 0.09); 4]);
    }
}

/// Everything the second card needs for one frame.
pub struct Frame2<'a> {
    pub widget: &'a gtk::Widget,
    pub st: &'a mut CardSt,
    /// "sound", "storage" or "day"
    pub kind: &'a str,
    pub style: &'a str,
    pub rect: [f64; 4],
    pub s: f64,
    /// the album colour (eq style) or the layout's own tint (the day line)
    pub color: [f64; 3],
}

/// The second card: Resonance's sound card, Vantage's storage card, Script's day line.
pub fn draw2(snap: &gtk::Snapshot, f: Frame2) {
    let theme = f.st.theme.get_or_insert_with(Theme::current).clone();
    let (sound, disks, net) = (f.st.sound.clone(), f.st.disks.clone(), f.st.net.clone());
    let mut p = Painter::plain(f.widget, snap, &mut f.st.layouts, f.s);
    let calm = f.style != "eq";
    match f.kind {
        "sound" => {
            frame(&p, calm, &theme, f.rect);
            sound_card(&mut p, sound.as_ref(), &theme, calm, f.color, f.rect);
        }
        "storage" => {
            frame(&p, calm, &theme, f.rect);
            storage_card(&mut p, &disks, &net, &theme, calm, f.rect);
        }
        "day" => {
            // (screenshots: a fixed morning, as in the layout preview; ANDALUS_VISUAL_DEMO)
            let now = if std::env::var_os("ANDALUS_VISUAL_DEMO").is_some() {
                glib::DateTime::from_local(2026, 12, 20, 7, 43, 0.0).ok()
            } else {
                glib::DateTime::now_local().ok()
            };
            if let Some(now) = now {
                day_line(&mut p, &now, f.color, DAY_INK, f.rect);
            }
        }
        _ => {}
    }
}

/// Resonance's right card, the mirror of the system card: where the sound goes (the output's
/// name, how it is connected, the format it runs at) and how loud: a volume wedge of rising bars
/// in the album colour, the volume and the microphone.
pub(crate) fn sound_card(p: &mut Painter, o: Option<&sound::Output>, th: &Theme, calm: bool, color: [f64; 3], [x, y, w, _h]: [f64; 4]) {
    let s = p.s;
    let (fg, tone) = if calm { (th.fg, th.accent) } else { ([0.965, 0.945, 0.92], color) };
    let light = rgba(fg, 0.94);
    let dim = rgba(fg, 0.6);
    let Some(o) = o else {
        p.text(p.tr("SOUND", "الصوت"), "Inter Display Medium", 13.0, 5.0, x, y + 26.0 * s, w / s, 1, dim, false);
        p.text(p.tr("No output", "لا مخرج صوت"), "Noto Serif Display Light Italic", 30.0, 0.0, x + 30.0 * s, y + 110.0 * s, w / s - 60.0, 1, light, false);
        return;
    };
    let out = p.tr("OUTPUT", "المخرج");
    let head = if o.format.is_empty() { out.to_string() } else { format!("{out}  ·  \u{2066}{}\u{2069}", o.format.to_uppercase().replace("KHZ", "kHz")) };
    p.text(&head, "Inter Display Medium", 13.0, 5.0, x, y + 26.0 * s, w / s, 1, dim, false);
    p.text(&o.name, "Noto Serif Display Light Italic", 30.0, 0.0, x + 30.0 * s, y + 58.0 * s, w / s - 60.0, 1, light, false);
    let link = match (o.link.is_empty(), o.muted) {
        (true, false) => String::new(),
        (true, true) => "MUTED".into(),
        (false, false) => o.link.to_uppercase(),
        (false, true) => format!("{}  ·  MUTED", o.link.to_uppercase()),
    };
    p.text(&link, "Inter Display Medium", 12.0, 4.0, x, y + 106.0 * s, w / s, 1, dim, false);
    // the wedge: 24 bars rising left to right, lit up to the volume
    let n = 24usize;
    let (x0, x1) = (x + 30.0 * s, x + w - 30.0 * s);
    let pitch = (x1 - x0) / n as f64;
    let bw = pitch * 0.5;
    let base = y + 216.0 * s;
    let (hmin, hmax) = (12.0 * s, 78.0 * s);
    let lit = (o.volume.clamp(0.0, 1.0) * n as f64).round() as usize;
    let (mut on, mut off) = (vec![], vec![]);
    for i in 0..n {
        let hh = hmin + (hmax - hmin) * i as f64 / (n - 1) as f64;
        let r = p.rrect(x0 + i as f64 * pitch + (pitch - bw) / 2.0, base - hh, bw, hh, bw / 2.0);
        if i < lit { on.push(r) } else { off.push(r) }
    }
    // (dark words: a light ground, where white would not be seen)
    let faint = if halo(light) == [0.0; 3] { [1.0; 3] } else { fg };
    pills(p.snap, &off, &Paint::Plain(rgba(faint, 0.10)));
    pills(p.snap, &on, &if o.muted { Paint::Plain(rgba(fg, 0.28)) } else { Paint::Across(x0, x1, rgba(tone, 0.55), rgba(tone, 0.98)) });
    let half = (w / s - 60.0) / 2.0;
    let vol = if o.muted { "OFF".to_string() } else { format!("{:.0}", o.volume * 100.0) };
    p.text(&vol, "Inter Display SemiBold", 24.0, 0.0, x0, base + 12.0 * s, half, 0, light, true);
    p.text(p.tr("VOLUME", "المستوى"), "Inter Display Medium", 12.0, 3.0, x0, base + 46.0 * s, half, 0, dim, false);
    if let Some((mv, mm)) = o.mic {
        let mx = x0 + half * s;
        let mic = if mm { "OFF".to_string() } else { format!("{:.0}", mv * 100.0) };
        p.text(&mic, "Inter Display SemiBold", 24.0, 0.0, mx, base + 12.0 * s, half, 2, light, true);
        p.text(p.tr("MICROPHONE", "الميكروفون"), "Inter Display Medium", 12.0, 3.0, mx, base + 46.0 * s, half, 2, dim, false);
    }
}

/// Vantage's left card, the mirror of the calendar: the drives (used / size, a meter that turns
/// warm above 90 %) and the network the PC is on, with its rate.
pub(crate) fn storage_card(p: &mut Painter, disks: &[sysstat::Disk], net: &sysstat::Net, th: &Theme, calm: bool, [x, y, w, h]: [f64; 4]) {
    let s = p.s;
    p.flip = p.ar;
    let pad = 28.0 * s;
    let inner = w / s - 56.0;
    let fg = if calm { th.fg } else { [0.965, 0.945, 0.92] };
    let dim = rgba(fg, 0.62);
    p.text(p.tr("STORAGE", "التخزين"), "Inter Display Medium", 13.0, 4.0, x + pad, y + 26.0 * s, inner, 0, dim, false);
    // the rows share the room between the title and the network line, centred in it
    let n = disks.len().clamp(1, 3) as f64;
    let step = if n >= 3.0 { 60.0 } else { 78.0 } * s;
    let room = (h - 70.0 * s - 66.0 * s).max(0.0);
    let top = y + 70.0 * s + ((room - (n - 1.0) * step - 34.0 * s) / 2.0).max(0.0);
    for (i, d) in disks.iter().take(3).enumerate() {
        let ry = top + i as f64 * step;
        let f = if d.total > 0 { d.used as f64 / d.total as f64 } else { 0.0 };
        let name = match d.name.as_str() {
            "System" => p.tr("System", "النظام"),
            "Home" => p.tr("Home", "المنزل"),
            n => n,
        };
        p.text(name, "Inter Display Medium", 15.0, 1.0, x + pad, ry, inner, 0, rgba(fg, 0.88), false);
        let val = format!("{} / {}", sysstat::size_text(d.used), sysstat::size_text(d.total));
        p.text(&val, "Inter Display SemiBold", 15.0, 0.0, x + pad, ry, inner, 2, rgba(fg, 0.96), true);
        let by = ry + 28.0 * s;
        let bw = w - 2.0 * pad;
        let bh = 6.0 * s;
        p.fill(&p.rrect(x + pad, by, bw, bh, bh / 2.0), rgba(fg, 0.13));
        let col = if f > 0.9 { th.tone([0.96, 0.58, 0.46]) } else { th.accent };
        let fw = (bw * f.clamp(0.0, 1.0)).max(bh);
        p.fill(&p.rrect(if p.flip { x + pad + bw - fw } else { x + pad }, by, fw, bh, bh / 2.0), rgba(col, 0.95));
    }
    if disks.is_empty() {
        p.text(p.tr("No drives found", "لا أقراص"), "Inter Display", 15.0, 0.0, x + pad, top, inner, 0, rgba(fg, 0.7), false);
    }
    // the network, along the bottom (where the system card has the temperatures)
    let ny = y + h - 50.0 * s;
    p.fill(&p.rrect(x + pad, ny - 16.0 * s, w - 2.0 * pad, 1.0 * s, 0.0), rgba(fg, 0.10));
    if net.kind.is_empty() {
        p.text(p.tr("OFFLINE", "بلا اتصال"), "Inter Display Medium", 13.0, 4.0, x + pad, ny, inner, 0, dim, false);
    } else {
        p.text(&net.kind.to_uppercase(), "Inter Display Medium", 13.0, 4.0, x + pad, ny, inner, 0, dim, false);
        let rate = format!("↓ {}    ↑ {}", sysstat::rate_text(net.down), sysstat::rate_text(net.up));
        p.text(&rate, "Inter Display", 13.0, 0.5, x + pad, ny, inner, 2, rgba(fg, 0.82), true);
    }
}

/// Script's hand-written line: the weekday and the part of the day ("Tuesday evening"). The
/// weekday lives here, under the clock, not across its digits (ClearClock's own day is off).
pub fn day_phrase(weekday: i32, hour: i32) -> String {
    const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    let part = match hour {
        5..=11 => "morning",
        12..=16 => "afternoon",
        17..=21 => "evening",
        _ => "night",
    };
    format!("{} {part}", DAYS[(weekday.clamp(1, 7) - 1) as usize])
}

/// "صباح الأحد"
pub fn day_phrase_ar(weekday: i32, hour: i32) -> String {
    let part = match hour {
        5..=11 => "صباح",
        12..=16 => "ظهيرة",
        17..=21 => "مساء",
        _ => "ليلة",
    };
    format!("{part} {}", crate::widgets::DAYS_AR[(weekday.clamp(1, 7) - 1) as usize])
}

/// "7 h 12 min left today", "45 min left today".
pub fn left_today(minute_of_day: i32) -> String {
    let left = (24 * 60 - minute_of_day).max(0);
    let (h, m) = (left / 60, left % 60);
    if h == 0 {
        format!("{m} min left today")
    } else {
        format!("{h} h {m} min left today")
    }
}

/// The day line's words on a wallpaper.
pub(crate) const DAY_INK: [f64; 3] = [0.96, 0.965, 0.97];

/// Script's day line, under the clock: the weekday and the part of the day, hand-written in the
/// layout's colour ("Tuesday evening"), the day
/// as a fine line from midnight to midnight (hour ticks, the part already gone inked in), a dot
/// at the time now, the week and day of the year on the left and what is left of today on the
/// right. Frameless, like the clock above it.
pub(crate) fn day_line(p: &mut Painter, now: &glib::DateTime, tint: [f64; 3], light: [f64; 3], [x, y, w, _h]: [f64; 4]) {
    let s = p.s;
    // (the small labels: ≥ 11 px on a 1080p screen, untracked, sentence case: readable)
    let dim = rgba(light, 0.8);
    let minute = now.hour() * 60 + now.minute();
    let shadowed = |p: &mut Painter, t: &str, font: &str, px: f64, sp: f64, tx: f64, ty: f64, tw: f64, al: u8, col: gdk::RGBA, tnum: bool| {
        if p.shade == Shade::Usual {
            p.snap.push_blur(6.0 * s);
            p.text(t, font, px, sp, tx, ty + 2.0 * s, tw, al, rgba(halo(col), 0.45 * col.alpha() as f64), tnum);
            p.snap.pop();
        }
        p.text(t, font, px, sp, tx, ty, tw, al, col, tnum);
    };
    let (phrase, hand, px, up) = if p.ar { (day_phrase_ar(now.day_of_week(), now.hour()), "Aref Ruqaa, Noto Nastaliq Urdu", 50.0, 4.0) } else { (day_phrase(now.day_of_week(), now.hour()), "Smooch", 80.0, -12.0) };
    shadowed(p, &phrase, hand, px, 0.0, x, y + up * s, w / s, 1, rgba(tint, 0.96), false);
    // the line
    let ly = y + 104.0 * s;
    let (x0, x1) = (x, x + w);
    let frac = minute as f64 / (24.0 * 60.0);
    let xn = x0 + (x1 - x0) * frac;
    let lw = 2.0 * s;
    p.snap.push_blur(5.0 * s);
    p.fill(&p.rrect(x0, ly - lw / 2.0 + 1.5 * s, x1 - x0, lw, lw / 2.0), rgba([0.0; 3], 0.35));
    p.snap.pop();
    p.fill(&p.rrect(x0, ly - lw / 2.0, x1 - x0, lw, lw / 2.0), rgba(light, 0.22));
    for hr in 0..=24 {
        let tx = x0 + (x1 - x0) * hr as f64 / 24.0;
        let major = hr % 6 == 0;
        let th = if major { 12.0 } else { 6.0 } * s;
        p.fill(&p.rrect(tx - 0.75 * s, ly - th / 2.0, 1.5 * s, th, 0.75 * s), rgba(light, if major { 0.5 } else { 0.26 }));
        if major && hr > 0 && hr < 24 {
            shadowed(p, &format!("{hr:02}"), "Inter Display Medium", 14.0, 0.5, tx - 30.0 * s, ly + 14.0 * s, 60.0, 1, rgba(light, 0.68), true);
        }
    }
    // the part of the day already gone: ink that gets darker toward now
    let ink = p.rrect(x0, ly - 1.75 * s, (xn - x0).max(3.5 * s), 3.5 * s, 1.75 * s);
    p.snap.push_rounded_clip(&ink);
    p.snap.append_linear_gradient(
        ink.bounds(),
        &graphene::Point::new(x0 as f32, 0.0),
        &graphene::Point::new(xn.max(x0 + 1.0) as f32, 0.0),
        &[gsk::ColorStop::new(0.0, rgba(tint, 0.25)), gsk::ColorStop::new(1.0, rgba(tint, 0.98))],
    );
    p.snap.pop();
    // now
    let r = 7.0 * s;
    p.snap.push_blur(10.0 * s);
    p.fill(&p.rrect(xn - r * 1.6, ly - r * 1.6, r * 3.2, r * 3.2, r * 1.6), rgba(tint, 0.55));
    p.snap.pop();
    p.fill(&p.rrect(xn - r, ly - r, 2.0 * r, 2.0 * r, r), rgba(tint, 1.0));
    p.fill(&p.rrect(xn - r * 0.4, ly - r * 0.4, 0.8 * r, 0.8 * r, r * 0.4), rgba([1.0; 3], 0.9));
    // the week and the day of the year · what is left of today
    let days = if glib::DateTime::from_local(now.year(), 12, 31, 0, 0, 0.0).map(|d| d.day_of_year()).unwrap_or(365) == 366 { 366 } else { 365 };
    let left = if p.ar { format!("الأسبوع {}  ·  اليوم {} من {days}", now.week_of_year(), now.day_of_year()) } else { format!("Week {}  ·  Day {} of {days}", now.week_of_year(), now.day_of_year()) };
    let by = ly + 42.0 * s;
    shadowed(p, &left, "Inter Display Medium", 16.0, 0.3, x0, by, w / s, 0, dim, true);
    let mut today = left_today(minute);
    if let Some(c) = today.get_mut(0..1) {
        c.make_ascii_uppercase();
    }
    if p.ar {
        let left = (24 * 60 - minute).max(0);
        today = format!("بقي من اليوم {}:{:02} ساعة", left / 60, left % 60);
    }
    shadowed(p, &today, "Inter Display Medium", 16.0, 0.3, x0, by, w / s, 2, dim, true);
}

/// "يعمل منذ 3:12 ساعة"
pub fn uptime_ar(s: u64) -> String {
    match s / 86_400 {
        0 => format!("يعمل منذ {}:{:02} ساعة", s / 3600, s % 3600 / 60),
        d => format!("يعمل منذ {d} {}", crate::widgets::days_text(d as i64, true)),
    }
}

fn pct(v: f64) -> String {
    format!("{:.0}%", (v * 100.0).round())
}

pub(crate) fn system_calm(p: &mut Painter, st: &sysstat::Stats, th: &Theme, [x, y, w, _h]: [f64; 4]) {
    let s = p.s;
    p.flip = p.ar;
    let pad = 28.0 * s;
    let inner = w / s - 56.0;
    let dim = rgba(th.fg, 0.62);
    p.text(p.tr("SYSTEM", "النظام"), "Inter Display Medium", 13.0, 4.0, x + pad, y + 26.0 * s, inner, 0, dim, false);
    let up = if p.ar { uptime_ar(st.uptime_s) } else { format!("up {}", sysstat::uptime_text(st.uptime_s)) };
    p.text(&up, "Inter Display", 13.0, 0.5, x + pad, y + 26.0 * s, inner, 2, dim, true);
    let mut rows: Vec<(&str, f64, String)> = vec![(p.tr("CPU", "المعالج"), st.cpu, pct(st.cpu))];
    if let Some(g) = st.gpu {
        rows.push((p.tr("GPU", "الرسوميات"), g, pct(g)));
    }
    rows.push((p.tr("RAM", "الذاكرة"), st.ram, format!("{:.1} / {:.0} GB", st.ram_used_gib, st.ram_total_gib)));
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
        p.fill(&p.rrect(if p.flip { x + pad + bw - fw } else { x + pad }, by, fw, bh, bh / 2.0), rgba(th.accent, 0.95));
    }
    let temps: Vec<String> = [("CPU", st.cpu_temp), ("GPU", st.gpu_temp)]
        .iter()
        .filter_map(|(n, t)| t.map(|t| format!("{n}  {t:.0}°")))
        .collect();
    if !temps.is_empty() {
        p.text(&temps.join("     "), "Inter Display", 13.0, 0.5, x + pad, y + 290.0 * s, inner, 0, dim, true);
    }
}

pub(crate) fn system_eq(p: &mut Painter, st: &sysstat::Stats, th: &Theme, color: [f64; 3], [x, y, w, h]: [f64; 4]) {
    let s = p.s;
    let light = rgba([0.965, 0.945, 0.92], 0.92);
    let dim = rgba([0.965, 0.945, 0.92], 0.6);
    let mut cols: Vec<(&str, f64, String)> = vec![("CPU", st.cpu, format!("{:.0}", st.cpu * 100.0))];
    if let Some(g) = st.gpu {
        cols.push(("GPU", g, format!("{:.0}", g * 100.0)));
    }
    cols.push(("RAM", st.ram, format!("{:.0}", st.ram * 100.0)));
    if let Some(t) = st.cpu_temp {
        cols.push(("°C", (t / 100.0).clamp(0.0, 1.0), format!("{t:.0}")));
    }
    let up = format!("SYSTEM  ·  {}", sysstat::uptime_text(st.uptime_s));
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
pub(crate) fn music_calm(p: &mut Painter, np: &mpris::NowPlaying, pos: i64, art: Option<&gdk::Texture>, th: &Theme, color: [f64; 3], [x, y, w, _h]: [f64; 4]) {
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
        let mut l = Vec::with_capacity(n);
        for i in 0..n {
            let (a, b) = (i * nb / n, ((i + 1) * nb / n).max(i * nb / n + 1));
            let v = bands[a..b].iter().sum::<f64>() / (b - a) as f64;
            let hh = (amp * v).max(3.0 * s);
            l.push(p.rrect(tx + i as f64 * pitch, base - hh, bw, hh, bw / 2.0));
        }
        pills(p.snap, &l, &Paint::Down(base - amp, base, rgba(color, 0.95), rgba(color, 0.5)));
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
        assert_eq!(mode2("sound", ""), "sound");
        assert_eq!(mode2("storage", "none"), "");
        assert_eq!(mode2("", ""), "");
        assert_eq!(day_phrase(2, 19), "Tuesday evening");
        assert_eq!(day_phrase(7, 1), "Sunday night");
        assert_eq!(day_phrase(1, 8), "Monday morning");
        assert_eq!(left_today(16 * 60 + 48), "7 h 12 min left today");
        assert_eq!(left_today(23 * 60 + 15), "45 min left today");
    }
}
