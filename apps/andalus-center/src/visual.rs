//! How a tweak is shown (pages/tweakrow.rs): a small picture of what it gives (drawn like the
//! Desktop look previews, or the setting's icon), one short line instead of the whole description,
//! and the facts that matter before applying (a password, packages, no way back) as small marks.
//! The long description, the notes and every risk stay one click away ("Details").
//! Presentation only: what a tweak does and how its state is read are in andalus-core.
use crate::preview::{self, rounded, Bar, Rgb, Style};
use crate::widgets::label;
use adw::prelude::*;
use andalus_core::tweaks::Tweak;
use gtk::gdk;

pub fn load_css() {
    let Some(d) = gdk::Display::default() else { return };
    let p = gtk::CssProvider::new();
    p.load_from_string(include_str!("look6.css"));
    gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 13);
}

/// The thumbnail's size.
const TW: i32 = 104;
const TH: i32 = 64;

/// The one line under a tweak's name: `tws.<id>` in the UI language, else the first sentence of
/// its description (a tweak added later still reads well).
pub fn short(t: &Tweak) -> String {
    if let Some(s) = crate::i18n::try_tr(&format!("tws.{}", t.id)) {
        return s.to_string();
    }
    let d = t.description_in(crate::i18n::lang());
    let end = d.find(". ").or_else(|| d.find("؛ ")).or_else(|| d.find(": ")).map(|i| i + 1).unwrap_or(d.len());
    d[..end].trim_end_matches(['.', ':']).to_string()
}

/// The setting's own icon (bundled symbolic icons), for the tweaks without a picture.
fn icon_of(t: &Tweak) -> &'static str {
    let name = match t.id.as_str() {
        "ntsync" | "gamemode-group" => "input-gaming",
        "firewall-lan-sharing" => "security-high",
        "bluetooth" => "bluetooth",
        "drivers" => "computer",
        "hello-autostart-off" => "system-run",
        "remove-orphans" => "edit-clear-all",
        "brave-debloat" | "brave-user" => "web-browser",
        "launcher-cleanup" => "view-grid",
        "default-apps" => "document-open",
        "icon-overrides" => "applications-graphics",
        "andalus-desktop-app" => "preferences-desktop-appearance",
        "kde-desktop-basics" => "input-keyboard",
        _ => match t.category.as_str() {
            "performance" => "power-profile-performance",
            "gaming" => "input-gaming",
            "security" => "security-high",
            "devices" | "drivers" => "video-display",
            "maintenance" => "edit-clear-all",
            "browser" => "web-browser",
            "input" => "input-mouse",
            "desktop" => "preferences-desktop-appearance",
            _ => "preferences-system",
        },
    };
    // a static table: the names above are all bundled as studio-<name>-symbolic
    match name {
        "input-gaming" => "studio-input-gaming-symbolic",
        "security-high" => "studio-security-high-symbolic",
        "bluetooth" => "studio-bluetooth-symbolic",
        "computer" => "studio-computer-symbolic",
        "system-run" => "studio-system-run-symbolic",
        "edit-clear-all" => "studio-edit-clear-all-symbolic",
        "web-browser" => "studio-web-browser-symbolic",
        "view-grid" => "studio-view-grid-symbolic",
        "document-open" => "studio-document-open-symbolic",
        "applications-graphics" => "studio-applications-graphics-symbolic",
        "preferences-desktop-appearance" => "studio-preferences-desktop-appearance-symbolic",
        "input-keyboard" => "studio-input-keyboard-symbolic",
        "power-profile-performance" => "studio-power-profile-performance-symbolic",
        "video-display" => "studio-video-display-symbolic",
        "input-mouse" => "studio-input-mouse-symbolic",
        _ => "studio-preferences-system-symbolic",
    }
}

/// The thumbnail at the start of a tweak's row.
pub fn thumb(t: &Tweak) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.add_css_class("tw-thumb");
    holder.set_size_request(TW, TH);
    holder.set_valign(gtk::Align::Start);
    holder.set_overflow(gtk::Overflow::Hidden);
    let w = picture(t).unwrap_or_else(|| {
        let i = gtk::Image::from_icon_name(icon_of(t));
        i.set_pixel_size(24);
        i.upcast()
    });
    w.set_vexpand(true);
    w.set_valign(gtk::Align::Center);
    w.set_halign(gtk::Align::Center);
    if w.has_css_class("tw-on-dark") {
        holder.add_css_class("on-dark");
    }
    holder.append(&w);
    // a picture of the desktop: never mirrored
    holder.set_direction(gtk::TextDirection::Ltr);
    holder.upcast()
}

