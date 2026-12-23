//! Previews of look options (docs/14 §7), drawn as they will look: on the Look page each option is
//! a card with a "stage" on top (font specimens in the font itself, icon grids, title bars with
//! their buttons, a window in a colour scheme, pointers at their size, terminals in their theme,
//! opacity and padding, blur, the minimise animation, login, splash and boot screens, controls in
//! an application or Plasma style), and each group's row starts with a small picture of the option
//! in effect. The preset cards' small screens are here too. Installed fonts and themes are shown
//! live; others from the images in data/appearance/previews (made in a VM by
//! scripts/render-look-previews.sh). An option whose preview kind is unknown simply has none.
use crate::lookdata::{CursorImg, LookCtx};
use adw::prelude::*;
use andalus_core::tweaks::Tweak;
use gtk::{gdk, glib, pango};

/// The twelve icons of an icon-theme preview: (name, fallbacks).
pub const ICONS: &[(&str, &[&str])] = &[
    ("folder", &["inode-directory"]),
    ("folder-documents", &["folder-document"]),
    ("folder-download", &["folder-downloads"]),
    ("utilities-terminal", &["org.gnome.Terminal", "konsole", "terminal"]),
    ("web-browser", &["firefox", "org.mozilla.firefox", "internet-web-browser"]),
    ("preferences-system", &["systemsettings", "org.gnome.Settings", "preferences-desktop"]),
    ("accessories-text-editor", &["org.kde.kate", "kate", "text-editor", "org.gnome.TextEditor"]),
    ("image-viewer", &["org.kde.gwenview", "gwenview", "eog", "org.gnome.eog", "image-x-generic"]),
    ("video-x-generic", &["video", "applications-multimedia"]),
    ("audio-x-generic", &["audio", "multimedia-audio-player"]),
    ("user-trash", &["trashcan_empty", "user-trash-empty"]),
    ("system-file-manager", &["org.kde.dolphin", "dolphin", "org.gnome.Nautilus", "file-manager"]),
];

/// Sample texts of the font specimens.
pub const SAMPLE_UI: &str = "The quick brown fox jumps over the lazy dog 0123";
pub const SAMPLE_CODE: &str = "fn main() => x != y && a === b // 0O 1lI";
pub const SAMPLE_AR: &str = "مرحبًا بك في أندلس — نصٌّ عربيٌّ واضح ١٢٣";

/// A widget kept left to right (a sample, a row of icons) at the start of the UI's lines: its own
/// `Start` would be the left even in a right-to-left window.
fn ltr_at_start(w: &impl IsA<gtk::Widget>) {
    w.set_direction(gtk::TextDirection::Ltr);
    w.set_halign(if crate::i18n::is_arabic() { gtk::Align::End } else { gtk::Align::Start });
}

pub fn slug(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect()
}

/// The image of a preview that is not installed here: `fonts/<family>.webp`, `icons/<theme>.webp`,
/// `cursors/<theme>.webp` under data/appearance/previews.
pub fn asset_path(kind: &str, name: &str) -> String {
    format!("{kind}/{}.webp", slug(name))
}

/// A pre-rendered image as a texture (decoded off the UI thread by lookdata).
pub fn asset_texture(lc: &LookCtx, rel: &str) -> Option<gdk::Texture> {
    let a = lc.assets.get(rel)?;
    let (fmt, bpp) = if a.alpha { (gdk::MemoryFormat::R8g8b8a8, 4) } else { (gdk::MemoryFormat::R8g8b8, 3) };
    Some(gdk::MemoryTexture::new(a.width as i32, a.height as i32, fmt, &glib::Bytes::from(&a.pixels[..]), (a.width * bpp) as usize).upcast())
}

/// A texture at half its pixel size (images are rendered at 2× for sharp HiDPI).
fn picture(tex: &gdk::Texture, class: &str) -> gtk::Picture {
    let p = gtk::Picture::for_paintable(tex);
    p.set_can_shrink(true);
    p.set_content_fit(gtk::ContentFit::ScaleDown);
    p.set_size_request(tex.width() / 2, tex.height() / 2);
    p.set_halign(gtk::Align::Start);
    if !class.is_empty() {
        p.add_css_class(class);
    }
    p
}

fn note(text: &str) -> gtk::Label {
    let l = crate::widgets::label(text, &["preview-note"]);
    l.set_margin_top(2);
    l
}

/// The UI font family in use (for the font-size previews).
pub fn ui_family(lc: &LookCtx, tweaks: &[Tweak]) -> String {
    lc.currents
        .get("ui-font")
        .and_then(|c| c.option.as_ref())
        .and_then(|id| tweaks.iter().find(|t| &t.id == id))
        .and_then(|t| t.preview.as_ref())
        .and_then(|p| p.values.get("family").cloned())
        .unwrap_or_else(|| "Noto Sans".into())
}

pub fn font_attrs(family: &str, size: f64) -> pango::AttrList {
    let attrs = pango::AttrList::new();
    let mut fd = pango::FontDescription::new();
    fd.set_family(family);
    fd.set_size((size * pango::SCALE as f64) as i32);
    attrs.insert(pango::AttrFontDesc::new(&fd));
    attrs
}

pub fn specimen_label(family: &str, text: &str, size: f64, arabic: bool) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_attributes(Some(&font_attrs(family, size)));
    l.add_css_class("specimen");
    l.set_wrap(true);
    l.set_xalign(0.0);
    // the sample keeps its own direction whatever the UI language, at the start of the UI's lines
    if arabic {
        l.set_direction(gtk::TextDirection::Rtl);
        l.set_halign(if crate::i18n::is_arabic() { gtk::Align::Start } else { gtk::Align::End });
    } else {
        ltr_at_start(&l);
    }
    l
}

/// Twelve common icons from the candidate theme.
pub fn icon_grid(lc: &LookCtx, theme: &str) -> gtk::Widget {
    if lc.has_icons(theme) || lc.force_live {
        let it = gtk::IconTheme::new();
        it.set_theme_name(Some(theme));
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        b.add_css_class("icon-grid");
        ltr_at_start(&b);
        for (name, fb) in ICONS {
            let p = it.lookup_icon(name, fb, 32, 2, gtk::TextDirection::Ltr, gtk::IconLookupFlags::empty());
            let i = gtk::Image::from_paintable(Some(&p));
            i.set_pixel_size(32);
            b.append(&i);
        }
        return b.upcast();
    }
    if let Some(tex) = asset_texture(lc, &asset_path("icons", theme)) {
        return picture(&tex, "").upcast();
    }
    note(crate::i18n::tr("look.preview_later")).upcast()
}

pub fn cursor_texture(c: &CursorImg) -> gdk::Texture {
    gdk::MemoryTexture::new(c.width as i32, c.height as i32, gdk::MemoryFormat::B8g8r8a8Premultiplied, &glib::Bytes::from(&c.pixels[..]), (c.width * 4) as usize).upcast()
}

/// The image of the size nearest `want` (its natural size is the cursor's size on screen).
pub fn nearest(imgs: &[CursorImg], want: u32) -> Option<&CursorImg> {
    imgs.iter().min_by_key(|c| (c.size as i64 - want as i64).abs())
}

/// Arrow, hand, text and busy cursors of a theme.
pub fn cursor_row(lc: &LookCtx, theme: &str) -> gtk::Widget {
    if let Some(roles) = lc.cursors.get(theme) {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 18);
        b.add_css_class("cursor-row");
        ltr_at_start(&b);
        for imgs in roles {
            let Some(c) = nearest(imgs, 32) else { continue };
            let p = gtk::Picture::for_paintable(&cursor_texture(c));
            p.set_size_request(32, 32);
            p.set_can_shrink(true);
            b.append(&p);
        }
        return b.upcast();
    }
    if let Some(tex) = asset_texture(lc, &asset_path("cursors", theme)) {
        return picture(&tex, "").upcast();
    }
    note(crate::i18n::tr("look.preview_later")).upcast()
}

fn dark() -> bool {
    adw::StyleManager::default().is_dark()
}

pub type Rgb = (f64, f64, f64);

pub fn rgb(c: (u8, u8, u8)) -> Rgb {
    (c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0)
}

/// Colours of the schemes the data names, for when the .colors file is not on this PC: window,
/// view, button, selection, text.
pub fn known_palette(scheme: &str) -> Option<Vec<(u8, u8, u8)>> {
    Some(match scheme {
        "BreezeDark" => vec![(32, 35, 38), (20, 22, 24), (41, 44, 48), (61, 174, 233), (252, 252, 252)],
        "BreezeLight" => vec![(239, 240, 241), (255, 255, 255), (252, 252, 252), (61, 174, 233), (35, 38, 41)],
        "Darkly" => vec![(35, 38, 43), (27, 30, 33), (45, 49, 55), (42, 130, 218), (240, 240, 240)],
        "KlassyDark" => vec![(30, 31, 34), (24, 25, 27), (44, 45, 49), (88, 140, 222), (232, 232, 232)],
        "CachyOSNord" => vec![(46, 52, 64), (59, 66, 82), (67, 76, 94), (136, 192, 208), (236, 239, 244)],
        // a typical Material You dark scheme (the real one follows the wallpaper)
        "wallpaper" => vec![(26, 28, 32), (18, 20, 24), (44, 47, 54), (164, 200, 255), (226, 226, 233)],
        _ => return None,
    })
}

pub fn palette_of(lc: &LookCtx, scheme: &str) -> Option<Vec<(u8, u8, u8)>> {
    if scheme == "wallpaper" {
        return known_palette(scheme);
    }
    lc.palettes.get(scheme).cloned().or_else(|| known_palette(scheme))
}

pub fn rounded(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    cr.arc(x + r, y + r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
    cr.close_path();
}

// ------------------------------------------------------------------------------- title bars

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Klassy "Windows 11": full-height square buttons, red close on hover
    Win11,
    /// Klassy integrated rounded rectangles
    Pills,
    /// coloured circles (macOS)
    Circles,
    /// Breeze: glyphs, a round close button
    Breeze,
}

