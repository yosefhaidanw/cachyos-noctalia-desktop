//! The Music layout's own visual, "Aura + Silk", drawn by the resident instance on a full-screen,
//! click-through layer-shell surface on the desktop (bottom) layer:
//!
//! - **Aura:** the album art (or the wallpaper when the player gives no local art), blurred once
//!   per track into a soft round blob. Four copies (25/50/80/125 % of the screen width) turn
//!   slowly in alternating directions, masked to the lower part of the screen. Opacity tops out at
//!   0.30. Bass adds at most +0.05 and +2 % scale (slow envelope: no flashing); mids speed the
//!   rotation up to 1.4x. After Apple Music's full-screen background.
//! - **Silk:** a ridgeline of 7 thin lines along the bottom. The newest line is the live spectrum
//!   (mirrored: bass in the middle, highs at the ends, tapered to flat ends). Every 90 ms a
//!   snapshot moves one line up: 18 px higher, 3 % narrower, fainter. Colour comes from the album
//!   art (most chromatic hue, lightened), cross-faded over 1.2 s when the track changes.
//!
//! Shown only while a player is playing; fades in over 1 s, out over 4 s, and then stops drawing
//! (no cost while idle). Turned on by `visual = "music"` on a layout in layouts.toml: the
//! resident instance follows ~/.local/state/desktop-layouts/current.
use crate::look::{self, Look};
use crate::widgets::Item;
use crate::{app, audio, layouts, mpris, noctalia, paths};
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene, gsk, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Per-layout settings, from `visual = "music"` / `"silk"` or a table in layouts.toml, e.g.
/// `visual = { style = "silk", y = 700, width = 1100, lines = 5, amplitude = 70 }`
/// (design units: the layouts' 2560x1440 canvas, scaled to the screen).
#[derive(Clone, Debug, PartialEq)]
pub struct Cfg {
    /// album-art glow from the bottom of the screen
    pub aura: bool,
    /// track title and artist above the lines
    pub title: bool,
    pub lines: usize,
    /// baseline of the newest line, and the lines' centre and width
    pub y: f64,
    pub cx: f64,
    pub width: f64,
    /// largest rise of a line
    pub amplitude: f64,
    /// the liquid-glass clock (glassclock.rs) and its centre
    pub clock: bool,
    pub clock_y: f64,
    pub clock_cx: f64,
    /// 1 = as large as on Resonance
    pub clock_size: f64,
    /// the person's own font for the clock ("" = its own)
    pub clock_font: String,
    /// the person's own glass clock and waves (widgets.rs), when more than that was chosen for them:
    /// their boxes and their settings
    pub clock_own: Option<Item>,
    pub wave_own: Option<Item>,
    /// the bars rise and fall from a middle line
    pub middle: bool,
    /// draw rounded spectrum bars (mirrored, with a reflection and falling peak caps) instead of
    /// the silk lines
    pub bars: bool,
    /// the side card (`card.rs`): "" none, "system" (the system at a glance), "music" (what
    /// plays, only when it is music; otherwise the system card). Settings › "Side card" can
    /// change it for every layout that has one.
    pub card: String,
    /// "calm" (a glass card like Noctalia's calendar) or "eq" (frameless, level bars like a
    /// spectrum, in the album colour)
    pub card_style: String,
    /// the card's box: centre and size (design units)
    pub card_box: [f64; 4],
    /// the second card (`card.rs` `draw2`): "" none, "sound" (Resonance: the output and its
    /// volume), "storage" (Vantage: the drives and the network), "day" (Script: the day line).
    /// Settings › "Second card" can hide it.
    pub card2: String,
    pub card2_style: String,
    pub card2_box: [f64; 4],
    /// the second card's colour ("#7FD0E0"); None = the album colour / the theme's accent
    pub card2_tint: Option<[f64; 3]>,
}

impl Cfg {
    /// Nothing drawn: the base of the "plain" style and of the others' second-card fields.
    fn none() -> Cfg {
        Cfg {
            aura: false,
            title: false,
            lines: 0,
            y: 1290.0,
            cx: 1280.0,
            width: 1400.0,
            amplitude: 90.0,
            clock: false,
            clock_y: 690.0,
            clock_cx: 1280.0,
            clock_size: 1.0,
            clock_font: String::new(),
            clock_own: None,
            wave_own: None,
            middle: false,
            bars: false,
            card: String::new(),
            card_style: "calm".into(),
            card_box: [220.0, 1120.0, 380.0, 340.0],
            card2: String::new(),
            card2_style: String::new(),
            card2_box: [2340.0, 1120.0, 380.0, 340.0],
            card2_tint: None,
        }
    }

    /// Does anything of this visual move with the sound (and so need the audio capture)?
    pub fn uses_sound(&self) -> bool {
        self.aura || self.title || self.bars || self.lines > 0 || self.clock
    }

    fn style(style: &str) -> Option<Cfg> {
        match style {
            "music" => Some(Cfg { aura: true, title: true, lines: 7, y: 1290.0, cx: 1280.0, width: 1840.0, amplitude: 115.0, clock: true, clock_y: 690.0, bars: false, card: String::new(), card_style: "eq".into(), card_box: [300.0, 1050.0, 480.0, 300.0], ..Cfg::none() }),
            "silk" => Some(Cfg { aura: false, title: false, lines: 5, y: 1290.0, cx: 1280.0, width: 1400.0, amplitude: 90.0, clock: false, clock_y: 690.0, bars: false, card: String::new(), card_style: "calm".into(), card_box: [220.0, 1120.0, 380.0, 340.0], ..Cfg::none() }),
            "bars" => Some(Cfg { aura: false, title: false, lines: 1, y: 1290.0, cx: 1280.0, width: 1000.0, amplitude: 170.0, clock: false, clock_y: 690.0, bars: true, card: String::new(), card_style: "calm".into(), card_box: [220.0, 1120.0, 380.0, 340.0], ..Cfg::none() }),
            // only the cards (Vantage, Script): no clock, aura, title or lines, and no sound capture
            "plain" | "none" => Some(Cfg::none()),
            _ => None,
        }
    }

    pub fn from_toml(v: &toml::Value) -> Option<Cfg> {
        if let Some(s) = v.as_str() {
            return Cfg::style(s);
        }
        let t = v.as_table()?;
        let mut c = Cfg::style(t.get("style").and_then(|s| s.as_str()).unwrap_or("silk"))?;
        let num = |k: &str| t.get(k).and_then(|x| x.as_float().or_else(|| x.as_integer().map(|i| i as f64)));
        let flag = |k: &str| t.get(k).and_then(|x| x.as_bool());
        if let Some(x) = flag("aura") { c.aura = x; }
        if let Some(x) = flag("title") { c.title = x; }
        if let Some(x) = num("lines") { c.lines = (x.max(0.0) as usize).min(12); }
        if let Some(x) = num("y") { c.y = x; }
        if let Some(x) = num("cx") { c.cx = x; }
        if let Some(x) = num("width") { c.width = x.max(100.0); }
        if let Some(x) = num("amplitude") { c.amplitude = x.max(0.0); }
        if let Some(x) = flag("clock") { c.clock = x; }
        if let Some(x) = num("clock_y") { c.clock_y = x; }
        if let Some(x) = num("clock_cx") { c.clock_cx = x; }
        if let Some(x) = num("clock_size") { c.clock_size = x.clamp(0.2, 2.5); }
        if let Some(x) = flag("bars") { c.bars = x; }
        let text = |k: &str| t.get(k).and_then(|x| x.as_str()).map(String::from);
        if let Some(x) = text("clock_font").filter(|f| crate::fonts::is_name(f)) { c.clock_font = x; }
        if let Some(x) = flag("middle") { c.middle = x; }
        let own = |k: &str| crate::page::items(Some(&toml::Value::Array(vec![t.get(k)?.clone()]))).pop();
        c.clock_own = own("clock_own").filter(|i| i.kind == "andalus:glass");
        c.wave_own = own("wave_own").filter(|i| i.kind == "andalus:wave");
        if let Some(x) = text("card") { c.card = x; }
        if let Some(x) = text("card_style") { c.card_style = x; }
        for (i, k) in ["card_cx", "card_cy", "card_w", "card_h"].iter().enumerate() {
            if let Some(x) = num(k) { c.card_box[i] = x; }
        }
        if let Some(x) = text("card2") { c.card2 = x; }
        if let Some(x) = text("card2_style") { c.card2_style = x; }
        for (i, k) in ["card2_cx", "card2_cy", "card2_w", "card2_h"].iter().enumerate() {
            if let Some(x) = num(k) { c.card2_box[i] = x; }
        }
        if let Some(x) = text("card2_color").and_then(|h| hex_rgb(&h)) { c.card2_tint = Some(x); }
        Some(c)
    }
}
/// "#7FD0E0" → [0.5, 0.82, 0.88]
pub fn hex_rgb(h: &str) -> Option<[f64; 3]> {
    let h = h.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|v| v as f64 / 255.0);
    Some([c(0)?, c(2)?, c(4)?])
}

const SNAP_US: i64 = 90_000;
const AURA_PX: u32 = 256;

#[derive(Default)]
pub struct St {
    aura: Option<gdk::Texture>,
    aura_prev: Option<gdk::Texture>,
    aura_mix: f64,
    color: [f64; 3],
    color_from: [f64; 3],
    color_to: [f64; 3],
    color_mix: f64,
    bands: Vec<f64>,
    hist: VecDeque<Vec<f64>>,
    peaks: Vec<f64>,
    last_snap: i64,
    bass: f64,
    mid: f64,
    treble: f64,
    level: f64,
    active: bool,
    rot: f64,
    last_frame: i64,
    art_key: String,
    ticking: bool,
    title: (String, String),
    title_prev: (String, String),
    title_mix: f64,
    cfg: Option<Cfg>,
    /// the side card: what plays, the system sample, the art, music shown 0..1
    pub card: crate::card::CardSt,
}