/// A drawing at the thumbnail's size; `f` draws at 1/0.62 of it (the look previews' scale).
fn mini(f: impl Fn(&gtk::cairo::Context, f64, f64) + 'static) -> gtk::Widget {
    let d = gtk::DrawingArea::new();
    d.set_content_width(TW);
    d.set_content_height(TH);
    d.set_draw_func(move |_, cr, w, h| {
        let s = 0.62;
        rounded(cr, 0.0, 0.0, w as f64, h as f64, 9.0);
        cr.clip();
        cr.scale(s, s);
        f(cr, w as f64 / s, h as f64 / s);
    });
    d.upcast()
}

fn keycap(text: &str) -> gtk::Label {
    let l = label(text, &["keycap"]);
    l.set_direction(gtk::TextDirection::Ltr);
    l
}

/// A row of key caps, "+" between them.
fn keys(caps: &[&str]) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    for (i, k) in caps.iter().enumerate() {
        if i > 0 {
            b.append(&label("+", &["dim", "caption"]));
        }
        b.append(&keycap(k));
    }
    b.upcast()
}

/// A text sample in a font (the app's own font stands in when it is not installed).
fn specimen(family: &str, text: &str, size: f64) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_attributes(Some(&preview::font_attrs(family, size)));
    l.add_css_class("specimen");
    l
}

fn desk_window(cr: &gtk::cairo::Context, w: f64, h: f64, pal: &[Rgb], bar: Bar, floating: bool) {
    preview::backdrop(cr, w, h);
    let (win, view, ink) = (pal[0], pal[1], pal[4]);
    if floating {
        rounded(cr, w * 0.22, h - 17.0, w * 0.56, 12.0, 6.0);
    } else {
        cr.rectangle(0.0, h - 13.0, w, 13.0);
    }
    cr.set_source_rgba(win.0, win.1, win.2, 0.92);
    let _ = cr.fill();
    preview::draw_window(cr, &bar, (w * 0.12, h * 0.1, w * 0.62, h * 0.62), None, (win, view, ink));
}

fn palette(name: &str) -> Vec<Rgb> {
    preview::known_palette(name).unwrap_or_default().into_iter().map(preview::rgb).collect()
}

/// The pictures: what the desktop looks like after the tweak, a gauge, a chart, keys.
fn picture(t: &Tweak) -> Option<gtk::Widget> {
    let win11 = || Bar { left: "M".into(), right: "IAX".into(), style: Style::Win11, margin: 7.0 };
    Some(match t.id.as_str() {
        "performance-power" => mini(gauge),
        "cachyos-services" => mini(priorities),
        "mangohud-config" => mini(overlay),
        "gpu-control-lact" => mini(fan_curve),
        "kde-look" => {
            let pal = palette("Darkly");
            mini(move |cr, w, h| desk_window(cr, w, h, &pal, win11(), false))
        }
        "andalus-desktop" | "kde-settings" => {
            let pal = palette("wallpaper");
            mini(move |cr, w, h| desk_window(cr, w, h, &pal, win11(), true))
        }
        "noctalia-shell" => mini(shell_bar),
        "kwin-effects" => mini(|cr, w, h| preview::paint_blur(cr, w, h, 2.5)),
        "window-decoration" => mini(move |cr, w, h| {
            let (win, view, ink) = preview::neutral();
            preview::draw_window(cr, &win11(), (12.0, 14.0, w - 24.0, h - 28.0), None, (win, view, ink));
        }),
        "desktop-dotfiles" => {
            let t = preview::TermLook::andalus();
            mini(move |cr, w, h| preview::paint_terminal(cr, w, h, &t))
        }
        "gtk-apps-match" => mini(|cr, w, h| preview::gtk_window(cr, w, h, true)),
        "andalus-wallpapers" => mini(frames),
        "desktop-menu" => mini(context_menu),
        "kde-fonts" => {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            b.append(&specimen("Inter", "Aa", 20.0));
            b.append(&specimen("JetBrainsMono Nerd Font", "{ }", 16.0));
            b.upcast()
        }
        "arabic-font" => specimen("Noto Naskh Arabic", "أبجد", 20.0).upcast(),
        "windows-shortcuts" => {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
            v.append(&keys(&["Win", "E"]));
            v.append(&keys(&["Win", "D"]));
            v.upcast()
        }
        "keyd-win-search" => keys(&["Win"]),
        // the dark variant's light icons, on dark
        "win11-icons" => {
            let w = win11_icons();
            w.add_css_class("tw-on-dark");
            w
        }
        _ => return None,
    })
}