impl Style {
    pub fn from(s: &str) -> Style {
        match s {
            "pills" => Style::Pills,
            "circles" => Style::Circles,
            "breeze" => Style::Breeze,
            _ => Style::Win11,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Bar {
    /// KWin letters (M menu, S all desktops, H help, I minimise, A maximise, X close)
    pub left: String,
    pub right: String,
    pub style: Style,
    /// title-bar top/bottom margin (Klassy), 4 / 7 / 10
    pub margin: f64,
}

/// The rectangles of a bar's buttons: (letter, x, y, w, h).
fn button_rects(bar: &Bar, width: f64, th: f64) -> Vec<(char, f64, f64, f64, f64)> {
    let (bw, bh, gap, pad) = match bar.style {
        Style::Win11 => (40.0, th, 0.0, 0.0),
        Style::Pills => (30.0, th - 12.0, 4.0, 6.0),
        Style::Circles => (13.0, 13.0, 8.0, 12.0),
        Style::Breeze => (18.0, 18.0, 8.0, 10.0),
    };
    let y = (th - bh) / 2.0;
    let wide = |c: char| if c == 'M' && bar.style == Style::Win11 { 34.0 } else { bw };
    // a small card cannot hold six full-size buttons: they shrink together, so the left and the
    // right group never run into each other (KDE's default "MS" + "HIAX" mixed both sides)
    let n = bar.left.chars().count() + bar.right.chars().count();
    let need: f64 = bar.left.chars().chain(bar.right.chars()).map(wide).sum::<f64>() + gap * n.saturating_sub(2) as f64;
    let room = width - 2.0 * pad - 16.0;
    let k = if need > room && room > 0.0 { room / need } else { 1.0 };
    let (gap, wide) = (gap * k, |c: char| wide(c) * k);
    let mut v = vec![];
    let mut x = pad;
    for c in bar.left.chars() {
        let w = wide(c);
        v.push((c, x, y, w, bh));
        x += w + gap;
    }
    let mut x = width - pad;
    for c in bar.right.chars().rev() {
        let w = wide(c);
        x -= w;
        v.push((c, x, y, w, bh));
        x -= gap;
    }
    v
}

/// The free part of a title bar, between its two groups of buttons.
pub fn title_room(bar: &Bar, width: f64) -> (f64, f64) {
    let all = button_rects(bar, width, 30.0 + 2.0 * (bar.margin - 7.0));
    let (left, right) = all.split_at(bar.left.chars().count());
    let from = left.iter().map(|r| r.1 + r.3).fold(6.0, f64::max);
    let to = right.iter().map(|r| r.1).fold(width - 6.0, f64::min);
    (from, to)
}

fn glyph(cr: &gtk::cairo::Context, c: char, cx: f64, cy: f64, s: f64, ink: Rgb) {
    cr.set_source_rgb(ink.0, ink.1, ink.2);
    cr.set_line_width(1.1);
    match c {
        'I' => {
            cr.move_to(cx - s, cy + 0.5);
            cr.line_to(cx + s, cy + 0.5);
            let _ = cr.stroke();
        }
        'A' => {
            cr.rectangle(cx - s + 0.5, cy - s + 0.5, 2.0 * s - 1.0, 2.0 * s - 1.0);
            let _ = cr.stroke();
        }
        'X' => {
            cr.move_to(cx - s, cy - s);
            cr.line_to(cx + s, cy + s);
            cr.move_to(cx + s, cy - s);
            cr.line_to(cx - s, cy + s);
            let _ = cr.stroke();
        }
        'M' => {
            // the window's app icon
            rounded(cr, cx - 6.0, cy - 6.0, 12.0, 12.0, 3.0);
            cr.set_source_rgba(ink.0, ink.1, ink.2, 0.55);
            let _ = cr.fill();
        }
        'S' => {
            cr.arc(cx, cy, 2.5, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }
        'H' => {
            cr.arc(cx, cy - 1.5, 3.0, std::f64::consts::PI, 2.2 * std::f64::consts::PI);
            let _ = cr.stroke();
            cr.arc(cx, cy + 4.0, 0.9, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }
        _ => {}
    }
}

/// Window colours: title bar, content, text.
pub type Colors = (Rgb, Rgb, Rgb);

/// Draw a window at `(x0, y0, w, h)`: its title bar with the buttons of `bar`, a hint of content.
pub fn draw_window(cr: &gtk::cairo::Context, bar: &Bar, (x0, y0, w, h): (f64, f64, f64, f64), hover: Option<(f64, f64)>, (win, view, ink): Colors) {
    let th = 30.0 + 2.0 * (bar.margin - 7.0);
    cr.save().ok();
    cr.translate(x0, y0);
    rounded(cr, 0.5, 0.5, w - 1.0, h - 1.0, 9.0);
    cr.clip_preserve();
    cr.set_source_rgb(view.0, view.1, view.2);
    let _ = cr.fill();
    // title bar
    cr.rectangle(0.0, 0.0, w, th);
    cr.set_source_rgb(win.0, win.1, win.2);
    let _ = cr.fill();
    // content skeleton
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.10);
    let mut y = th + 12.0;
    let mut i = 0;
    while y + 6.0 < h - 6.0 {
        let lw = [0.62, 0.48, 0.70, 0.40][i % 4];
        rounded(cr, 14.0, y, (w - 28.0) * lw, 6.0, 3.0);
        let _ = cr.fill();
        y += 14.0;
        i += 1;
    }
    for (c, bx, by, bw, bh) in button_rects(bar, w, th) {
        let hot = hover.is_some_and(|(px, py)| px - x0 >= bx && px - x0 <= bx + bw && py - y0 >= by && py - y0 <= by + bh);
        let (cx, cy) = (bx + bw / 2.0, by + bh / 2.0);
        match bar.style {
            Style::Win11 | Style::Pills => {
                if hot {
                    if c == 'X' {
                        cr.set_source_rgb(0.769, 0.169, 0.110);
                    } else {
                        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.10);
                    }
                    if bar.style == Style::Pills {
                        rounded(cr, bx, by, bw, bh, bh / 2.0);
                    } else {
                        cr.rectangle(bx, by, bw, bh);
                    }
                    let _ = cr.fill();
                } else if bar.style == Style::Pills && c != 'M' {
                    rounded(cr, bx, by, bw, bh, bh / 2.0);
                    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.07);
                    let _ = cr.fill();
                }
                let g = if hot && c == 'X' { (1.0, 1.0, 1.0) } else { ink };
                glyph(cr, c, cx, cy, 4.5, g);
            }
            Style::Circles => {
                let col = match c {
                    'X' => (1.0, 0.373, 0.341),
                    'I' => (0.996, 0.737, 0.180),
                    'A' => (0.157, 0.784, 0.251),
                    _ => (ink.0 * 0.5 + win.0 * 0.5, ink.1 * 0.5 + win.1 * 0.5, ink.2 * 0.5 + win.2 * 0.5),
                };
                cr.arc(cx, cy, bw / 2.0, 0.0, std::f64::consts::TAU);
                cr.set_source_rgb(col.0, col.1, col.2);
                let _ = cr.fill();
                if hot {
                    glyph(cr, c, cx, cy, 2.6, (0.25, 0.1, 0.1));
                }
            }
            Style::Breeze => {
                if c == 'X' || hot {
                    cr.arc(cx, cy, bw / 2.0, 0.0, std::f64::consts::TAU);
                    if hot && c == 'X' {
                        cr.set_source_rgb(0.855, 0.267, 0.325);
                    } else {
                        cr.set_source_rgba(ink.0, ink.1, ink.2, if c == 'X' { 0.75 } else { 0.12 });
                    }
                    let _ = cr.fill();
                }
                let g = if c == 'X' { (win.0, win.1, win.2) } else { ink };
                glyph(cr, c, cx, cy, 3.5, g);
            }
        }
    }
    cr.restore().ok();
    // hairline
    rounded(cr, x0 + 0.5, y0 + 0.5, w - 1.0, h - 1.0, 9.0);
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.18);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
}

pub fn neutral() -> (Rgb, Rgb, Rgb) {
    if dark() {
        ((0.17, 0.17, 0.18), (0.13, 0.13, 0.14), (0.93, 0.93, 0.93))
    } else {
        ((0.95, 0.95, 0.95), (1.0, 1.0, 1.0), (0.11, 0.11, 0.12))
    }
}

// ------------------------------------------------------------------------------- preset screens

/// What a preset card's little screen shows.
#[derive(Debug, Clone)]
pub struct Screen {
    pub bar: Bar,
    /// window, view, button, selection, text
    pub palette: Option<Vec<(u8, u8, u8)>>,
    /// a dock at the bottom centre instead of a full-width taskbar
    pub dock: bool,
}

pub fn screen(s: Screen) -> gtk::Widget {
    let d = gtk::DrawingArea::new();
    d.set_content_width(150);
    d.set_content_height(96);
    d.add_css_class("preset-screen");
    d.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        rounded(cr, 0.0, 0.0, w, h, 8.0);
        cr.clip();
        let pal: Vec<Rgb> = s.palette.clone().unwrap_or_else(|| known_palette("BreezeDark").unwrap_or_default()).into_iter().map(rgb).collect();
        let (win, view, sel, ink) = (pal[0], pal[1], pal[3], pal[4]);
        // the wallpaper: a calm gradient tinted by the selection colour
        let g = gtk::cairo::LinearGradient::new(0.0, 0.0, w, h);
        g.add_color_stop_rgb(0.0, 0.30 + sel.0 * 0.25, 0.32 + sel.1 * 0.25, 0.36 + sel.2 * 0.25);
        g.add_color_stop_rgb(1.0, 0.10 + sel.0 * 0.15, 0.11 + sel.1 * 0.15, 0.14 + sel.2 * 0.15);
        cr.set_source(&g).ok();
        let _ = cr.paint();
        // a taskbar or a dock
        if s.dock {
            rounded(cr, w * 0.3, h - 13.0, w * 0.4, 9.0, 4.0);
        } else {
            cr.rectangle(0.0, h - 11.0, w, 11.0);
        }
        cr.set_source_rgba(win.0, win.1, win.2, 0.92);
        let _ = cr.fill();
        let mut bar = s.bar.clone();
        bar.margin = 7.0;
        cr.save().ok();
        // a window at 60 % scale
        let scale = 0.62;
        cr.translate(w * 0.12, h * 0.12);
        cr.scale(scale, scale);
        draw_window(cr, &bar, (0.0, 0.0, (w * 0.76) / scale, (h * 0.66) / scale), None, (win, view, ink));
        cr.restore().ok();
    });
    d.upcast()
}

// ------------------------------------------------------------------------------- choice cards
//
// The Look page shows a group's options as cards (docs/14 §7): each card has a "stage" of one
// height on top with the option drawn as it will look, the name below. Wide cards (fonts, icon
// themes) need room for a line of text or a row of icons; the rest are narrow.

/// The height of a card's stage.
pub const STAGE_H: i32 = 92;