fn demo() -> bool {
    std::env::var_os("ANDALUS_VISUAL_DEMO").is_some()
}

/// The demo's track: music, unless ANDALUS_VISUAL_DEMO=video (then the side card shows the
/// system, as for a YouTube video). ANDALUS_VISUAL_DEMO_ART: a picture as its album art.
fn demo_track() -> mpris::NowPlaying {
    let video = std::env::var("ANDALUS_VISUAL_DEMO").as_deref() == Ok("video");
    let art = std::env::var("ANDALUS_VISUAL_DEMO_ART").map(|p| format!("file://{p}")).unwrap_or_default();
    mpris::NowPlaying {
        title: if video { "A talk about cities".into() } else { "Andalusian Nights".into() },
        artist: if video { "Some channel".into() } else { "Demo signal".into() },
        art_url: art,
        playing: true,
        music: !video,
        length_us: 225_000_000,
        position_us: 83_000_000,
        ..Default::default()
    }
}

/// System samples for the side card (sysstat.rs keeps the last CPU counters).
/// `gpu`: the system card can be seen (see `Visual::system_seen`), so the GPU load is read too.
fn sample_stats(gpu: bool) -> crate::sysstat::Stats {
    if demo() {
        return crate::sysstat::demo();
    }
    static S: std::sync::Mutex<Option<crate::sysstat::Sampler>> = std::sync::Mutex::new(None);
    let mut g = S.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(Default::default).sample_with(gpu)
}

/// What the second card shows, sampled with the system (off the UI thread).
enum Extra {
    Sound(Option<crate::sound::Output>),
    Storage(Vec<crate::sysstat::Disk>, crate::sysstat::Net),
    Nothing,
}

fn sample_extra(kind: &str) -> Extra {
    match kind {
        "sound" if demo() => Extra::Sound(Some(crate::sound::demo())),
        "sound" => Extra::Sound(crate::sound::sample()),
        "storage" if demo() => {
            let (d, n) = crate::sysstat::demo_disks();
            Extra::Storage(d, n)
        }
        "storage" => {
            static N: std::sync::Mutex<Option<crate::sysstat::NetSampler>> = std::sync::Mutex::new(None);
            let net = N.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).sample();
            Extra::Storage(crate::sysstat::disks(), net)
        }
        _ => Extra::Nothing,
    }
}

/// Test signal for screenshots without playing sound: a slow, music-like spectrum.
fn demo_spectrum(now: i64) -> audio::Spectrum {
    let t = now as f64 / 1e6;
    let beat = (0.5 + 0.5 * (t * 2.0 * std::f64::consts::TAU).sin()).powf(3.0);
    let bands: Vec<f32> = (0..audio::BANDS)
        .map(|i| {
            let x = i as f64 / audio::BANDS as f64;
            let shape = (1.0 - x).powf(1.4) * (0.55 + 0.45 * beat) + 0.25 * (x * 9.0 + t * 1.7).sin().abs() * (1.0 - x * 0.6);
            (shape * (0.85 + 0.15 * (t * 5.0 + i as f64).sin())).clamp(0.0, 1.0) as f32
        })
        .collect();
    let avg = |r: std::ops::Range<usize>| bands[r.clone()].iter().sum::<f32>() / r.len() as f32;
    audio::Spectrum { bass: avg(0..8), mid: avg(8..32), treble: avg(32..48), silent: false, bands }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Visual {
        pub st: RefCell<St>,
        pub audio: RefCell<Option<audio::Handle>>,
        pub layouts: RefCell<std::collections::HashMap<String, gtk::pango::Layout>>,
        pub last_draw: Cell<i64>,
        /// a wallpaper transition covers this screen (see `hold`)
        pub held: Cell<bool>,
        pub glass: RefCell<crate::glassclock::GlassClock>,
        /// the older ridgelines as they were painted, and for which snapshot, place and size
        pub silk: RefCell<SilkKept>,
        /// when a frame was last painted, and when the oldest unanswered redraw was asked for:
        /// KWin sends no frames to a surface that windows cover completely (see `covered`)
        pub painted: Cell<i64>,
        pub asked: Cell<i64>,
        /// the backgrounds under the clock and the waves, painted once: what for, the picture, its place
        pub backs: RefCell<[Option<(String, gdk::Texture, graphene::Rect)>; 2]>,
        /// samples were skipped while covered: take them at the next painted frame
        pub starved: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Visual {
        const NAME: &'static str = "AndalusMusicVisual";
        type Type = super::Visual;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Visual {}

    impl WidgetImpl for Visual {
        fn snapshot(&self, snap: &gtk::Snapshot) {
            self.painted.set(glib::monotonic_time());
            if self.starved.replace(false) {
                // on screen again after being covered: fresh samples now, not at the next tick
                if std::env::var_os("ANDALUS_DEBUG").is_some() {
                    eprintln!("andalus-desktop: visual on screen again: sampling now");
                }
                let v = self.obj().downgrade();
                glib::idle_add_local_once(move || {
                    if let Some(v) = v.upgrade() {
                        super::sample_cards(std::slice::from_ref(&v));
                        super::poll_players(vec![v]);
                    }
                });
            }
            let obj = self.obj();
            let oy = layouts::fit(obj.width() as f64, obj.height() as f64).oy;
            snap.save();
            snap.translate(&graphene::Point::new(0.0, oy as f32));
            obj.draw(snap);
            snap.restore();
        }
    }
}

glib::wrapper! {
    pub struct Visual(ObjectSubclass<imp::Visual>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn rgb(c: gdk::RGBA) -> [f64; 3] {
    [c.red() as f64, c.green() as f64, c.blue() as f64]
}

fn approach(cur: f64, target: f64, dt: f64, attack: f64, release: f64) -> f64 {
    let tau = if target > cur { attack } else { release };
    cur + (target - cur) * (1.0 - (-dt / tau).exp())
}

// ───────────────────────────── art → aura texture + colour (worker thread)

pub fn hsl_to_rgb(h: f64, s: f64, l: f64) -> [f64; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h / 60.0) % 6.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r + m, g + m, b + m]
}

/// Most chromatic hue that covers > 5 % of the image, made light and soft for thin lines.
fn pick_color(img: &image::RgbImage) -> Option<[f64; 3]> {
    let mut hist = [(0f64, 0f64, 0u32); 36]; // weight, weighted saturation, count
    let n = img.pixels().len() as f64;
    for p in img.pixels() {
        let (r, g, b) = (p[0] as f64 / 255.0, p[1] as f64 / 255.0, p[2] as f64 / 255.0);
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let d = mx - mn;
        if d < 0.08 || mx < 0.15 {
            continue;
        }
        let h = if mx == r { 60.0 * (((g - b) / d) % 6.0) } else if mx == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) };
        let h = (h + 360.0) % 360.0;
        let s = d / mx;
        let i = ((h / 10.0) as usize).min(35);
        hist[i].0 += s * mx;
        hist[i].1 += s;
        hist[i].2 += 1;
    }
    let (bi, b) = hist.iter().enumerate().filter(|(_, b)| b.2 as f64 > n * 0.05).max_by(|a, b| a.1 .0.partial_cmp(&b.1 .0).unwrap())?;
    let h = bi as f64 * 10.0 + 5.0;
    let sat = (b.1 / b.2 as f64).clamp(0.35, 0.65);
    Some(hsl_to_rgb(h, sat, 0.78))
}

