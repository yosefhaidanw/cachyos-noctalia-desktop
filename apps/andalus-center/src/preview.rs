//! Previews of look options (docs/14 §7): font specimens, icon grids, a title-bar mock with the
//! window buttons, colour swatches, cursor samples, a terminal and a translucency sample, and the
//! small screens of the preset cards. Installed fonts and themes are shown live; others from the
//! images in data/appearance/previews (made in a VM by scripts/render-look-previews.sh). An option
//! whose preview kind is unknown simply has none.
use crate::lookdata::{CursorImg, LookCtx};
use adw::prelude::*;
use andalus_core::tweaks::Tweak;
use gtk::{gdk, glib, pango};
use std::cell::Cell;
use std::rc::Rc;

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
fn asset_texture(lc: &LookCtx, rel: &str) -> Option<gdk::Texture> {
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
fn ui_family(lc: &LookCtx, tweaks: &[Tweak]) -> String {
    lc.currents
        .get("ui-font")
        .and_then(|c| c.option.as_ref())
        .and_then(|id| tweaks.iter().find(|t| &t.id == id))
        .and_then(|t| t.preview.as_ref())
        .and_then(|p| p.values.get("family").cloned())
        .unwrap_or_else(|| "Noto Sans".into())
}

/// The preview of a look option, if its kind has one.
pub fn for_option(lc: &LookCtx, t: &Tweak, tweaks: &[Tweak]) -> Option<gtk::Widget> {
    let p = t.preview.as_ref()?;
    let v = |k: &str| p.values.get(k).map(String::as_str).unwrap_or("");
    Some(match p.kind.as_str() {
        "font" => font_specimen(lc, v("family"), v("sample")),
        "font-size" => {
            let size: f64 = v("size").parse().unwrap_or(10.0);
            let fam = ui_family(lc, tweaks);
            let l = gtk::Label::new(Some(SAMPLE_UI));
            l.set_xalign(0.0);
            ltr_at_start(&l);
            l.set_ellipsize(pango::EllipsizeMode::End);
            l.set_attributes(Some(&font_attrs(&fam, size * 1.25)));
            l.add_css_class("specimen");
            l.upcast()
        }
        "icons" => icon_grid(lc, v("theme")),
        // the buttons always sit on the right: the macOS circles too (docs/14 §13.10)
        "buttons" if v("style") == "circles" => titlebar(Bar { left: String::new(), right: "IAX".into(), style: Style::Circles, margin: 7.0 }),
        "buttons" if !v("style").is_empty() => titlebar(Bar { left: "M".into(), right: "IAX".into(), style: Style::from(v("style")), margin: 7.0 }),
        "buttons" => titlebar(Bar { left: v("left").into(), right: v("right").into(), style: if v("left").contains('X') { Style::Circles } else { Style::Win11 }, margin: 7.0 }),
        "decoration" => titlebar(Bar { left: "M".into(), right: "IAX".into(), style: if v("theme") == "Breeze" { Style::Breeze } else { Style::Win11 }, margin: 7.0 }),
        "titlebar" => titlebar(Bar { left: "M".into(), right: "IAX".into(), style: Style::Win11, margin: v("margin").parse().unwrap_or(7.0) }),
        "colors" => swatches(lc, v("scheme")),
        "cursor" => cursor_row(lc, v("theme")),
        "cursor-size" => cursor_sizes(lc, v("size").parse().unwrap_or(24)),
        "terminal" => glass(v("opacity").parse().unwrap_or(1.0), true),
        "blur" => glass(
            match v("strength") {
                "0" => 0.97,
                "default" => 0.82,
                _ => 0.68,
            },
            false,
        ),
        "gtk" => mini_window(v("theme").to_lowercase().contains("dark")),
        _ => return None,
    })
}

pub fn font_attrs(family: &str, size: f64) -> pango::AttrList {
    let attrs = pango::AttrList::new();
    let mut fd = pango::FontDescription::new();
    fd.set_family(family);
    fd.set_size((size * pango::SCALE as f64) as i32);
    attrs.insert(pango::AttrFontDesc::new(&fd));
    attrs
}

/// A font specimen: the sample in the candidate font itself (live when installed, else its
/// pre-rendered image; without either, a note).
pub fn font_specimen(lc: &LookCtx, family: &str, sample: &str) -> gtk::Widget {
    let (text, size, arabic) = match sample {
        "code" => (SAMPLE_CODE, 12.5, false),
        "arabic" => (SAMPLE_AR, 16.0, true),
        _ => (SAMPLE_UI, 13.5, false),
    };
    if lc.has_font(family) || lc.force_live {
        return specimen_label(family, text, size, arabic).upcast();
    }
    if let Some(tex) = asset_texture(lc, &asset_path("fonts", family)) {
        return picture(&tex, "specimen-img").upcast();
    }
    note(crate::i18n::tr("look.preview_later")).upcast()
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

fn cursor_texture(c: &CursorImg) -> gdk::Texture {
    gdk::MemoryTexture::new(c.width as i32, c.height as i32, gdk::MemoryFormat::B8g8r8a8Premultiplied, &glib::Bytes::from(&c.pixels[..]), (c.width * 4) as usize).upcast()
}

/// The image of the size nearest `want` (its natural size is the cursor's size on screen).
fn nearest(imgs: &[CursorImg], want: u32) -> Option<&CursorImg> {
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

/// The pointer in use at one size.
pub fn cursor_sizes(lc: &LookCtx, size: u32) -> gtk::Widget {
    let Some(imgs) = lc.current_cursor.as_ref().and_then(|t| lc.cursors.get(t)).and_then(|r| r.first()) else {
        return note(crate::i18n::tr("look.preview_none")).upcast();
    };
    let Some(c) = nearest(imgs, size) else { return note(crate::i18n::tr("look.preview_none")).upcast() };
    let p = gtk::Picture::for_paintable(&cursor_texture(c));
    // drawn at the size it will have on screen
    let px = size as i32;
    p.set_size_request(px, px);
    p.set_can_shrink(true);
    p.set_halign(gtk::Align::Start);
    p.upcast()
}

fn dark() -> bool {
    adw::StyleManager::default().is_dark()
}

type Rgb = (f64, f64, f64);

fn rgb(c: (u8, u8, u8)) -> Rgb {
    (c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0)
}

/// Colours of the schemes the data names, for when the .colors file is not on this PC: window,
/// view, button, selection, text.
fn known_palette(scheme: &str) -> Option<Vec<(u8, u8, u8)>> {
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

/// Five swatches: window, view, button, selection, text.
pub fn swatches(lc: &LookCtx, scheme: &str) -> gtk::Widget {
    let Some(pal) = palette_of(lc, scheme) else { return note(crate::i18n::tr("look.preview_none")).upcast() };
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    ltr_at_start(&b);
    for c in pal {
        let d = gtk::DrawingArea::new();
        d.set_content_width(30);
        d.set_content_height(30);
        d.set_draw_func(move |_, cr, w, h| {
            let (r, g, bl) = rgb(c);
            rounded(cr, 0.5, 0.5, w as f64 - 1.0, h as f64 - 1.0, 8.0);
            cr.set_source_rgb(r, g, bl);
            let _ = cr.fill_preserve();
            let a = if dark() { (1.0, 0.16) } else { (0.0, 0.16) };
            cr.set_source_rgba(a.0, a.0, a.0, a.1);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        });
        b.append(&d);
    }
    if scheme == "wallpaper" {
        let l = note(crate::i18n::tr("look.from_wallpaper"));
        l.set_valign(gtk::Align::Center);
        l.set_margin_start(6);
        b.append(&l);
    }
    b.upcast()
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
    let mut v = vec![];
    let mut x = pad;
    for c in bar.left.chars() {
        let w = if c == 'M' && bar.style == Style::Win11 { 34.0 } else { bw };
        v.push((c, x, y, w, bh));
        x += w + gap;
    }
    let mut x = width - pad;
    for c in bar.right.chars().rev() {
        let w = if c == 'M' && bar.style == Style::Win11 { 34.0 } else { bw };
        x -= w;
        v.push((c, x, y, w, bh));
        x -= gap;
    }
    v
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

fn neutral() -> (Rgb, Rgb, Rgb) {
    if dark() {
        ((0.17, 0.17, 0.18), (0.13, 0.13, 0.14), (0.93, 0.93, 0.93))
    } else {
        ((0.95, 0.95, 0.95), (1.0, 1.0, 1.0), (0.11, 0.11, 0.12))
    }
}

/// A window with the buttons of `bar`; the close button turns red under the pointer. Never
/// mirrored: KWin keeps the buttons on their side in a right-to-left session (docs/14 §8).
pub fn titlebar(bar: Bar) -> gtk::Widget {
    let d = gtk::DrawingArea::new();
    d.set_content_height(30 + 2 * (bar.margin as i32 - 7) + 40);
    d.set_content_width(300);
    d.set_size_request(300, -1);
    d.set_halign(gtk::Align::Start);
    d.add_css_class("titlebar-mock");
    let hover: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
    let h2 = hover.clone();
    d.set_draw_func(move |_, cr, w, h| {
        let (win, view, ink) = neutral();
        draw_window(cr, &bar, (0.0, 0.0, w as f64, h as f64), h2.get(), (win, view, ink));
    });
    let m = gtk::EventControllerMotion::new();
    let (h3, d3) = (hover.clone(), d.clone());
    m.connect_motion(move |_, x, y| {
        h3.set(Some((x, y)));
        d3.queue_draw();
    });
    let (h4, d4) = (hover, d.clone());
    m.connect_leave(move |_| {
        h4.set(None);
        d4.queue_draw();
    });
    d.add_controller(m);
    d.upcast()
}

/// A terminal (or a panel) over a busy background, at an opacity.
pub fn glass(opacity: f64, terminal: bool) -> gtk::Widget {
    let d = gtk::DrawingArea::new();
    d.set_content_width(260);
    d.set_content_height(84);
    d.set_halign(gtk::Align::Start);
    d.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        rounded(cr, 0.5, 0.5, w - 1.0, h - 1.0, 9.0);
        cr.clip();
        // a wallpaper: soft diagonal bands
        let g = gtk::cairo::LinearGradient::new(0.0, 0.0, w, h);
        g.add_color_stop_rgb(0.0, 0.83, 0.55, 0.36);
        g.add_color_stop_rgb(0.5, 0.42, 0.47, 0.70);
        g.add_color_stop_rgb(1.0, 0.20, 0.36, 0.42);
        cr.set_source(&g).ok();
        let _ = cr.paint();
        for i in 0..6 {
            cr.arc(30.0 + i as f64 * 48.0, 20.0 + (i % 2) as f64 * 40.0, 16.0, 0.0, std::f64::consts::TAU);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
            let _ = cr.fill();
        }
        let (x, y, pw, ph) = (18.0, 12.0, w - 36.0, h - 24.0);
        rounded(cr, x, y, pw, ph, 8.0);
        cr.set_source_rgba(0.08, 0.08, 0.09, opacity);
        let _ = cr.fill();
        if terminal {
            for (i, lw) in [0.55, 0.35, 0.68].iter().enumerate() {
                let ly = y + 12.0 + i as f64 * 13.0;
                cr.set_source_rgba(0.55, 0.85, 0.6, 0.95);
                rounded(cr, x + 12.0, ly, 8.0, 6.0, 2.0);
                let _ = cr.fill();
                cr.set_source_rgba(0.92, 0.92, 0.92, 0.9);
                rounded(cr, x + 24.0, ly, (pw - 40.0) * lw, 6.0, 3.0);
                let _ = cr.fill();
            }
        } else {
            for i in 0..4 {
                cr.set_source_rgba(0.92, 0.92, 0.92, 0.85);
                rounded(cr, x + 14.0 + i as f64 * 34.0, y + ph / 2.0 - 9.0, 18.0, 18.0, 5.0);
                let _ = cr.fill();
            }
        }
    });
    d.upcast()
}

/// A small window in a light or dark GTK theme.
pub fn mini_window(is_dark: bool) -> gtk::Widget {
    let d = gtk::DrawingArea::new();
    d.set_content_width(200);
    d.set_content_height(70);
    d.set_halign(gtk::Align::Start);
    d.set_draw_func(move |_, cr, w, h| {
        let (win, view, ink) = if is_dark { ((0.19, 0.19, 0.20), (0.14, 0.14, 0.15), (0.92, 0.92, 0.92)) } else { ((0.92, 0.92, 0.92), (0.99, 0.99, 0.99), (0.15, 0.15, 0.16)) };
        let bar = Bar { left: String::new(), right: "X".into(), style: Style::Breeze, margin: 4.0 };
        draw_window(cr, &bar, (0.0, 0.0, w as f64, h as f64), None, (win, view, ink));
        // a button and a switch
        rounded(cr, 14.0, h as f64 - 26.0, 52.0, 16.0, 5.0);
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.12);
        let _ = cr.fill();
        rounded(cr, 76.0, h as f64 - 24.0, 26.0, 12.0, 6.0);
        cr.set_source_rgb(0.21, 0.52, 0.89);
        let _ = cr.fill();
    });
    d.upcast()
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