/// The stage of an option's card, and whether the card is wide; None when the kind has no picture.
pub fn card_preview(lc: &LookCtx, t: &Tweak, tweaks: &[Tweak]) -> Option<(gtk::Widget, bool)> {
    let p = t.preview.as_ref()?;
    let v = |k: &str| p.values.get(k).map(String::as_str).unwrap_or("");
    let (w, wide): (gtk::Widget, bool) = match p.kind.as_str() {
        "font" => (font_card(lc, v("family"), v("sample")), true),
        "font-size" => (font_size_card(&ui_family(lc, tweaks), v("size").parse().unwrap_or(10.0)), false),
        "icons" => (icon_card(lc, v("theme")), true),
        "cursor" => (cursor_card(lc, v("theme")), false),
        "cursor-size" => (cursor_size_card(lc, v("size").parse().unwrap_or(24)), false),
        _ => (stage_painted(painter(lc, t, tweaks)?), false),
    };
    Some((w, wide))
}

/// A pre-rendered preview (made at 2×) drawn at half size, or smaller to fit the card; never wider
/// than the card asks for (a picture's natural width would be the image's).
fn asset_stage(lc: &LookCtx, rel: &str) -> Option<gtk::Widget> {
    let a = lc.assets.get(rel)?;
    let (w, h) = (a.width as i32, a.height as i32);
    let surf = surface(a)?;
    Some(stage_draw(move |cr, sw, sh| {
        let s = (0.5f64).min((sw - 20.0) / w as f64).min((sh - 12.0) / h as f64);
        let (dw, dh) = (w as f64 * s, h as f64 * s);
        cr.save().ok();
        cr.translate((sw - dw) / 2.0, (sh - dh) / 2.0);
        cr.scale(s, s);
        let _ = cr.set_source_surface(&surf, 0.0, 0.0);
        cr.source().set_filter(gtk::cairo::Filter::Good);
        let _ = cr.paint();
        cr.restore().ok();
    }))
}

/// The pre-rendered icon row (twelve 32 px icons, 10 px apart, at 2×) as the live grid: its first
/// ten icons in two lines of five at 28 px.
fn asset_icon_grid(lc: &LookCtx, rel: &str) -> Option<gtk::Widget> {
    let a = lc.assets.get(rel)?;
    let surf = surface(a)?;
    Some(stage_draw(move |cr, sw, sh| {
        let (icon, gap_x, gap_y) = (28.0, 12.0, 8.0);
        let (gw, gh) = (5.0 * icon + 4.0 * gap_x, 2.0 * icon + gap_y);
        let (x0, y0) = ((sw - gw) / 2.0, (sh - gh) / 2.0);
        let s = icon / 64.0;
        for i in 0..10 {
            let (dx, dy) = (x0 + (i % 5) as f64 * (icon + gap_x), y0 + (i / 5) as f64 * (icon + gap_y));
            cr.save().ok();
            cr.rectangle(dx, dy, icon, icon);
            cr.clip();
            cr.translate(dx - i as f64 * 84.0 * s, dy);
            cr.scale(s, s);
            let _ = cr.set_source_surface(&surf, 0.0, 0.0);
            cr.source().set_filter(gtk::cairo::Filter::Good);
            let _ = cr.paint();
            cr.restore().ok();
        }
    }))
}

/// A decoded image as a cairo surface (premultiplied, native-endian ARGB).
fn surface(a: &crate::lookdata::Asset) -> Option<gtk::cairo::ImageSurface> {
    let (w, h) = (a.width as i32, a.height as i32);
    let mut surf = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, w, h).ok()?;
    let stride = surf.stride() as usize;
    {
        let mut data = surf.data().ok()?;
        let bpp = if a.alpha { 4 } else { 3 };
        for y in 0..h as usize {
            for x in 0..w as usize {
                let i = (y * w as usize + x) * bpp;
                let (r, g, b) = (a.pixels[i] as u32, a.pixels[i + 1] as u32, a.pixels[i + 2] as u32);
                let al = if a.alpha { a.pixels[i + 3] as u32 } else { 255 };
                let o = y * stride + x * 4;
                let px = (al << 24) | ((r * al / 255) << 16) | ((g * al / 255) << 8) | (b * al / 255);
                data[o..o + 4].copy_from_slice(&px.to_ne_bytes());
            }
        }
    }
    Some(surf)
}

/// A drawing of an option at any size (the card's stage, a group's thumbnail).
pub type Painter = std::rc::Rc<dyn Fn(&gtk::cairo::Context, f64, f64)>;

fn paint(f: impl Fn(&gtk::cairo::Context, f64, f64) + 'static) -> Painter {
    std::rc::Rc::new(f)
}

fn stage_painted(p: Painter) -> gtk::Widget {
    stage_draw(move |cr, w, h| p(cr, w, h))
}

/// The drawing of an option whose kind is drawn (not a font, icon or pointer theme).
pub fn painter(lc: &LookCtx, t: &Tweak, tweaks: &[Tweak]) -> Option<Painter> {
    let p = t.preview.as_ref()?;
    let v = |k: &str| p.values.get(k).map(String::as_str).unwrap_or("");
    Some(match p.kind.as_str() {
        "colors" => palette_window(palette_of(lc, v("scheme")), v("scheme") == "wallpaper"),
        "terminal" => terminal_card(TermLook::of(&p.values)),
        "fastfetch" => fastfetch_card(v("style")),
        "blur" => blur_card(v("strength")),
        "animation" => animation_card(v("effect") == "magiclamp"),
        "switcher" => switcher_card(v("style")),
        "switcher-scope" => scope_card(v("scope") == "all"),
        "switcher-highlight" => highlight_card(v("on") == "true"),
        "gtk" => {
            let dark = v("theme").to_lowercase().contains("dark");
            paint(move |cr, w, h| gtk_window(cr, w, h, dark))
        }
        "login" => login_card(lc, tweaks, v("match") == "true", v("theme") == "breeze"),
        "splash" => splash_card(v("theme") != "None"),
        "boot" => boot_card(v("theme")),
        "style" | "plasma" => widgets_card(&style_look(p.kind.as_str(), v("style"), v("theme"))),
        // the title-bar kinds
        "buttons" | "decoration" | "titlebar" => {
            let bar = match (p.kind.as_str(), v("style")) {
                ("buttons", "circles") => Bar { left: String::new(), right: "IAX".into(), style: Style::Circles, margin: 7.0 },
                ("buttons", s) if !s.is_empty() => Bar { left: "M".into(), right: "IAX".into(), style: Style::from(s), margin: 7.0 },
                ("buttons", _) => Bar { left: v("left").into(), right: v("right").into(), style: if v("left").contains('X') { Style::Circles } else { Style::Win11 }, margin: 7.0 },
                ("decoration", _) => Bar { left: "M".into(), right: "IAX".into(), style: if v("theme") == "Breeze" { Style::Breeze } else { Style::Win11 }, margin: 7.0 },
                _ => Bar { left: "M".into(), right: "IAX".into(), style: Style::Win11, margin: v("margin").parse().unwrap_or(7.0) },
            };
            titlebar_card(bar)
        }
        _ => return None,
    })
}

/// A drawing that fills the stage's width.
fn stage_draw(f: impl Fn(&gtk::cairo::Context, f64, f64) + 'static) -> gtk::Widget {
    let d = gtk::DrawingArea::new();
    d.set_content_height(STAGE_H);
    d.set_content_width(160);
    d.set_hexpand(true);
    d.set_draw_func(move |_, cr, w, h| f(cr, w as f64, h as f64));
    // never mirrored: a picture of the desktop, which keeps its own left and right
    d.set_direction(gtk::TextDirection::Ltr);
    d.upcast()
}

/// A stage that centres a widget (labels, icons, images).
fn stage_box(child: &impl IsA<gtk::Widget>) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.set_size_request(-1, STAGE_H);
    b.set_valign(gtk::Align::Fill);
    child.set_valign(gtk::Align::Center);
    child.set_halign(gtk::Align::Center);
    child.set_vexpand(true);
    b.append(child);
    b.upcast()
}

/// "Aa" and a sample in the font (Arabic and code fonts their own sample); the pre-rendered line
/// when the font is not installed.
fn font_card(lc: &LookCtx, family: &str, sample: &str) -> gtk::Widget {
    if !(lc.has_font(family) || lc.force_live) {
        if let Some(w) = asset_stage(lc, &asset_path("fonts", family)) {
            return w;
        }
        return stage_box(&note(crate::i18n::tr("look.preview_later")));
    }
    let (big, line, rtl) = match sample {
        "code" => ("{ }", "fn main() => 0O 1lI != ===", false),
        "arabic" => ("أبجد", "مرحبًا بك في أندلس ١٢٣", true),
        _ => ("Aa", "The quick brown fox jumps", false),
    };
    let v = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    v.set_direction(if rtl { gtk::TextDirection::Rtl } else { gtk::TextDirection::Ltr });
    let a = gtk::Label::new(Some(big));
    a.set_attributes(Some(&font_attrs(family, if rtl { 22.0 } else { 26.0 })));
    a.add_css_class("specimen");
    let l = gtk::Label::new(Some(line));
    l.set_attributes(Some(&font_attrs(family, if sample == "code" { 10.5 } else { 11.5 })));
    l.add_css_class("specimen");
    l.set_wrap(true);
    l.set_lines(2);
    l.set_ellipsize(pango::EllipsizeMode::End);
    l.set_max_width_chars(18);
    l.set_xalign(if rtl { 1.0 } else { 0.0 });
    v.append(&a);
    v.append(&l);
    v.set_margin_start(12);
    v.set_margin_end(12);
    stage_box(&v)
}

/// A paragraph at the size, in the interface font.
fn font_size_card(family: &str, size: f64) -> gtk::Widget {
    let l = gtk::Label::new(Some("Aa  Bb  12"));
    l.set_attributes(Some(&font_attrs(family, size * 1.6)));
    l.add_css_class("specimen");
    l.set_direction(gtk::TextDirection::Ltr);
    stage_box(&l)
}