/// Blurred, saturated, round (soft-edged) RGBA blob of the art, and its colour.
fn build_aura(path: &Path) -> Option<(Vec<u8>, Option<[f64; 3]>)> {
    let img = crate::library::open_image(path)?;
    let sq = img.resize_to_fill(AURA_PX, AURA_PX, image::imageops::FilterType::Triangle).to_rgb8();
    let color = pick_color(&sq);
    let mut b = image::imageops::blur(&sq, 14.0);
    for p in b.pixels_mut() {
        // saturate x1.3 around the pixel's grey
        let g = (p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114).clamp(0.0, 255.0);
        // and lift it, so it reads as light (a glow), not as a shadow over the wallpaper
        let mut v = [0f32; 3];
        for c in 0..3 {
            v[c] = (g + (p[c] as f32 - g) * 1.3).clamp(0.0, 255.0);
        }
        let lift = (215.0 / v[0].max(v[1]).max(v[2]).max(1.0)).clamp(1.0, 2.4);
        for c in 0..3 {
            p[c] = (v[c] * lift).min(255.0) as u8;
        }
    }
    let mut out = Vec::with_capacity((AURA_PX * AURA_PX * 4) as usize);
    let c = AURA_PX as f32 / 2.0;
    for (x, y, p) in b.enumerate_pixels() {
        let d = (((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt() / c).min(1.0);
        // soft round falloff: full in the middle, nothing at the edge of the square
        let a = (1.0 - d).clamp(0.0, 1.0);
        let a = a * a * (3.0 - 2.0 * a);
        out.extend_from_slice(&[p[0], p[1], p[2], (a * 255.0) as u8]);
    }
    Some((out, color))
}

pub fn art_path(np: &mpris::NowPlaying) -> Option<PathBuf> {
    // only local files (Chromium/Brave write the art to /tmp); nothing is downloaded
    let p = np.art_url.strip_prefix("file://")?;
    let p = glib::uri_unescape_string(p, None::<&str>).map(|s| s.to_string()).unwrap_or_else(|| p.to_string());
    Path::new(&p).exists().then(|| PathBuf::from(p))
}

impl Visual {
    /// The size the design is drawn at: the screen, or on one turned upright the band across its
    /// middle where the layout's widgets are too (layouts.rs `fit`).
    fn canvas(&self) -> (f64, f64) {
        let (w, h) = (self.width() as f64, self.height() as f64);
        (w, h - 2.0 * layouts::fit(w, h).oy)
    }

    /// `queue_draw`, remembering when a frame was asked for (see `covered`).
    fn ask_draw(&self) {
        let imp = self.imp();
        if imp.asked.get() <= imp.painted.get() {
            imp.asked.set(glib::monotonic_time());
        }
        self.queue_draw();
    }

    /// Covered by windows: a frame asked for over 1.5 s ago was never painted. The samples for the
    /// cards and the players are then skipped (nothing of them can be seen) until a frame is painted.
    fn covered(&self) -> bool {
        if self.still() {
            return true;
        }
        let imp = self.imp();
        imp.asked.get() > imp.painted.get() && glib::monotonic_time() - imp.asked.get() > 1_500_000
    }

    fn set_track(&self, np: &mpris::NowPlaying) {
        // no local art (e.g. a browser tab): the wallpaper the clock already knows, so this
        // 1.2 s poll never runs a subprocess on the UI thread
        let wall = self.imp().glass.borrow().wall_key.clone();
        let src = art_path(np).or_else(|| (!wall.is_empty()).then(|| PathBuf::from(wall)));
        let Some(src) = src else { return };
        {
            let mut st = self.imp().st.borrow_mut();
            let t = (np.title.clone(), np.artist.clone());
            if st.title != t {
                st.title_prev = std::mem::replace(&mut st.title, t);
                st.title_mix = 0.0;
            }
        }
        let key = src.to_string_lossy().to_string();
        if self.imp().st.borrow().art_key == key {
            return;
        }
        self.imp().st.borrow_mut().art_key = key.clone();
        let this = self.downgrade();
        glib::spawn_future_local(async move {
            let Ok(Some((px, color))) = gio::spawn_blocking(move || build_aura(&src)).await else { return };
            let Some(this) = this.upgrade() else { return };
            let tex: gdk::Texture = gdk::MemoryTexture::new(
                AURA_PX as i32,
                AURA_PX as i32,
                gdk::MemoryFormat::R8g8b8a8,
                &glib::Bytes::from_owned(px),
                (AURA_PX * 4) as usize,
            )
            .upcast();
            let mut st = this.imp().st.borrow_mut();
            if st.art_key != key {
                return;
            }
            st.aura_prev = st.aura.take();
            st.aura = Some(tex);
            st.aura_mix = 0.0;
            st.color_from = st.color;
            st.color_to = color.unwrap_or_else(|| rgb(app::accent_from_theme()));
            st.color_mix = 0.0;
        });
    }

    /// What plays, for the side card (every poll; also with nothing playing). Music art is
    /// decoded once per track, off the UI thread.
    fn feed_card(&self, np: Option<mpris::NowPlaying>) {
        let want_art = np.as_ref().filter(|n| n.music).and_then(|n| art_path(n).map(|p| (n.art_url.clone(), p)));
        let changed;
        {
            let seen = self.system_seen();
            let mut st = self.imp().st.borrow_mut();
            let (choice, choice2) = card_choices();
            // a playing track's position moves on: drawn each time, as before
            changed = st.card.np != np || np.as_ref().is_some_and(|n| n.playing) || st.card.choice != choice || st.card.choice2 != choice2;
            st.card.np = np;
            st.card.np_at = glib::monotonic_time();
            st.card.choice = choice;
            st.card.choice2 = choice2;
            // nothing animates while idle: go straight to the card that should show
            if !st.ticking {
                let want = st.cfg.as_ref().is_some_and(|c| st.card.music_wanted(&crate::card::mode(&c.card, &st.card.choice)));
                st.card.music_mix = if want { 1.0 } else { 0.0 };
            }
            drop(st);
            // the system card comes back (the music stopped): its GPU load was not read meanwhile
            if !seen && self.system_seen() {
                sample_cards(std::slice::from_ref(self));
            }
        }
        if let Some((key, path)) = want_art {
            if self.imp().st.borrow().card.art.as_ref().is_none_or(|(k, _)| *k != key) {
                let this = self.downgrade();
                glib::spawn_future_local(async move {
                    let Ok(Some((px, w, h))) = gio::spawn_blocking(move || {
                        let img = crate::library::open_image(&path)?.resize_to_fill(256, 256, image::imageops::FilterType::Triangle).to_rgba8();
                        let (w, h) = img.dimensions();
                        Some((img.into_raw(), w, h))
                    })
                    .await
                    else {
                        return;
                    };
                    let Some(this) = this.upgrade() else { return };
                    let tex: gdk::Texture =
                        gdk::MemoryTexture::new(w as i32, h as i32, gdk::MemoryFormat::R8g8b8a8, &glib::Bytes::from_owned(px), (w * 4) as usize).upcast();
                    this.imp().st.borrow_mut().card.art = Some((key, tex));
                    this.ask_draw();
                });
            }
        }
        // nothing of the card changed (nothing plays, or the same paused track): no redraw
        if changed && self.card_shown() {
            self.ask_draw();
        }
    }

    /// The system card is on screen (or fading in): not while the side card shows the music
    /// that plays.
    fn system_seen(&self) -> bool {
        let st = self.imp().st.borrow();
        let Some(c) = st.cfg.as_ref() else { return false };
        let mode = crate::card::mode(&c.card, &st.card.choice);
        !mode.is_empty() && (st.card.music_mix < 0.999 || !st.card.music_wanted(&mode))
    }

    /// The current layout has a side card on screen.
    fn card_shown(&self) -> bool {
        let st = self.imp().st.borrow();
        st.cfg.as_ref().is_some_and(|c| !crate::card::mode(&c.card, &st.card.choice).is_empty() || !self.card2_kind().is_empty())
    }

    /// The second card on screen now ("" none).
    fn card2_kind(&self) -> String {
        let st = self.imp().st.try_borrow();
        let Ok(st) = st else { return String::new() };
        st.cfg.as_ref().map(|c| crate::card::mode2(&c.card2, &st.card.choice2)).unwrap_or_default()
    }

    fn set_active(&self, on: bool) {
        let imp = self.imp();
        // a visual of cards only (Vantage, Script) has nothing that moves with the sound: no
        // capture, no frame clock
        let on = on && imp.st.borrow().cfg.as_ref().is_some_and(|c| c.uses_sound());
        if on && imp.audio.borrow().is_none() && !demo() {
            imp.audio.replace(Some(audio::subscribe()));
        }
        imp.st.borrow_mut().active = on;
        if on {
            self.ensure_ticking();
        }
    }

    /// Nothing moves now: the picker is open, or a transition covers this screen.
    fn still(&self) -> bool {
        self.imp().held.get() || PAUSED.with(|p| p.get())
    }

    fn ensure_ticking(&self) {
        if self.imp().st.borrow().ticking || self.still() {
            return;
        }
        {
            let mut st = self.imp().st.borrow_mut();
            st.ticking = true;
            st.last_frame = 0;
        }
        self.add_tick_callback(|w, clock| {
            if w.still() {
                w.imp().st.borrow_mut().ticking = false; // `pause(false)` starts it again
                return glib::ControlFlow::Break;
            }
            let now = clock.frame_time();
            // the motion is slow and smoothed: 60 steps and frames a second are plenty (the
            // frame clock runs at the monitor's rate, 180 Hz here)
            // (30 while a wallpaper transition plays on another screen)
            let step = if HELD.with(|h| h.get()) { 31_000 } else { 15_500 };
            if now - w.imp().last_draw.get() < step {
                return glib::ControlFlow::Continue;
            }
            let go = w.step(now);
            w.imp().last_draw.set(now);
            w.ask_draw();
            if go {
                glib::ControlFlow::Continue
            } else {
                let active = {
                    let mut st = w.imp().st.borrow_mut();
                    st.ticking = false;
                    st.active
                };
                // idle: stop capturing audio too (kept while a player is active but quiet)
                if !active {
                    w.imp().audio.replace(None);
                }
                glib::ControlFlow::Break
            }
        });
    }

    /// Advance the animation; false when fully faded out and idle.
    fn step(&self, now: i64) -> bool {
        let spec = if demo() { demo_spectrum(now) } else { audio::latest() };
        let mut st = self.imp().st.borrow_mut();
        let dt = if st.last_frame == 0 { 1.0 / 120.0 } else { ((now - st.last_frame) as f64 / 1e6).clamp(0.0, 0.1) };
        st.last_frame = now;
        let playing = st.active && !spec.silent;
        // fade: in over 1 s, out over 4 s
        let lv = if playing { (st.level + dt / 1.0).min(1.0) } else { (st.level - dt / 4.0).max(0.0) };
        st.level = lv;
        // bands: attack 30 ms, release 280 ms, then a 3-tap gaussian across neighbours
        let n = audio::BANDS;
        if st.bands.len() != n {
            st.bands = vec![0.0; n];
        }
        for (i, band) in st.bands.iter_mut().enumerate() {
            let target = if playing { *spec.bands.get(i).unwrap_or(&0.0) as f64 } else { 0.0 };
            *band = approach(*band, target, dt, 0.030, 0.280);
        }
        let b = st.bands.clone();
        for i in 0..n {
            let l = b[i.saturating_sub(1)];
            let r = b[(i + 1).min(n - 1)];
            st.bands[i] = 0.25 * l + 0.5 * b[i] + 0.25 * r;
        }
        // peak caps: jump to a new high, then fall slowly (classic peak hold)
        if st.peaks.len() != n {
            st.peaks = vec![0.0; n];
        }
        for i in 0..n {
            let b = st.bands[i];
            st.peaks[i] = if b > st.peaks[i] { b } else { (st.peaks[i] - dt * 0.45).max(b) };
        }
        let (tb, tm, tt) = if playing { (spec.bass as f64, spec.mid as f64, spec.treble as f64) } else { (0.0, 0.0, 0.0) };
        st.bass = approach(st.bass, tb, dt, 0.120, 0.900);
        st.mid = approach(st.mid, tm, dt, 0.300, 1.200);
        st.treble = approach(st.treble, tt, dt, 0.060, 0.400);
        if now - st.last_snap > SNAP_US {
            st.last_snap = now;
            let snap = st.bands.clone();
            st.hist.push_front(snap);
            let keep = st.cfg.as_ref().map(|c| c.lines).unwrap_or(7).saturating_sub(1);
            st.hist.truncate(keep);
        }
        st.rot += dt * (1.0 + 0.4 * st.mid) * if lv > 0.0 { 1.0 } else { 0.0 };
        st.aura_mix = (st.aura_mix + dt / 1.5).min(1.0);
        if st.aura_mix >= 1.0 {
            st.aura_prev = None;
        }
        st.color_mix = (st.color_mix + dt / 1.2).min(1.0);
        st.title_mix = (st.title_mix + dt / 1.2).min(1.0);
        let want = st.cfg.as_ref().is_some_and(|c| st.card.music_wanted(&crate::card::mode(&c.card, &st.card.choice)));
        let target = if want { 1.0 } else { 0.0 };
        st.card.music_mix = if target > st.card.music_mix { (st.card.music_mix + dt / 0.6).min(1.0) } else { (st.card.music_mix - dt / 0.6).max(0.0) };
        let e = st.color_mix * st.color_mix * (3.0 - 2.0 * st.color_mix);
        for c in 0..3 {
            st.color[c] = st.color_from[c] + (st.color_to[c] - st.color_from[c]) * e;
        }
        // a player that says "Playing" but is silent (muted tab, paused stream) does not keep the
        // frame clock running: the 1.2 s poll restarts the tick and sound brings it back
        let card_moving = st.card.music_mix != target;
        playing || lv > 0.0 || card_moving || self.imp().glass.borrow().animating(now)
    }

    /// Mirrored rounded bars (bass in the middle), a faint reflection under the baseline and
    /// small peak caps that fall slowly: `caps_in` their colour on the wallpaper; None: the bars', on a background.
    #[allow(clippy::too_many_arguments)]
    fn draw_bars(&self, snap: &gtk::Snapshot, st: &St, cfg: &Cfg, (color, caps_in): ([f64; 3], Option<[f64; 3]>), sx: f64, sy: f64, ease: f64) {
        let nb = st.bands.len().min(st.peaks.len());
        if nb < 4 {
            return;
        }
        // 26 chunky bars a side: each averages its share of the 48 bands (peaks: the highest)
        let n = 26usize;
        let span = |q: usize| (q * nb / n, ((q + 1) * nb / n).max(q * nb / n + 1));
        let vals: Vec<f64> = (0..n).map(|q| { let (a, b) = span(q); st.bands[a..b].iter().sum::<f64>() / (b - a) as f64 }).collect();
        let pks: Vec<f64> = (0..n).map(|q| { let (a, b) = span(q); st.peaks[a..b].iter().cloned().fold(0.0, f64::max) }).collect();
        let [r, g, b] = color;
        let col = |a: f64| gdk::RGBA::new(r as f32, g as f32, b as f32, (a * ease) as f32);
        let count = 2 * n;
        let (x0, x1) = ((cfg.cx - cfg.width / 2.0) * sx, (cfg.cx + cfg.width / 2.0) * sx);
        let pitch = (x1 - x0) / count as f64;
        let bw = (pitch * 0.62).max(2.0);
        let base = cfg.y * sy;
        let amp = cfg.amplitude * sy;
        let minh = 3.0 * sy;
        let band = |j: usize| if j < n { n - 1 - j } else { j - n };
        // taper the far ends a little so the row reads as one shape
        let taper = |j: usize| {
            let u = (j as f64 + 0.5) / count as f64;
            0.55 + 0.45 * (std::f64::consts::PI * u).sin()
        };
        let (mut bars, mut refl, mut caps) = (Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count));
        for j in 0..count {
            let k = band(j);
            let x = x0 + j as f64 * pitch + (pitch - bw) / 2.0;
            let hgt = (amp * vals[k] * taper(j)).max(minh);
            if cfg.middle {
                let r = graphene::Rect::new(x as f32, (base - amp / 2.0 - hgt / 2.0) as f32, bw as f32, hgt as f32);
                bars.push(gsk::RoundedRect::from_rect(r, (bw.min(hgt) / 2.0) as f32));
                continue;
            }
            let rr = |y: f64, h: f64| {
                gsk::RoundedRect::from_rect(graphene::Rect::new(x as f32, y as f32, bw as f32, h as f32), (bw.min(h) / 2.0) as f32)
            };
            bars.push(rr(base - hgt, hgt));
            let rh = hgt * 0.32;
            refl.push(rr(base + 4.0 * sy, rh.max(minh * 0.6)));
            let ph = amp * pks[k] * taper(j);
            if ph > minh * 2.0 {
                caps.push(rr(base - ph - 7.0 * sy, (2.5 * sy).max(2.0)));
            }
        }
        let top = base - amp;
        // a soft shadow under the bars keeps them readable on bright wallpapers
        // (on a background of their own they are seen without it)
        if caps_in.is_some() {
            snap.push_blur(10.0 * sy);
            pills(snap, &bars, &Paint::Plain(gdk::RGBA::new(0.0, 0.0, 0.0, (0.35 * ease) as f32)));
            snap.pop();
        }
        pills(snap, &bars, &Paint::Down(top, base, col(0.95), col(0.55)));
        pills(snap, &refl, &Paint::Down(base, base + amp * 0.32, col(0.22), col(0.0)));
        let [r, g, b] = caps_in.unwrap_or(color);
        pills(snap, &caps, &Paint::Plain(gdk::RGBA::new(r as f32, g as f32, b as f32, (0.75 * ease) as f32)));
    }

    fn draw(&self, snap: &gtk::Snapshot) {
        let mut st = self.imp().st.borrow_mut();
        let own = |i: &Option<Item>, st: &mut St| i.as_ref().map(|i| (i.clone(), look::of(i, st.card.theme.get_or_insert_with(crate::card::Theme::current), None)));
        if let Some(cfg) = st.cfg.clone().filter(|c| c.clock) {
            let (w, h) = self.canvas();
            let own = own(&cfg.clock_own, &mut st);
            let (mut size, mut down) = (cfg.clock_size, 0.0);
            if let Some((i, l)) = own.as_ref().filter(|o| o.1.back.is_some()) {
                self.draw_back(snap, 0, i, l, w, h);
                // (a little room at its edges, and the date with the digits in the middle)
                let dated = i.get("date") != "no";
                size *= if dated { 0.80 } else { 0.86 };
                down = if dated { 54.0 * h / 1440.0 * size } else { 0.0 };
            }
            let set = own.as_ref().map(|(i, l)| crate::glassclock::Set::of(i, l)).unwrap_or_default();
            let frame = crate::glassclock::Frame {
                w,
                h,
                s: h / 1440.0 * size,
                cx: cfg.clock_cx * w / 2560.0,
                cy: cfg.clock_y * h / 1440.0 + down,
                aside: 0.0,
                font: &cfg.clock_font,
                set: &set,
                color: own.as_ref().filter(|o| !o.0.get("color").is_empty()).map_or(st.color, |o| o.1.color),
                bass: st.bass,
                treble: st.treble,
                now: gtk::glib::monotonic_time(),
                moving: st.ticking && st.level > 0.01,
            };
            self.imp().glass.borrow_mut().draw(self.upcast_ref(), snap, &frame);
        }
        // ── the side card (card.rs): drawn while idle too
        let card_mode = st.cfg.as_ref().map(|c| crate::card::mode(&c.card, &st.card.choice)).unwrap_or_default();
        if let Some(cfg) = st.cfg.clone().filter(|_| !card_mode.is_empty()) {
            let (w, h) = self.canvas();
            let (sx, sy) = (w / 2560.0, h / 1440.0);
            let [cx, cy, cw, ch] = cfg.card_box;
            let (color, bands) = (st.color, st.bands.clone());
            crate::card::draw(
                snap,
                crate::card::Frame {
                    widget: self.upcast_ref(),
                    st: &mut st.card,
                    mode: &card_mode,
                    style: &cfg.card_style,
                    rect: [(cx - cw / 2.0) * sx, (cy - ch / 2.0) * sy, cw * sy, ch * sy],
                    s: sy,
                    color,
                    now: glib::monotonic_time(),
                    bands: &bands,
                },
            );
        }
        // ── the second card (card.rs draw2): drawn while idle too
        let kind2 = st.cfg.as_ref().map(|c| crate::card::mode2(&c.card2, &st.card.choice2)).unwrap_or_default();
        if let Some(cfg) = st.cfg.clone().filter(|_| !kind2.is_empty()) {
            let (w, h) = self.canvas();
            let (sx, sy) = (w / 2560.0, h / 1440.0);
            let [cx, cy, cw, ch] = cfg.card2_box;
            let style = if cfg.card2_style.is_empty() { cfg.card_style.clone() } else { cfg.card2_style.clone() };
            let color = cfg.card2_tint.unwrap_or(st.color);
            crate::card::draw2(
                snap,
                crate::card::Frame2 {
                    widget: self.upcast_ref(),
                    st: &mut st.card,
                    kind: &kind2,
                    style: &style,
                    rect: [(cx - cw / 2.0) * sx, (cy - ch / 2.0) * sy, cw * sy, ch * sy],
                    s: sy,
                    color,
                },
            );
        }
        if st.level <= 0.001 {
            return;
        }
        let (w, h) = self.canvas();
        let (sx, sy) = (w / 2560.0, h / 1440.0);
        let Some(cfg) = st.cfg.clone() else { return };
        let lv = st.level;
        let ease = lv * lv * (3.0 - 2.0 * lv);

        // ── aura
        let draw_aura = |tex: &gdk::Texture, alpha: f64| {
            snap.push_opacity(alpha);
            let sizes = [0.25, 0.5, 0.8, 1.25];
            let periods = [90.0, 140.0, 200.0, 260.0];
            for k in (0..4).rev() {
                let s = sizes[k] * w * (1.0 + 0.02 * st.bass);
                let dir = if k % 2 == 0 { 1.0 } else { -1.0 };
                let a = st.rot / periods[k] * std::f64::consts::TAU;
                let (cx, cy) = if k < 2 {
                    // the two small ones drift on slow circles
                    (w * 0.5 + (a * 0.6).cos() * w * 0.20 * dir, h * 0.86 + (a * 0.6).sin() * h * 0.06)
                } else {
                    (w * 0.5, h * 0.98)
                };
                snap.save();
                snap.translate(&graphene::Point::new(cx as f32, cy as f32));
                snap.rotate((a.to_degrees() * dir) as f32);
                snap.append_scaled_texture(
                    tex,
                    gsk::ScalingFilter::Linear,
                    &graphene::Rect::new((-s / 2.0) as f32, (-s / 2.0) as f32, s as f32, s as f32),
                );
                snap.restore();
            }
            snap.pop();
        };
        if cfg.aura && st.aura.is_some() {
            let full = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
            // the mask is transparent above 45 % of the height: clip there, so the offscreen
            // passes of the mask cover only the lower part of the screen (same pixels)
            let top = (h * 0.45).floor() as f32;
            snap.push_clip(&graphene::Rect::new(0.0, top, w as f32, h as f32 - top));
            snap.push_mask(gsk::MaskMode::Alpha);
            let stops = [
                gsk::ColorStop::new(0.0, gdk::RGBA::new(1.0, 1.0, 1.0, 0.0)),
                gsk::ColorStop::new(1.0, gdk::RGBA::new(1.0, 1.0, 1.0, 1.0)),
            ];
            snap.append_linear_gradient(
                &full,
                &graphene::Point::new(0.0, (h * 0.45) as f32),
                &graphene::Point::new(0.0, (h * 0.82) as f32),
                &stops,
            );
            snap.pop();
            let base = ease * (0.30 + 0.05 * st.bass);
            if let Some(p) = st.aura_prev.as_ref() {
                draw_aura(p, base * (1.0 - st.aura_mix));
            }
            if let Some(t) = st.aura.as_ref() {
                draw_aura(t, base * st.aura_mix);
            }
            snap.pop();
            snap.pop();
        }

        // ── track title (serif italic) and artist (spaced capitals), above the silk
        let text = |s: &str, font: &str, spacing: i32, y: f64, alpha: f64| {
            if s.is_empty() || alpha <= 0.002 {
                return;
            }
            let key = format!("{font}|{spacing}|{s}");
            let mut cache = self.imp().layouts.borrow_mut();
            if !cache.contains_key(&key) {
                if cache.len() > 8 {
                    cache.clear();
                }
                let lay = self.create_pango_layout(Some(s));
                let fd = gtk::pango::FontDescription::from_string(font);
                lay.set_font_description(Some(&fd));
                let attrs = gtk::pango::AttrList::new();
                attrs.insert(gtk::pango::AttrInt::new_letter_spacing(spacing * gtk::pango::SCALE));
                lay.set_attributes(Some(&attrs));
                lay.set_width((1600.0 * sx) as i32 * gtk::pango::SCALE);
                lay.set_ellipsize(gtk::pango::EllipsizeMode::End);
                lay.set_alignment(gtk::pango::Alignment::Center);
                cache.insert(key.clone(), lay);
            }
            let lay = cache[&key].clone();
            drop(cache);
            let (_, lr) = lay.pixel_extents();
            snap.save();
            snap.translate(&graphene::Point::new((w / 2.0 - 800.0 * sx) as f32, (y - lr.height() as f64 / 2.0) as f32));
            snap.append_layout(&lay, &gdk::RGBA::new(0.965, 0.945, 0.92, alpha as f32));
            snap.restore();
        };
        let fs = |px: f64| (px * sy).round().max(8.0);
        let tm = st.title_mix * st.title_mix * (3.0 - 2.0 * st.title_mix);
        // (a music side card shows the track itself)
        let title_pairs = if cfg.title && card_mode != "music" { vec![(&st.title_prev, 1.0 - tm), (&st.title, tm)] } else { vec![] };
        for ((ti, ar), a) in title_pairs {
            text(ti, &format!("Noto Serif Display Light Italic {}px", fs(40.0)), 0, 1012.0 * sy, 0.92 * a * ease);
            text(&ar.to_uppercase(), &format!("Inter Display Medium {}px", fs(15.0)), (5.0 * sy).round() as i32, 1066.0 * sy, 0.62 * a * ease);
        }

        let (mut color, mut caps) = (st.color, Some([1.0; 3]));
        if let Some(i) = &cfg.wave_own {
            let l = look::of(i, st.card.theme.as_ref().unwrap_or(&crate::card::Theme::current()), None);
            // (it comes and goes with the sound: an empty card would lie there all day)
            if l.back.is_some() {
                snap.push_opacity(ease);
                self.draw_back(snap, 1, i, &l, w, h);
                snap.pop();
            }
            if !i.get("color").is_empty() {
                color = l.color;
            } else if l.back.is_some() {
                // (the colour of the song, as light or dark as it takes to be seen there)
                color = l.th.tone(color);
            }
            if l.back.is_some() {
                caps = None;
            }
        }
        if cfg.bars {
            self.draw_bars(snap, &st, &cfg, (color, caps), sx, sy, ease);
            return;
        }
        self.draw_silk(snap, &st, &cfg, color, sx, sy, ease);
    }

    /// The background of the clock (0) or the waves (1). They are drawn sixty times a second, and it
    /// stands still: painted once, with its shadow, and shown as a picture from then on.
    fn draw_back(&self, snap: &gtk::Snapshot, which: usize, i: &Item, l: &Look, w: f64, h: f64) {
        let Some(b) = &l.back else { return };
        let (sx, sy) = (w / 2560.0, h / 1440.0);
        let s = sx.min(sy);
        let r = [(i.cx - i.w / 2.0) * sx, (i.cy - i.h / 2.0) * sy, i.w * sx, i.h * sy];
        let glass = self.imp().glass.borrow();
        let key = format!("{r:?}|{b:?}|{w}x{h}|{:p}", glass.wall.as_ref().map_or(std::ptr::null(), |t| t.as_ptr() as *const ()));
        let mut kept = self.imp().backs.borrow_mut();
        if kept[which].as_ref().is_none_or(|k| k.0 != key) {
            let k = self.native().and_then(|n| n.surface()).map_or(1.0, |s| s.scale()).max(1.0);
            let m = 60.0 * s;
            let rect = graphene::Rect::new((r[0] - m) as f32, (r[1] - m) as f32, (r[2] + 2.0 * m) as f32, (r[3] + 2.0 * m) as f32);
            let one = gtk::Snapshot::new();
            one.scale(k as f32, k as f32);
            one.translate(&graphene::Point::new(-rect.x(), -rect.y()));
            b.draw(&one, glass.wall.as_ref(), [0.0, 0.0, w, h], r, (24.0 * s).min(r[3] * 0.35), s);
            let vp = graphene::Rect::new(0.0, 0.0, (rect.width() as f64 * k).ceil() as f32, (rect.height() as f64 * k).ceil() as f32);
            kept[which] = one.to_node().zip(self.native().and_then(|n| n.renderer())).map(|(n, r)| (key, r.render_texture(&n, Some(&vp)), rect));
        }
        if let Some((_, t, rect)) = &kept[which] {
            snap.append_texture(t, rect);
        }
    }

    /// The ridgelines. A path given to GSK is painted by the processor and sent to the graphics card
    /// again for every frame, one by one (GTK 4.24: 15 % of a core for as long as music plays). So
    /// they are painted here, as one mask without a colour: the older lines, which stand still, once
    /// for each snapshot; the newest with its tint for each frame.
    #[allow(clippy::too_many_arguments)]
    fn draw_silk(&self, snap: &gtk::Snapshot, st: &St, cfg: &Cfg, color: [f64; 3], sx: f64, sy: f64, ease: f64) {
        if st.bands.len() < 4 || cfg.lines == 0 {
            return;
        }
        let k = self.native().and_then(|n| n.surface()).map_or(1.0, |s| s.scale()).max(1.0);
        let silk = Silk { x0: (cfg.cx - cfg.width / 2.0) * sx, x1: (cfg.cx + cfg.width / 2.0) * sx, base: cfg.y * sy, disp: cfg.amplitude * sy, sy, k, oy: layouts::fit(self.width() as f64, self.height() as f64).oy };
        let mut old = self.imp().silk.borrow_mut();
        let key = (st.last_snap, [silk.x0, silk.x1, silk.base, silk.disp, silk.k, silk.oy]);
        if old.as_ref().is_none_or(|o| o.0 != key) {
            let lines: Vec<(usize, &[f64], f64)> = st.hist.iter().enumerate().map(|(i, b)| (i + 1, b.as_slice(), (0.72 - 0.09 * (i + 1) as f64).max(0.0))).rev().collect();
            *old = Some((key, silk.mask(&lines, false)));
        }
        // (the tint has no edge of its own, the line lies on it: a quarter of the pixels is enough)
        let tint = Silk { k: silk.k / 4.0, ..silk }.mask(&[(0, &st.bands, 0.10)], true);
        let new = silk.mask(&[(0, &st.bands, (0.68 + 0.08 * st.treble).clamp(0.0, 1.0))], false);
        let [r, g, b] = color.map(|c| c as f32);
        // the mask's alpha, faded, in the colour of the song
        let m = graphene::Matrix::from_float([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, ease as f32]);
        for (rect, tex) in [old.as_ref().and_then(|o| o.1.as_ref()), tint.as_ref(), new.as_ref()].into_iter().flatten() {
            snap.push_color_matrix(&m, &graphene::Vec4::new(r, g, b, 0.0));
            snap.append_texture(tex, rect);
            snap.pop();
        }
    }
}

/// How the [`pills`] are painted.
pub enum Paint {
    Plain(gdk::RGBA),
    /// from one height to another
    Down(f64, f64, gdk::RGBA, gdk::RGBA),
    /// from the left to the right
    Across(f64, f64, gdk::RGBA, gdk::RGBA),
}

/// Bars with round ends, each a clip of its own: the graphics card draws those by itself. (All of them
/// as one path are painted by the processor anew for every frame.)
pub fn pills(snap: &gtk::Snapshot, l: &[gsk::RoundedRect], paint: &Paint) {
    let p = |x: f64, y: f64| graphene::Point::new(x as f32, y as f32);
    for r in l {
        snap.push_rounded_clip(r);
        match paint {
            Paint::Plain(c) => snap.append_color(c, r.bounds()),
            Paint::Down(a, b, from, to) => snap.append_linear_gradient(r.bounds(), &p(0.0, *a), &p(0.0, *b), &[gsk::ColorStop::new(0.0, *from), gsk::ColorStop::new(1.0, *to)]),
            Paint::Across(a, b, from, to) => snap.append_linear_gradient(r.bounds(), &p(*a, 0.0), &p(*b, 0.0), &[gsk::ColorStop::new(0.0, *from), gsk::ColorStop::new(1.0, *to)]),
        }
        snap.pop();
    }
}

type SilkKey = (i64, [f64; 6]);
/// The older ridgelines as painted last, and where they lie.
type SilkKept = Option<(SilkKey, Option<(graphene::Rect, gdk::Texture)>)>;

/// Where the ridgelines lie (px of the widget), and how many pixels of the screen one of them is.
#[derive(Clone, Copy)]
struct Silk {
    x0: f64,
    x1: f64,
    base: f64,
    disp: f64,
    sy: f64,
    k: f64,
    /// the widget's picture begins this far down
    oy: f64,
}

impl Silk {
    /// The points of line `i` (0 = the newest), mirrored: highs … bass … highs.
    fn points(&self, i: usize, bands: &[f64]) -> Vec<(f64, f64)> {
        let n = bands.len();
        let m = 2 * n - 1;
        let cx = (self.x0 + self.x1) / 2.0;
        let half = (self.x1 - self.x0) / 2.0 * (1.0 - 0.03 * i as f64);
        let y0 = self.base - i as f64 * 18.0 * self.sy;
        (0..m)
            .map(|j| {
                let u = j as f64 / (m - 1) as f64;
                let taper = (std::f64::consts::PI * u).sin().max(0.0).powf(1.5);
                (cx - half + u * 2.0 * half, y0 - self.disp * bands[(n - 1).abs_diff(j)] * taper)
            })
            .collect()
    }

    /// The lines (number, bands, strength) as one mask and where it belongs. `under`: not the lines but
    /// what lies under them, fading out towards the baseline.
    fn mask(&self, lines: &[(usize, &[f64], f64)], under: bool) -> Option<(graphene::Rect, gdk::Texture)> {
        let pts: Vec<Vec<(f64, f64)>> = lines.iter().map(|(i, b, _)| self.points(*i, b)).collect();
        let ys = || pts.iter().flatten().map(|p| p.1);
        let line = (1.5 * self.sy).max(1.2);
        // whole pixels of the screen, with room for the thickness and a curve that swings over
        let (pad, k) = (line + 4.0 + self.disp * 0.04, self.k);
        let low = if under { self.base } else { ys().fold(f64::MIN, f64::max) };
        let (left, top) = (((self.x0 - pad) * k).floor(), ((ys().fold(f64::MAX, f64::min) - pad + self.oy) * k).floor());
        let (w, h) = (((self.x1 + pad) * k).ceil() - left, ((low + pad + self.oy) * k).ceil() - top);
        if pts.is_empty() || !(1.0..16_384.0).contains(&w) || !(1.0..16_384.0).contains(&h) {
            return None;
        }
        let tex = crate::slant::mask_texture(w as i32, h as i32, |c| {
            c.scale(k, k);
            c.translate(-left / k, self.oy - top / k);
            c.set_line_width(line);
            c.set_line_join(gtk::cairo::LineJoin::Round);
            c.set_line_cap(gtk::cairo::LineCap::Round);
            for (p, (_, _, a)) in pts.iter().zip(lines) {
                let curve = || {
                    c.move_to(p[0].0, p[0].1);
                    for i in 0..p.len() - 1 {
                        let (p0, p1, p2, p3) = (p[i.saturating_sub(1)], p[i], p[i + 1], p[(i + 2).min(p.len() - 1)]);
                        c.curve_to(p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0, p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0, p2.0, p2.1);
                    }
                };
                curve();
                if under {
                    c.line_to(p[p.len() - 1].0, self.base);
                    c.line_to(p[0].0, self.base);
                    c.close_path();
                    let g = gtk::cairo::LinearGradient::new(0.0, p.iter().map(|p| p.1).fold(f64::MAX, f64::min), 0.0, self.base);
                    g.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, *a);
                    g.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, 0.0);
                    let _ = c.set_source(&g);
                    let _ = c.fill();
                } else {
                    c.set_source_rgba(1.0, 1.0, 1.0, *a);
                    let _ = c.stroke();
                }
            }
        })?;
        Some((graphene::Rect::new((left / k) as f32, (top / k - self.oy) as f32, (w / k) as f32, (h / k) as f32), tex))
    }
}