/// Three Win11 icons: live when the theme is installed, else cut from its pre-rendered preview
/// (data/appearance/previews/icons: twelve 32 px icons 10 px apart, at 2×).
fn win11_icons() -> gtk::Widget {
    const THEME: &str = "Win11-dark";
    let installed = crate::lookdata::icon_dirs().iter().any(|d| d.join(THEME).join("index.theme").is_file());
    if installed {
        let it = gtk::IconTheme::new();
        it.set_theme_name(Some(THEME));
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        for (name, fb) in preview::ICONS.iter().take(3) {
            let p = it.lookup_icon(name, fb, 24, 2, gtk::TextDirection::Ltr, gtk::IconLookupFlags::empty());
            let i = gtk::Image::from_paintable(Some(&p));
            i.set_pixel_size(24);
            b.append(&i);
        }
        return b.upcast();
    }
    let path = andalus_core::data::dir().join("appearance/previews").join(preview::asset_path("icons", THEME));
    let Some(a) = std::fs::read(path).ok().and_then(|b| crate::lookdata::decode_webp(&b)) else {
        let i = gtk::Image::from_icon_name("studio-applications-graphics-symbolic");
        i.set_pixel_size(24);
        return i.upcast();
    };
    let tex = gdk::MemoryTexture::new(
        a.width as i32,
        a.height as i32,
        if a.alpha { gdk::MemoryFormat::R8g8b8a8 } else { gdk::MemoryFormat::R8g8b8 },
        &gtk::glib::Bytes::from(&a.pixels[..]),
        (a.width * if a.alpha { 4 } else { 3 }) as usize,
    );
    // the first three icons: 3 × 84 − 20 px of the 2× image, shown at 1×
    let snap = gtk::Snapshot::new();
    let full = gtk::graphene::Rect::new(0.0, 0.0, a.width as f32 / 2.0, a.height as f32 / 2.0);
    snap.push_clip(&gtk::graphene::Rect::new(0.0, 0.0, 116.0, 32.0));
    snap.append_texture(&tex, &full);
    snap.pop();
    let Some(pt) = snap.to_paintable(Some(&gtk::graphene::Size::new(116.0, 32.0))) else { return gtk::Box::new(gtk::Orientation::Horizontal, 0).upcast() };
    let pic = gtk::Picture::for_paintable(&pt);
    pic.set_can_shrink(false);
    pic.upcast()
}

fn ink() -> Rgb {
    preview::neutral().2
}

/// A speed gauge with the needle near the top of its range.
fn gauge(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let (cx, cy, r) = (w / 2.0, h * 0.78, h * 0.55);
    let pi = std::f64::consts::PI;
    cr.set_line_width(9.0);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.arc(cx, cy, r, pi, 2.0 * pi);
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.14);
    let _ = cr.stroke();
    cr.arc(cx, cy, r, pi, 1.85 * pi);
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.85);
    let _ = cr.stroke();
    let a = 1.85 * pi;
    cr.set_line_width(3.0);
    cr.move_to(cx, cy);
    cr.line_to(cx + (r - 14.0) * a.cos(), cy + (r - 14.0) * a.sin());
    let _ = cr.stroke();
    cr.arc(cx, cy, 5.0, 0.0, 2.0 * pi);
    let _ = cr.fill();
}

/// Three lanes: the game's long and dark, background work short and light.
fn priorities(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    for (i, (len, a)) in [(0.78, 0.85), (0.46, 0.35), (0.30, 0.2)].iter().enumerate() {
        let y = h * 0.22 + i as f64 * h * 0.22;
        rounded(cr, 22.0, y, 12.0, 12.0, 3.0);
        cr.set_source_rgba(ink.0, ink.1, ink.2, *a);
        let _ = cr.fill();
        rounded(cr, 42.0, y + 1.0, (w - 64.0) * len, 10.0, 5.0);
        let _ = cr.fill();
    }
}