/// Eight icons of the theme in two lines (live), or its pre-rendered row.
fn icon_card(lc: &LookCtx, theme: &str) -> gtk::Widget {
    if lc.has_icons(theme) || lc.force_live {
        let it = gtk::IconTheme::new();
        it.set_theme_name(Some(theme));
        let g = gtk::Grid::new();
        g.set_row_spacing(8);
        g.set_column_spacing(12);
        g.set_direction(gtk::TextDirection::Ltr);
        for (i, (name, fb)) in ICONS.iter().take(10).enumerate() {
            let p = it.lookup_icon(name, fb, 28, 2, gtk::TextDirection::Ltr, gtk::IconLookupFlags::empty());
            let img = gtk::Image::from_paintable(Some(&p));
            img.set_pixel_size(28);
            g.attach(&img, (i % 5) as i32, (i / 5) as i32, 1, 1);
        }
        return stage_box(&g);
    }
    if let Some(w) = asset_icon_grid(lc, &asset_path("icons", theme)) {
        return w;
    }
    stage_box(&note(crate::i18n::tr("look.preview_later")))
}

fn cursor_card(lc: &LookCtx, theme: &str) -> gtk::Widget {
    if let Some(roles) = lc.cursors.get(theme) {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        b.set_direction(gtk::TextDirection::Ltr);
        for imgs in roles {
            let Some(c) = nearest(imgs, 32) else { continue };
            let p = gtk::Picture::for_paintable(&cursor_texture(c));
            p.set_size_request(28, 28);
            p.set_can_shrink(true);
            b.append(&p);
        }
        return stage_box(&b);
    }
    if let Some(w) = asset_stage(lc, &asset_path("cursors", theme)) {
        return w;
    }
    stage_box(&note(crate::i18n::tr("look.preview_later")))
}

/// The pointer in use at the size it will have, next to a line of text for scale.
fn cursor_size_card(lc: &LookCtx, size: u32) -> gtk::Widget {
    let Some(c) = lc.current_cursor.as_ref().and_then(|t| lc.cursors.get(t)).and_then(|r| r.first()).and_then(|imgs| nearest(imgs, size)) else {
        // no pointer images here: a drawn arrow at the size
        let s = size as f64;
        return stage_draw(move |cr, w, h| {
            let (_, _, ink) = neutral();
            let (x, y) = (w / 2.0 - s * 0.3, h / 2.0 - s * 0.5);
            cr.move_to(x, y);
            cr.line_to(x, y + s * 0.9);
            cr.line_to(x + s * 0.25, y + s * 0.68);
            cr.line_to(x + s * 0.62, y + s * 0.68);
            cr.close_path();
            cr.set_source_rgb(ink.0, ink.1, ink.2);
            let _ = cr.fill();
        });
    };
    let p = gtk::Picture::for_paintable(&cursor_texture(c));
    p.set_size_request(size as i32, size as i32);
    p.set_can_shrink(true);
    stage_box(&p)
}

fn titlebar_card(bar: Bar) -> Painter {
    let th = 30.0 + 2.0 * (bar.margin - 7.0);
    paint(move |cr, w, h| {
        let (win, view, ink) = neutral();
        let ww = (w - 24.0).min(260.0);
        let x = (w - ww) / 2.0;
        let wh = (th + 34.0).min(h - 16.0);
        draw_window(cr, &bar, (x, (h - wh) / 2.0, ww, wh), None, (win, view, ink));
    })
}

/// A window in a colour scheme: title bar, a list with the selected row, text.
pub fn palette_window(pal: Option<Vec<(u8, u8, u8)>>, from_wallpaper: bool) -> Painter {
    let pal: Vec<Rgb> = pal.unwrap_or_else(|| known_palette("BreezeDark").unwrap_or_default()).into_iter().map(rgb).collect();
    paint(move |cr, w, h| paint_palette(cr, w, h, &pal, from_wallpaper))
}

/// A window in the colours of a scheme (window, view, button, selection, text).
pub fn paint_palette(cr: &gtk::cairo::Context, w: f64, h: f64, pal: &[Rgb], from_wallpaper: bool) {
    {
        let (win, view, button, sel, ink) = (pal[0], pal[1], pal[2], pal[3], pal[4]);
        let ww = (w - 24.0).min(240.0);
        let (x, y, wh) = ((w - ww) / 2.0, 10.0, h - 20.0);
        let bar = Bar { left: String::new(), right: "IAX".into(), style: Style::Breeze, margin: 4.0 };
        draw_window(cr, &bar, (x, y, ww, wh), None, (win, view, ink));
        // a sidebar in the window colour, the selected row, a button
        let top = y + 24.0;
        cr.rectangle(x + 1.0, top, ww * 0.32, wh - 25.0);
        cr.set_source_rgb(win.0, win.1, win.2);
        let _ = cr.fill();
        rounded(cr, x + 6.0, top + 8.0, ww * 0.32 - 12.0, 10.0, 3.0);
        cr.set_source_rgb(sel.0, sel.1, sel.2);
        let _ = cr.fill();
        for i in 0..2 {
            rounded(cr, x + 8.0, top + 24.0 + i as f64 * 12.0, ww * 0.2, 5.0, 2.5);
            cr.set_source_rgba(ink.0, ink.1, ink.2, 0.35);
            let _ = cr.fill();
        }
        let bx = x + ww * 0.32 + 10.0;
        rounded(cr, bx, top + 32.0, 40.0, 13.0, 4.0);
        cr.set_source_rgb(button.0, button.1, button.2);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.2);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        rounded(cr, bx + 46.0, top + 32.0, 40.0, 13.0, 4.0);
        cr.set_source_rgb(sel.0, sel.1, sel.2);
        let _ = cr.fill();
        if from_wallpaper {
            // the colours come from the picture: a small landscape in the corner
            let (px, py, pw, ph) = (x + ww - 40.0, top + 6.0, 30.0, 20.0);
            rounded(cr, px, py, pw, ph, 3.0);
            cr.set_source_rgb(sel.0 * 0.6, sel.1 * 0.6, sel.2 * 0.7);
            let _ = cr.fill();
            cr.move_to(px + 2.0, py + ph - 2.0);
            cr.line_to(px + 11.0, py + 8.0);
            cr.line_to(px + 18.0, py + 14.0);
            cr.line_to(px + 22.0, py + 10.0);
            cr.line_to(px + pw - 2.0, py + ph - 2.0);
            cr.close_path();
            cr.set_source_rgb(sel.0, sel.1, sel.2);
            let _ = cr.fill();
        }
    }
}

// ---- terminals

/// The colours of a terminal theme: background, text, prompt, accent.
pub fn term_palette(theme: &str) -> (Rgb, Rgb, Rgb, Rgb) {
    let c = |r: u8, g: u8, b: u8| rgb((r, g, b));
    match theme {
        "Adwaita Dark" => (c(29, 29, 32), c(255, 255, 255), c(51, 209, 122), c(98, 160, 234)),
        "Catppuccin Mocha" => (c(30, 30, 46), c(205, 214, 244), c(166, 227, 161), c(203, 166, 247)),
        "Nord" => (c(46, 52, 64), c(216, 222, 233), c(163, 190, 140), c(129, 161, 193)),
        "TokyoNight" => (c(26, 27, 38), c(192, 202, 245), c(158, 206, 106), c(122, 162, 247)),
        "noctalia" | "Andalus" => (c(26, 28, 32), c(226, 226, 233), c(164, 200, 255), c(222, 188, 223)),
        "konsole" => (c(35, 38, 39), c(252, 252, 252), c(28, 220, 154), c(29, 153, 243)),
        // Ghostty's own colours
        _ => (c(40, 44, 52), c(255, 255, 255), c(152, 195, 121), c(97, 175, 239)),
    }
}

/// What a terminal option changes; the rest is the Andalus terminal.
pub struct TermLook {
    pub opacity: f64,
    pub padding: f64,
    pub theme: String,
}

impl TermLook {
    /// The Andalus terminal (Ghostty in the wallpaper's colours, a little glass).
    pub fn andalus() -> TermLook {
        TermLook { opacity: 0.92, padding: 10.0, theme: "noctalia".into() }
    }

    pub fn of(v: &std::collections::BTreeMap<String, String>) -> TermLook {
        let theme = match (v.get("theme"), v.get("profile").map(String::as_str)) {
            (Some(t), _) => t.clone(),
            (None, Some("default")) => "konsole".into(),
            (None, Some(p)) => p.to_string(),
            (None, None) => "noctalia".into(),
        };
        let opacity = v.get("opacity").and_then(|o| o.parse().ok()).unwrap_or(if v.contains_key("profile") { 1.0 } else { 0.92 });
        let padding = v.get("padding").and_then(|p| p.parse().ok()).unwrap_or(if v.get("profile").map(String::as_str) == Some("default") { 3.0 } else { 10.0 });
        TermLook { opacity, padding, theme }
    }
}

/// A calm desk behind translucent things: two tones and a few shapes that show through.
pub fn backdrop(cr: &gtk::cairo::Context, w: f64, h: f64) {
    // (by day or by night, like the page it is on)
    let (sky, land, sun) = if dark() { ((0.15, 0.24, 0.30), (0.09, 0.16, 0.21), (0.90, 0.84, 0.70)) } else { ((0.80, 0.76, 0.70), (0.33, 0.42, 0.48), (0.86, 0.55, 0.36)) };
    cr.set_source_rgb(sky.0, sky.1, sky.2);
    let _ = cr.paint();
    cr.move_to(0.0, h * 0.75);
    cr.line_to(w, h * 0.35);
    cr.line_to(w, h);
    cr.line_to(0.0, h);
    cr.close_path();
    cr.set_source_rgb(land.0, land.1, land.2);
    let _ = cr.fill();
    cr.arc(w * 0.78, h * 0.30, h * 0.22, 0.0, std::f64::consts::TAU);
    cr.set_source_rgb(sun.0, sun.1, sun.2);
    let _ = cr.fill();
}

fn terminal_card(t: TermLook) -> Painter {
    paint(move |cr, w, h| paint_terminal(cr, w, h, &t))
}

/// A terminal over the desk in a theme, at an opacity, with its padding.
pub fn paint_terminal(cr: &gtk::cairo::Context, w: f64, h: f64, t: &TermLook) {
    {
        rounded(cr, 0.0, 0.0, w, h, 9.0);
        cr.clip();
        backdrop(cr, w, h);
        let (bg, fg, prompt, accent) = term_palette(&t.theme);
        let (x, y, tw, th) = (14.0, 10.0, w - 28.0, h - 20.0);
        rounded(cr, x, y, tw, th, 7.0);
        cr.set_source_rgba(bg.0, bg.1, bg.2, t.opacity);
        let _ = cr.fill();
        // the text starts after the padding (scaled to the mock)
        let pad = 3.0 + t.padding * 0.8;
        let lines: [(Rgb, f64, f64); 4] = [(prompt, 0.0, 0.10), (fg, 0.14, 0.40), (accent, 0.0, 0.55), (fg, 0.0, 0.30)];
        for (i, (col, off, len)) in lines.iter().enumerate() {
            let ly = y + pad + i as f64 * 11.0;
            if ly + 6.0 > y + th - 3.0 {
                break;
            }
            let lx = x + pad + off * tw;
            rounded(cr, lx, ly, ((tw - 2.0 * pad) * len).max(6.0), 6.0, 2.0);
            cr.set_source_rgb(col.0, col.1, col.2);
            let _ = cr.fill();
            if i == 0 {
                rounded(cr, lx + (tw - 2.0 * pad) * 0.12, ly, (tw - 2.0 * pad) * 0.36, 6.0, 2.0);
                cr.set_source_rgba(fg.0, fg.1, fg.2, 0.9);
                let _ = cr.fill();
            }
        }
    }
}