// ───────────────────────────── surface + following the current layout

/// One surface per screen whose layout has a visual, by connector. They share the sound capture,
/// the players' answers and the system samples.
type Wins = std::collections::BTreeMap<String, (gtk::Window, Visual)>;
thread_local!(static WINS: RefCell<Wins> = const { RefCell::new(Wins::new()) });
// The picker is open: it covers the visual on its own screen, and on the others a visual at 60
// frames a second would take its time from the picker (they share the drawing thread).
thread_local!(static PAUSED: Cell<bool> = const { Cell::new(false) });
// A wallpaper transition is playing somewhere (`hold`).
thread_local!(static HELD: Cell<bool> = const { Cell::new(false) });
thread_local!(static POLL: Cell<bool> = const { Cell::new(false) });
thread_local!(static POLLS: Cell<u32> = const { Cell::new(0) });

/// Blurred copy of the current wallpaper for the glass clock (only when it changed).
fn refresh_wall(view: &Visual) {
    // (also without the clock: it is the colour source when the player has no local art)
    let v = view.downgrade();
    let on = WINS.with(|w| w.borrow().iter().find(|(_, (_, x))| x == view).map(|(c, _)| c.clone()));
    glib::spawn_future_local(async move {
        let here = move || on.and_then(|c| noctalia::wallpapers(&crate::screens::list()).remove(&c)).or_else(noctalia::current_wallpaper);
        let Ok(Some(path)) = gio::spawn_blocking(here).await else { return };
        let Some(view) = v.upgrade() else { return };
        if view.imp().glass.borrow().wall_key == path {
            return;
        }
        let p2 = PathBuf::from(&path);
        let Ok(Some((px, bw, bh))) = gio::spawn_blocking(move || crate::stage::blurred(&p2)).await else { return };
        let tex: gdk::Texture = gdk::MemoryTexture::new(bw as i32, bh as i32, gdk::MemoryFormat::R8g8b8, &glib::Bytes::from_owned(px), (bw * 3) as usize).upcast();
        let mut g = view.imp().glass.borrow_mut();
        g.wall = Some(tex);
        g.wall_key = path;
        drop(g);
        view.ask_draw();
        crate::pace::give_back();
    });
}