/// A game frame with the overlay's figures in its corner.
fn overlay(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let g = gtk::cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
    g.add_color_stop_rgb(0.0, 0.45, 0.55, 0.66);
    g.add_color_stop_rgb(1.0, 0.20, 0.25, 0.22);
    cr.set_source(&g).ok();
    let _ = cr.paint();
    cr.move_to(0.0, h * 0.8);
    cr.line_to(w * 0.35, h * 0.55);
    cr.line_to(w * 0.6, h * 0.7);
    cr.line_to(w, h * 0.5);
    cr.line_to(w, h);
    cr.line_to(0.0, h);
    cr.close_path();
    cr.set_source_rgb(0.16, 0.20, 0.17);
    let _ = cr.fill();
    rounded(cr, 10.0, 10.0, 66.0, 50.0, 5.0);
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.6);
    let _ = cr.fill();
    for (i, (c, len)) in [((0.55, 0.85, 0.45), 0.9), ((1.0, 1.0, 1.0), 0.7), ((0.95, 0.7, 0.4), 0.8), ((0.6, 0.75, 1.0), 0.6)].iter().enumerate() {
        rounded(cr, 16.0, 16.0 + i as f64 * 10.0, 54.0 * len, 5.0, 2.0);
        cr.set_source_rgb(c.0, c.1, c.2);
        let _ = cr.fill();
    }
}

/// A fan curve: speed rising with temperature, on a quiet grid.
fn fan_curve(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let (x0, y0, x1, y1) = (18.0, h - 16.0, w - 16.0, 14.0);
    cr.set_line_width(1.0);
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.15);
    for i in 0..4 {
        let y = y1 + (y0 - y1) * i as f64 / 3.0;
        cr.move_to(x0, y);
        cr.line_to(x1, y);
    }
    let _ = cr.stroke();
    cr.set_line_width(3.0);
    cr.set_source_rgba(ink.0, ink.1, ink.2, 0.85);
    let pts = [(0.0, 0.9), (0.35, 0.8), (0.6, 0.5), (0.8, 0.2), (1.0, 0.1)];
    for (i, (fx, fy)) in pts.iter().enumerate() {
        let (x, y) = (x0 + (x1 - x0) * fx, y1 + (y0 - y1) * fy);
        if i == 0 {
            cr.move_to(x, y);
        } else {
            cr.line_to(x, y);
        }
    }
    let _ = cr.stroke();
    for (fx, fy) in pts.iter().skip(1).take(3) {
        cr.arc(x0 + (x1 - x0) * fx, y1 + (y0 - y1) * fy, 4.0, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
    }
}

/// The shell: a floating glass taskbar and a bar of widgets on the wallpaper.
fn shell_bar(cr: &gtk::cairo::Context, w: f64, h: f64) {
    preview::backdrop(cr, w, h);
    rounded(cr, 8.0, 8.0, w - 16.0, 12.0, 6.0);
    cr.set_source_rgba(0.10, 0.11, 0.13, 0.72);
    let _ = cr.fill();
    rounded(cr, w * 0.2, h - 22.0, w * 0.6, 15.0, 7.5);
    let _ = cr.fill();
    for i in 0..5 {
        rounded(cr, w * 0.2 + 10.0 + i as f64 * 18.0, h - 18.5, 8.0, 8.0, 2.5);
        cr.set_source_rgba(0.95, 0.95, 0.95, if i == 1 { 0.95 } else { 0.6 });
        let _ = cr.fill();
    }
    rounded(cr, 14.0, 11.5, 22.0, 5.0, 2.5);
    rounded(cr, w - 40.0, 11.5, 26.0, 5.0, 2.5);
    cr.set_source_rgba(0.95, 0.95, 0.95, 0.8);
    let _ = cr.fill();
}