/// fastfetch's output: a logo and many lines (stock), a small logo and one column (Andalus), or
/// five lines (minimal).
fn fastfetch_card(style: &str) -> Painter {
    let style = style.to_string();
    paint(move |cr, w, h| {
        let (bg, fg, prompt, accent) = term_palette("noctalia");
        let (x, y, tw, th) = (14.0, 8.0, w - 28.0, h - 16.0);
        rounded(cr, x, y, tw, th, 7.0);
        cr.set_source_rgb(bg.0, bg.1, bg.2);
        let _ = cr.fill();
        let (logo, rows) = match style.as_str() {
            "stock" => (30.0, 7),
            "minimal" => (0.0, 5),
            _ => (18.0, 5),
        };
        let mut tx = x + 10.0;
        if logo > 0.0 {
            // a logo block in the distribution's colour
            rounded(cr, tx, y + 9.0, logo, logo * 1.1, 4.0);
            cr.set_source_rgb(prompt.0 * 0.6 + 0.1, prompt.1 * 0.7 + 0.2, prompt.2 * 0.5);
            let _ = cr.fill();
            tx += logo + 10.0;
        }
        let step = ((th - 14.0) / rows as f64).min(10.0);
        for i in 0..rows {
            let ly = y + 8.0 + i as f64 * step;
            rounded(cr, tx, ly, 20.0, 5.0, 2.0);
            cr.set_source_rgb(accent.0, accent.1, accent.2);
            let _ = cr.fill();
            rounded(cr, tx + 24.0, ly, (x + tw - tx - 34.0) * [0.8, 0.55, 0.7, 0.45, 0.6, 0.5, 0.65][i % 7], 5.0, 2.0);
            cr.set_source_rgba(fg.0, fg.1, fg.2, 0.85);
            let _ = cr.fill();
        }
    })
}

/// A panel over the desk: lines behind it sharp (no blur) or softened (blur).
fn blur_card(strength: &str) -> Painter {
    let radius = match strength {
        "0" => 0.0,
        "default" => 4.0,
        _ => 2.5,
    };
    paint(move |cr, w, h| paint_blur(cr, w, h, radius))
}

/// A translucent panel over the desk, blurred by `radius` (0: sharp).
pub fn paint_blur(cr: &gtk::cairo::Context, w: f64, h: f64, radius: f64) {
    {
        rounded(cr, 0.0, 0.0, w, h, 9.0);
        cr.clip();
        backdrop(cr, w, h);
        let (px, py, pw, ph) = (w * 0.18, h * 0.2, w * 0.64, h * 0.6);
        // behind the panel: the desk again, softened by drawing it a few times shifted
        cr.save().ok();
        rounded(cr, px, py, pw, ph, 8.0);
        cr.clip();
        if radius > 0.0 {
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (0.0, 0.0)] {
                cr.save().ok();
                cr.translate(dx * radius, dy * radius);
                cr.push_group();
                backdrop(cr, w, h);
                let _ = cr.pop_group_to_source();
                let _ = cr.paint_with_alpha(0.3);
                cr.restore().ok();
            }
        }
        cr.set_source_rgba(0.10, 0.10, 0.12, 0.55);
        let _ = cr.paint();
        cr.restore().ok();
        // the panel's own content
        for i in 0..4 {
            rounded(cr, px + 12.0 + i as f64 * 26.0, py + ph / 2.0 - 8.0, 16.0, 16.0, 4.0);
            cr.set_source_rgba(0.95, 0.95, 0.95, 0.9);
            let _ = cr.fill();
        }
    }
}

/// A window going down to its taskbar button: a genie funnel (magic lamp) or shrinking frames
/// (squash).
fn animation_card(lamp: bool) -> Painter {
    paint(move |cr, w, h| {
        let (win, view, ink) = neutral();
        rounded(cr, 0.0, 0.0, w, h, 9.0);
        cr.clip();
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.04);
        let _ = cr.paint();
        // the taskbar and the window's button on it
        cr.rectangle(0.0, h - 12.0, w, 12.0);
        cr.set_source_rgb(win.0, win.1, win.2);
        let _ = cr.fill();
        let (bx, by) = (w * 0.62, h - 6.0);
        rounded(cr, bx - 6.0, by - 4.0, 12.0, 8.0, 2.0);
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.6);
        let _ = cr.fill();
        let (x0, y0, ww, wh) = (w * 0.12, 8.0, w * 0.42, h * 0.50);
        if lamp {
            // the window, then its outline flowing into the button
            cr.move_to(x0, y0 + wh);
            cr.curve_to(x0, y0 + wh + 18.0, bx - 6.0, by - 24.0, bx - 5.0, by - 4.0);
            cr.line_to(bx + 5.0, by - 4.0);
            cr.curve_to(bx + 6.0, by - 20.0, x0 + ww, y0 + wh + 6.0, x0 + ww, y0 + wh);
            cr.close_path();
            cr.set_source_rgba(ink.0, ink.1, ink.2, 0.14);
            let _ = cr.fill();
            draw_window(cr, &Bar { left: String::new(), right: "IAX".into(), style: Style::Breeze, margin: 4.0 }, (x0, y0, ww, wh), None, (win, view, ink));
        } else {
            // three frames, smaller and lighter towards the button
            for (i, s) in [1.0, 0.62, 0.30].iter().enumerate() {
                let (cw, ch) = (ww * s, wh * s);
                let t = i as f64 / 2.0;
                let cx = x0 + ww / 2.0 + (bx - x0 - ww / 2.0) * t;
                let cy = y0 + wh / 2.0 + (by - 10.0 - y0 - wh / 2.0) * t;
                cr.push_group();
                draw_window(cr, &Bar { left: String::new(), right: if i == 0 { "IAX".into() } else { String::new() }, style: Style::Breeze, margin: 4.0 }, (cx - cw / 2.0, cy - ch / 2.0, cw, ch), None, (win, view, ink));
                let _ = cr.pop_group_to_source();
                let _ = cr.paint_with_alpha([1.0, 0.55, 0.3][i]);
            }
        }
    })
}

// ------------------------------------------------------------------------------- window switcher

/// The apps of the switcher pictures: one colour each (title bar and icon), so a window and its
/// entry in the switcher read as the same thing.
const SW_APPS: [Rgb; 4] = [(0.24, 0.53, 0.92), (0.93, 0.49, 0.22), (0.30, 0.68, 0.44), (0.60, 0.42, 0.86)];
const SW_ACCENT: Rgb = (0.24, 0.53, 0.92);

/// A small window: light body, its app's colour as the title bar, two lines of content.
fn sw_window(cr: &gtk::cairo::Context, (x, y, w, h): (f64, f64, f64, f64), c: Rgb, alpha: f64) {
    cr.push_group();
    let r = (w.min(h) * 0.12).clamp(2.0, 6.0);
    rounded(cr, x, y, w, h, r);
    cr.save().ok();
    cr.clip_preserve();
    cr.set_source_rgb(0.97, 0.97, 0.98);
    let _ = cr.fill();
    let tb = (h * 0.18).max(3.0);
    cr.rectangle(x, y, w, tb);
    cr.set_source_rgb(c.0, c.1, c.2);
    let _ = cr.fill();
    cr.set_source_rgba(0.1, 0.1, 0.12, 0.13);
    for (i, f) in [0.62, 0.44].iter().enumerate() {
        let ly = y + tb + h * 0.16 + i as f64 * h * 0.18;
        if ly + 2.0 < y + h - 2.0 {
            rounded(cr, x + w * 0.12, ly, w * f, (h * 0.07).max(1.5), 1.0);
            let _ = cr.fill();
        }
    }
    cr.restore().ok();
    rounded(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, r);
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.22);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
    let _ = cr.pop_group_to_source();
    let _ = cr.paint_with_alpha(alpha);
}

/// An app icon: a rounded square in the app's colour with a light mark.
fn sw_icon(cr: &gtk::cairo::Context, cx: f64, cy: f64, s: f64, c: Rgb) {
    rounded(cr, cx - s / 2.0, cy - s / 2.0, s, s, s * 0.26);
    cr.set_source_rgb(c.0, c.1, c.2);
    let _ = cr.fill();
    cr.arc(cx, cy, s * 0.2, 0.0, std::f64::consts::TAU);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
    let _ = cr.fill();
}

/// The switcher's own dark, slightly translucent panel.
fn sw_panel(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64) {
    rounded(cr, x, y, w, h, 7.0);
    cr.set_source_rgba(0.12, 0.12, 0.14, 0.92);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.10);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
}

/// The highlight behind the selected entry.
fn sw_selected(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64) {
    rounded(cr, x, y, w, h, 4.0);
    cr.set_source_rgba(SW_ACCENT.0, SW_ACCENT.1, SW_ACCENT.2, 0.38);
    let _ = cr.fill_preserve();
    cr.set_source_rgb(SW_ACCENT.0, SW_ACCENT.1, SW_ACCENT.2);
    cr.set_line_width(1.2);
    let _ = cr.stroke();
}

/// A window title in the switcher: a short light line.
fn sw_caption(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, a: f64) {
    rounded(cr, x, y, w, 3.0, 1.5);
    cr.set_source_rgba(1.0, 1.0, 1.0, a);
    let _ = cr.fill();
}

/// The desk with two windows on it, behind the switcher.
fn sw_desk(cr: &gtk::cairo::Context, w: f64, h: f64) {
    rounded(cr, 0.0, 0.0, w, h, 9.0);
    cr.clip();
    backdrop(cr, w, h);
    sw_window(cr, (w * 0.06, h * 0.10, w * 0.42, h * 0.62), SW_APPS[2], 1.0);
    sw_window(cr, (w * 0.50, h * 0.22, w * 0.44, h * 0.66), SW_APPS[0], 1.0);
}