fn views() -> Vec<Visual> {
    WINS.with(|w| w.borrow().values().map(|(_, v)| v.clone()).collect())
}

/// Hold the visuals still (the picker is open) or let them go on.
pub fn pause(on: bool) {
    if PAUSED.with(|p| p.replace(on)) == on || on {
        return;
    }
    for v in views() {
        // (a frame asked for before the pause says nothing about being covered)
        v.imp().asked.set(0);
        v.ask_draw();
        v.ensure_ticking(); // stops by itself when nothing moves
    }
}

/// A wallpaper transition plays on the screens `on`: their visuals lie under it and stand still,
/// the ones on other screens go at half the rate. None: it is over.
pub fn hold(on: Option<&[String]>) {
    HELD.with(|h| h.set(on.is_some()));
    let all: Vec<(String, Visual)> = WINS.with(|w| w.borrow().iter().map(|(c, (_, v))| (c.clone(), v.clone())).collect());
    for (c, v) in all {
        let held = on.is_some_and(|l| l.contains(&c));
        if v.imp().held.replace(held) && !held {
            v.imp().asked.set(0);
            v.ask_draw();
            v.ensure_ticking();
        }
    }
}

/// The screens with an animated layout.
pub fn on_screens() -> Vec<String> {
    WINS.with(|w| w.borrow().keys().cloned().collect())
}

