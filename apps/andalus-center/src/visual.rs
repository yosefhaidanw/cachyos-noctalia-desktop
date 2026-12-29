//! How a tweak is shown (pages/tweakrow.rs): a small picture of what it gives (drawn like the
//! Desktop look previews, or the setting's icon), one short line instead of the whole description,
//! and the facts that matter before applying (a password, packages, no way back) as small marks.
//! The long description, the notes and every risk stay one click away ("Details").
//! Presentation only: what a tweak does and how its state is read are in andalus-core.
use crate::pic::{Paint, Pic};
use crate::preview::{self, rounded, Bar, Rgb, Style};
use adw::prelude::*;
use andalus_core::tweaks::Tweak;

pub fn load_css() {
    crate::theme::sheet(include_str!("look6.css"), 13);
}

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
pub fn icon_of(t: &Tweak) -> &'static str {
    let name = match t.id.as_str() {
        "ntsync" | "gamemode-group" | "game-power" | "dual-gpu-games" => "input-gaming",
        "firewall-lan-sharing" => "security-high",
        "bluetooth" => "bluetooth",
        "drivers" => "computer",
        "hello-autostart-off" => "system-run",
        "remove-orphans" => "edit-clear-all",
        "brave-debloat" | "brave-user" => "web-browser",
        "launcher-cleanup" => "view-grid",
        "default-apps" => "document-open",
        "icon-overrides" | "brand-app-icons" => "applications-graphics",
        "thunar-explorer" => "document-open",
        "andalus-desktop-app" => "preferences-desktop-appearance",
        "kde-desktop-basics" => "input-keyboard",
        _ => match t.category.as_str() {
            "performance" => "power-profile-performance",
            "gaming" => "input-gaming",
            "security" => "security-high",
            "devices" | "drivers" => "video-display",
            "maintenance" => "edit-clear-all",
            "browser" => "web-browser",
            "input" | "access" => "input-mouse",
            "desktop" | "look" => "preferences-desktop-appearance",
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

/// The picture of a tweak, as large as its card.
pub fn pic(t: &Tweak) -> Pic {
    Pic::tweak(&t.id, picture(t), icon_of(t))
}

pub fn text_size_pic() -> Pic {
    Pic::paint(Box::new(text_size))
}

pub fn pointer_size_pic() -> Pic {
    Pic::paint(Box::new(|cr, w, h| {
        arrow(cr, w * 0.26, h * 0.40, 0.9, 0.35);
        arrow(cr, w * 0.48, h * 0.20, 2.2, 0.88);
    }))
}

pub fn scheduler_pic() -> Pic {
    Pic::paint(Box::new(scheduler))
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

/// Three windows (a KDE app, a GTK app, a browser) with the very same buttons; the front one's
/// close is hovered.
fn unified_buttons(cr: &gtk::cairo::Context, w: f64, h: f64) {
    preview::backdrop(cr, w, h);
    let bar = || Bar { left: String::new(), right: "IAX".into(), style: Style::Win11, margin: 4.0 };
    let (win, view, ink) = preview::neutral();
    let tint = |c: Rgb, d: f64| (c.0 + d, c.1 + d, c.2 + d);
    let rects = [(w * 0.05, h * 0.07, w * 0.58, h * 0.5), (w * 0.22, h * 0.25, w * 0.58, h * 0.5), (w * 0.39, h * 0.43, w * 0.56, h * 0.5)];
    for (i, r) in rects.iter().enumerate() {
        let d = [-0.03, 0.0, 0.03][i];
        let hover = (i == 2).then_some((r.0 + r.2 - 18.0, r.1 + 8.0));
        preview::draw_window(cr, &bar(), *r, hover, (tint(win, d), tint(view, d), ink));
    }
}

/// The pictures: what the desktop looks like after the tweak, a gauge, a chart (the keyboard's are
/// in pic.rs).
fn picture(t: &Tweak) -> Option<Paint> {
    let win11 = || Bar { left: "M".into(), right: "IAX".into(), style: Style::Win11, margin: 7.0 };
    Some(match t.id.as_str() {
        "performance-power" => Box::new(gauge),
        "cachyos-services" => Box::new(priorities),
        "scx-loader" => Box::new(cpu_cores),
        "mangohud-config" => Box::new(overlay),
        "gpu-control-lact" => Box::new(fan_curve),
        "kde-look" => {
            let pal = palette("Darkly");
            Box::new(move |cr, w, h| desk_window(cr, w, h, &pal, win11(), false))
        }
        "andalus-desktop" | "kde-settings" => {
            let pal = palette("wallpaper");
            Box::new(move |cr, w, h| desk_window(cr, w, h, &pal, win11(), true))
        }
        "noctalia-shell" => Box::new(shell_bar),
        "kwin-effects" => Box::new(|cr, w, h| preview::paint_blur(cr, w, h, 2.5)),
        "window-decoration" => Box::new(move |cr, w, h| {
            let (win, view, ink) = preview::neutral();
            preview::draw_window(cr, &win11(), (12.0, 14.0, w - 24.0, h - 28.0), None, (win, view, ink));
        }),
        "desktop-dotfiles" => {
            let t = preview::TermLook::andalus();
            Box::new(move |cr, w, h| preview::paint_terminal(cr, w, h, &t))
        }
        "gtk-apps-match" => Box::new(|cr, w, h| preview::gtk_window(cr, w, h, true)),
        "unified-window-buttons" => Box::new(unified_buttons),
        "andalus-wallpapers" => Box::new(frames),
        "desktop-menu" => Box::new(|cr, w, h| context_menu(cr, w, h, false)),
        "desktop-refresh" => Box::new(|cr, w, h| context_menu(cr, w, h, true)),
        "game-power" => Box::new(gauge),
        "dual-gpu-games" => Box::new(graphics_card),
        "ntsync" => Box::new(ntsync),
        "gamemode-group" => Box::new(gamemode),
        "launcher-cleanup" => Box::new(launcher),
        "default-apps" => Box::new(default_app),
        "andalus-desktop-app" => Box::new(studio_app),
        "firewall-lan-sharing" => Box::new(firewall),
        "bluetooth" => Box::new(bluetooth),
        "drivers" => Box::new(graphics_card),
        "hello-autostart-off" => Box::new(autostart_off),
        "remove-orphans" => Box::new(orphans),
        "brave-debloat" => Box::new(|cr, w, h| browser(cr, w, h, false)),
        "brave-user" => Box::new(|cr, w, h| browser(cr, w, h, true)),
        "icon-overrides" => Box::new(icon_swap),
        "brand-app-icons" => Box::new(app_tiles),
        "thunar-explorer" => Box::new(explorer),
        "less-motion" => Box::new(less_motion),
        "sticky-keys" => Box::new(sticky_keys),
        "slow-double-click" => Box::new(double_click),
        "find-pointer" => Box::new(find_pointer),
        // the dark variant's light icons, on dark
        "win11-icons" => win11_icons()?,
        _ => return None,
    })
}

/// Three Win11 icons on dark, cut from the theme's pre-rendered preview
/// (data/appearance/previews/icons: twelve 32 px icons 10 px apart, at 2×).
fn win11_icons() -> Option<Paint> {
    let path = andalus_core::data::dir().join("appearance/previews").join(preview::asset_path("icons", "Win11-dark"));
    let a = crate::lookdata::decode_webp(&std::fs::read(path).ok()?)?;
    let (n, step) = (3usize, if a.alpha { 4usize } else { 3 });
    // the first three icons: 3 × 84 − 20 px of the 2× image
    let (iw, ih) = ((n * 84 - 20).min(a.width as usize), 64.min(a.height as usize));
    let img = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, iw as i32, ih as i32).ok();
    let mut img = img?;
    let stride = img.stride() as usize;
    {
        let mut d = img.data().ok()?;
        for y in 0..ih {
            for x in 0..iw {
                let p = &a.pixels[(y * a.width as usize + x) * step..];
                let al = if a.alpha { u32::from(p[3]) } else { 255 };
                let c = |v: u8| u32::from(v) * al / 255;
                d[y * stride + x * 4..][..4].copy_from_slice(&(al << 24 | c(p[0]) << 16 | c(p[1]) << 8 | c(p[2])).to_ne_bytes());
            }
        }
    }
    Some(Box::new(move |cr, w, h| {
        cr.set_source_rgb(0.13, 0.15, 0.18);
        let _ = cr.paint();
        let k = (w * 0.78 / iw as f64).min(h * 0.5 / ih as f64);
        cr.translate((w - iw as f64 * k) / 2.0, (h - ih as f64 * k) / 2.0);
        cr.scale(k, k);
        if cr.set_source_surface(&img, 0.0, 0.0).is_ok() {
            let _ = cr.paint();
        }
    }))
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

/// Eight cores, each with a task the scheduler placed on it: busy ones dark, idle ones light.
fn cpu_cores(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let (cols, rows, gap) = (4.0, 2.0, 6.0);
    let side = ((w - 24.0 - gap * (cols - 1.0)) / cols).min((h - 16.0 - gap * (rows - 1.0)) / rows);
    let x0 = (w - (side * cols + gap * (cols - 1.0))) / 2.0;
    let y0 = (h - (side * rows + gap * (rows - 1.0))) / 2.0;
    for i in 0..8 {
        let (c, r) = ((i % 4) as f64, (i / 4) as f64);
        let (x, y) = (x0 + c * (side + gap), y0 + r * (side + gap));
        rounded(cr, x, y, side, side, 4.0);
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.14);
        let _ = cr.fill();
        let load = [0.85, 0.55, 0.3, 0.7, 0.2, 0.6, 0.4, 0.25][i];
        rounded(cr, x + 3.0, y + side - 3.0 - (side - 6.0) * load, side - 6.0, (side - 6.0) * load, 2.0);
        cr.set_source_rgba(ink.0, ink.1, ink.2, 0.3 + 0.55 * load);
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

fn set(cr: &gtk::cairo::Context, c: Rgb, a: f64) {
    cr.set_source_rgba(c.0, c.1, c.2, a);
}

/// A small window: the view colour, a hairline edge and a title strip.
fn card(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64) {
    let (_, view, ink) = preview::neutral();
    rounded(cr, x, y, w, h, 6.0);
    set(cr, view, 1.0);
    let _ = cr.fill_preserve();
    set(cr, ink, 0.16);
    cr.set_line_width(1.2);
    let _ = cr.stroke();
    cr.save().ok();
    rounded(cr, x, y, w, h, 6.0);
    cr.clip();
    cr.rectangle(x, y, w, 11.0);
    set(cr, ink, 0.07);
    let _ = cr.fill();
    cr.restore().ok();
}

/// Text lines in a window: (x, y, length) at an ink strength.
fn lines(cr: &gtk::cairo::Context, x: f64, y: f64, lens: &[f64], a: f64) {
    let ink = ink();
    for (i, l) in lens.iter().enumerate() {
        rounded(cr, x, y + i as f64 * 10.0, *l, 5.0, 2.5);
        set(cr, ink, a);
        let _ = cr.fill();
    }
}

/// A round badge in ink with a ring of the view colour, to sit on another drawing.
fn badge(cr: &gtk::cairo::Context, cx: f64, cy: f64, r: f64) {
    let (_, view, ink) = preview::neutral();
    cr.arc(cx, cy, r + 3.0, 0.0, std::f64::consts::TAU);
    set(cr, view, 1.0);
    let _ = cr.fill();
    cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
    set(cr, ink, 0.88);
    let _ = cr.fill();
}

/// A check mark in the view colour (on a badge).
fn check(cr: &gtk::cairo::Context, cx: f64, cy: f64, s: f64) {
    let view = preview::neutral().1;
    cr.set_line_width(s * 0.32);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_line_join(gtk::cairo::LineJoin::Round);
    cr.move_to(cx - s * 0.5, cy);
    cr.line_to(cx - s * 0.15, cy + s * 0.38);
    cr.line_to(cx + s * 0.55, cy - s * 0.4);
    set(cr, view, 1.0);
    let _ = cr.stroke();
}

/// An arrow head at the end of an arc of a circle (`a` the angle it ends at, `dir` +1 clockwise).
fn arc_head(cr: &gtk::cairo::Context, cx: f64, cy: f64, r: f64, a: f64, dir: f64, s: f64) {
    let (px, py) = (cx + r * a.cos(), cy + r * a.sin());
    let (tx, ty) = (-a.sin() * dir, a.cos() * dir);
    let (nx, ny) = (a.cos(), a.sin());
    cr.move_to(px + tx * s, py + ty * s);
    cr.line_to(px - tx * s * 0.4 + nx * s * 0.85, py - ty * s * 0.4 + ny * s * 0.85);
    cr.line_to(px - tx * s * 0.4 - nx * s * 0.85, py - ty * s * 0.4 - ny * s * 0.85);
    cr.close_path();
    let _ = cr.fill();
}

/// Two circling arrows (sync, refresh) in the current colour.
fn circling(cr: &gtk::cairo::Context, cx: f64, cy: f64, r: f64, lw: f64, both: bool) {
    let pi = std::f64::consts::PI;
    cr.set_line_width(lw);
    cr.set_line_cap(gtk::cairo::LineCap::Butt);
    let arcs: &[(f64, f64)] = if both { &[(1.08, 1.82), (0.08, 0.82)] } else { &[(1.2, 2.75)] };
    for (a0, a1) in arcs {
        cr.new_sub_path();
        cr.arc(cx, cy, r, a0 * pi, a1 * pi);
        let _ = cr.stroke();
        arc_head(cr, cx, cy, r, a1 * pi, 1.0, lw * 1.7);
    }
}

/// The desktop's right-click menu: a short list; `refresh` shows its Refresh item picked.
fn context_menu(cr: &gtk::cairo::Context, w: f64, h: f64, refresh: bool) {
    preview::backdrop(cr, w, h);
    let (win, view, ink) = preview::neutral();
    let (x, y, mw, mh) = (w * 0.27, 10.0, w * 0.46, h - 20.0);
    rounded(cr, x, y, mw, mh, 6.0);
    cr.set_source_rgb(win.0, win.1, win.2);
    let _ = cr.fill();
    for i in 0..4 {
        let ly = y + 10.0 + i as f64 * ((mh - 16.0) / 4.0);
        let picked = refresh && i == 1;
        if picked {
            rounded(cr, x + 4.0, ly - 5.0, mw - 8.0, 15.0, 3.5);
            set(cr, ink, 0.85);
            let _ = cr.fill();
            set(cr, view, 1.0);
            circling(cr, x + 14.0, ly + 2.5, 3.6, 1.6, false);
            rounded(cr, x + 23.0, ly, (mw - 30.0) * 0.62, 5.0, 2.5);
            let _ = cr.fill();
            continue;
        }
        if i == 0 && !refresh {
            rounded(cr, x + 4.0, ly - 4.0, mw - 8.0, 13.0, 3.0);
            set(cr, ink, 0.10);
            let _ = cr.fill();
        }
        rounded(cr, x + 10.0, ly, (mw - 20.0) * [0.7, 0.5, 0.62, 0.4][i], 5.0, 2.5);
        set(cr, ink, if refresh { 0.35 } else { 0.7 });
        let _ = cr.fill();
    }
}

/// Two windows of one game, kept in step: a sync mark where they overlap.
fn ntsync(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let (_, view, _) = preview::neutral();
    card(cr, w * 0.14, h * 0.13, w * 0.46, h * 0.52);
    lines(cr, w * 0.14 + 9.0, h * 0.13 + 19.0, &[30.0, 22.0], 0.22);
    card(cr, w * 0.40, h * 0.36, w * 0.46, h * 0.52);
    lines(cr, w * 0.40 + 9.0, h * 0.36 + 19.0, &[34.0, 24.0, 28.0], 0.22);
    let (cx, cy) = (w * 0.5, h * 0.5);
    badge(cr, cx, cy, 18.0);
    set(cr, view, 1.0);
    circling(cr, cx, cy, 9.5, 2.8, true);
}

/// A game pad at (cx, cy), `s` its scale, in the current colour; the buttons cut out in `hole`.
fn gamepad(cr: &gtk::cairo::Context, cx: f64, cy: f64, s: f64, hole: Rgb) {
    let src = cr.source();
    rounded(cr, cx - 38.0 * s, cy - 16.0 * s, 76.0 * s, 32.0 * s, 16.0 * s);
    let _ = cr.fill();
    for dx in [-24.0, 24.0] {
        cr.arc(cx + dx * s, cy + 8.0 * s, 15.0 * s, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
    }
    set(cr, hole, 1.0);
    let (dx, dy) = (cx - 22.0 * s, cy - 2.0 * s);
    rounded(cr, dx - 8.0 * s, dy - 2.5 * s, 16.0 * s, 5.0 * s, 1.5 * s);
    rounded(cr, dx - 2.5 * s, dy - 8.0 * s, 5.0 * s, 16.0 * s, 1.5 * s);
    let _ = cr.fill();
    for (bx, by) in [(18.0, -5.0), (26.0, 1.0), (10.0, 1.0), (18.0, 7.0)] {
        cr.arc(cx + bx * s, cy + by * s, 3.0 * s, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
    }
    cr.set_source(&src).ok();
}

/// A game pad with a "faster" badge.
fn gamemode(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let (_, view, ink) = preview::neutral();
    set(cr, ink, 0.85);
    gamepad(cr, w * 0.46, h * 0.55, 1.0, view);
    let (bx, by) = (w * 0.46 + 40.0, h * 0.55 - 26.0);
    badge(cr, bx, by, 12.0);
    // a lightning bolt
    cr.move_to(bx + 2.0, by - 8.0);
    cr.line_to(bx - 5.0, by + 1.5);
    cr.line_to(bx - 0.5, by + 1.5);
    cr.line_to(bx - 2.0, by + 8.0);
    cr.line_to(bx + 5.0, by - 1.5);
    cr.line_to(bx + 0.5, by - 1.5);
    cr.close_path();
    set(cr, view, 1.0);
    let _ = cr.fill();
}

/// A mouse pointer with its tip at (x, y).
fn arrow(cr: &gtk::cairo::Context, x: f64, y: f64, s: f64, a: f64) {
    let (_, view, ink) = preview::neutral();
    for (i, (dx, dy)) in [(0.0, 0.0), (0.0, 26.0), (6.2, 20.4), (10.6, 30.0), (15.2, 28.0), (10.9, 18.6), (19.0, 18.6)].iter().enumerate() {
        if i == 0 { cr.move_to(x, y) } else { cr.line_to(x + dx * s, y + dy * s) }
    }
    cr.close_path();
    cr.set_line_join(gtk::cairo::LineJoin::Round);
    set(cr, view, 1.0);
    cr.set_line_width(5.0);
    let _ = cr.stroke_preserve();
    set(cr, ink, a);
    let _ = cr.fill();
}

/// A window that is simply there; where it would have come from is only an outline, crossed out.
fn less_motion(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let (_, view, ink) = preview::neutral();
    let (cw, ch) = (w * 0.44, h * 0.56);
    cr.set_line_width(1.4);
    cr.set_dash(&[4.0, 4.0], 0.0);
    for (i, a) in [(0.0, 0.18), (1.0, 0.32)] {
        rounded(cr, w * (0.12 + 0.12 * i), h * (0.30 - 0.05 * i), cw, ch, 6.0);
        set(cr, ink, a);
        let _ = cr.stroke();
    }
    cr.set_dash(&[], 0.0);
    let (x, y) = (w * 0.40, h * 0.18);
    card(cr, x, y, cw, ch);
    lines(cr, x + 12.0, y + 24.0, &[cw * 0.6, cw * 0.42, cw * 0.52], 0.22);
    let (bx, by) = (x + 2.0, y + ch);
    badge(cr, bx, by, 13.0);
    // "at once": a bar beside a play mark stopped by it
    set(cr, view, 1.0);
    cr.move_to(bx - 6.0, by - 6.0);
    cr.line_to(bx + 2.0, by);
    cr.line_to(bx - 6.0, by + 6.0);
    cr.close_path();
    let _ = cr.fill();
    rounded(cr, bx + 3.5, by - 6.0, 3.0, 12.0, 1.0);
    let _ = cr.fill();
}

/// A key with this on it; `down`: held.
fn key(cr: &gtk::cairo::Context, (x, y, w, h): (f64, f64, f64, f64), text: &str, down: bool) {
    let (_, view, ink) = preview::neutral();
    if !down {
        rounded(cr, x, y + 4.0, w, h, 7.0);
        set(cr, ink, 0.3);
        let _ = cr.fill();
    }
    let y = if down { y + 3.0 } else { y };
    rounded(cr, x, y, w, h, 7.0);
    set(cr, view, 1.0);
    let _ = cr.fill_preserve();
    set(cr, ink, if down { 0.88 } else { 0.2 });
    if !down {
        cr.set_line_width(1.3);
        let _ = cr.stroke();
    } else {
        let _ = cr.fill();
    }
    cr.select_font_face("IBM Plex Sans", gtk::cairo::FontSlant::Normal, gtk::cairo::FontWeight::Bold);
    cr.set_font_size(h * 0.36);
    if let Ok(e) = cr.text_extents(text) {
        cr.move_to(x + (w - e.width()) / 2.0 - e.x_bearing(), y + (h - e.height()) / 2.0 - e.y_bearing());
        set(cr, if down { view } else { ink }, if down { 1.0 } else { 0.75 });
        let _ = cr.show_text(text);
    }
}

/// Ctrl stays down by itself, then C.
fn sticky_keys(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let k = h * 0.40;
    let (y, cw) = (h * 0.32, k * 1.7);
    let x = (w - cw - k - 34.0) / 2.0;
    key(cr, (x, y, cw, k), "Ctrl", true);
    key(cr, (x + cw + 34.0, y, k, k), "C", false);
    // one after the other
    for i in 0..3 {
        cr.arc(x + cw + 9.0 + 8.0 * f64::from(i), y + k * 0.55, 2.0, 0.0, std::f64::consts::TAU);
        set(cr, ink, 0.45);
        let _ = cr.fill();
    }
}

/// Two clicks and the time between them.
fn double_click(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let (y, a, b) = (h * 0.68, w * 0.22, w * 0.78);
    rounded(cr, a, y - 2.5, b - a, 5.0, 2.5);
    set(cr, ink, 0.2);
    let _ = cr.fill();
    // how far apart they had to be before
    rounded(cr, a, y - 2.5, (b - a) / 2.0, 5.0, 2.5);
    set(cr, ink, 0.35);
    let _ = cr.fill();
    for x in [a, b] {
        cr.arc(x, y, 6.5, 0.0, std::f64::consts::TAU);
        set(cr, ink, 0.88);
        let _ = cr.fill();
        arrow(cr, x - 4.0, h * 0.20, 1.1, 0.88);
        cr.set_line_width(2.2);
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        for t in [-2.7_f64, -2.0, -1.2] {
            cr.move_to(x - 4.0 + 6.0 * t.cos(), h * 0.20 + 6.0 * t.sin());
            cr.line_to(x - 4.0 + 12.0 * t.cos(), h * 0.20 + 12.0 * t.sin());
            set(cr, ink, 0.45);
            let _ = cr.stroke();
        }
    }
}

/// The pointer with circles turning around it.
fn find_pointer(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let (cx, cy) = (w * 0.5, h * 0.5);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    for (r, turn, a) in [(h * 0.24, 0.3, 0.7), (h * 0.37, 1.1, 0.4)] {
        cr.set_line_width(4.0);
        for i in 0..3 {
            let from = turn + f64::from(i) * std::f64::consts::TAU / 3.0;
            cr.new_sub_path();
            cr.arc(cx, cy, r, from, from + 1.5);
            set(cr, ink, a);
            let _ = cr.stroke();
        }
    }
    arrow(cr, cx - 5.0, cy - 10.0, 0.95, 0.88);
}

/// The same letter, small and large.
fn text_size(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    cr.select_font_face("IBM Plex Sans", gtk::cairo::FontSlant::Normal, gtk::cairo::FontWeight::Bold);
    for (x, size, a) in [(w * 0.24, h * 0.28, 0.4), (w * 0.44, h * 0.66, 0.88)] {
        cr.set_font_size(size);
        cr.move_to(x, h * 0.74);
        set(cr, ink, a);
        let _ = cr.show_text("A");
    }
}

/// The app launcher: a grid of apps, two of them faded out.
fn launcher(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let (x, y, lw, lh) = (w * 0.17, 9.0, w * 0.66, h - 18.0);
    card(cr, x, y, lw, lh);
    rounded(cr, x + 10.0, y + 17.0, lw - 20.0, 9.0, 4.5);
    set(cr, ink, 0.08);
    let _ = cr.fill();
    let (n, size) = (4, 17.0);
    let gap = (lw - 20.0 - n as f64 * size) / (n - 1) as f64;
    for i in 0..8 {
        let (c, r) = (i % n, i / n);
        let (tx, ty) = (x + 10.0 + c as f64 * (size + gap), y + 35.0 + r as f64 * (size + 9.0));
        rounded(cr, tx, ty, size, size, 5.0);
        if i == 2 || i == 5 {
            set(cr, ink, 0.05);
            let _ = cr.fill_preserve();
            set(cr, ink, 0.28);
            cr.set_line_width(1.2);
            cr.set_dash(&[3.0, 2.5], 0.0);
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);
        } else {
            set(cr, ink, [0.85, 0.55, 0.0, 0.7, 0.45, 0.0, 0.8, 0.6][i]);
            let _ = cr.fill();
        }
    }
}

/// A file with the app that opens it as its badge.
fn default_app(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let (_, view, ink) = preview::neutral();
    let (dw, dh) = (48.0, 64.0);
    let (x, y) = (w / 2.0 - dw / 2.0 - 6.0, (h - dh) / 2.0);
    let f = 13.0;
    cr.move_to(x + 5.0, y);
    cr.line_to(x + dw - f, y);
    cr.line_to(x + dw, y + f);
    cr.line_to(x + dw, y + dh - 5.0);
    cr.arc(x + dw - 5.0, y + dh - 5.0, 5.0, 0.0, std::f64::consts::FRAC_PI_2);
    cr.line_to(x + 5.0, y + dh);
    cr.arc(x + 5.0, y + dh - 5.0, 5.0, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    cr.line_to(x, y + 5.0);
    cr.arc(x + 5.0, y + 5.0, 5.0, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
    cr.close_path();
    set(cr, view, 1.0);
    let _ = cr.fill_preserve();
    set(cr, ink, 0.22);
    cr.set_line_width(1.2);
    let _ = cr.stroke();
    cr.move_to(x + dw - f, y);
    cr.line_to(x + dw - f, y + f);
    cr.line_to(x + dw, y + f);
    let _ = cr.stroke();
    lines(cr, x + 8.0, y + 22.0, &[30.0, 24.0, 28.0], 0.2);
    let (bx, by) = (x + dw, y + dh - 6.0);
    badge(cr, bx, by, 14.0);
    // the app: a play mark
    cr.move_to(bx - 4.0, by - 6.5);
    cr.line_to(bx + 7.0, by);
    cr.line_to(bx - 4.0, by + 6.5);
    cr.close_path();
    set(cr, view, 1.0);
    let _ = cr.fill();
}

/// Andalus Studio: its tabs and a strip of layouts to pick from.
fn studio_app(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let (x, y, cw, ch) = (10.0, 10.0, w - 20.0, h - 20.0);
    card(cr, x, y, cw, ch);
    for (i, l) in [22.0, 18.0, 20.0].iter().enumerate() {
        rounded(cr, x + 10.0 + i as f64 * 28.0, y + 17.0, *l, 7.0, 3.5);
        set(cr, ink, if i == 0 { 0.8 } else { 0.18 });
        let _ = cr.fill();
    }
    let (tw, th, gap) = (40.0, 28.0, 7.0);
    let x0 = x + (cw - 3.0 * tw - 2.0 * gap) / 2.0;
    let ty = y + 34.0;
    for i in 0..3 {
        let tx = x0 + i as f64 * (tw + gap);
        cr.save().ok();
        rounded(cr, tx, ty, tw, th, 4.0);
        cr.clip();
        cr.translate(tx, ty);
        preview::backdrop(cr, tw, th);
        cr.set_source_rgba(0.10, 0.11, 0.13, 0.75);
        match i {
            0 => cr.rectangle(0.0, th - 5.0, tw, 5.0),
            1 => rounded(cr, tw * 0.25, th - 7.0, tw * 0.5, 5.0, 2.5),
            _ => cr.rectangle(0.0, 0.0, tw, 4.0),
        }
        let _ = cr.fill();
        cr.restore().ok();
        if i == 1 {
            rounded(cr, tx - 3.0, ty - 3.0, tw + 6.0, th + 6.0, 6.0);
            set(cr, ink, 0.85);
            cr.set_line_width(2.0);
            let _ = cr.stroke();
        }
    }
    lines(cr, x0, ty + th + 10.0, &[46.0], 0.15);
}

/// A shield path at (cx, cy), `s` half its height.
fn shield(cr: &gtk::cairo::Context, cx: f64, cy: f64, s: f64) {
    cr.move_to(cx, cy - s);
    cr.line_to(cx + 0.78 * s, cy - 0.68 * s);
    cr.line_to(cx + 0.78 * s, cy + 0.02 * s);
    cr.curve_to(cx + 0.78 * s, cy + 0.55 * s, cx + 0.35 * s, cy + 0.85 * s, cx, cy + s);
    cr.curve_to(cx - 0.35 * s, cy + 0.85 * s, cx - 0.78 * s, cy + 0.55 * s, cx - 0.78 * s, cy + 0.02 * s);
    cr.line_to(cx - 0.78 * s, cy - 0.68 * s);
    cr.close_path();
}

/// A small screen on a stand.
fn screen(cr: &gtk::cairo::Context, x: f64, y: f64) {
    let ink = ink();
    rounded(cr, x, y, 24.0, 16.0, 3.0);
    set(cr, ink, 0.6);
    let _ = cr.fill();
    rounded(cr, x + 8.0, y + 18.0, 8.0, 3.0, 1.5);
    let _ = cr.fill();
}

/// The firewall: what comes from outside stops at the shield; the PCs at home still talk.
fn firewall(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let (cx, cy) = (w * 0.44, h * 0.5);
    // the internet: a globe, its connection cut short
    let (gx, gr) = (24.0, 11.0);
    cr.set_line_width(2.2);
    cr.arc(gx, cy, gr, 0.0, std::f64::consts::TAU);
    cr.move_to(gx - gr, cy);
    cr.line_to(gx + gr, cy);
    set(cr, ink, 0.4);
    let _ = cr.stroke();
    cr.save().ok();
    cr.translate(gx, cy);
    cr.scale(0.45, 1.0);
    cr.arc(0.0, 0.0, gr, 0.0, std::f64::consts::TAU);
    cr.restore().ok();
    let _ = cr.stroke();
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_dash(&[4.0, 4.0], 0.0);
    cr.move_to(gx + gr + 6.0, cy);
    cr.line_to(cx - 28.0, cy);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
    shield(cr, cx, cy, 30.0);
    set(cr, ink, 0.85);
    let _ = cr.fill();
    check(cr, cx, cy, 16.0);
    // home: two screens, linked
    let sx = cx + 36.0;
    screen(cr, sx, 16.0);
    screen(cr, sx, 60.0);
    cr.set_line_width(2.0);
    cr.move_to(sx + 24.0, 24.0);
    cr.line_to(sx + 32.0, 24.0);
    cr.line_to(sx + 32.0, 68.0);
    cr.line_to(sx + 24.0, 68.0);
    set(cr, ink, 0.6);
    let _ = cr.stroke();
}

/// Bluetooth: headphones and a game pad around the Bluetooth mark.
fn bluetooth(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let (_, view, ink) = preview::neutral();
    let (cx, cy) = (w / 2.0, h / 2.0);
    // the signal on both sides
    cr.set_line_width(2.0);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    set(cr, ink, 0.3);
    for (side, r) in [(-1.0, 22.0), (-1.0, 28.0), (1.0, 22.0), (1.0, 28.0)] {
        let a = if side < 0.0 { std::f64::consts::PI } else { 0.0 };
        cr.new_sub_path();
        cr.arc(cx, cy, r, a - 0.45, a + 0.45);
        let _ = cr.stroke();
    }
    cr.arc(cx, cy, 15.0, 0.0, std::f64::consts::TAU);
    set(cr, ink, 0.85);
    let _ = cr.fill();
    cr.set_line_width(2.4);
    cr.set_line_join(gtk::cairo::LineJoin::Round);
    cr.move_to(cx - 5.5, cy - 5.0);
    cr.line_to(cx + 5.5, cy + 5.0);
    cr.line_to(cx, cy + 10.0);
    cr.line_to(cx, cy - 10.0);
    cr.line_to(cx + 5.5, cy - 5.0);
    cr.line_to(cx - 5.5, cy + 5.0);
    set(cr, view, 1.0);
    let _ = cr.stroke();
    // headphones
    let (hx, hy) = (cx - 52.0, cy + 2.0);
    cr.set_line_width(4.0);
    cr.new_sub_path();
    cr.arc(hx, hy, 14.0, std::f64::consts::PI, 2.0 * std::f64::consts::PI);
    set(cr, ink, 0.85);
    let _ = cr.stroke();
    rounded(cr, hx - 17.0, hy - 2.0, 8.0, 16.0, 3.0);
    rounded(cr, hx + 9.0, hy - 2.0, 8.0, 16.0, 3.0);
    let _ = cr.fill();
    gamepad(cr, cx + 54.0, cy, 0.5, view);
}

/// The graphics card, with its driver in place.
fn graphics_card(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let (_, view, ink) = preview::neutral();
    let (x, y, cw, ch) = (w * 0.2, h * 0.24, w * 0.62, h * 0.46);
    rounded(cr, x - 9.0, y - 6.0, 5.0, ch + 20.0, 2.0);
    set(cr, ink, 0.55);
    let _ = cr.fill();
    rounded(cr, x, y, cw, ch, 6.0);
    set(cr, ink, 0.85);
    let _ = cr.fill();
    for fx in [0.3, 0.7] {
        let (fcx, fcy) = (x + cw * fx, y + ch / 2.0);
        cr.arc(fcx, fcy, ch * 0.34, 0.0, std::f64::consts::TAU);
        set(cr, view, 1.0);
        let _ = cr.fill();
        cr.arc(fcx, fcy, ch * 0.12, 0.0, std::f64::consts::TAU);
        set(cr, ink, 0.85);
        let _ = cr.fill();
    }
    for i in 0..2 {
        rounded(cr, x + cw * (0.18 + i as f64 * 0.38), y + ch + 2.0, cw * 0.32, 6.0, 1.5);
        set(cr, ink, 0.45);
        let _ = cr.fill();
    }
    badge(cr, x + cw, y, 11.0);
    check(cr, x + cw, y, 11.0);
}

/// A switch, off.
fn switch_off(cr: &gtk::cairo::Context, x: f64, y: f64) {
    let (_, view, ink) = preview::neutral();
    rounded(cr, x, y, 34.0, 18.0, 9.0);
    set(cr, ink, 0.2);
    let _ = cr.fill();
    cr.arc(x + 9.0, y + 9.0, 7.0, 0.0, std::f64::consts::TAU);
    set(cr, view, 1.0);
    let _ = cr.fill();
}

/// The welcome app, its "open at login" switch off.
fn autostart_off(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let (x, y, cw, ch) = (w * 0.14, 12.0, w * 0.72, h - 24.0);
    card(cr, x, y, cw, ch);
    cr.arc(x + 22.0, y + 32.0, 9.0, 0.0, std::f64::consts::TAU);
    set(cr, ink, 0.3);
    let _ = cr.fill();
    lines(cr, x + 38.0, y + 25.0, &[46.0, 32.0], 0.22);
    lines(cr, x + 14.0, y + ch - 22.0, &[48.0], 0.35);
    switch_off(cr, x + cw - 46.0, y + ch - 28.0);
}

/// A package box at (x, y), `s` its size.
fn package(cr: &gtk::cairo::Context, x: f64, y: f64, s: f64, a: f64, faded: bool) {
    let (_, view, ink) = preview::neutral();
    rounded(cr, x, y, s, s, 4.0);
    if faded {
        set(cr, ink, 0.05);
        let _ = cr.fill_preserve();
        set(cr, ink, 0.3);
        cr.set_line_width(1.4);
        cr.set_dash(&[3.5, 3.0], 0.0);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
        return;
    }
    set(cr, ink, a);
    let _ = cr.fill();
    set(cr, view, 1.0);
    cr.rectangle(x, y + s * 0.3, s, 2.0);
    cr.rectangle(x + s / 2.0 - 1.5, y, 3.0, s * 0.3);
    let _ = cr.fill();
}

/// Packages nothing needs: two kept, one going.
fn orphans(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let ink = ink();
    let s = 32.0;
    let x0 = (w - (3.0 * s + 42.0)) / 2.0;
    let y = h / 2.0 - s / 2.0 + 8.0;
    package(cr, x0, y, s, 0.85, false);
    package(cr, x0 + s + 8.0, y, s, 0.6, false);
    let (fx, fy) = (x0 + 2.0 * s + 42.0, y - 16.0);
    package(cr, fx, fy, s, 0.0, true);
    // it leaves: three motion lines
    cr.set_line_width(2.0);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    set(cr, ink, 0.3);
    for (i, l) in [10.0, 14.0, 8.0].iter().enumerate() {
        let ly = fy + 8.0 + i as f64 * 7.0;
        cr.move_to(fx - 6.0, ly);
        cr.line_to(fx - 6.0 - l, ly);
    }
    let _ = cr.stroke();
}

/// A browser: tabs, the address bar, a page. Without its extras (`user` false: the buttons of
/// Rewards, Wallet, News faded) or with an ad blocked and a shield (`user`).
fn browser(cr: &gtk::cairo::Context, w: f64, h: f64, user: bool) {
    let ink = ink();
    let (x, y, bw, bh) = (12.0, 10.0, w - 24.0, h - 20.0);
    card(cr, x, y, bw, bh);
    rounded(cr, x + 8.0, y + 16.0, bw * 0.55, 9.0, 4.5);
    set(cr, ink, 0.09);
    let _ = cr.fill();
    for i in 0..3 {
        let bx = x + bw * 0.55 + 20.0 + i as f64 * 13.0;
        cr.arc(bx, y + 20.5, 4.0, 0.0, std::f64::consts::TAU);
        if user || i == 0 {
            set(cr, ink, 0.5);
            let _ = cr.fill();
        } else {
            set(cr, ink, 0.3);
            cr.set_line_width(1.2);
            cr.set_dash(&[2.0, 2.0], 0.0);
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);
        }
    }
    lines(cr, x + 10.0, y + 36.0, &[54.0, 40.0, 48.0], 0.2);
    if user {
        // a blocked ad
        let (ax, ay, aw, ah) = (x + bw - 62.0, y + 31.0, 40.0, 24.0);
        rounded(cr, ax, ay, aw, ah, 4.0);
        set(cr, ink, 0.3);
        cr.set_line_width(1.2);
        cr.set_dash(&[3.0, 2.5], 0.0);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
        cr.move_to(ax + 6.0, ay + 6.0);
        cr.line_to(ax + aw - 6.0, ay + ah - 6.0);
        cr.move_to(ax + aw - 6.0, ay + 6.0);
        cr.line_to(ax + 6.0, ay + ah - 6.0);
        let _ = cr.stroke();
        let (sx, sy) = (x + bw - 20.0, y + bh - 17.0);
        let view = preview::neutral().1;
        shield(cr, sx, sy, 14.0);
        set(cr, view, 1.0);
        cr.set_line_width(5.0);
        let _ = cr.stroke_preserve();
        set(cr, ink, 0.88);
        let _ = cr.fill();
        check(cr, sx, sy, 9.0);
    } else {
        // the side panel of extras, folded away
        let (px, py) = (x + bw - 46.0, y + 33.0);
        rounded(cr, px, py, 34.0, bh - 40.0, 4.0);
        set(cr, ink, 0.28);
        cr.set_line_width(1.2);
        cr.set_dash(&[3.0, 2.5], 0.0);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
    }
}

/// An app icon swapped for a better one.
fn icon_swap(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let (_, view, ink) = preview::neutral();
    let (so, sn, arrow) = (32.0, 46.0, 24.0);
    let ox = (w - (so + 12.0 + arrow + 12.0 + sn)) / 2.0;
    let nx = ox + so + 24.0 + arrow;
    let (oy, ny) = (h / 2.0 - so / 2.0, h / 2.0 - sn / 2.0);
    rounded(cr, ox, oy, so, so, 6.0);
    set(cr, ink, 0.06);
    let _ = cr.fill_preserve();
    set(cr, ink, 0.3);
    cr.set_line_width(1.4);
    cr.set_dash(&[3.0, 2.5], 0.0);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
    // the arrow
    let (ax0, ax1) = (ox + so + 12.0, nx - 12.0);
    cr.set_line_width(2.5);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.move_to(ax0, h / 2.0);
    cr.line_to(ax1 - 5.0, h / 2.0);
    set(cr, ink, 0.45);
    let _ = cr.stroke();
    cr.move_to(ax1, h / 2.0);
    cr.line_to(ax1 - 7.0, h / 2.0 - 6.0);
    cr.line_to(ax1 - 7.0, h / 2.0 + 6.0);
    cr.close_path();
    let _ = cr.fill();
    // the new icon: a tile with a folder on it, a spark at its corner
    rounded(cr, nx, ny, sn, sn, 11.0);
    set(cr, ink, 0.85);
    let _ = cr.fill();
    let (fx, fy, fw, fh) = (nx + 11.0, ny + 14.0, sn - 22.0, sn - 27.0);
    rounded(cr, fx, fy, fw * 0.45, 6.0, 2.0);
    rounded(cr, fx, fy + 3.0, fw, fh, 3.0);
    set(cr, view, 1.0);
    let _ = cr.fill();
    let (sx, sy, r) = (nx + sn + 5.0, ny - 1.0, 6.0);
    cr.move_to(sx, sy - r);
    cr.curve_to(sx + 1.0, sy - 1.0, sx + 1.0, sy - 1.0, sx + r, sy);
    cr.curve_to(sx + 1.0, sy + 1.0, sx + 1.0, sy + 1.0, sx, sy + r);
    cr.curve_to(sx - 1.0, sy + 1.0, sx - 1.0, sy + 1.0, sx - r, sy);
    cr.curve_to(sx - 1.0, sy - 1.0, sx - 1.0, sy - 1.0, sx, sy - r);
    set(cr, ink, 0.6);
    let _ = cr.fill();
}

/// A file manager window drawn like the Windows 11 File Explorer: back / forward / up and the
/// address bar on top, the folders pane with its selected place (an accent pill), the details list
/// with its column header and one selected row.
fn explorer(cr: &gtk::cairo::Context, w: f64, h: f64) {
    const FOLDER: (f64, f64, f64) = (0.96, 0.74, 0.27);
    let ink = ink();
    let (x, y, ww, wh) = (12.0, 9.0, w - 24.0, h - 18.0);
    card(cr, x, y, ww, wh);
    // the command bar: three arrows, the address field, the search glass
    let by = y + 19.0;
    cr.set_line_width(1.6);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_line_join(gtk::cairo::LineJoin::Round);
    for (i, (dx, dy)) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0)].iter().enumerate() {
        let cx = x + 10.0 + i as f64 * 10.0;
        if *dy == 0.0 {
            cr.move_to(cx - 2.0 * dx, by - 3.0);
            cr.line_to(cx + 1.5 * dx, by);
            cr.line_to(cx - 2.0 * dx, by + 3.0);
        } else {
            cr.move_to(cx - 3.0, by + 2.0);
            cr.line_to(cx, by - 1.5);
            cr.line_to(cx + 3.0, by + 2.0);
        }
        set(cr, ink, if i == 0 { 0.75 } else { 0.4 });
        let _ = cr.stroke();
    }
    let (ax, aw) = (x + 39.0, ww - 62.0);
    rounded(cr, ax, by - 5.0, aw, 10.0, 3.0);
    set(cr, ink, 0.08);
    let _ = cr.fill();
    rounded(cr, ax + 4.0, by - 1.5, 16.0, 3.0, 1.5);
    rounded(cr, ax + 24.0, by - 1.5, 14.0, 3.0, 1.5);
    set(cr, ink, 0.45);
    let _ = cr.fill();
    cr.arc(x + ww - 13.0, by - 0.8, 2.8, 0.0, std::f64::consts::TAU);
    cr.move_to(x + ww - 11.0, by + 1.2);
    cr.line_to(x + ww - 8.5, by + 3.7);
    set(cr, ink, 0.6);
    let _ = cr.stroke();
    // the folders pane and its edge
    let top = by + 9.0;
    let pw = 40.0;
    cr.rectangle(x + pw, top, 1.0, y + wh - top - 3.0);
    set(cr, ink, 0.1);
    let _ = cr.fill();
    for i in 0..6 {
        let ry = top + 5.0 + i as f64 * 9.5;
        if i == 2 {
            rounded(cr, x + 3.0, ry - 3.0, pw - 6.0, 9.0, 2.5);
            set(cr, ink, 0.1);
            let _ = cr.fill();
            rounded(cr, x + 3.0, ry - 1.0, 2.0, 5.0, 1.0);
            set(cr, ink, 0.85);
            let _ = cr.fill();
        }
        // File Explorer's yellow folders: the one thing that says "Explorer" at this size
        rounded(cr, x + 7.5, ry - 0.5, 5.0, 4.0, 1.0);
        cr.set_source_rgb(FOLDER.0, FOLDER.1, FOLDER.2);
        let _ = cr.fill();
        rounded(cr, x + 14.0, ry, [18.0, 14.0, 20.0, 16.0, 13.0, 17.0][i], 3.0, 1.5);
        set(cr, ink, if i == 2 { 0.7 } else { 0.32 });
        let _ = cr.fill();
    }
    // the details list: a header, then rows (Name, Date modified, Size)
    let lx = x + pw + 5.0;
    let cols = [lx, lx + 40.0, lx + 70.0];
    for (c, l) in cols.iter().zip([16.0, 20.0, 10.0]) {
        rounded(cr, *c, top + 4.0, l, 3.0, 1.5);
        set(cr, ink, 0.3);
        let _ = cr.fill();
    }
    for r in 0..5 {
        let ry = top + 14.0 + r as f64 * 9.0;
        if r == 1 {
            rounded(cr, lx - 2.0, ry - 3.0, x + ww - lx - 2.0, 9.0, 2.5);
            set(cr, ink, 0.12);
            let _ = cr.fill();
        }
        rounded(cr, cols[0] - 0.5, ry - 0.5, 5.0, 4.0, 1.0);
        cr.set_source_rgb(FOLDER.0, FOLDER.1, FOLDER.2);
        let _ = cr.fill();
        for (c, l) in cols.iter().zip([[26.0, 22.0, 30.0, 18.0, 24.0][r] - 6.0, 22.0, 8.0]) {
            let cx = if *c == cols[0] { c + 6.0 } else { *c };
            rounded(cr, cx, ry, l, 3.0, 1.5);
            set(cr, ink, if r == 1 { 0.62 } else { 0.3 });
            let _ = cr.fill();
        }
    }
}

/// A taskbar with three app tiles in their own colours (WhatsApp, Discord, Teams).
fn app_tiles(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let (_, _, ink) = preview::neutral();
    let (bw, bh) = (w * 0.8, 40.0);
    let (bx, by) = ((w - bw) / 2.0, (h - bh) / 2.0);
    rounded(cr, bx, by, bw, bh, bh / 2.0);
    set(cr, ink, 0.08);
    let _ = cr.fill();
    // today's icons as they sit in the taskbar: a tile in each app's own colour, a white sign
    let s = 26.0;
    let gap = bw / 4.0;
    const TILES: [(f64, f64, f64); 3] = [(0.15, 0.83, 0.40), (0.35, 0.40, 0.95), (0.38, 0.39, 0.78)];
    cr.set_line_width(2.0);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_line_join(gtk::cairo::LineJoin::Round);
    for (i, c) in TILES.iter().enumerate() {
        let (cx, cy) = (bx + gap * (i as f64 + 1.0), by + bh / 2.0);
        rounded(cr, cx - s / 2.0, cy - s / 2.0, s, s, 7.0);
        cr.set_source_rgb(c.0, c.1, c.2);
        let _ = cr.fill();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        match i {
            // a speech bubble
            0 => {
                cr.arc(cx, cy - 0.5, 5.5, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
                cr.move_to(cx - 4.8, cy + 2.8);
                cr.line_to(cx - 6.2, cy + 6.2);
                cr.line_to(cx - 2.2, cy + 4.9);
                let _ = cr.stroke();
            }
            // a face: two eyes
            1 => {
                for dx in [-3.0, 3.0] {
                    cr.arc(cx + dx, cy, 2.0, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                }
            }
            // a letter
            _ => {
                cr.move_to(cx - 5.0, cy - 4.5);
                cr.line_to(cx + 5.0, cy - 4.5);
                cr.move_to(cx, cy - 4.5);
                cr.line_to(cx, cy + 5.5);
                let _ = cr.stroke();
            }
        }
    }
}

/// The processor and the queues it hands work to.
fn scheduler(cr: &gtk::cairo::Context, w: f64, h: f64) {
    let (_, view, ink) = preview::neutral();
    let (cs, cx, cy) = (38.0, 20.0, h / 2.0 - 19.0);
    for i in 0..3 {
        let o = 8.0 + i as f64 * 11.0;
        set(cr, ink, 0.55);
        cr.rectangle(cx + o, cy - 6.0, 3.0, 6.0);
        cr.rectangle(cx + o, cy + cs, 3.0, 6.0);
        cr.rectangle(cx - 6.0, cy + o, 6.0, 3.0);
        let _ = cr.fill();
    }
    rounded(cr, cx, cy, cs, cs, 6.0);
    set(cr, ink, 0.85);
    let _ = cr.fill();
    rounded(cr, cx + 11.0, cy + 11.0, cs - 22.0, cs - 22.0, 3.0);
    set(cr, view, 1.0);
    let _ = cr.fill();
    // three queues, the work in them
    let x0 = cx + cs + 10.0;
    let len = w - x0 - 14.0;
    let jobs: [&[(f64, f64)]; 3] = [&[(0.34, 0.85), (0.22, 0.5), (0.16, 0.3)], &[(0.22, 0.6), (0.3, 0.35)], &[(0.42, 0.75), (0.14, 0.3)]];
    for (i, q) in jobs.iter().enumerate() {
        let ly = cy + 3.0 + i as f64 * 12.0;
        cr.set_line_width(2.0);
        cr.move_to(cx + cs, ly + 4.0);
        cr.line_to(x0, ly + 4.0);
        set(cr, ink, 0.35);
        let _ = cr.stroke();
        rounded(cr, x0, ly, len, 8.0, 4.0);
        set(cr, ink, 0.07);
        let _ = cr.fill();
        let mut jx = x0;
        for (l, a) in q.iter() {
            rounded(cr, jx, ly, len * l - 2.0, 8.0, 4.0);
            set(cr, ink, *a);
            let _ = cr.fill();
            jx += len * l;
        }
    }
}

/// A profile's picture: the icons of up to three of its apps, overlapping a little (its own apps
/// first, then its presets' in their order); a profile of settings only shows the icons of their
/// groups; `fallback` (a symbolic) when it has neither.
pub fn profile_picture(cat: &andalus_core::catalog::Catalog, tweaks: &[Tweak], p: &andalus_core::profile::Profile, fallback: &str) -> gtk::Widget {
    const SIZE: i32 = 26;
    const STEP: i32 = 20;
    let mut ids: Vec<&str> = p.apps.iter().map(String::as_str).collect();
    for pid in &p.presets {
        let mut cur = cat.preset(pid);
        let mut hops = 0;
        while let Some(pr) = cur {
            ids.extend(pr.apps.iter().map(String::as_str));
            if pr.dynamic.as_deref() == Some("installed_on_reference") {
                ids.extend(cat.apps.iter().filter(|a| a.installed_on_reference).map(|a| a.id.as_str()));
            }
            hops += 1;
            cur = pr.extends.as_deref().filter(|_| hops < 8).and_then(|e| cat.preset(e));
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut all: Vec<_> = ids.into_iter().filter(|id| seen.insert(*id)).filter_map(|id| cat.app(id)).collect();
    // apps people open first; looks, fonts and bundles last
    all.sort_by_key(|a| matches!(a.source, andalus_core::catalog::Source::Meta) || matches!(a.category.as_str(), "theming" | "fonts"));
    let apps: Vec<_> = all.into_iter().filter(|a| crate::widgets::resolve_app_icon(a).is_some()).take(3).collect();
    let f = gtk::Fixed::new();
    let width = SIZE + 2 * STEP;
    f.set_size_request(width, SIZE);
    f.set_valign(gtk::Align::Center);
    f.set_direction(gtk::TextDirection::Ltr);
    if apps.is_empty() {
        let mut syms: Vec<&str> = vec![];
        for id in &p.tweaks {
            let s = tweaks.iter().find(|t| &t.id == id).map(|t| crate::changes::category_icon(&t.category));
            if let Some(s) = s.filter(|s| !syms.contains(s)) {
                syms.push(s);
            }
        }
        syms.truncate(3);
        if syms.is_empty() {
            syms.push(fallback);
        }
        let gap = (width - 16 * syms.len() as i32) / (syms.len() as i32 + 1);
        for (i, s) in syms.iter().enumerate() {
            f.put(&crate::widgets::sym(s), (gap + i as i32 * (16 + gap)) as f64, ((SIZE - 16) / 2) as f64);
        }
        return f.upcast();
    }
    // centred, the first app on top
    let x0 = (width - (SIZE + (apps.len() as i32 - 1) * STEP)) / 2;
    for (i, a) in apps.iter().enumerate().rev() {
        f.put(&crate::widgets::app_icon(a, SIZE), (x0 + i as i32 * STEP) as f64, 0.0);
    }
    f.upcast()
}