/// One window-switcher layout (KWin's tabbox) as it shows over the desk.
fn switcher_card(style: &str) -> Painter {
    let style = style.to_string();
    paint(move |cr, w, h| {
        cr.save().ok();
        match style.as_str() {
            // three live thumbnails in a row, icon and title under each
            "grid" => {
                sw_desk(cr, w, h);
                let tw = ((w - 56.0) / 3.0).min(54.0);
                let th = tw * 0.68;
                let (pw, ph) = (3.0 * tw + 4.0 * 8.0, th + 30.0);
                let (px, py) = ((w - pw) / 2.0, (h - ph) / 2.0);
                sw_panel(cr, px, py, pw, ph);
                for (i, &app) in SW_APPS.iter().enumerate().take(3) {
                    let x = px + 8.0 + i as f64 * (tw + 8.0);
                    if i == 1 {
                        sw_selected(cr, x - 4.0, py + 4.0, tw + 8.0, ph - 8.0);
                    }
                    sw_window(cr, (x, py + 8.0, tw, th), app, 1.0);
                    sw_icon(cr, x + tw / 2.0, py + 8.0 + th, 9.0, app);
                    sw_caption(cr, x + tw * 0.2, py + th + 19.0, tw * 0.6, if i == 1 { 0.95 } else { 0.55 });
                }
            }
            // big app icons in a row, the selected one's title under the row
            "icons" => {
                sw_desk(cr, w, h);
                let n = 4;
                let s = ((w - 60.0) / n as f64 - 10.0).min(26.0);
                let (pw, ph) = (n as f64 * (s + 10.0) + 10.0, s + 30.0);
                let (px, py) = ((w - pw) / 2.0, (h - ph) / 2.0);
                sw_panel(cr, px, py, pw, ph);
                for (i, &app) in SW_APPS.iter().enumerate().take(n) {
                    let cx = px + 10.0 + i as f64 * (s + 10.0) + s / 2.0;
                    if i == 1 {
                        sw_selected(cr, cx - s / 2.0 - 4.0, py + 5.0, s + 8.0, s + 8.0);
                    }
                    sw_icon(cr, cx, py + 9.0 + s / 2.0, s, app);
                }
                sw_caption(cr, px + pw * 0.3, py + ph - 11.0, pw * 0.4, 0.95);
            }
            // a small list: icon and title per line
            "compact" => {
                sw_desk(cr, w, h);
                let (pw, row) = ((w * 0.46).clamp(70.0, 120.0), 14.0);
                let ph = 4.0 * row + 10.0;
                let (px, py) = ((w - pw) / 2.0, (h - ph) / 2.0);
                sw_panel(cr, px, py, pw, ph);
                for i in 0..4 {
                    let y = py + 5.0 + i as f64 * row;
                    if i == 1 {
                        sw_selected(cr, px + 4.0, y, pw - 8.0, row);
                    }
                    sw_icon(cr, px + 13.0, y + row / 2.0, 9.0, SW_APPS[i]);
                    sw_caption(cr, px + 23.0, y + row / 2.0 - 1.5, (pw - 34.0) * [0.8, 0.65, 0.9, 0.55][i], if i == 1 { 0.95 } else { 0.6 });
                }
            }
            // a tall list on the left edge; the selected window itself beside it
            "sidebar" => {
                rounded(cr, 0.0, 0.0, w, h, 9.0);
                cr.clip();
                backdrop(cr, w, h);
                let sw = (w * 0.38).clamp(56.0, 110.0);
                sw_window(cr, (sw + (w - sw) * 0.12, h * 0.14, (w - sw) * 0.76, h * 0.72), SW_APPS[1], 1.0);
                cr.rectangle(0.0, 0.0, sw, h);
                cr.set_source_rgba(0.12, 0.12, 0.14, 0.92);
                let _ = cr.fill();
                // each entry: the window's picture, its icon and title under it
                let (row, th) = (30.0, 17.0);
                for i in 0..3 {
                    let y = 3.0 + i as f64 * row;
                    if i == 1 {
                        sw_selected(cr, 3.0, y, sw - 6.0, row - 2.0);
                    }
                    let tw = th * 1.5;
                    sw_window(cr, (sw / 2.0 - tw / 2.0, y + 2.0, tw, th), SW_APPS[i], 1.0);
                    sw_icon(cr, 11.0, y + th + 6.5, 7.0, SW_APPS[i]);
                    sw_caption(cr, 18.0, y + th + 5.0, (sw - 28.0) * [0.8, 0.65, 0.9][i], if i == 1 { 0.95 } else { 0.6 });
                }
            }
            // a carousel: the selected window facing, its neighbours turned away
            "cover" => {
                sw_dim(cr, w, h);
                let (cw, ch) = ((w * 0.34).min(84.0), (h * 0.50).min(54.0));
                let (cx, cy) = (w / 2.0, h * 0.44);
                for (side, i) in [(-1.0, 0usize), (1.0, 2usize)] {
                    cr.save().ok();
                    cr.translate(cx + side * cw * 0.78, cy);
                    // turned away: narrower, the far edge raised (a shear on the vertical)
                    cr.transform(gtk::cairo::Matrix::new(0.55, side * 0.16, 0.0, 0.86, 0.0, 0.0));
                    sw_window(cr, (-cw / 2.0, -ch / 2.0, cw, ch), SW_APPS[i], 0.75);
                    cr.restore().ok();
                }
                sw_window(cr, (cx - cw / 2.0, cy - ch / 2.0, cw, ch), SW_APPS[1], 1.0);
                // the reflection on the floor
                cr.save().ok();
                cr.rectangle(cx - cw / 2.0, cy + ch / 2.0 + 1.0, cw, ch * 0.22);
                cr.clip();
                cr.translate(0.0, 2.0 * (cy + ch / 2.0) + 1.0);
                cr.scale(1.0, -1.0);
                sw_window(cr, (cx - cw / 2.0, cy - ch / 2.0, cw, ch), SW_APPS[1], 0.18);
                cr.restore().ok();
                sw_icon(cr, cx - 16.0, h - 10.0, 9.0, SW_APPS[1]);
                sw_caption(cr, cx - 9.0, h - 11.5, 28.0, 0.95);
            }
            // a deck of cards leaning back, the selected one in front
            "flip" => {
                sw_dim(cr, w, h);
                let (cw, ch) = ((w * 0.32).min(78.0), (h * 0.44).min(48.0));
                // KWin's deck: the front card low on the right, the others up and to the left
                for k in (0..4).rev() {
                    let t = k as f64;
                    cr.save().ok();
                    cr.translate(w * 0.62 - t * 17.0, h * 0.57 - t * 9.0);
                    cr.transform(gtk::cairo::Matrix::new(0.84, 0.16, 0.0, 0.92, 0.0, 0.0));
                    sw_window(cr, (-cw / 2.0, -ch / 2.0, cw, ch), SW_APPS[(k + 1) % 4], 1.0 - t * 0.2);
                    cr.restore().ok();
                }
                sw_icon(cr, w / 2.0 - 16.0, h - 10.0, 9.0, SW_APPS[1]);
                sw_caption(cr, w / 2.0 - 9.0, h - 11.5, 28.0, 0.95);
            }
            _ => sw_desk(cr, w, h),
        }
        cr.restore().ok();
    })
}

/// The full-screen layouts darken the whole desk.
fn sw_dim(cr: &gtk::cairo::Context, w: f64, h: f64) {
    rounded(cr, 0.0, 0.0, w, h, 9.0);
    cr.clip();
    backdrop(cr, w, h);
    cr.set_source_rgba(0.06, 0.06, 0.08, 0.80);
    let _ = cr.paint();
}

/// Two virtual desktops above the switcher: the switcher lists the windows of the current one
/// or of both (the listed desktops outlined).
fn scope_card(all: bool) -> Painter {
    paint(move |cr, w, h| {
        let (_, _, ink) = neutral();
        cr.save().ok();
        rounded(cr, 0.0, 0.0, w, h, 9.0);
        cr.clip();
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.04);
        let _ = cr.paint();
        let dw = ((w - 36.0) / 2.0).min(86.0);
        let dh = (dw * 0.5).min(h * 0.46);
        let gap = 10.0;
        let x0 = (w - 2.0 * dw - gap) / 2.0;
        for d in 0..2 {
            let x = x0 + d as f64 * (dw + gap);
            cr.save().ok();
            rounded(cr, x, 8.0, dw, dh, 5.0);
            cr.clip();
            cr.translate(x, 8.0);
            backdrop(cr, dw, dh);
            sw_window(cr, (dw * 0.08, dh * 0.14, dw * 0.50, dh * 0.70), SW_APPS[2 * d], 1.0);
            sw_window(cr, (dw * 0.44, dh * 0.26, dw * 0.48, dh * 0.66), SW_APPS[2 * d + 1], 1.0);
            cr.restore().ok();
            rounded(cr, x - 1.5, 6.5, dw + 3.0, dh + 3.0, 6.0);
            // the desktops the switcher lists are outlined: the current one, or both
            if d == 0 || all {
                cr.set_source_rgb(SW_ACCENT.0, SW_ACCENT.1, SW_ACCENT.2);
                cr.set_line_width(2.0);
            } else {
                cr.set_source_rgba(ink.0, ink.1, ink.2, 0.25);
                cr.set_line_width(1.0);
            }
            let _ = cr.stroke();
        }
        // the switcher strip: one icon per window it lists
        let n = if all { 4 } else { 2 };
        let s = 12.0;
        let pw = n as f64 * (s + 8.0) + 8.0;
        let (px, py) = ((w - pw) / 2.0, 8.0 + dh + 10.0);
        let ph = (h - py - 6.0).min(s + 10.0);
        sw_panel(cr, px, py, pw, ph);
        for (i, &app) in SW_APPS.iter().enumerate().take(n) {
            sw_icon(cr, px + 8.0 + i as f64 * (s + 8.0) + s / 2.0, py + ph / 2.0, s, app);
        }
        cr.restore().ok();
    })
}