pub fn css_once() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let p = gtk::CssProvider::new();
    p.load_from_string("window.andalus-visual { background: none; }");
    if let Some(d) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

fn show(app: &gtk::Application, on: &str, cfg: Cfg) {
    if let Some(v) = WINS.with(|w| w.borrow().get(on).map(|(_, v)| v.clone())) {
        // (nothing to redraw when only the screens or another screen's layout changed)
        let same = v.imp().st.borrow().cfg.as_ref() == Some(&cfg);
        refresh_wall(&v);
        if !same {
            v.imp().st.borrow_mut().cfg = Some(cfg);
            v.ask_draw();
        }
        return;
    }
    let Some(mon) = crate::screens::monitor(on) else { return };
    css_once();
    let view: Visual = glib::Object::new();
    // the desktop's text is English and left to right, also when Andalus is in Arabic
    view.set_direction(gtk::TextDirection::Ltr);
    {
        let c = rgb(app::accent_from_theme());
        let mut st = view.imp().st.borrow_mut();
        (st.color, st.color_from, st.color_to, st.color_mix) = (c, c, c, 1.0);
        st.cfg = Some(cfg);
    }
    let win = gtk::Window::new();
    win.set_application(Some(app));
    win.add_css_class("andalus-visual");
    win.init_layer_shell();
    win.set_monitor(Some(&mon));
    win.set_layer(Layer::Bottom);
    win.set_namespace(Some("andalus-music"));
    for e in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        win.set_anchor(e, true);
    }
    win.set_exclusive_zone(-1);
    win.set_keyboard_mode(KeyboardMode::None);
    win.set_can_target(false);
    win.set_child(Some(&view));
    win.connect_realize(|w| {
        if let Some(s) = w.surface() {
            s.set_input_region(&gtk::cairo::Region::create());
        }
    });
    // its screen was unplugged: the compositor closes the surface
    {
        let on = on.to_string();
        win.connect_destroy(move |x| {
            let gone = WINS.with(|w| {
                let mut w = w.borrow_mut();
                if w.get(&on).is_some_and(|(y, _)| y == x) { w.remove(&on) } else { None }
            });
            if let Some((_, v)) = gone {
                v.imp().audio.replace(None);
            }
        });
    }
    win.present();
    WINS.with(|w| w.borrow_mut().insert(on.to_string(), (win, view.clone())));
    refresh_wall(&view);
    // the clock: a new minute starts its change animation (nothing is redrawn in between); a
    // layout without the clock has no timer (a change of `clock` makes a new window)
    if view.imp().st.borrow().cfg.as_ref().is_some_and(|c| c.clock) {
        let v = view.downgrade();
        glib::timeout_add_local_once(Duration::from_millis(1000), move || clock_timer(v));
    }
    // the first system sample of a new surface; then with the others every 2 s
    {
        let v = view.downgrade();
        glib::timeout_add_local_once(Duration::from_millis(2000), move || {
            if let Some(v) = v.upgrade() {
                sample_cards(&[v]);
            }
        });
    }
    // what is playing: checked every 1.2 s; the players are asked (off the UI thread) only after
    // one of them signalled a change, else every 10 s (see `unchanged_players`)
    if !POLL.with(|p| p.replace(true)) {
        // the side cards: a system sample every 2 s (only while a layout has a card)
        glib::timeout_add_local(Duration::from_millis(2000), || {
            if !POLL.with(|p| p.get()) {
                return glib::ControlFlow::Break;
            }
            let mut seen = vec![];
            for view in views().into_iter().filter(|v| v.card_shown()) {
                if !view.covered() {
                    seen.push(view);
                } else if !view.imp().starved.replace(true) && std::env::var_os("ANDALUS_DEBUG").is_some() {
                    eprintln!("andalus-desktop: visual covered by windows: samples paused");
                }
            }
            sample_cards(&seen);
            glib::ControlFlow::Continue
        });
        let watch = watch_players();
        let watch = RefCell::new(Some(watch));
        glib::timeout_add_local(Duration::from_millis(1200), move || {
            let views = views();
            if views.is_empty() {
                POLL.with(|p| p.set(false));
                if let Some(w) = watch.borrow_mut().take() {
                    unwatch_players(w);
                }
                return glib::ControlFlow::Break;
            }
            let (hidden, seen): (Vec<Visual>, Vec<Visual>) = views.into_iter().partition(|v| v.covered());
            for view in hidden {
                // nothing of it can be seen: no player questions, no audio capture
                view.imp().starved.set(true);
                view.imp().audio.replace(None);
            }
            if !seen.is_empty() {
                poll_players(seen);
            }
            glib::ControlFlow::Continue
        });
    }
}