/// Three photos fanned out.
fn frames(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let photos = [((0.86, 0.62, 0.42), (0.32, 0.38, 0.47), -0.12), ((0.55, 0.70, 0.82), (0.22, 0.34, 0.30), 0.10), ((0.80, 0.76, 0.70), (0.33, 0.42, 0.48), 0.0)];
    for (sky, land, rot) in photos {
        cr.save().ok();
        cr.translate(w / 2.0, h / 2.0);
        cr.rotate(rot);
        let (fw, fh) = (w * 0.52, h * 0.62);
        rounded(cr, -fw / 2.0, -fh / 2.0, fw, fh, 5.0);
        cr.set_source_rgb(sky.0, sky.1, sky.2);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.2);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        cr.move_to(-fw / 2.0, fh / 2.0);
        cr.line_to(-fw / 2.0, fh * 0.15);
        cr.line_to(-fw * 0.1, -fh * 0.1);
        cr.line_to(fw * 0.15, fh * 0.1);
        cr.line_to(fw / 2.0, -fh * 0.05);
        cr.line_to(fw / 2.0, fh / 2.0);
        cr.close_path();
        cr.set_source_rgb(land.0, land.1, land.2);
        let _ = cr.fill();
        cr.restore().ok();
    }
}

/// The desktop's right-click menu: a short list.
fn context_menu(cr: &gtk::cairo::Context, w: f64, h: f64) {
    preview::backdrop(cr, w, h);
    let (win, _, ink) = preview::neutral();
    let (x, y, mw, mh) = (w * 0.3, 10.0, w * 0.46, h - 20.0);
    rounded(cr, x, y, mw, mh, 6.0);
    cr.set_source_rgb(win.0, win.1, win.2);
    let _ = cr.fill();
    for i in 0..4 {
        let ly = y + 10.0 + i as f64 * ((mh - 16.0) / 4.0);
        if i == 0 {
            rounded(cr, x + 4.0, ly - 4.0, mw - 8.0, 13.0, 3.0);
            cr.set_source_rgba(ink.0, ink.1, ink.2, 0.10);
            let _ = cr.fill();
        }
        rounded(cr, x + 10.0, ly, (mw - 20.0) * [0.7, 0.5, 0.62, 0.4][i], 5.0, 2.5);
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.7);
        let _ = cr.fill();
    }
    // the pointer that opened it
    let (px, py) = (x - 2.0, y - 2.0);
    cr.move_to(px, py);
    cr.line_to(px, py + 14.0);
    cr.line_to(px + 4.0, py + 10.5);
    cr.line_to(px + 9.5, py + 10.5);
    cr.close_path();
    cr.set_source_rgb(1.0, 1.0, 1.0);
    let _ = cr.fill_preserve();
    cr.set_source_rgb(0.1, 0.1, 0.1);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
}

/// The marks under a tweak's line: what applying it asks for or cannot take back. The rest of its
/// risks are in Details.
pub fn facts(t: &Tweak) -> Option<gtk::Box> {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.add_css_class("tw-facts");
    let fact = |icon: &str, text: &str, tip: Option<&str>, bad: bool| {
        let f = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let i = gtk::Image::from_icon_name(icon);
        i.set_pixel_size(12);
        f.append(&i);
        let l = label(text, &["tw-fact"]);
        if bad {
            l.add_css_class("level-fail");
            i.add_css_class("level-fail");
        }
        f.append(&l);
        f.set_tooltip_text(tip);
        f
    };
    let has = |r: &str| t.risk.iter().any(|x| x == r);
    if has("root") {
        b.append(&fact("studio-system-lock-screen-symbolic", crate::i18n::tr("tw6.f_root"), crate::i18n::try_tr("risk.root.tip"), false));
    }
    if has("package") {
        b.append(&fact("studio-package-x-generic-symbolic", crate::i18n::tr("tw6.f_pkg"), crate::i18n::try_tr("risk.package.tip"), false));
    }
    for r in ["kernel", "boot"] {
        if has(r) {
            b.append(&fact("studio-system-reboot-symbolic", crate::i18n::try_tr(&format!("risk.{r}")).unwrap_or(r), crate::i18n::try_tr(&format!("risk.{r}.tip")), true));
        }
    }
    if t.actions.iter().any(|a| matches!(a, andalus_core::tweaks::Action::RemoveOrphans)) {
        b.append(&fact("studio-dialog-warning-symbolic", crate::i18n::tr("tw.irreversible"), None, true));
    }
    b.first_child().is_some().then_some(b)
}