/// While switching: the selected window brought to the front with the others faded, or the
/// windows left as they are.
fn highlight_card(on: bool) -> Painter {
    paint(move |cr, w, h| {
        cr.save().ok();
        rounded(cr, 0.0, 0.0, w, h, 9.0);
        cr.clip();
        backdrop(cr, w, h);
        let wins = [(w * 0.06, h * 0.08, w * 0.40, h * 0.56, 0usize), (w * 0.30, h * 0.16, w * 0.40, h * 0.56, 1), (w * 0.54, h * 0.06, w * 0.40, h * 0.56, 2)];
        // the selected window (the middle app) is the one under the others when nothing changes
        let order: [usize; 3] = if on { [0, 2, 1] } else { [1, 0, 2] };
        for i in order {
            let (x, y, ww, wh, c) = wins[i];
            let a = if on && i != 1 { 0.22 } else { 1.0 };
            sw_window(cr, (x, y, ww, wh), SW_APPS[c], a);
            if on && i != 1 {
                rounded(cr, x + 0.5, y + 0.5, ww - 1.0, wh - 1.0, 5.0);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.55);
                cr.set_line_width(1.0);
                cr.set_dash(&[3.0, 2.0], 0.0);
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }
        }
        let s = 11.0;
        let pw = 3.0 * (s + 8.0) + 8.0;
        let (px, py) = ((w - pw) / 2.0, h - s - 16.0);
        sw_panel(cr, px, py, pw, s + 10.0);
        for (i, &app) in SW_APPS.iter().enumerate().take(3) {
            let cx = px + 8.0 + i as f64 * (s + 8.0) + s / 2.0;
            if i == 1 {
                sw_selected(cr, cx - s / 2.0 - 3.0, py + 2.0, s + 6.0, s + 6.0);
            }
            sw_icon(cr, cx, py + 5.0 + s / 2.0, s, app);
        }
        cr.restore().ok();
    })
}

/// A small GTK window, light or dark.
pub fn gtk_window(cr: &gtk::cairo::Context, w: f64, h: f64, is_dark: bool) {
    let (win, view, ink) = if is_dark { ((0.19, 0.19, 0.20), (0.14, 0.14, 0.15), (0.92, 0.92, 0.92)) } else { ((0.92, 0.92, 0.92), (0.99, 0.99, 0.99), (0.15, 0.15, 0.16)) };
    let ww = (w - 24.0).min(220.0);
    let (x, y, wh) = ((w - ww) / 2.0, 10.0, h - 20.0);
    let bar = Bar { left: String::new(), right: "X".into(), style: Style::Breeze, margin: 4.0 };
    draw_window(cr, &bar, (x, y, ww, wh), None, (win, view, ink));
    rounded(cr, x + 14.0, y + wh - 24.0, 52.0, 14.0, 5.0);
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.12);
    let _ = cr.fill();
    rounded(cr, x + 74.0, y + wh - 22.0, 24.0, 11.0, 5.5);
    cr.set_source_rgb(0.21, 0.52, 0.89);
    let _ = cr.fill();
    cr.arc(x + 92.5, y + wh - 16.5, 4.0, 0.0, std::f64::consts::TAU);
    cr.set_source_rgb(1.0, 1.0, 1.0);
    let _ = cr.fill();
}

/// The colours of the look in use (for the login screen that copies it).
fn current_palette(lc: &LookCtx, tweaks: &[Tweak]) -> Vec<Rgb> {
    lc.currents
        .get("colors")
        .and_then(|c| c.option.as_ref())
        .and_then(|id| tweaks.iter().find(|t| &t.id == id))
        .and_then(|t| t.preview.as_ref())
        .and_then(|p| p.values.get("scheme"))
        .and_then(|s| palette_of(lc, s))
        .or_else(|| known_palette("wallpaper"))
        .unwrap_or_default()
        .into_iter()
        .map(rgb)
        .collect()
}

/// A login screen: a picture, the user's circle, a password field. "Match" in the desktop's
/// colours, Breeze in its blue, the system's own plain.
fn login_card(lc: &LookCtx, tweaks: &[Tweak], matched: bool, breeze: bool) -> Painter {
    let pal = current_palette(lc, tweaks);
    paint(move |cr, w, h| {
        rounded(cr, 0.0, 0.0, w, h, 9.0);
        cr.clip();
        let (top, bottom, field, ink) = if matched && pal.len() >= 5 {
            (pal[1], pal[0], pal[2], pal[4])
        } else if breeze {
            ((0.11, 0.30, 0.45), (0.06, 0.13, 0.22), (0.95, 0.95, 0.96), (1.0, 1.0, 1.0))
        } else {
            ((0.26, 0.27, 0.29), (0.18, 0.19, 0.20), (0.92, 0.92, 0.93), (1.0, 1.0, 1.0))
        };
        let g = gtk::cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
        g.add_color_stop_rgb(0.0, top.0, top.1, top.2);
        g.add_color_stop_rgb(1.0, bottom.0, bottom.1, bottom.2);
        cr.set_source(&g).ok();
        let _ = cr.paint();
        let cx = w / 2.0;
        cr.arc(cx, h * 0.32, 11.0, 0.0, std::f64::consts::TAU);
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.85);
        let _ = cr.fill();
        rounded(cr, cx - 22.0, h * 0.32 + 16.0, 44.0, 5.0, 2.5);
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.8);
        let _ = cr.fill();
        rounded(cr, cx - 40.0, h * 0.32 + 28.0, 80.0, 14.0, if matched { 7.0 } else { 3.0 });
        cr.set_source_rgba(field.0, field.1, field.2, if matched { 0.9 } else { 0.95 });
        let _ = cr.fill();
        for i in 0..5 {
            cr.arc(cx - 30.0 + i as f64 * 7.0, h * 0.32 + 35.0, 1.6, 0.0, std::f64::consts::TAU);
        }
        cr.set_source_rgba(0.2, 0.2, 0.22, 0.8);
        let _ = cr.fill();
    })
}

/// Plasma's splash (a dark screen, a mark and a progress line) or straight to the desktop.
fn splash_card(on: bool) -> Painter {
    paint(move |cr, w, h| {
        rounded(cr, 0.0, 0.0, w, h, 9.0);
        cr.clip();
        if on {
            cr.set_source_rgb(0.12, 0.13, 0.15);
            let _ = cr.paint();
            cr.set_line_width(3.0);
            cr.arc(w / 2.0, h * 0.42, 12.0, 0.0, std::f64::consts::TAU);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.85);
            let _ = cr.stroke();
            rounded(cr, w / 2.0 - 32.0, h * 0.72, 64.0, 3.0, 1.5);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.18);
            let _ = cr.fill();
            rounded(cr, w / 2.0 - 32.0, h * 0.72, 40.0, 3.0, 1.5);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.85);
            let _ = cr.fill();
        } else {
            // the desktop at once
            let (win, view, ink) = neutral();
            backdrop(cr, w, h);
            cr.rectangle(0.0, h - 11.0, w, 11.0);
            cr.set_source_rgba(win.0, win.1, win.2, 0.95);
            let _ = cr.fill();
            draw_window(cr, &Bar { left: String::new(), right: "IAX".into(), style: Style::Breeze, margin: 4.0 }, (w * 0.18, 10.0, w * 0.5, h * 0.55), None, (win, view, ink));
        }
    })
}

/// The boot screen: black, with the PC maker's logo and a spinner (bgrt), CachyOS's mark (still or
/// with its motion), or only a spinner.
fn boot_card(theme: &str) -> Painter {
    let theme = theme.to_string();
    paint(move |cr, w, h| {
        rounded(cr, 0.0, 0.0, w, h, 9.0);
        cr.clip();
        cr.set_source_rgb(0.0, 0.0, 0.0);
        let _ = cr.paint();
        let (cx, cy) = (w / 2.0, h * 0.42);
        let spinner = |cr: &gtk::cairo::Context, x: f64, y: f64, r: f64| {
            for i in 0..8 {
                let a = i as f64 * std::f64::consts::TAU / 8.0;
                cr.arc(x + r * a.cos(), y + r * a.sin(), 1.6, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.25 + 0.09 * i as f64);
                let _ = cr.fill();
            }
        };
        match theme.as_str() {
            "bgrt" => {
                // the maker's logo: a plain mark in the firmware's place
                rounded(cr, cx - 26.0, cy - 14.0, 52.0, 22.0, 4.0);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.85);
                let _ = cr.fill();
                spinner(cr, cx, h * 0.80, 6.0);
            }
            "spinner" => spinner(cr, cx, h / 2.0, 9.0),
            t => {
                // CachyOS teal: a ring with a gap, its motion as trailing arcs
                cr.set_line_width(4.0);
                cr.arc(cx, cy + 4.0, 15.0, 0.9, 5.6);
                cr.set_source_rgb(0.09, 0.78, 0.70);
                let _ = cr.stroke();
                if t.ends_with("bootanimation") {
                    cr.set_line_width(2.0);
                    for (i, r) in [21.0, 26.0].iter().enumerate() {
                        cr.arc(cx, cy + 4.0, *r, 3.6 + i as f64 * 0.4, 5.4);
                        cr.set_source_rgba(0.09, 0.78, 0.70, 0.5 - i as f64 * 0.2);
                        let _ = cr.stroke();
                    }
                }
            }
        }
    })
}

/// How an application or Plasma style looks: its colours and how round it is.
pub struct StyleLook {
    pal: (Rgb, Rgb, Rgb, Rgb),
    radius: f64,
    plasma: bool,
}

fn style_look(kind: &str, style: &str, theme: &str) -> StyleLook {
    let c = |r: u8, g: u8, b: u8| rgb((r, g, b));
    // window, raised, accent, text
    let (pal, radius) = match (kind, style, theme) {
        (_, "kvantum", "KvArcDark") => ((c(56, 60, 74), c(64, 69, 82), c(82, 148, 226), c(211, 218, 227)), 3.0),
        (_, "kvantum", "KvGnomeDark") => ((c(36, 36, 36), c(48, 48, 48), c(53, 132, 228), c(238, 238, 236)), 6.0),
        (_, "kvantum", "KvMojave") => ((c(40, 40, 40), c(56, 56, 56), c(10, 132, 255), c(230, 230, 230)), 6.0),
        (_, "kvantum", "MateriaDark") => ((c(33, 33, 33), c(48, 48, 48), c(130, 177, 255), c(240, 240, 240)), 2.0),
        (_, "kvantum", _) => ((c(232, 232, 232), c(248, 248, 248), c(51, 122, 183), c(40, 40, 40)), 4.0),
        ("plasma", _, "default") => ((c(239, 240, 241), c(252, 252, 252), c(61, 174, 233), c(35, 38, 41)), 4.0),
        ("plasma", _, "breeze-dark") => ((c(32, 35, 38), c(41, 44, 48), c(61, 174, 233), c(252, 252, 252)), 4.0),
        ("plasma", _, "klassy-dark") => ((c(30, 31, 34), c(44, 45, 49), c(88, 140, 222), c(232, 232, 232)), 8.0),
        ("plasma", _, _) => ((c(35, 38, 43), c(45, 49, 55), c(42, 130, 218), c(240, 240, 240)), 7.0),
        (_, "Darkly", _) => ((c(35, 38, 43), c(45, 49, 55), c(42, 130, 218), c(240, 240, 240)), 10.0),
        (_, "Klassy", _) => ((c(30, 31, 34), c(44, 45, 49), c(88, 140, 222), c(232, 232, 232)), 9.0),
        _ => ((c(32, 35, 38), c(41, 44, 48), c(61, 174, 233), c(252, 252, 252)), 3.0),
    };
    StyleLook { pal, radius, plasma: kind == "plasma" }
}