thread_local! {
    /// the players' last answer (monotonic µs) and whether one signalled a change since
    static LAST_NP: RefCell<Option<(i64, Option<mpris::NowPlaying>)>> = const { RefCell::new(None) };
    static PLAYERS_CHANGED: Cell<bool> = const { Cell::new(true) };
}

/// Ask the players again at least this often (players that do not signal everything).
const PLAYERS_RECHECK_US: i64 = 10_000_000;

/// The last answer, carried forward, while no player signalled a change: the same as asking them
/// (a playing track's position advances with the clock, as the card already assumes). None = ask.
fn unchanged_players() -> Option<Option<mpris::NowPlaying>> {
    if PLAYERS_CHANGED.with(|c| c.replace(false)) {
        return None;
    }
    let (at, np) = LAST_NP.with(|l| l.borrow().clone())?;
    let now = glib::monotonic_time();
    if now - at >= PLAYERS_RECHECK_US {
        return None;
    }
    Some(np.map(|mut n| {
        if n.playing && n.position_us > 0 {
            n.position_us += now - at;
            if n.length_us > 0 {
                n.position_us = n.position_us.min(n.length_us);
            }
        }
        n
    }))
}

/// Session-bus subscriptions that mark the players' state as changed: a player appearing or going
/// (NameOwnerChanged), its status, track or rate changing (PropertiesChanged), a seek (Seeked).
fn watch_players() -> Option<(gio::DBusConnection, Vec<gio::SignalSubscriptionId>)> {
    PLAYERS_CHANGED.with(|c| c.set(true));
    let bus = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()?;
    let mark = |_: &gio::DBusConnection, _: &str, _: &str, _: &str, _: &str, _: &glib::Variant| PLAYERS_CHANGED.with(|c| c.set(true));
    #[allow(deprecated)]
    let ids = vec![
        bus.signal_subscribe(
            Some("org.freedesktop.DBus"),
            Some("org.freedesktop.DBus"),
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
            Some("org.mpris.MediaPlayer2"),
            gio::DBusSignalFlags::MATCH_ARG0_NAMESPACE,
            mark,
        ),
        bus.signal_subscribe(
            None,
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged"),
            Some("/org/mpris/MediaPlayer2"),
            Some("org.mpris.MediaPlayer2.Player"),
            gio::DBusSignalFlags::NONE,
            mark,
        ),
        bus.signal_subscribe(None, Some("org.mpris.MediaPlayer2.Player"), Some("Seeked"), Some("/org/mpris/MediaPlayer2"), None, gio::DBusSignalFlags::NONE, mark),
    ];
    Some((bus, ids))
}

fn unwatch_players(w: Option<(gio::DBusConnection, Vec<gio::SignalSubscriptionId>)>) {
    if let Some((bus, ids)) = w {
        for id in ids {
            #[allow(deprecated)]
            bus.signal_unsubscribe(id);
        }
    }
    LAST_NP.with(|l| l.borrow_mut().take());
}

/// What is playing (asked only after a change, see `unchanged_players`) and, every ~6 s, the
/// wallpaper behind the glass clock. One answer for all the surfaces.
fn poll_players(views: Vec<Visual>) {
    // the wallpaper behind the glass clock: re-read every ~6 s
    if POLLS.with(|c| { let n = c.get() + 1; c.set(n); n % 5 == 0 }) {
        for view in &views {
            refresh_wall(view);
            // the theme follows the wallpaper: the card's colours too
            view.imp().st.borrow_mut().card.theme = None;
        }
    }
    glib::spawn_future_local(async move {
        let np = if demo() {
            Some(demo_track())
        } else if let Some(np) = unchanged_players() {
            np
        } else {
            let np = gio::spawn_blocking(mpris::now_playing).await.ok().flatten();
            LAST_NP.with(|l| *l.borrow_mut() = Some((glib::monotonic_time(), np.clone())));
            np
        };
        // ANDALUS_VISUAL_STILL: never react (overlay captures for the layout cards)
        let np = np.filter(|_| std::env::var_os("ANDALUS_VISUAL_STILL").is_none());
        for view in views {
            match np.as_ref() {
                Some(np) if np.playing => {
                    view.set_track(np);
                    view.set_active(true);
                }
                _ => view.set_active(false),
            }
            view.feed_card(np.clone());
        }
    });
}

/// The clock's timer: wakes just after each new minute, and every 5 s at most (a clock change or
/// a wake from sleep shows within 5 s; it woke every second before).
fn clock_timer(v: glib::WeakRef<Visual>) {
    let Some(view) = v.upgrade() else { return };
    if view.imp().glass.borrow_mut().tick_time(glib::monotonic_time()) {
        view.ensure_ticking();
    }
    let ms = if demo() {
        1000 // the demo's "minute" is 4 s
    } else {
        let into = glib::DateTime::now_local().map(|d| d.second() as u64 * 1000 + d.microsecond() as u64 / 1000).unwrap_or(0);
        (60_000 - into.min(59_999) + 20).min(5000)
    };
    glib::timeout_add_local_once(Duration::from_millis(ms), move || clock_timer(v));
}

/// The settings' side and second card choices, read again only when settings.json changed.
fn card_choices() -> (String, String) {
    /// settings.json's modification time, size and inode
    type Key = Option<(std::time::SystemTime, u64, u64)>;
    thread_local! {
        static LAST: RefCell<Option<(Key, String, String)>> = const { RefCell::new(None) };
    }
    use std::os::unix::fs::MetadataExt;
    let key = std::fs::metadata(crate::paths::settings_file()).ok().and_then(|m| Some((m.modified().ok()?, m.len(), m.ino())));
    LAST.with(|l| {
        let mut l = l.borrow_mut();
        if let Some((_, a, b)) = l.as_ref().filter(|(k, _, _)| key.is_some() && *k == key) {
            return (a.clone(), b.clone());
        }
        let set = crate::settings::load();
        *l = Some((key, set.side_card.clone(), set.second_card.clone()));
        (set.side_card, set.second_card)
    })
}

/// A system sample (and the second cards') for the cards, off the UI thread: taken once, however
/// many screens show it.
fn sample_cards(views: &[Visual]) {
    if views.is_empty() {
        return;
    }
    let gpu = views.iter().any(|v| v.system_seen());
    let to: Vec<(glib::WeakRef<Visual>, String)> = views.iter().map(|v| (v.downgrade(), v.card2_kind())).collect();
    let mut kinds: Vec<String> = to.iter().map(|t| t.1.clone()).collect();
    kinds.sort();
    kinds.dedup();
    glib::spawn_future_local(async move {
        let sampled = gio::spawn_blocking(move || (sample_stats(gpu), kinds.into_iter().map(|k| (sample_extra(&k), k)).collect::<Vec<_>>())).await;
        let Ok((stats, extras)) = sampled else { return };
        for (view, kind) in to {
            let Some(view) = view.upgrade() else { continue };
            {
                let mut st = view.imp().st.borrow_mut();
                st.card.stats = stats.clone();
                match extras.iter().find(|(_, k)| *k == kind).map(|e| &e.0) {
                    Some(Extra::Sound(o)) => st.card.sound = o.clone(),
                    Some(Extra::Storage(d, n)) => (st.card.disks, st.card.net) = (d.clone(), n.clone()),
                    _ => {}
                }
            }
            view.ask_draw();
        }
    });
}

/// What the surface of a screen shows right now, for a picture of it (editmode.rs).
pub fn sight(snap: &gtk::Snapshot, on: &str, (w, h): (f64, f64)) {
    if let Some(v) = WINS.with(|x| x.borrow().get(on).map(|(_, v)| v.clone())) {
        gtk::WidgetPaintable::new(Some(&v)).current_image().snapshot(snap, w, h);
    }
}

fn hide(on: &str) {
    let gone = WINS.with(|w| w.borrow_mut().remove(on));
    if let Some((w, v)) = gone {
        v.imp().audio.replace(None);
        w.destroy();
        if WINS.with(|w| w.borrow().is_empty()) {
            crate::sound::stop();
        }
    }
}

// The main screen's layout when `sync` last ran.
thread_local!(static SYNCED: RefCell<Option<String>> = const { RefCell::new(None) });

/// Show on each screen what its layout asks for, and only that: switching from Resonance to any
/// other layout removes its clock, aura and lines (the window goes; a layout with lines of its own
/// gets a fresh configuration). Idempotent; also run when screens come, go or change.
pub fn sync(app: &gtk::Application) {
    let id = layouts::current();
    let doc = layouts::load().ok();
    let l = crate::screens::list();
    let st = crate::screens::load();
    let cfg_of = |id: &str, on: &str| doc.as_ref().and_then(|d| d.find(id)).and_then(|l| crate::page::visual(l, on)).and_then(|v| Cfg::from_toml(&v));
    // a screen named in layouts.toml is the only one with a layout, whatever is connected
    let pinned = doc.as_ref().and_then(|d| d.output.clone()).filter(|o| l.iter().any(|s| s.connector == *o));
    let want: Vec<(String, Option<Cfg>)> = l
        .iter()
        .map(|s| {
            let here = pinned.as_ref().is_none_or(|o| *o == s.connector) || st.layout.own(s).is_some();
            (s.connector.clone(), here.then(|| cfg_of(&layouts::shown_on(&st, s, &id), &s.connector)).flatten())
        })
        .collect();
    // the widgets we draw ourselves (desk.rs)
    let own = l
        .iter()
        .filter(|s| pinned.as_ref().is_none_or(|o| *o == s.connector) || st.layout.own(s).is_some())
        .filter_map(|s| {
            let on = layouts::shown_on(&st, s, &id);
            let items = crate::desk::ours(doc.as_ref()?.find(&on)?, &s.connector);
            Some((s.connector.clone(), on, items))
        })
        .collect();
    crate::desk::sync(app, own);
    if std::env::var_os("ANDALUS_DEBUG").is_some() {
        for (c, w) in &want {
            eprintln!("andalus-desktop: visual on {c} for layout {id:?}: {:?}", w.as_ref().map(|c| (c.clock, c.aura, c.bars)));
        }
    }
    SYNCED.with(|s| *s.borrow_mut() = Some(id));
    let there: Vec<String> = WINS.with(|w| w.borrow().keys().cloned().collect());
    for c in there.iter().filter(|c| !want.iter().any(|(w, _)| w == *c)) {
        hide(c);
    }
    for (on, cfg) in want {
        match cfg {
            Some(cfg) => {
                // another visual's leftovers (the glass clock's last frame, the aura) must not stay
                let replace = WINS
                    .with(|w| w.borrow().get(&on).map(|(_, v)| v.imp().st.borrow().cfg.clone()))
                    .flatten()
                    .is_some_and(|old| old.clock != cfg.clock || old.aura != cfg.aura || old.bars != cfg.bars);
                if replace {
                    hide(&on);
                }
                show(app, &on, cfg)
            }
            None => hide(&on),
        }
    }
}

/// Is the visual on screen what the current layout asks for? (for tests and the safety check)
fn in_sync() -> bool {
    let id = layouts::current();
    SYNCED.with(|s| s.borrow().as_ref() == Some(&id))
}

/// Follow the current layout (resident instance only).
pub fn watch(app: &gtk::Application) {
    sync(app);
    // the folder must exist for the file monitor to see the first layout switch of a new user
    if let Some(d) = paths::layout_state().parent() {
        let _ = std::fs::create_dir_all(d);
    }
    // the folder is watched, not only the file: a replaced file (renamed over it) or one made
    // later is seen too, so no periodic check is needed (it woke the process every 4 s)
    let state = paths::layout_state();
    let name = state.file_name().map(|n| n.to_os_string());
    let mon = state.parent().and_then(|d| gio::File::for_path(d).monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, None::<&gio::Cancellable>).ok());
    let Some(mon) = mon else {
        // no file monitoring at all: check now and then instead
        let a = app.clone();
        glib::timeout_add_seconds_local(4, move || {
            if !in_sync() {
                sync(&a);
            }
            glib::ControlFlow::Continue
        });
        return;
    };
    let a = app.clone();
    mon.connect_changed(move |_, f, other, ev| {
        let ours = |f: Option<&gio::File>| f.and_then(|f| f.basename()).is_some_and(|b| Some(b.into_os_string()) == name);
        if !(ours(Some(f)) || ours(other)) {
            return;
        }
        match ev {
            gio::FileMonitorEvent::ChangesDoneHint | gio::FileMonitorEvent::Created | gio::FileMonitorEvent::MovedIn | gio::FileMonitorEvent::Renamed => sync(&a),
            // written in place: once it is complete (ChangesDoneHint); a deletion or a partial
            // write only when the id really differs
            _ if !in_sync() => sync(&a),
            _ => {}
        }
    });
    std::mem::forget(mon);
}

/// `render-visual`: a layout's visual surface in a plain window, with the demo signal, drawn
/// into a transparent PNG (for the layout cards' overlays and screenshots; run it in a headless
/// compositor). `what`: "music" (a music track plays), "video" (a video plays: the side card
/// shows the system) or "idle" (nothing plays).
pub fn render(id: &str, w: i32, h: i32, wall: PathBuf, out: PathBuf, what: &str) -> Result<(), String> {
    std::env::set_var("ANDALUS_VISUAL_DEMO", if what == "video" { "video" } else { "1" });
    let cfg = layouts::load()
        .map_err(|e| e.to_string())?
        .layouts
        .into_iter()
        .find(|l| l.id == id)
        .ok_or_else(|| format!("no layout '{id}'"))?;
    // (a preset says it itself; on one's own page it comes from the widgets)
    let cfg = cfg
        .raw
        .get("visual")
        .cloned()
        .or_else(|| crate::page::visual(&cfg, ""))
        .as_ref()
        .and_then(Cfg::from_toml)
        .ok_or_else(|| format!("layout '{id}' has no visual"))?;
    let app = gtk::Application::builder()
        .application_id("org.andalus.Desktop.RenderVisual")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let result: std::rc::Rc<RefCell<Result<(), String>>> = std::rc::Rc::new(RefCell::new(Err("not rendered".into())));
    let r2 = result.clone();
    let what = what.to_string();
    app.connect_activate(move |app| {
        let view: Visual = glib::Object::new();
        view.set_direction(gtk::TextDirection::Ltr);
        {
            let c = rgb(app::accent_from_theme());
            let mut st = view.imp().st.borrow_mut();
            (st.color, st.color_from, st.color_to, st.color_mix) = (c, c, c, 1.0);
            st.cfg = Some(cfg.clone());
            st.card.stats = crate::sysstat::demo();
            st.card.sound = Some(crate::sound::demo());
            (st.card.disks, st.card.net) = crate::sysstat::demo_disks();
        }
        if let Some((px, bw, bh)) = crate::stage::blurred(&wall) {
            let tex: gdk::Texture =
                gdk::MemoryTexture::new(bw as i32, bh as i32, gdk::MemoryFormat::R8g8b8, &glib::Bytes::from_owned(px), (bw * 3) as usize).upcast();
            let mut g = view.imp().glass.borrow_mut();
            g.wall = Some(tex);
            g.wall_key = wall.to_string_lossy().to_string();
        }
        let p = gtk::CssProvider::new();
        p.load_from_string("window.andalus-visual { background: none; }");
        if let Some(d) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        let win = gtk::Window::new();
        win.set_application(Some(app));
        win.add_css_class("andalus-visual");
        win.set_decorated(false);
        win.set_default_size(w, h);
        win.set_child(Some(&view));
        win.present();
        let np = (what != "idle").then(demo_track);
        if let Some(np) = np.as_ref() {
            view.set_track(np);
            view.set_active(true);
        }
        view.feed_card(np);
        let (app, out, r3, v) = (app.clone(), out.clone(), r2.clone(), view.clone());
        glib::timeout_add_local_once(Duration::from_millis(3500), move || {
            *r3.borrow_mut() = app::capture(v.upcast_ref(), &out);
            app.quit();
        });
    });
    app.run_with_args(&[std::env::args().next().unwrap_or_default()]);
    let r = result.borrow().clone();
    r
}