/// Controls in a style: a button, a check box, a slider and a field (application style), or a
/// panel with a pop-up (Plasma style).
fn widgets_card(s: &StyleLook) -> Painter {
    let (win, raised, accent, ink) = s.pal;
    let (r, plasma) = (s.radius, s.plasma);
    paint(move |cr, w, h| paint_widgets(cr, w, h, (win, raised, accent, ink), r, plasma))
}

/// Controls (or a Plasma pop-up over its panel) in colours (window, raised, accent, text) and a
/// corner radius.
pub fn paint_widgets(cr: &gtk::cairo::Context, w: f64, h: f64, (win, raised, accent, ink): (Rgb, Rgb, Rgb, Rgb), r: f64, plasma: bool) {
    {
        rounded(cr, 0.0, 0.0, w, h, 9.0);
        cr.clip();
        if plasma {
            backdrop(cr, w, h);
            // a pop-up over the panel
            let (px, py, pw, ph) = (w * 0.22, 8.0, w * 0.56, h - 30.0);
            rounded(cr, px, py, pw, ph, r);
            cr.set_source_rgba(win.0, win.1, win.2, 0.96);
            let _ = cr.fill();
            for i in 0..3 {
                let ly = py + 10.0 + i as f64 * 14.0;
                if i == 0 {
                    rounded(cr, px + 6.0, ly - 3.0, pw - 12.0, 12.0, r.min(4.0));
                    cr.set_source_rgba(accent.0, accent.1, accent.2, 0.35);
                    let _ = cr.fill();
                }
                rounded(cr, px + 12.0, ly, 8.0, 6.0, 2.0);
                cr.set_source_rgb(accent.0, accent.1, accent.2);
                let _ = cr.fill();
                rounded(cr, px + 26.0, ly, pw * 0.5, 6.0, 3.0);
                cr.set_source_rgba(ink.0, ink.1, ink.2, 0.7);
                let _ = cr.fill();
            }
            cr.rectangle(0.0, h - 16.0, w, 16.0);
            cr.set_source_rgba(win.0, win.1, win.2, 0.98);
            let _ = cr.fill();
            for i in 0..5 {
                rounded(cr, w / 2.0 - 40.0 + i as f64 * 17.0, h - 12.0, 9.0, 9.0, 2.5);
                cr.set_source_rgba(ink.0, ink.1, ink.2, if i == 1 { 0.9 } else { 0.45 });
                let _ = cr.fill();
            }
            return;
        }
        cr.set_source_rgb(win.0, win.1, win.2);
        let _ = cr.paint();
        let x = 14.0;
        // a button and a default button
        rounded(cr, x, 12.0, 54.0, 18.0, r);
        cr.set_source_rgb(raised.0, raised.1, raised.2);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.18);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        rounded(cr, x + 62.0, 12.0, 54.0, 18.0, r);
        cr.set_source_rgb(accent.0, accent.1, accent.2);
        let _ = cr.fill();
        // a check box, ticked, and its label
        rounded(cr, x, 40.0, 13.0, 13.0, (r * 0.5).min(4.0));
        cr.set_source_rgb(accent.0, accent.1, accent.2);
        let _ = cr.fill();
        cr.move_to(x + 3.0, 46.5);
        cr.line_to(x + 5.5, 49.5);
        cr.line_to(x + 10.0, 43.5);
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.set_line_width(1.6);
        let _ = cr.stroke();
        rounded(cr, x + 20.0, 44.0, 60.0, 5.0, 2.5);
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.6);
        let _ = cr.fill();
        // a slider
        let sw = (w - 2.0 * x).min(170.0);
        rounded(cr, x, 68.0, sw, 4.0, 2.0);
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.2);
        let _ = cr.fill();
        rounded(cr, x, 68.0, sw * 0.6, 4.0, 2.0);
        cr.set_source_rgb(accent.0, accent.1, accent.2);
        let _ = cr.fill();
        cr.arc(x + sw * 0.6, 70.0, 6.0, 0.0, std::f64::consts::TAU);
        cr.set_source_rgb(raised.0.max(0.85), raised.1.max(0.85), raised.2.max(0.85));
        let _ = cr.fill();
    }
}

/// The small picture at the start of a group's row on the Look page: the option in effect, so the
/// page reads at a glance with every group closed. Empty (but the same size) when the value is not
/// one of the options.
/// `by_hand`: a value set outside these options — (preview kind, value, sample): a font family or
/// an icon theme still shows as itself.
pub fn group_thumb(lc: &LookCtx, t: Option<&Tweak>, tweaks: &[Tweak], by_hand: Option<(&str, &str, &str)>) -> gtk::Widget {
    const W: i32 = 64;
    const H: i32 = 40;
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.add_css_class("group-thumb");
    holder.set_size_request(W, H);
    holder.set_valign(gtk::Align::Center);
    holder.set_overflow(gtk::Overflow::Hidden);
    holder.set_direction(gtk::TextDirection::Ltr);
    let sample = |family: &str, kind: &str| {
        let text = match kind {
            "code" => "{ }",
            "arabic" => "أب",
            _ => "Aa",
        };
        let l = gtk::Label::new(Some(text));
        l.set_attributes(Some(&font_attrs(family, 15.0)));
        l.add_css_class("specimen");
        l.set_vexpand(true);
        l.set_valign(gtk::Align::Center);
        l
    };
    let Some(t) = t else {
        match by_hand {
            Some(("font", family, kind)) => holder.append(&sample(family, kind)),
            Some(("icons", theme, _)) if lc.has_icons(theme) => {
                if is_dark_theme(theme) {
                    holder.add_css_class("on-dark");
                }
                holder.append(&icon_pair(theme));
            }
            _ => {}
        }
        return holder.upcast();
    };
    let Some(p) = t.preview.as_ref() else { return holder.upcast() };
    let v = |k: &str| p.values.get(k).map(String::as_str).unwrap_or("");
    let child: Option<gtk::Widget> = match p.kind.as_str() {
        "font" => Some(sample(v("family"), v("sample")).upcast()),
        "font-size" => {
            let l = gtk::Label::new(Some("Aa"));
            l.set_attributes(Some(&font_attrs(&ui_family(lc, tweaks), v("size").parse::<f64>().unwrap_or(10.0) * 1.35)));
            l.add_css_class("specimen");
            Some(l.upcast())
        }
        "icons" if lc.has_icons(v("theme")) => {
            // a dark theme's light glyphs on a dark tile: on the light card they were invisible
            if is_dark_theme(v("theme")) {
                holder.add_css_class("on-dark");
            }
            Some(icon_pair(v("theme")).upcast())
        }
        "cursor" | "cursor-size" => {
            let theme = if p.kind == "cursor" { Some(v("theme").to_string()) } else { lc.current_cursor.clone() };
            let want: u32 = if p.kind == "cursor" { 24 } else { v("size").parse().unwrap_or(24) };
            theme.and_then(|th| lc.cursors.get(&th)).and_then(|r| r.first()).and_then(|imgs| nearest(imgs, want)).map(|c| {
                let pic = gtk::Picture::for_paintable(&cursor_texture(c));
                let px = (want as i32).min(H - 4);
                pic.set_size_request(px, px);
                pic.set_can_shrink(true);
                pic.upcast()
            })
        }
        _ => painter(lc, t, tweaks).map(|pt| {
            let d = gtk::DrawingArea::new();
            d.set_content_width(W);
            d.set_content_height(H);
            d.set_draw_func(move |_, cr, w, h| {
                // the card's drawing, scaled down from the stage's height
                let s = h as f64 / STAGE_H as f64;
                cr.scale(s, s);
                pt(cr, w as f64 / s, h as f64 / s);
            });
            d.upcast()
        }),
    };
    if let Some(c) = child {
        c.set_vexpand(true);
        c.set_valign(gtk::Align::Center);
        c.set_halign(gtk::Align::Center);
        holder.append(&c);
    }
    holder.upcast()
}

/// A dark icon theme (light glyphs): breeze-dark, Papirus-Dark, klassy-dark…
fn is_dark_theme(theme: &str) -> bool {
    let t = theme.to_lowercase();
    t.ends_with("-dark") || t.ends_with("_dark") || t.ends_with("dark")
}

/// A folder and a document icon of a theme, side by side.
fn icon_pair(theme: &str) -> gtk::Box {
    let it = gtk::IconTheme::new();
    it.set_theme_name(Some(theme));
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    b.set_vexpand(true);
    b.set_valign(gtk::Align::Center);
    b.set_halign(gtk::Align::Center);
    for (name, fb) in ICONS.iter().take(2) {
        let pi = it.lookup_icon(name, fb, 22, 2, gtk::TextDirection::Ltr, gtk::IconLookupFlags::empty());
        let i = gtk::Image::from_paintable(Some(&pi));
        i.set_pixel_size(22);
        b.append(&i);
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// KDE's default layout (menu and all-desktops left; help, minimise, maximise, close right)
    /// in a narrow option card: the right group ran over the left one ("■? • –  □ ×").
    #[test]
    fn button_groups_never_overlap() {
        for style in [Style::Win11, Style::Pills, Style::Circles, Style::Breeze] {
            for width in [120.0, 170.0, 400.0] {
                let bar = Bar { left: "MS".into(), right: "HIAX".into(), style, margin: 7.0 };
                let r = button_rects(&bar, width, 30.0);
                let left_end = r.iter().take(2).map(|b| b.1 + b.3).fold(0.0, f64::max);
                let right_start = r.iter().skip(2).map(|b| b.1).fold(f64::MAX, f64::min);
                assert!(left_end < right_start, "{style:?} at {width}: {left_end} >= {right_start}");
            }
        }
    }
}
