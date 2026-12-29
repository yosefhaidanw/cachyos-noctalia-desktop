//! The desktop in small beside the options of the look: every group of the Look page changes
//! something in it. A real photograph as the wallpaper (the same court by day and by night), the
//! file manager in front of a terminal of glass, and the taskbar in its style, all in the chosen
//! colours, fonts and icons. While a style, a theme or a font is chosen, two applications (one
//! drawn in the application style, one in the GTK theme) and Plasma's pop-up take their place.
//! Alt+Tab opens the switcher over these very windows; the login page shows the three screens
//! before the desktop. The window goes down into the panel the way it was chosen to
//! ([`Desk::play`]).
use crate::i18n::is_arabic;
use crate::lookdata::LookCtx;
use crate::mock::{value, Icons};
use crate::pic::Pic;
use crate::preview::{self, Bar, Painter, Rgb, Style, StyleLook, TermLook};
use andalus_core::tweaks::Tweak;
use gtk::prelude::*;
use gtk::{cairo, gdk, graphene, gsk, pango};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

mod bar;
mod files;
mod near;
pub mod wall;
use bar::{Edge, Hides, Taskbar};

/// The height the desktop is drawn for.
const H: f64 = 350.0;
const EDGE: f64 = 13.0;
const GAP: f64 = 11.0;
/// Until then the window stands, then it goes down, is gone, and comes back (seconds).
const PLAY: [f64; 5] = [0.25, 0.95, 1.35, 2.05, 2.15];

const WHITE: Rgb = (1.0, 1.0, 1.0);

type Node = gsk::RenderNode;
/// x, y, width, height
type At = (f64, f64, f64, f64);

fn rect(x: f64, y: f64, w: f64, h: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, w as f32, h as f32)
}

fn point(x: f64, y: f64) -> graphene::Point {
    graphene::Point::new(x as f32, y as f32)
}

fn node(f: impl FnOnce(&gtk::Snapshot)) -> Option<Node> {
    let s = gtk::Snapshot::new();
    f(&s);
    s.to_node()
}

fn fill(cr: &cairo::Context, c: Rgb, a: f64) {
    cr.set_source_rgba(c.0, c.1, c.2, a);
    let _ = cr.fill();
}

fn line(cr: &cairo::Context, c: Rgb, a: f64) {
    cr.set_source_rgba(c.0, c.1, c.2, a);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
}

fn bright(c: Rgb) -> f64 {
    c.0 * 0.3 + c.1 * 0.59 + c.2 * 0.11
}

/// The wallpaper alone.
pub fn wall_card(lc: &LookCtx, light: bool) -> Pic {
    let court = photo(lc, light);
    Pic::free(
        Box::new(move |sn, _, w, h| {
            if let Some(t) = wall::now().map(|x| x.sharp).or_else(|| court.clone()) {
                cover(sn, &t, w, h);
            }
        }),
        60.0,
    )
}

/// Is this colour scheme one for the day?
pub fn is_bright(lc: &LookCtx, scheme: &str) -> bool {
    bright(preview::colors_of(lc, scheme)[0]) > 0.5
}

/// What can be read on `c`.
fn on(c: Rgb) -> Rgb {
    if bright(c) > 0.62 { (0.08, 0.09, 0.1) } else { WHITE }
}

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

/// Slow at both ends.
fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A picture for behind the windows, with edges enough to tell a blurred one from a sharp one.
pub fn wallpaper(cr: &cairo::Context, w: f64, h: f64) {
    preview::backdrop(cr, w, h);
    cr.save().ok();
    // the fields of the hill, light and dark
    cr.move_to(0.0, h * 0.75);
    cr.line_to(w, h * 0.35);
    cr.line_to(w, h);
    cr.line_to(0.0, h);
    cr.close_path();
    cr.clip();
    let step = h * 0.075;
    let mut x = -h;
    let mut i = 0;
    while x < w + h {
        cr.move_to(x, h);
        cr.line_to(x + h * 0.75, 0.0);
        cr.line_to(x + h * 0.75 + step * 0.45, 0.0);
        cr.line_to(x + step * 0.45, h);
        cr.close_path();
        fill(cr, if i % 2 == 0 { WHITE } else { (0.0, 0.0, 0.0) }, 0.16);
        x += step;
        i += 1;
    }
    cr.restore().ok();
}

/// Glass over the wallpaper: what is behind a surface, softened by `blur`, and the surface's own colour.
pub fn glass(sn: &gtk::Snapshot, behind: Option<&Node>, (x, y, w, h): At, r: f64, blur: f64, c: Rgb, a: f64) {
    sn.push_rounded_clip(&gsk::RoundedRect::from_rect(rect(x, y, w, h), r as f32));
    if let (Some(b), true) = (behind, blur > 0.0 && a < 1.0) {
        // (only what can be seen through it is softened: without a GPU a blur is dear)
        let m = blur * 3.0;
        sn.push_blur(blur);
        sn.push_clip(&rect(x - m, y - m, w + 2.0 * m, h + 2.0 * m));
        sn.append_node(b);
        sn.pop();
        sn.pop();
    }
    sn.append_color(&gdk::RGBA::new(c.0 as f32, c.1 as f32, c.2 as f32, a as f32), &rect(x, y, w, h));
    sn.pop();
}

/// The blur of an option, in the small picture.
pub fn blur_of(strength: &str) -> f64 {
    match strength {
        "0" => 0.0,
        "default" => 9.0,
        _ => 3.0,
    }
}

/// Text in the desktop's fonts.
struct Pen<'a> {
    of: &'a gtk::Widget,
    desk: &'a Desk,
}

impl Pen<'_> {
    fn text(&self, t: &str, px: f64, bold: bool) -> pango::Layout {
        let arabic = t.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
        self.with(t, if arabic { &self.desk.arabic } else { &self.desk.ui.0 }, px, bold)
    }

    fn code(&self, t: &str, px: f64) -> pango::Layout {
        self.with(t, &self.desk.mono, px, false)
    }

    fn with(&self, t: &str, family: &str, px: f64, bold: bool) -> pango::Layout {
        let l = self.of.create_pango_layout(Some(t));
        let mut f = pango::FontDescription::new();
        // (one that is not installed: another of its kind)
        f.set_family(&format!("{family}, {}", if family == self.desk.mono { "monospace" } else { "sans-serif" }));
        f.set_absolute_size(px * f64::from(pango::SCALE));
        if bold {
            f.set_weight(pango::Weight::Semibold);
        }
        l.set_font_description(Some(&f));
        l
    }

    fn put(&self, sn: &gtk::Snapshot, l: &pango::Layout, x: f64, y: f64, c: Rgb) {
        sn.save();
        sn.translate(&point(x, y));
        sn.append_layout(l, &gdk::RGBA::new(c.0 as f32, c.1 as f32, c.2 as f32, 1.0));
        sn.restore();
    }

    #[allow(clippy::too_many_arguments)]
    /// Cut at `room`; `at` 0: from the left, 0.5: in the middle, 1: to the right. `y`: its middle.
    fn fit(&self, sn: &gtk::Snapshot, l: &pango::Layout, x: f64, y: f64, room: f64, at: f64, c: Rgb) {
        if f64::from(l.pixel_size().0) > room {
            l.set_ellipsize(pango::EllipsizeMode::End);
            l.set_width((room.max(1.0) * f64::from(pango::SCALE)) as i32);
        }
        let (w, h) = l.pixel_size();
        self.put(sn, l, x + (room - f64::from(w)) * at, y - f64::from(h) / 2.0, c);
    }
}

/// The colours and corners an application draws its controls with.
#[derive(Clone, Copy)]
struct Look {
    win: Rgb,
    view: Rgb,
    button: Rgb,
    accent: Rgb,
    ink: Rgb,
    radius: f64,
    /// how strong the lines round buttons and fields are
    edge: f64,
}

impl Look {
    fn button(&self, cr: &cairo::Context, (x, y, w, h): At, main: bool) {
        preview::rounded(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, self.radius);
        fill(cr, if main { self.accent } else { self.button }, 1.0);
        if !main && self.edge > 0.0 {
            preview::rounded(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, self.radius);
            line(cr, self.ink, self.edge);
        }
    }

    fn tick(&self, cr: &cairo::Context, x: f64, y: f64, s: f64) {
        preview::rounded(cr, x, y, s, s, (self.radius * 0.6).min(s * 0.35));
        fill(cr, self.accent, 1.0);
        cr.move_to(x + s * 0.24, y + s * 0.52);
        cr.line_to(x + s * 0.43, y + s * 0.72);
        cr.line_to(x + s * 0.77, y + s * 0.30);
        let c = on(self.accent);
        cr.set_source_rgb(c.0, c.1, c.2);
        cr.set_line_width(1.6);
        let _ = cr.stroke();
    }

    fn slider(&self, cr: &cairo::Context, x: f64, y: f64, w: f64, part: f64) {
        let t = if self.radius > 6.0 { 6.0 } else { 4.0 };
        preview::rounded(cr, x, y - t / 2.0, w, t, t / 2.0);
        fill(cr, self.ink, 0.22);
        preview::rounded(cr, x, y - t / 2.0, w * part, t, t / 2.0);
        fill(cr, self.accent, 1.0);
        // round as the style is
        let r = 6.5;
        preview::rounded(cr, x + w * part - r, y - r, 2.0 * r, 2.0 * r, if self.radius < 3.5 { 3.0 } else { r });
        fill(cr, mix(self.button, WHITE, if bright(self.button) < 0.5 { 0.75 } else { 1.0 }), 1.0);
        preview::rounded(cr, x + w * part - r + 0.5, y - r + 0.5, 2.0 * r - 1.0, 2.0 * r - 1.0, if self.radius < 3.5 { 3.0 } else { r });
        line(cr, (0.0, 0.0, 0.0), 0.35);
    }
}

/// A GTK theme.
#[derive(Clone, Copy)]
struct Gtk {
    look: Look,
    head: Rgb,
    /// the window's corners
    corner: f64,
    /// buttons of the Windows kind in the header
    square: bool,
}

/// What the desktop is seen doing.
#[derive(Clone, Copy, PartialEq)]
enum Scene {
    /// the desktop as one sees it every day
    Desk,
    /// programs with buttons, fields and text, and a pop-up: what styles and fonts are about
    Work,
    /// one thing for a card
    Files,
    Bar,
    /// a ready look, close by
    Near,
    /// the window switcher is open
    Tab,
    /// before the desktop: the screen in the front (0 login, 1 splash, 2 boot)
    Before(usize),
}

/// The parts that stay while the window moves.
struct Made {
    size: (i32, i32, i32, i32),
    rest: Option<Node>,
    window: Option<Node>,
    /// the window as one picture, for its way
    moving: RefCell<Option<Node>>,
    at: At,
    /// where it goes: the panel's button
    to: (f64, f64),
}

/// The desktop as the chosen options make it.
pub struct Desk {
    scene: Scene,
    bar: Bar,
    palette: [Rgb; 5],
    app: Look,
    /// the colours of what lies in front: the file window and the taskbar
    front: Look,
    gtk: Gtk,
    /// the GTK window's buttons, left and right
    gtk_bar: (usize, String),
    plasma: Look,
    ui: (String, f64),
    mono: String,
    arabic: String,
    /// the pre-rendered lines of the fonts that are not installed (interface, Arabic, code)
    lines: [Option<gdk::Texture>; 3],
    /// the fonts are being chosen: the window shows a page of text
    page: bool,
    icons: Icons,
    pointer: Option<(gdk::Texture, f64)>,
    term: TermLook,
    konsole: bool,
    fetch: String,
    blur: f64,
    lamp: bool,
    dock: bool,
    /// the taskbar of Andalus, None: Plasma's panel
    shell: Option<Taskbar>,
    /// the file manager
    files: String,
    /// the photograph behind it all
    photo: Option<gdk::Texture>,
    near: String,
    tabs: String,
    all_desks: bool,
    shine: bool,
    login: String,
    splash: Painter,
    boot: Painter,
    /// how far the window is on its way into the panel (0..1)
    way: Rc<Cell<f64>>,
    made: RefCell<Option<Made>>,
}

impl Desk {
    /// `pick`: the option of a group; `by_hand`: a font or theme that was set without Andalus;
    /// `near`: the group that is being looked at: what it needs to be seen is there, too.
    pub fn new<'a>(lc: &LookCtx, pick: impl Fn(&str) -> Option<&'a Tweak>, by_hand: impl Fn(&str) -> Option<String>, near: &str) -> Desk {
        let one = |group: &str, key: &str| value(pick(group), key).or_else(|| by_hand(group));
        // (the buttons' shape and the bar's height are Klassy's: chosen, they are seen on its bar)
        let klassy = matches!(near, "klassy-style" | "titlebar-height") || value(pick("decoration"), "theme").as_deref() != Some("Breeze");
        let style = if klassy { Style::from(&value(pick("klassy-style"), "style").unwrap_or_default()) } else { Style::Breeze };
        let bar = Bar {
            left: value(pick("button-layout"), "left").unwrap_or_else(|| "M".into()),
            right: value(pick("button-layout"), "right").unwrap_or_else(|| "IAX".into()),
            style,
            margin: value(pick("titlebar-height"), "margin").filter(|_| klassy).and_then(|m| m.parse().ok()).unwrap_or(7.0),
        };
        let scheme = value(pick("colors"), "scheme").unwrap_or_else(|| "BreezeDark".into());
        let p = preview::colors_of(lc, &scheme);
        let own = |style: &str, theme: &str, kind: &str| -> Look {
            let StyleLook { pal: (win, button, accent, ink), radius, edge, .. } = preview::style_look(kind, style, theme, &p);
            // (a kvantum theme brings its colours, the others take the scheme's)
            let view = if (win, ink) == (p[0], p[4]) { p[1] } else { mix(win, if bright(win) > 0.5 { WHITE } else { (0.0, 0.0, 0.0) }, 0.25) };
            Look { win, view, button, accent, ink, radius, edge }
        };
        let kvantum = near == "kvantum-theme" || value(pick("app-style"), "style").as_deref() == Some("kvantum");
        let app = if kvantum {
            own("kvantum", &value(pick("kvantum-theme"), "theme").unwrap_or_default(), "style")
        } else {
            own(&value(pick("app-style"), "style").unwrap_or_else(|| "Breeze".into()), "", "style")
        };
        let gtk = gtk_look(&value(pick("gtk-theme"), "theme").or_else(|| by_hand("gtk-theme")).unwrap_or_default(), &p);
        // (the colour scheme is what one sees; only where GTK's theme is the question, it is that)
        let front = if matches!(near, "gtk-theme" | "file-manager") { gtk.look } else { Look { win: p[0], view: p[1], button: p[2], accent: p[3], ink: p[4], radius: gtk.look.radius, edge: gtk.look.edge } };
        let size = value(pick("cursor-size"), "size").and_then(|s| s.parse().ok()).unwrap_or(24u32);
        let pointer = one("cursor", "theme").or_else(|| lc.current_cursor.clone()).and_then(|t| preview::pointer(lc, &t, size));
        // the terminal's options are three groups; Konsole has a profile of its own
        let konsole = near == "konsole-profile";
        let mut look = std::collections::BTreeMap::new();
        for g in if konsole { ["konsole-profile"].as_slice() } else { ["terminal-opacity", "terminal-padding", "terminal-theme"].as_slice() } {
            if let Some(p) = pick(g).and_then(|t| t.preview.as_ref()) {
                look.extend(p.values.clone());
            }
        }
        let family = |group: &str, other: &str| one(group, "family").unwrap_or_else(|| other.into());
        let (ui, arabic, mono) = (family("ui-font", "Noto Sans"), family("arabic-font", "sans-serif"), family("mono-font", "monospace"));
        let line = |f: &str| if lc.has_font(f) || lc.force_live { None } else { preview::asset_texture(lc, &preview::asset_path("fonts", f)) };
        let layout = value(pick("button-layout"), "gtk").unwrap_or_else(|| ":minimize,maximize,close".into());
        let (l, r) = layout.split_once(':').unwrap_or(("", "close"));
        Desk {
            scene: match near {
                "window-switcher" | "switcher-windows" | "switcher-highlight" => Scene::Tab,
                "login-screen" => Scene::Before(0),
                "splash" => Scene::Before(1),
                "boot-splash" => Scene::Before(2),
                "app-style" | "kvantum-theme" | "plasma-style" | "gtk-theme" | "ui-font" | "ui-font-size" | "mono-font" | "arabic-font" => Scene::Work,
                _ => Scene::Desk,
            },
            gtk,
            front,
            gtk_bar: (l.split(',').filter(|x| !x.is_empty()).count(), r.split(',').filter_map(|x| match x { "minimize" => Some('I'), "maximize" => Some('A'), "close" => Some('X'), _ => None }).collect()),
            plasma: own("", &value(pick("plasma-style"), "theme").unwrap_or_else(|| "default".into()), "plasma"),
            lines: [line(&ui), line(&arabic), line(&mono)],
            page: near.contains("font"),
            ui: (ui, value(pick("ui-font-size"), "size").and_then(|s| s.parse().ok()).unwrap_or(10.0)),
            mono,
            arabic,
            icons: Icons::of(lc, &one("icons", "theme").unwrap_or_default()),
            pointer,
            term: { let mut t = TermLook::of(&look); if t.theme == "Adwaita" && bright(p[0]) < 0.5 { t.theme = "Adwaita Dark".into() } t },
            konsole,
            fetch: value(pick("fastfetch"), "style").unwrap_or_else(|| "stock".into()),
            blur: blur_of(&value(pick("translucency"), "strength").unwrap_or_else(|| "default".into())),
            lamp: value(pick("minimize-animation"), "effect").as_deref() == Some("magiclamp"),
            dock: style == Style::Circles,
            shell: value(pick("taskbar-style"), "style").map(|style| Taskbar {
                style,
                edge: match value(pick("taskbar-position"), "position").as_deref() {
                    Some("top") => Some(Edge::Top),
                    Some("bottom") => Some(Edge::Bottom),
                    Some("left") => Some(Edge::Left),
                    Some("right") => Some(Edge::Right),
                    _ => None,
                },
                size: match value(pick("taskbar-size"), "size").as_deref() {
                    Some("compact") => 0.88,
                    Some("large") => 1.15,
                    _ => 1.0,
                },
                hides: match value(pick("taskbar-visibility"), "visibility").as_deref() {
                    Some("smart") => Hides::Smart,
                    Some("auto") => Hides::Auto,
                    _ => Hides::No,
                },
            }),
            files: value(pick("file-manager"), "app").unwrap_or_else(|| "thunar".into()),
            photo: photo(lc, bright(p[0]) > 0.5),
            near: near.into(),
            tabs: value(pick("window-switcher"), "style").unwrap_or_else(|| "sidebar".into()),
            all_desks: value(pick("switcher-windows"), "scope").as_deref() == Some("all"),
            shine: value(pick("switcher-highlight"), "on").as_deref() != Some("false"),
            login: match (value(pick("login-screen"), "match").as_deref(), value(pick("login-screen"), "theme").as_deref()) {
                (Some("true"), _) => "match".into(),
                (_, Some(t)) => t.into(),
                _ => String::new(),
            },
            splash: preview::splash_card(value(pick("splash"), "theme").as_deref() != Some("None")),
            boot: preview::boot_card(&value(pick("boot-splash"), "theme").unwrap_or_else(|| "bgrt".into())),
            way: Rc::default(),
            made: RefCell::default(),
            palette: p,
            app,
            bar,
        }
    }

    /// The window's way into the panel is told by this from now on.
    pub fn on_way(mut self, way: &Rc<Cell<f64>>) -> Desk {
        self.way = way.clone();
        self
    }

    pub fn pic(self) -> Pic {
        self.pic_of(H)
    }

    /// For the card of a ready look.
    pub fn near_pic(mut self) -> Pic {
        self.scene = Scene::Near;
        self.pic_of(near::HIGH)
    }

    fn pic_of(self, high: f64) -> Pic {
        Pic::free(Box::new(move |sn, of, w, h| self.draw(sn, of, w, h)), high)
    }

    /// Let the window go down and come back once in `pic`, whose desktop follows `way`. Without
    /// animations it stands half way.
    pub fn play(pic: &Pic, way: &Rc<Cell<f64>>) {
        if !gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations()) {
            way.set(0.5);
            pic.queue_draw();
            return;
        }
        thread_local! { static TURN: Cell<u32> = const { Cell::new(0) }; }
        let turn = TURN.get() + 1;
        TURN.set(turn);
        let (way, from) = (way.clone(), Cell::new(None));
        pic.add_tick_callback(move |p, clock| {
            // (pressed again meanwhile: the newer one plays)
            if TURN.get() != turn {
                return gtk::glib::ControlFlow::Break;
            }
            let now = clock.frame_time();
            let t = (now - from.get().unwrap_or_else(|| {
                from.set(Some(now));
                now
            })) as f64 / 1e6;
            let [a, b, c, d, end] = PLAY;
            way.set(if t < c { (t - a) / (b - a) } else { (d - t) / (d - c) }.clamp(0.0, 1.0));
            p.queue_draw();
            if t < end { gtk::glib::ControlFlow::Continue } else { gtk::glib::ControlFlow::Break }
        });
    }

    fn draw(&self, sn: &gtk::Snapshot, of: &gtk::Widget, w: f64, h: f64) {
        let pen = Pen { of, desk: self };
        let size = ((w * 8.0) as i32, (h * 8.0) as i32, drawn_width(of), wall::turn());
        if self.made.borrow().as_ref().is_none_or(|m| m.size != size) {
            self.made.replace(Some(match self.scene {
                Scene::Before(front) => Made { size, rest: node(|sn| self.before(&pen, sn, w, h, front)), window: None, moving: RefCell::default(), at: (0.0, 0.0, 1.0, 1.0), to: (0.0, 0.0) },
                Scene::Files => Made { size, rest: node(|sn| self.alone(&pen, sn, w, h)), window: None, moving: RefCell::default(), at: (0.0, 0.0, 1.0, 1.0), to: (0.0, 0.0) },
                Scene::Bar => Made { size, rest: node(|sn| { let back = self.paper(&pen, w, h); if let Some(p) = &back { sn.append_node(p) } self.bar_only(&pen, sn, back.as_ref(), w, h, &self.near) }), window: None, moving: RefCell::default(), at: (0.0, 0.0, 1.0, 1.0), to: (0.0, 0.0) },
                Scene::Near => Made { size, rest: node(|sn| self.close_by(&pen, sn, w, h)), window: None, moving: RefCell::default(), at: (0.0, 0.0, 1.0, 1.0), to: (0.0, 0.0) },
                Scene::Desk => self.day(&pen, size, w, h),
                s => self.make(&pen, size, w, h, s == Scene::Tab),
            }));
        }
        let made = self.made.borrow();
        let Some(m) = made.as_ref() else { return };
        if let Some(n) = &m.rest {
            sn.append_node(n);
        }
        if let Some(n) = &m.window {
            let t = self.way.get();
            if t <= 0.0 {
                shift(sn, n, m.at.0, m.at.1);
            } else {
                // (drawn once: every step only bends the picture)
                let mut p = m.moving.borrow_mut();
                let n = p.get_or_insert_with(|| still(of, n, m.at.2, m.at.3).unwrap_or_else(|| n.clone()));
                if self.lamp {
                    lamp(sn, n, m.at, m.to, t);
                } else {
                    squash(sn, n, m.at, m.to, t);
                }
            }
        }
    }

    // --------------------------------------------------------------------------- the desktop

    /// What lies behind it all: the person's own picture, else a photograph of the court; for the
    /// card of a taskbar without its details.
    fn ground(&self) -> Option<gdk::Texture> {
        let soft = self.scene == Scene::Bar;
        match wall::now() {
            Some(w) => Some(if soft { w.soft } else { w.sharp }),
            None => self.photo.as_ref().map(|t| if soft { wall::softened(t).unwrap_or_else(|| t.clone()) } else { t.clone() }),
        }
    }

    /// The wallpaper, filling its place, or the drawn hill.
    fn paper(&self, pen: &Pen, w: f64, h: f64) -> Option<Node> {
        let ground = self.ground();
        if let Some(t) = ground.as_ref().and_then(|t| ready_photo(pen.of, t, w, h)) {
            return node(|sn| sn.append_texture(&t, &rect(0.0, 0.0, w, h)));
        }
        node(|sn| match &ground {
            Some(t) => {
                cover(sn, t, w, h);
            }
            None => wallpaper(&sn.append_cairo(&rect(0.0, 0.0, w, h)), w, h),
        })
    }

    /// The place the taskbar or the panel leaves: left, top, width, height.
    fn free(&self, w: f64, h: f64) -> At {
        match &self.shell {
            Some(b) => {
                let [t, r, d, l] = b.room(w, h);
                (l, t, w - l - r, h - t - d)
            }
            None => (0.0, 0.0, w, h - self.panel_h()),
        }
    }

    fn panel_h(&self) -> f64 {
        if self.dock { 40.0 } else { 34.0 }
    }

    /// The taskbar, or Plasma's panel; returns where a window goes.
    fn foot(&self, pen: &Pen, sn: &gtk::Snapshot, back: Option<&Node>, w: f64, h: f64) -> (f64, f64) {
        match &self.shell {
            Some(b) => self.taskbar(pen, sn, back, b, w, h),
            None => self.panel(pen, sn, back, w, h, self.panel_h())[0],
        }
    }

    /// The desktop of every day: the file manager in front of the terminal, the wallpaper round them.
    fn day(&self, pen: &Pen, size: (i32, i32, i32, i32), w: f64, h: f64) -> Made {
        let paper = self.paper(pen, w, h);
        let (fx, fy, fw, fh) = self.free(w, h);
        // (never wider than a window is; the wallpaper stays round them, so that a busy one has room)
        let used = fw.min(fh * 1.8);
        let left = fx + (fw - used) / 2.0;
        let term = ((left + used * 0.05).round(), (fy + fh * 0.08).round(), (used * 0.50).round(), (fh * 0.50).round());
        let at = ((left + used * 0.27).round(), (fy + fh * 0.19).round(), (used * 0.66).round(), (fh * 0.72).round());
        // (the command window is chosen: it stands alone, and large)
        let alone = self.near.starts_with("terminal-") || matches!(self.near.as_str(), "konsole-profile" | "fastfetch");
        let term = if alone { ((left + used * 0.12).round(), (fy + fh * 0.10).round(), (used * 0.76).round(), (fh * 0.80).round()) } else { term };
        let window = if alone { None } else { node(|sn| {
            let all = (0.0, 0.0, at.2, at.3);
            lift(sn, all, 11.0);
            self.manager(pen, sn, at.2, at.3);
            glass_edge(sn, all, 9.0, self.palette[4]);
        }) };
        let mut to = (0.0, 0.0);
        let rest = node(|sn| {
            if let Some(p) = &paper {
                sn.append_node(p);
            }
            lift(sn, term, 9.0);
            self.terminal(pen, sn, paper.as_ref(), term);
            glass_edge(sn, term, 9.0, self.palette[4]);
            to = self.foot(pen, sn, paper.as_ref(), w, h);
        });
        Made { size, rest, window, moving: RefCell::default(), at, to }
    }

    /// The file manager alone, for its card.
    fn alone(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64) {
        if let Some(p) = self.paper(pen, w, h) {
            sn.append_node(&p);
        }
        let at = (w * 0.05, h * 0.07, w * 0.90, h * 0.86);
        shadow(sn, at, 11.0);
        if let Some(n) = node(|sn| self.manager(pen, sn, at.2, at.3)) {
            shift(sn, &n, at.0, at.1);
        }
    }

    fn make(&self, pen: &Pen, size: (i32, i32, i32, i32), w: f64, h: f64, tab: bool) -> Made {
        let paper = self.paper(pen, w, h);
        let (fx, fy, fw, fh) = self.free(w, h);
        let (inner, lw) = (fh - EDGE - 10.0, ((fw - 2.0 * EDGE - GAP) * 0.6).round());
        let (rw, th) = (fw - 2.0 * EDGE - GAP - lw, ((inner - GAP) * 0.61).round());
        let (lx, ty) = (fx + EDGE, fy + EDGE);
        let (rx, by, bh) = (lx + lw + GAP, ty + th + GAP, inner - GAP - th);
        let files = node(|sn| if tab { self.manager(pen, sn, lw, th) } else { self.dialog(pen, sn, lw, th) });
        let other = node(|sn| self.gtk_app(pen, sn, lw, bh));
        let mut to = (0.0, 0.0);
        let rest = node(|sn| {
            if let Some(p) = &paper {
                sn.append_node(p);
            }
            let back = paper.as_ref();
            if tab {
                // the windows the switcher is about, the pop-up is closed
                if self.shine {
                    sn.push_opacity(0.25);
                }
                self.terminal(pen, sn, back, (rx, ty, rw, inner));
                if self.shine {
                    sn.pop();
                }
                to = self.foot(pen, sn, back, w, h);
                let term = node(|sn| {
                    let own = self.paper(pen, lw, th);
                    self.terminal(pen, sn, own.as_ref(), (0.0, 0.0, lw, th))
                });
                let web = node(|sn| self.web(pen, sn, lw, th));
                let ar = is_arabic();
                let open: [(Option<&Node>, At, usize, &str); 4] = [
                    (files.as_ref(), (lx, ty, lw, th), 11, if ar { "ملفاتي" } else { "Files" }),
                    (other.as_ref(), (lx, by, lw, bh), 7, if ar { "الصور" } else { "Photos" }),
                    (term.as_ref(), (rx, ty, lw, th), 3, if ar { "الطرفية" } else { "Terminal" }),
                    (web.as_ref(), (0.0, 0.0, lw, th), 4, if ar { "الويب" } else { "Web" }),
                ];
                for (i, (n, at, ..)) in open.iter().enumerate().take(2) {
                    // the chosen one in its place, the others faint
                    let faint = self.shine && i != 1;
                    if faint {
                        sn.push_opacity(0.25);
                    }
                    if let Some(n) = n {
                        shift(sn, n, at.0, at.1);
                    }
                    if faint {
                        sn.pop();
                    }
                }
                self.switcher(pen, sn, back, w, h, &open[..if self.all_desks { 4 } else { 3 }]);
                return;
            }
            self.terminal(pen, sn, back, (rx, ty, rw, th));
            if let Some(n) = &other {
                shift(sn, n, lx, by);
            }
            self.popup(pen, sn, back, (rx, by, rw, bh));
            to = self.foot(pen, sn, back, w, h);
        });
        Made { size, rest, window: if tab { None } else { files }, moving: RefCell::default(), at: (lx, ty, lw, th), to }
    }

    /// A program in the application style: some files to open, or while fonts are chosen a page of text.
    fn dialog(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64) {
        let [win, _, _, _, ink] = self.palette;
        let k = &self.app;
        let th = 30.0 + 2.0 * (self.bar.margin - 7.0);
        let size = self.ui.1 * 96.0 / 72.0;
        let ar = is_arabic();
        let (row, foot) = (size + 10.0, size + 12.0);
        let (x0, x1, by) = (12.0, w - 12.0, h - 10.0 - foot);
        let (main, no) = if ar { ("فتح", "إلغاء") } else { ("Open", "Cancel") };
        let bw = size * 4.6;
        let shown = by - 6.0 - row;
        {
            let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
            preview::draw_bar(&cr, &self.bar, (w, h), (win, k.win, ink));
            // what the window is about, on its own ground
            cr.rectangle(1.0, th, w - 2.0, shown - th - 2.0);
            fill(&cr, k.view, 1.0);
            // a tick box, a slider, a field and two buttons
            let y = shown + row / 2.0;
            k.tick(&cr, self.from(w, x0, 14.0), y - 7.0, 14.0);
            self.slide(&cr, k, w, w * 0.55, y, x1 - w * 0.55 - 7.0, 0.62);
            k.button(&cr, (self.from(w, x1 - bw, bw), by, bw, foot), true);
            k.button(&cr, (self.from(w, x1 - 2.0 * bw - 8.0, bw), by, bw, foot), false);
            let fw = x1 - 2.0 * bw - 18.0 - x0;
            let fx = self.from(w, x0, fw);
            preview::rounded(&cr, fx + 0.5, by + 0.5, fw - 1.0, foot - 1.0, k.radius);
            fill(&cr, k.view, 1.0);
            preview::rounded(&cr, fx + 0.5, by + 0.5, fw - 1.0, foot - 1.0, k.radius);
            line(&cr, k.accent, 0.8);
        }
        let (from, to) = preview::title_room(&self.bar, w);
        pen.fit(sn, &pen.text(if ar { "ملفاتي" } else { "Files" }, size, true), from + 4.0, th / 2.0, to - from - 8.0, 0.5, ink);
        let y = shown + row / 2.0;
        self.say(pen, sn, &pen.text(if ar { "الملفات المخفية" } else { "Hidden files" }, size, false), w, x0 + 20.0, y, w * 0.55 - x0 - 30.0, 0.0, k.ink);
        self.say(pen, sn, &pen.text(main, size, true), w, x1 - bw + 4.0, by + foot / 2.0, bw - 8.0, 0.5, on(k.accent));
        self.say(pen, sn, &pen.text(no, size, false), w, x1 - 2.0 * bw - 4.0, by + foot / 2.0, bw - 8.0, 0.5, k.ink);
        self.say(pen, sn, &pen.text(if ar { "Notes 12" } else { "ملاحظات ١٢" }, size, false), w, x0 + 7.0, by + foot / 2.0, x1 - 2.0 * bw - 32.0 - x0, 0.0, k.ink);
        let room = shown - 2.0 - th;
        if self.page {
            // the three fonts, each a line as wide as the window
            let each = room / 3.0;
            for (i, (text, family)) in [(preview::SAMPLE_UI, &self.ui.0), (preview::SAMPLE_AR, &self.arabic), (preview::SAMPLE_CODE, &self.mono)].into_iter().enumerate() {
                let y = th + each * i as f64;
                let least = (w - 28.0, each - 4.0);
                sn.save();
                if let Some(t) = &self.lines[i] {
                    let k2 = (least.0 / f64::from(t.width())).min(least.1 / f64::from(t.height()));
                    let (tw, tall) = (f64::from(t.width()) * k2, f64::from(t.height()) * k2);
                    let all = rect((w - tw) / 2.0, y + (each - tall) / 2.0, tw, tall);
                    // (its letters, in this window's colour)
                    sn.push_mask(gsk::MaskMode::Alpha);
                    sn.append_scaled_texture(t, gsk::ScalingFilter::Trilinear, &all);
                    sn.pop();
                    sn.append_color(&gdk::RGBA::new(k.ink.0 as f32, k.ink.1 as f32, k.ink.2 as f32, 1.0), &all);
                    sn.pop();
                } else {
                    // (the interface font also shows its size)
                    let l = pen.with(text, family, if i == 0 { size * 1.15 } else { 16.0 }, false);
                    let (lw, lh) = l.pixel_size();
                    let k2 = (least.0 / f64::from(lw.max(1))).min(least.1 / f64::from(lh.max(1))).min(1.0);
                    sn.translate(&point((w - f64::from(lw) * k2) / 2.0, y + (each - f64::from(lh) * k2) / 2.0));
                    sn.scale(k2 as f32, k2 as f32);
                    pen.put(sn, &l, 0.0, 0.0, k.ink);
                }
                sn.restore();
            }
            return;
        }
        // three files, and the pointer in a place of its own
        let cell = (w - 24.0) / 3.7;
        let pic = (room - size * 1.5 - 14.0).clamp(14.0, 44.0);
        let top = th + (room - pic - size * 1.5 - 5.0) / 2.0;
        let names: [(usize, &str); 3] = if ar { [(1, "مستندات"), (7, "الصور"), (8, "Videos")] } else { [(1, "Notes"), (7, "Pictures"), (8, "فيديو")] };
        {
            let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
            preview::rounded(&cr, self.from(w, x0 + 2.0, cell - 4.0), top - 4.0, cell - 4.0, pic + size * 1.5 + 11.0, k.radius.min(8.0));
            fill(&cr, k.accent, 0.32);
        }
        for (i, (icon, name)) in names.iter().enumerate() {
            let x = self.from(w, x0 + cell * i as f64, cell);
            self.icons.draw(sn, *icon, x + (cell - pic) / 2.0, top, pic);
            pen.fit(sn, &pen.text(name, size, false), x + 4.0, top + pic + 4.0 + size * 0.75, cell - 8.0, 0.5, k.ink);
        }
        if let Some((t, s)) = &self.pointer {
            let k = s / f64::from(t.height()).max(1.0);
            let pw = f64::from(t.width()) * k;
            sn.append_scaled_texture(t, gsk::ScalingFilter::Trilinear, &rect(self.from(w, x0 + cell * 3.35 - pw / 2.0, pw), th + (room - s) / 2.0, pw, *s));
        }
    }

    /// A slider, which fills from the side one reads from.
    #[allow(clippy::too_many_arguments)]
    fn slide(&self, cr: &cairo::Context, k: &Look, all: f64, x: f64, y: f64, w: f64, part: f64) {
        cr.save().ok();
        if is_arabic() {
            cr.translate(all, 0.0);
            cr.scale(-1.0, 1.0);
        }
        k.slider(cr, x, y, w, part);
        cr.restore().ok();
    }

    /// A GTK program in its theme.
    fn gtk_app(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64) {
        let (g, k) = (&self.gtk, &self.gtk.look);
        let size = self.ui.1 * 96.0 / 72.0;
        let head = 29.0;
        let ar = is_arabic();
        let foot = size + 11.0;
        let card = h - head - foot - 21.0;
        let bw = size * 4.6;
        {
            let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
            cr.save().ok();
            preview::rounded(&cr, 0.5, 0.5, w - 1.0, h - 1.0, g.corner);
            cr.clip();
            cr.rectangle(0.0, 0.0, w, h);
            fill(&cr, k.win, 1.0);
            cr.rectangle(0.0, 0.0, w, head);
            fill(&cr, g.head, 1.0);
            cr.restore().ok();
            preview::rounded(&cr, 0.5, 0.5, w - 1.0, h - 1.0, g.corner);
            line(&cr, k.ink, 0.2);
            // the header's buttons, in the order that was chosen
            for i in 0..self.gtk_bar.0 {
                preview::rounded(&cr, 10.0 + 18.0 * i as f64, head / 2.0 - 6.0, 12.0, 12.0, 3.0);
                fill(&cr, k.ink, 0.5);
            }
            let step = if g.square { 30.0 } else { 25.0 };
            for (i, c) in self.gtk_bar.1.chars().rev().enumerate() {
                let cx = w - step * (i as f64 + 0.5) - if g.square { 2.0 } else { 6.0 };
                if !g.square {
                    cr.arc(cx, head / 2.0, 9.0, 0.0, std::f64::consts::TAU);
                    fill(&cr, k.ink, 0.12);
                }
                preview::sign(&cr, c, cx, head / 2.0, 3.8, k.ink);
            }
            // a row with a switch
            let (cy, r) = (head + 7.0, k.radius);
            preview::rounded(&cr, 12.0, cy, w - 24.0, card, r);
            fill(&cr, k.view, 1.0);
            preview::rounded(&cr, 12.5, cy + 0.5, w - 25.0, card - 1.0, r);
            line(&cr, k.ink, 0.10);
            let (sw, sh) = (32.0, 17.0);
            let (sx, sy) = (self.from(w, w - 22.0 - sw, sw), cy + (card - sh) / 2.0);
            preview::rounded(&cr, sx, sy, sw, sh, sh / 2.0);
            fill(&cr, k.accent, 1.0);
            cr.arc(if ar { sx + sh / 2.0 } else { sx + sw - sh / 2.0 }, sy + sh / 2.0, sh / 2.0 - 2.0, 0.0, std::f64::consts::TAU);
            fill(&cr, WHITE, 1.0);
            let y = h - foot - 7.0;
            k.button(&cr, (self.from(w, w - 12.0 - bw, bw), y, bw, foot), true);
            k.button(&cr, (self.from(w, w - 20.0 - 2.0 * bw, bw), y, bw, foot), false);
        }
        pen.fit(sn, &pen.text("GTK", size, true), w * 0.3, head / 2.0, w * 0.4, 0.5, k.ink);
        self.say(pen, sn, &pen.text(if ar { "الوضع الليلي" } else { "Night light" }, size, false), w, 22.0, head + 7.0 + card / 2.0, w - 92.0, 0.0, k.ink);
        let y = h - foot / 2.0 - 7.0;
        self.say(pen, sn, &pen.text(if ar { "حفظ" } else { "Save" }, size, true), w, w - 8.0 - bw, y, bw - 8.0, 0.5, on(k.accent));
        self.say(pen, sn, &pen.text(if ar { "رجوع" } else { "Back" }, size, false), w, w - 16.0 - 2.0 * bw, y, bw - 8.0, 0.5, k.ink);
    }

    /// The window of the other desktop.
    fn web(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64) {
        let [win, _, _, _, ink] = self.palette;
        preview::draw_window(&sn.append_cairo(&rect(0.0, 0.0, w, h)), &self.bar, (0.0, 0.0, w, h), None, (win, self.app.view, ink));
        let (from, to) = preview::title_room(&self.bar, w);
        pen.fit(sn, &pen.text(if is_arabic() { "الويب" } else { "Web" }, self.ui.1 * 96.0 / 72.0, true), from + 4.0, 15.0 + self.bar.margin - 7.0, to - from - 8.0, 0.5, ink);
    }

    /// The terminal, through which the desk is seen, with fastfetch's lines and some code.
    fn terminal(&self, pen: &Pen, sn: &gtk::Snapshot, back: Option<&Node>, (x, y, w, h): At) {
        let (bg, fg, prompt, accent) = self.term_colors();
        glass(sn, back, (x, y, w, h), 9.0, self.blur, bg, self.term.opacity);
        let pad = 5.0 + self.term.padding;
        let mut top = y + pad;
        sn.push_clip(&rect(x, y, w, h - pad / 2.0));
        if self.konsole {
            // Konsole's own bar
            pen.fit(sn, &pen.text("Konsole", 11.5, true), x + 10.0, y + 12.0, w - 20.0, 0.5, fg);
            top += 20.0;
        }
        let px = 11.0;
        let step = px * 1.5;
        // (fastfetch's lines come after the command)
        let begin = top + step;
        let mut row = |x: f64, room: f64, parts: &[(&str, Rgb)]| {
            if top + step > y + h - pad / 2.0 {
                return;
            }
            let mut at = x;
            for (t, c) in parts {
                let l = pen.code(t, px);
                let left = (x + room - at).max(1.0);
                if f64::from(l.pixel_size().0) > left {
                    l.set_ellipsize(pango::EllipsizeMode::End);
                    l.set_width((left * f64::from(pango::SCALE)) as i32);
                }
                pen.put(sn, &l, at, top, *c);
                at += f64::from(l.pixel_size().0);
                if at >= x + room {
                    break;
                }
            }
            top += step;
        };
        let room = w - 2.0 * pad;
        row(x + pad, room, &[("~ > ", prompt), ("fastfetch", fg)]);
        let facts = [("OS ", "CachyOS"), ("DE ", "Plasma"), ("CPU ", "8 cores"), ("RAM ", "32 GiB"), ("Up ", "2 h")];
        let (logo, n) = match self.fetch.as_str() {
            "minimal" => (0.0, 3),
            "stock" => ((room * 0.36).min(56.0), 5),
            _ => ((room * 0.24).min(34.0), 3),
        };
        for (k, v) in facts.iter().take(n) {
            let by = if logo > 0.0 { logo + 9.0 } else { 0.0 };
            row_at(&mut row, x + pad + by, room - by, k, v, accent, fg);
        }
        row(x + pad, room, &[("~ > ", prompt), ("cat main.rs", fg)]);
        row(x + pad, room, &[("if a != b { run(0O, 1l) }", accent)]);
        row(x + pad, room, &[("~ > ", prompt)]);
        if logo > 0.0 {
            // the distribution's ring
            let r = logo * 0.40;
            let cr = sn.append_cairo(&rect(x + pad, begin, logo, logo + 2.0));
            cr.set_line_width(r * 0.38);
            cr.arc(x + pad + logo / 2.0, begin + logo / 2.0 + 1.0, r, 0.9, 5.6);
            cr.set_source_rgb(0.09, 0.78, 0.70);
            let _ = cr.stroke();
        }
        sn.pop();
    }

    /// The colours the terminal takes: a theme's, or the wallpaper's, light or dark as the desktop is.
    fn term_colors(&self) -> (Rgb, Rgb, Rgb, Rgb) {
        if self.term.theme != "noctalia" {
            return preview::term_palette(&self.term.theme);
        }
        let k = &self.gtk.look;
        // (an accent made for a ground, not for text, is moved until it can be read)
        let read = |c: Rgb| (0..8).map(|i| mix(c, k.ink, f64::from(i) * 0.12)).find(|c| (bright(*c) - bright(k.view)).abs() > 0.42).unwrap_or(k.ink);
        (k.view, k.ink, read(k.accent), read(mix(k.accent, (0.80, 0.42, 0.55), 0.55)))
    }

    /// Plasma's pop-up over its panel.
    fn popup(&self, pen: &Pen, sn: &gtk::Snapshot, back: Option<&Node>, (x, y, w, h): At) {
        let k = &self.plasma;
        glass(sn, back, (x, y, w, h), k.radius + 3.0, self.blur, k.win, 0.74);
        let size = self.ui.1 * 96.0 / 72.0;
        let (pad, tile) = (11.0, 26.0f64.min(h * 0.26));
        let cr = sn.append_cairo(&rect(x, y, w, h));
        preview::rounded(&cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, k.radius + 3.0);
        line(&cr, k.ink, 0.18);
        let mid = y + 8.0 + size + (h - 8.0 - size - pad - tile) / 2.0;
        let all = 2.0 * x + w;
        self.slide(&cr, k, all, x + pad, mid, w - 2.0 * pad, 0.7);
        let n = 4;
        let tw = (w - 2.0 * pad - 6.0 * (n as f64 - 1.0)) / n as f64;
        for i in 0..n {
            let tx = self.from(all, x + pad + i as f64 * (tw + 6.0), tw);
            let at = (tx, y + h - pad - tile, tw, tile);
            k.button(&cr, at, i == 0);
            cr.arc(tx + tw / 2.0, at.1 + tile / 2.0, 4.0, 0.0, std::f64::consts::TAU);
            fill(&cr, if i == 0 { on(k.accent) } else { k.ink }, 0.85);
        }
        drop(cr);
        let l = pen.text("70%", size, false);
        let n = f64::from(l.pixel_size().0);
        let ty = y + 9.0 + size * 0.6;
        self.say(pen, sn, &pen.text(if is_arabic() { "الصوت" } else { "Volume" }, size, true), all, x + pad, ty, w - 2.0 * pad - n - 6.0, 0.0, k.ink);
        self.say(pen, sn, &l, all, x + w - pad - n, ty, n + 1.0, 0.0, k.ink);
    }

    /// The panel, or a dock; returns the middle of its buttons.
    fn panel(&self, pen: &Pen, sn: &gtk::Snapshot, back: Option<&Node>, w: f64, h: f64, high: f64) -> [(f64, f64); 5] {
        let k = &self.plasma;
        let (step, s) = (32.0, 21.0);
        let long = 5.0 * step;
        let at = if self.dock { ((w - long) / 2.0 - 8.0, h - high, long + 16.0, high - 6.0) } else { (0.0, h - high, w, high) };
        glass(sn, back, at, if self.dock { k.radius + 4.0 } else { 0.0 }, self.blur, k.win, 0.80);
        let mut mids = [(0.0, 0.0); 5];
        let y = at.1 + at.3 / 2.0;
        for (i, m) in mids.iter_mut().enumerate() {
            *m = (self.from(w, (w - long) / 2.0 + step * (i as f64 + 0.5), 0.0), y);
        }
        {
            // the open window's button is lit
            let cr = sn.append_cairo(&rect(at.0, at.1, at.2, at.3));
            preview::rounded(&cr, mids[0].0 - step / 2.0 + 2.0, at.1 + 3.0, step - 4.0, at.3 - 6.0, k.radius.min(9.0));
            fill(&cr, k.accent, 0.30);
            preview::rounded(&cr, mids[0].0 - 7.0, at.1 + at.3 - 4.0, 14.0, 2.4, 1.2);
            fill(&cr, k.accent, 1.0);
        }
        for (i, m) in mids.iter().enumerate() {
            self.icons.draw(sn, [0, 4, 3, 5, 6][i], m.0 - s / 2.0, y - s / 2.0, s);
        }
        if !self.dock {
            let l = pen.text("10:08", self.ui.1 * 96.0 / 72.0, false);
            let lw = f64::from(l.pixel_size().0);
            self.say(pen, sn, &l, w, w - 14.0 - lw, y, lw + 1.0, 0.0, k.ink);
        }
        mids
    }

    // --------------------------------------------------------------------------- Alt+Tab

    /// The switcher over the desk, with the windows that are open (the second one is chosen).
    fn switcher(&self, pen: &Pen, sn: &gtk::Snapshot, back: Option<&Node>, w: f64, h: f64, open: &[(Option<&Node>, At, usize, &str)]) {
        let k = &self.plasma;
        let size = self.ui.1 * 96.0 / 72.0;
        let n = open.len() as f64;
        let ground = |at: At| glass(sn, back, at, k.radius + 4.0, self.blur, k.win, 0.92);
        let chosen = |(x, y, w, h): At| {
            let cr = sn.append_cairo(&rect(x - 1.0, y - 1.0, w + 2.0, h + 2.0));
            preview::rounded(&cr, x, y, w, h, k.radius.min(8.0));
            fill(&cr, k.accent, 0.34);
            preview::rounded(&cr, x, y, w, h, k.radius.min(8.0));
            line(&cr, k.accent, 1.0);
        };
        // a window in a box, whole, in the middle of it
        let small = |o: &(Option<&Node>, At, usize, &str), (x, y, w, h): At| {
            let Some(node) = o.0 else { return };
            let (ow, oh) = (o.1 .2, o.1 .3);
            let s = (w / ow).min(h / oh);
            sn.save();
            sn.translate(&point(x + (w - ow * s) / 2.0, y + (h - oh * s) / 2.0));
            sn.scale(s as f32, s as f32);
            sn.append_node(node);
            sn.restore();
        };
        match self.tabs.as_str() {
            "icons" => {
                let s = 46.0;
                let (pw, ph) = (n * (s + 18.0) + 20.0, s + size + 44.0);
                let (px, py) = ((w - pw) / 2.0, (h - ph) / 2.0 - 10.0);
                ground((px, py, pw, ph));
                for (i, o) in open.iter().enumerate() {
                    let x = px + 10.0 + i as f64 * (s + 18.0);
                    if i == 1 {
                        chosen((x + 1.0, py + 9.0, s + 16.0, s + 14.0));
                        pen.fit(sn, &pen.text(o.3, size, true), px + 10.0, py + ph - 11.0 - size * 0.5, pw - 20.0, 0.5, k.ink);
                    }
                    self.icons.draw(sn, o.2, x + 9.0, py + 16.0, s);
                }
            }
            "compact" => {
                let row = size + 16.0;
                let (pw, ph) = (w * 0.36, row * n + 14.0);
                let (px, py) = ((w - pw) / 2.0, (h - ph) / 2.0 - 10.0);
                ground((px, py, pw, ph));
                for (i, o) in open.iter().enumerate() {
                    let y = py + 7.0 + row * i as f64;
                    if i == 1 {
                        chosen((px + 7.0, y, pw - 14.0, row));
                    }
                    self.icons.draw(sn, o.2, px + 15.0, y + (row - 20.0) / 2.0, 20.0);
                    pen.fit(sn, &pen.text(o.3, size, i == 1), px + 44.0, y + row / 2.0, pw - 58.0, 0.0, k.ink);
                }
            }
            "cover" | "flip" => {
                sn.append_color(&gdk::RGBA::new(0.05, 0.05, 0.07, 0.80), &rect(0.0, 0.0, w, h));
                let (cw, ch) = (w * 0.40, h * 0.44);
                let card = |o: &(Option<&Node>, At, usize, &str), t: gsk::Transform, a: f64| {
                    sn.save();
                    sn.transform(Some(&t));
                    sn.push_opacity(a);
                    small(o, (-cw / 2.0, -ch / 2.0, cw, ch));
                    sn.pop();
                    sn.restore();
                };
                let to = |x: f64, y: f64| gsk::Transform::new().translate(&point(x, y));
                if self.tabs == "cover" {
                    let (cx, cy) = (w / 2.0, h * 0.43);
                    if let Some(o) = open.get(3) {
                        card(o, to(cx + cw * 1.02, cy).skew(0.0, 9.0).scale(0.38, 0.70), 0.55);
                    }
                    card(&open[0], to(cx - cw * 0.74, cy).skew(0.0, -9.0).scale(0.5, 0.85), 0.8);
                    card(&open[2], to(cx + cw * 0.74, cy).skew(0.0, 9.0).scale(0.5, 0.85), 0.8);
                    card(&open[1], to(cx, cy), 1.0);
                } else {
                    for i in (0..open.len()).rev() {
                        let t = i as f64;
                        card(&open[(i + 1) % open.len()], to(w * 0.60 - t * w * 0.085, h * 0.52 - t * h * 0.065).skew(0.0, 8.0).scale(0.84, 0.92), 1.0 - t * 0.2);
                    }
                }
                let l = pen.text(open[1].3, size * 1.15, true);
                let lw = f64::from(l.pixel_size().0);
                self.icons.draw(sn, open[1].2, (w - lw) / 2.0 - 32.0, h * 0.86 - 12.0, 24.0);
                pen.fit(sn, &l, (w - lw) / 2.0, h * 0.86, lw + 1.0, 0.0, WHITE);
            }
            "grid" => {
                let (gap, inner) = (12.0, w * 0.86);
                let tw = ((inner - gap * (n + 1.0)) / n).min(150.0);
                let th = tw * 0.62;
                let (pw, ph) = (tw * n + gap * (n + 1.0), th + size + 42.0);
                let (px, py) = ((w - pw) / 2.0, (h - ph) / 2.0 - 10.0);
                ground((px, py, pw, ph));
                for (i, o) in open.iter().enumerate() {
                    let x = px + gap + i as f64 * (tw + gap);
                    if i == 1 {
                        chosen((x - 6.0, py + 7.0, tw + 12.0, ph - 14.0));
                    }
                    small(o, (x, py + 13.0, tw, th));
                    let y = py + th + 13.0 + (ph - th - 20.0) / 2.0;
                    self.icons.draw(sn, o.2, x, y - 10.0, 20.0);
                    pen.fit(sn, &pen.text(o.3, size, i == 1), x + 25.0, y, tw - 25.0, 0.0, k.ink);
                }
            }
            // Plasma's own: a list at the left edge, over the whole height
            _ => {
                let (pw, row) = (w * 0.29, (h / n).min(h / 3.2));
                glass(sn, back, (0.0, 0.0, pw, h), 0.0, self.blur, k.win, 0.92);
                for (i, o) in open.iter().enumerate() {
                    let y = (h - row * n) / 2.0 + row * i as f64;
                    if i == 1 {
                        chosen((5.0, y + 2.0, pw - 10.0, row - 4.0));
                    }
                    let foot = size + 10.0;
                    small(o, (12.0, y + 8.0, pw - 24.0, row - foot - 13.0));
                    let ty = y + row - 4.0 - foot / 2.0;
                    self.icons.draw(sn, o.2, 12.0, ty - 9.0, 18.0);
                    pen.fit(sn, &pen.text(o.3, size, i == 1), 35.0, ty, pw - 47.0, 0.0, k.ink);
                }
            }
        }
    }

    // --------------------------------------------------------------------------- before the desktop

    /// The three screens: the one that is being chosen large, the others under it, each with its name.
    fn before(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64, front: usize) {
        // (a dark room, so that only the screens are bright)
        sn.append_color(&gdk::RGBA::new(0.11, 0.15, 0.18, 1.0), &rect(0.0, 0.0, w, h));
        let ar = is_arabic();
        let names = if ar { ["شاشة الدخول", "شاشة البداية", "الإقلاع"] } else { ["Login screen", "Splash screen", "Boot"] };
        let (big, low) = ((h - 2.0 * EDGE - GAP) * 0.66, (h - 2.0 * EDGE - GAP) * 0.34);
        let bw = (big * 1.78).min(w - 2.0 * EDGE);
        self.screen(pen, sn, front, ((w - bw) / 2.0, EDGE, bw, big));
        let sw = low * 1.78;
        let from = (w - 2.0 * sw - GAP * 2.0) / 2.0;
        for (i, which) in (0..3).filter(|i| *i != front).enumerate() {
            let (x, y) = (from + i as f64 * (sw + GAP * 2.0), EDGE + big + GAP);
            self.screen(pen, sn, which, (x, y, sw, low));
            // its name stands beside it, outside
            let (nx, room, at) = if i == 0 { (6.0, x - 16.0, 1.0) } else { (x + sw + 10.0, w - x - sw - 16.0, 0.0) };
            let l = pen.text(names[which], 12.0, true);
            l.set_wrap(pango::WrapMode::Word);
            l.set_width((room.max(1.0) * f64::from(pango::SCALE)) as i32);
            l.set_alignment(if (at > 0.5) != ar { pango::Alignment::Right } else { pango::Alignment::Left });
            let lh = f64::from(l.pixel_size().1);
            sn.push_rounded_clip(&gsk::RoundedRect::from_rect(rect(nx, y + (low - lh) / 2.0 - 4.0, room, lh + 8.0), 5.0));
            pen.put(sn, &l, nx, y + (low - lh) / 2.0, WHITE);
            sn.pop();
        }
    }

    fn screen(&self, pen: &Pen, sn: &gtk::Snapshot, which: usize, (x, y, w, h): At) {
        sn.save();
        sn.translate(&point(x, y));
        sn.push_rounded_clip(&gsk::RoundedRect::from_rect(rect(0.0, 0.0, w, h), 7.0));
        if which == 0 {
            self.login(pen, sn, w, h);
        } else {
            // (drawn for a card)
            let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
            let k = h / 92.0;
            cr.scale(k, k);
            (if which == 1 { &self.splash } else { &self.boot })(&cr, w / k, h / k);
        }
        sn.pop();
        sn.append_border(&gsk::RoundedRect::from_rect(rect(0.0, 0.0, w, h), 7.0), &[1.0; 4], &[gdk::RGBA::new(1.0, 1.0, 1.0, 0.45); 4]);
        sn.restore();
    }

    /// The login screen: the desktop's own picture, colours and font, or Breeze's, or the system's.
    fn login(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64) {
        let own = self.login == "match";
        let [win, _, button, accent, ink] = self.palette;
        let k = h / 210.0;
        let photo = self.ground().is_some();
        if let (true, Some(p)) = (own && photo, self.paper(pen, w, h)) {
            sn.append_node(p);
        }
        let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
        let (field, text, r) = if own {
            // (the photograph lies under this drawing)
            if !photo {
                wallpaper(&cr, w, h);
            }
            cr.rectangle(0.0, 0.0, w, h);
            fill(&cr, win, 0.62);
            (button, ink, self.plasma.radius)
        } else {
            let (top, low) = if self.login == "breeze" { ((0.11, 0.30, 0.45), (0.06, 0.13, 0.22)) } else { ((0.26, 0.27, 0.29), (0.18, 0.19, 0.20)) };
            let g = cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
            g.add_color_stop_rgb(0.0, top.0, top.1, top.2);
            g.add_color_stop_rgb(1.0, low.0, low.1, low.2);
            cr.set_source(&g).ok();
            let _ = cr.paint();
            ((0.93, 0.93, 0.94), WHITE, 3.0)
        };
        let cx = w / 2.0;
        cr.arc(cx, 92.0 * k, 25.0 * k, 0.0, std::f64::consts::TAU);
        fill(&cr, if own { accent } else { (0.80, 0.82, 0.84) }, 1.0);
        let (fw, fh) = (130.0 * k, 25.0 * k);
        preview::rounded(&cr, cx - fw / 2.0, 152.0 * k, fw, fh, r * k);
        fill(&cr, field, 1.0);
        for i in 0..6 {
            cr.arc(cx - fw / 2.0 + (13.0 + i as f64 * 9.0) * k, 152.0 * k + fh / 2.0, 2.4 * k, 0.0, std::f64::consts::TAU);
        }
        fill(&cr, on(field), 0.8);
        drop(cr);
        // (only the one that copies the desktop has its fonts)
        let write = |t: &str, px: f64| if own { pen.text(t, px * k, true) } else { pen.with(t, "Noto Sans", px * k, true) };
        pen.fit(sn, &write("10:08", 26.0), 0.0, 38.0 * k, w, 0.5, text);
        pen.fit(sn, &write("A", 24.0), 0.0, 92.0 * k, w, 0.5, if own { on(accent) } else { (0.2, 0.2, 0.22) });
        pen.fit(sn, &write(if is_arabic() { "أندلس" } else { "Andalus" }, 14.0), 0.0, 134.0 * k, w, 0.5, text);
    }
}

/// One line of fastfetch.
fn row_at<'a>(row: &mut impl FnMut(f64, f64, &[(&'a str, Rgb)]), x: f64, room: f64, k: &'a str, v: &'a str, accent: Rgb, fg: Rgb) {
    row(x, room, &[(k, accent), (v, fg)]);
}

fn gtk_look(theme: &str, p: &[Rgb; 5]) -> Gtk {
    let c = |v: u32| (f64::from(v >> 16 & 255) / 255.0, f64::from(v >> 8 & 255) / 255.0, f64::from(v & 255) / 255.0);
    let look = |win, view, button, accent, ink, radius, edge| Look { win, view, button, accent, ink, radius, edge };
    let light = bright(p[0]) > 0.5;
    match theme {
        // the Andalus GTK look: the desktop's colours, square buttons (when both are light or dark)
        "adw-gtk3-dark" | "adw-gtk3" if light == (theme == "adw-gtk3") => Gtk { look: look(p[0], p[1], mix(p[0], p[4], 0.10), p[3], p[4], 8.0, 0.0), head: p[0], corner: 12.0, square: true },
        "adw-gtk3-dark" => Gtk { look: look(c(0x222226), c(0x343438), c(0x3a3a3f), p[3], WHITE, 8.0, 0.0), head: c(0x2e2e32), corner: 12.0, square: true },
        "adw-gtk3" => Gtk { look: look(c(0xfafafb), WHITE, c(0xe6e6e9), c(0x3584e4), c(0x333338), 8.0, 0.0), head: WHITE, corner: 12.0, square: true },
        t if t.starts_with("Breeze") => Gtk { look: look(p[0], p[1], p[2], p[3], p[4], 3.0, 0.25), head: p[0], corner: 5.0, square: false },
        t if t.to_lowercase().contains("dark") => Gtk { look: look(c(0x353535), c(0x2d2d2d), c(0x3f3f3f), c(0x15539e), WHITE, 5.0, 0.25), head: c(0x2b2b2b), corner: 8.0, square: false },
        _ => Gtk { look: look(c(0xf6f5f4), WHITE, c(0xedebe9), c(0x3584e4), c(0x2e3436), 5.0, 0.25), head: c(0xe1dedb), corner: 8.0, square: false },
    }
}

/// The photograph of the small desktop: the court by day or by night (one texture for all of them).
fn photo(lc: &LookCtx, day: bool) -> Option<gdk::Texture> {
    thread_local! { static KEPT: RefCell<HashMap<bool, gdk::Texture>> = RefCell::default(); }
    if let Some(t) = KEPT.with_borrow(|k| k.get(&day).cloned()) {
        return Some(t);
    }
    let t = preview::asset_texture(lc, preview::PHOTOS[usize::from(!day)])?;
    KEPT.with_borrow_mut(|k| k.insert(day, t.clone()));
    Some(t)
}

/// A picture that fills a place and keeps its shape.
fn cover(sn: &gtk::Snapshot, t: &gdk::Texture, w: f64, h: f64) {
    let (tw, th) = (f64::from(t.width()), f64::from(t.height()));
    let k = (w / tw).max(h / th);
    sn.push_clip(&rect(0.0, 0.0, w, h));
    sn.append_scaled_texture(t, gsk::ScalingFilter::Trilinear, &rect((w - tw * k) / 2.0, (h - th * k) / 2.0, tw * k, th * k));
    sn.pop();
}

/// How wide a picture is in the screen's own points, where the processor draws the window (0: a GPU
/// does, for which another size costs nothing).
fn drawn_width(of: &gtk::Widget) -> i32 {
    let slow = of.native().and_then(|n| n.renderer()).is_some_and(|r| r.is::<gsk::CairoRenderer>());
    if slow { of.width() * of.scale_factor() } else { 0 }
}

/// Without a GPU: the photograph in the size it is drawn in, made once and kept, or every frame would
/// make it smaller again.
fn ready_photo(of: &gtk::Widget, t: &gdk::Texture, w: f64, h: f64) -> Option<gdk::Texture> {
    type Key = (usize, i32, i32);
    thread_local! { static KEPT: RefCell<HashMap<Key, gdk::Texture>> = RefCell::default(); }
    let wide = drawn_width(of);
    if wide <= 0 || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let (pw, ph) = (f64::from(wide), (f64::from(wide) * h / w).round());
    let key = (t.as_ptr() as usize, wide, ph as i32);
    if let Some(p) = KEPT.with_borrow(|k| k.get(&key).cloned()) {
        return Some(p);
    }
    let n = node(|sn| cover(sn, t, pw, ph))?;
    let p = of.native()?.renderer()?.render_texture(&n, Some(&rect(0.0, 0.0, pw, ph)));
    KEPT.with_borrow_mut(|k| {
        // (the sizes of a few windows ago are not needed again)
        if k.len() >= 8 {
            k.clear();
        }
        k.insert(key, p.clone());
    });
    Some(p)
}

/// What a window throws on the desk.
fn shadow(sn: &gtk::Snapshot, (x, y, w, h): At, r: f64) {
    sn.append_outset_shadow(&gsk::RoundedRect::from_rect(rect(x, y, w, h), r as f32), &gdk::RGBA::new(0.0, 0.0, 0.0, 0.42), 0.0, 4.0, 0.0, 16.0);
}

/// A window stands off its ground, whatever the wallpaper is: a soft shadow far round it, a close one
/// at its foot.
fn lift(sn: &gtk::Snapshot, (x, y, w, h): At, r: f64) {
    let of = gsk::RoundedRect::from_rect(rect(x, y, w, h), r as f32);
    sn.append_outset_shadow(&of, &gdk::RGBA::new(0.0, 0.0, 0.0, 0.40), 0.0, 7.0, 1.0, 26.0);
    sn.append_outset_shadow(&of, &gdk::RGBA::new(0.0, 0.0, 0.0, 0.34), 0.0, 1.5, 0.0, 4.0);
}

/// The fine line round a window, which parts a dark one from a dark wallpaper.
fn glass_edge(sn: &gtk::Snapshot, (x, y, w, h): At, r: f64, ink: Rgb) {
    sn.append_border(&gsk::RoundedRect::from_rect(rect(x, y, w, h), r as f32), &[1.0; 4], &[gdk::RGBA::new(ink.0 as f32, ink.1 as f32, ink.2 as f32, 0.20); 4]);
}

/// Plasma's own taskbar on a card.
pub fn plasma_bar(lc: &LookCtx) -> Pic {
    let mut d = Desk::new(lc, |_| None, |g| lc.currents.get(g).and_then(|c| c.value.clone()).filter(|v| !v.is_empty()), "taskbar-style");
    d.scene = Scene::Bar;
    d.shell = None;
    Pic::free(Box::new(move |sn, of, w, h| d.draw(sn, of, w, h)), 195.0)
}

/// The picture of a taskbar option or a file manager on its card: with everything else as it is.
pub fn option_card(lc: &LookCtx, t: &Tweak, tweaks: &[Tweak]) -> Pic {
    let near = t.choice.clone().unwrap_or_default();
    let pick = |g: &str| -> Option<&Tweak> {
        if t.choice.as_deref() == Some(g) {
            return Some(t);
        }
        let now = lc.currents.get(g).and_then(|c| c.option.clone());
        // (without a taskbar its options still show what they would do, on the first style)
        let id = now.or_else(|| (g == "taskbar-style").then(|| "look-bar-glass-pill".to_string()))?;
        tweaks.iter().find(|x| x.id == id)
    };
    let mut d = Desk::new(lc, pick, |g| lc.currents.get(g).and_then(|c| c.value.clone()).filter(|v| !v.is_empty()), &near);
    let files = near == "file-manager";
    d.scene = if files { Scene::Files } else { Scene::Bar };
    Pic::free(Box::new(move |sn, of, w, h| d.draw(sn, of, w, h)), if files { 215.0 } else { 195.0 })
}

fn shift(sn: &gtk::Snapshot, n: &Node, x: f64, y: f64) {
    sn.save();
    sn.translate(&point(x, y));
    sn.append_node(n);
    sn.restore();
}

/// What a node draws, as one picture.
fn still(of: &gtk::Widget, n: &Node, w: f64, h: f64) -> Option<Node> {
    const FINE: f64 = 2.5;
    let large = node(|sn| {
        sn.scale(FINE as f32, FINE as f32);
        sn.append_node(n);
    })?;
    let t = of.native()?.renderer()?.render_texture(&large, Some(&rect(0.0, 0.0, w * FINE, h * FINE)));
    node(|sn| sn.append_texture(&t, &rect(0.0, 0.0, w, h)))
}

/// The window on its way into the panel like a genie into its lamp: its lower edge reaches for the
/// button first, then the rest flows after it.
pub fn lamp(sn: &gtk::Snapshot, n: &Node, (x, y, w, h): At, (tx, ty): (f64, f64), t: f64) {
    const STRIPS: usize = 90;
    let bend = ease(t / 0.45);
    let slide = ease((t - 0.25) / 0.75);
    if slide >= 1.0 {
        return;
    }
    let far = ty - y;
    // where a line of the window is now, and how wide it is there
    let down = |v: f64| y + v * (h + bend * (far - h)) + slide * far;
    let side = |at: f64, from: f64, to: f64| from + (to - from) * bend * ease((at - y) / far);
    for i in 0..STRIPS {
        let (v0, v1) = (i as f64 / STRIPS as f64, (i + 1) as f64 / STRIPS as f64);
        let (a, b) = (down(v0), down(v1).min(ty));
        if a >= ty {
            break;
        }
        let (l, r) = (side((a + b) / 2.0, x, tx - 11.0), side((a + b) / 2.0, x + w, tx + 11.0));
        let tall = (down(v1) - a) / ((v1 - v0) * h);
        sn.save();
        sn.translate(&point(l, a));
        // (a little into the next one: no seams)
        sn.push_clip(&rect(0.0, 0.0, r - l, (b - a + 0.6).min(ty - a)));
        sn.scale(((r - l) / w) as f32, tall as f32);
        sn.translate(&point(0.0, -v0 * h));
        sn.append_node(n);
        sn.pop();
        sn.restore();
    }
}

/// The window becomes small and faint on its way to the panel.
fn squash(sn: &gtk::Snapshot, n: &Node, (x, y, w, h): At, (tx, ty): (f64, f64), t: f64) {
    let e = ease(t);
    if e >= 1.0 {
        return;
    }
    let (sx, sy) = (1.0 + (24.0 / w - 1.0) * e, 1.0 + (20.0 / h - 1.0) * e);
    let (cx, cy) = (x + w / 2.0 + (tx - x - w / 2.0) * e, y + h / 2.0 + (ty - y - h / 2.0) * e);
    sn.save();
    sn.translate(&point(cx - w * sx / 2.0, cy - h * sy / 2.0));
    sn.scale(sx as f32, sy as f32);
    sn.push_opacity(1.0 - 0.8 * e);
    sn.append_node(n);
    sn.pop();
    sn.restore();
}

// ------------------------------------------------------------------------------- pictures on cards

/// A picture of `h` units, drawn whole at any size.
const CARD: f64 = 92.0;

/// Controls in an application style.
pub fn style_card(s: &StyleLook) -> Painter {
    let (win, button, accent, ink) = s.pal;
    let k = Look { win, view: win, button, accent, ink, radius: s.radius, edge: s.edge };
    Rc::new(move |cr, w, h| {
        cr.rectangle(0.0, 0.0, w, h);
        fill(cr, k.win, 1.0);
        let (x, y) = (16.0, (h - 66.0) / 2.0);
        let bw = (w - 2.0 * x - 10.0) / 2.0;
        k.button(cr, (x, y, bw, 22.0), false);
        k.button(cr, (x + bw + 10.0, y, bw, 22.0), true);
        k.tick(cr, x, y + 29.0, 13.0);
        preview::rounded(cr, x + 20.0, y + 33.0, (w - 2.0 * x - 20.0) * 0.55, 5.0, 2.5);
        fill(cr, k.ink, 0.55);
        k.slider(cr, x, y + 58.0, w - 2.0 * x - 7.0, 0.6);
    })
}

/// A window in a GTK theme.
pub fn gtk_card(theme: &str, p: &[Rgb; 5]) -> Painter {
    let g = gtk_look(theme, p);
    Rc::new(move |cr, w, h| {
        let k = &g.look;
        let (x, y, ww, wh) = (13.0, 9.0, w - 26.0, h - 18.0);
        cr.save().ok();
        preview::rounded(cr, x, y, ww, wh, g.corner * 0.8);
        cr.clip();
        cr.rectangle(x, y, ww, wh);
        fill(cr, k.win, 1.0);
        cr.rectangle(x, y, ww, 21.0);
        fill(cr, g.head, 1.0);
        cr.restore().ok();
        preview::rounded(cr, x + 0.5, y + 0.5, ww - 1.0, wh - 1.0, g.corner * 0.8);
        line(cr, k.ink, 0.2);
        preview::rounded(cr, x + ww * 0.36, y + 8.0, ww * 0.28, 5.0, 2.5);
        fill(cr, k.ink, 0.6);
        let cx = x + ww - 13.0;
        if !g.square {
            cr.arc(cx, y + 10.5, 7.5, 0.0, std::f64::consts::TAU);
            fill(cr, k.ink, 0.13);
        }
        preview::sign(cr, 'X', cx, y + 10.5, 3.2, k.ink);
        let (r, ry) = (k.radius * 0.7, y + 26.0);
        preview::rounded(cr, x + 8.0, ry, ww - 16.0, 22.0, r);
        fill(cr, k.view, 1.0);
        preview::rounded(cr, x + 8.5, ry + 0.5, ww - 17.0, 21.0, r);
        line(cr, k.ink, 0.1);
        preview::rounded(cr, x + 15.0, ry + 8.5, ww * 0.34, 5.0, 2.5);
        fill(cr, k.ink, 0.4);
        let sx = x + ww - 38.0;
        preview::rounded(cr, sx, ry + 5.0, 23.0, 12.0, 6.0);
        fill(cr, k.accent, 1.0);
        cr.arc(sx + 17.0, ry + 11.0, 4.2, 0.0, std::f64::consts::TAU);
        fill(cr, WHITE, 1.0);
        let bw = ((ww - 24.0) / 2.0).min(46.0);
        k.button(cr, (x + ww - 8.0 - bw, y + wh - 21.0, bw, 14.0), true);
        k.button(cr, (x + ww - 16.0 - 2.0 * bw, y + wh - 21.0, bw, 14.0), false);
    })
}

/// A Plasma style: its pop-up over the panel, both of them glass.
pub fn plasma_card(s: &StyleLook) -> Pic {
    let (win, button, accent, ink) = s.pal;
    let k = Look { win, view: win, button, accent, ink, radius: s.radius, edge: s.edge };
    Pic::free(
        Box::new(move |sn, _, w, h| {
            let paper = node(|sn| wallpaper(&sn.append_cairo(&rect(0.0, 0.0, w, h)), w, h));
            if let Some(p) = &paper {
                sn.append_node(p);
            }
            let (x, y, pw, ph) = (w * 0.2, 9.0, w * 0.6, h - 34.0);
            glass(sn, paper.as_ref(), (x, y, pw, ph), k.radius + 1.0, 5.0, k.win, 0.80);
            glass(sn, paper.as_ref(), (0.0, h - 19.0, w, 19.0), 0.0, 5.0, k.win, 0.86);
            let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
            preview::rounded(&cr, x + 0.5, y + 0.5, pw - 1.0, ph - 1.0, k.radius + 1.0);
            line(&cr, k.ink, 0.2);
            k.slider(&cr, x + 10.0, y + 14.0, pw - 27.0, 0.65);
            let tw = (pw - 28.0) / 3.0;
            for i in 0..3 {
                k.button(&cr, (x + 9.0 + i as f64 * (tw + 5.0), y + ph - 25.0, tw, 16.0), i == 0);
            }
            for i in 0..5 {
                let ix = w / 2.0 - 40.0 + i as f64 * 17.0;
                if i == 1 {
                    preview::rounded(&cr, ix - 3.0, h - 17.0, 15.0, 15.0, k.radius.min(5.0));
                    fill(&cr, k.accent, 0.45);
                }
                preview::rounded(&cr, ix, h - 14.0, 9.0, 9.0, 2.5);
                fill(&cr, k.ink, if i == 1 { 0.95 } else { 0.5 });
            }
        }),
        CARD,
    )
}

/// The pointers of a theme side by side: arrow, hand, text and busy.
pub fn pointer_card(roles: Vec<gdk::Texture>) -> Pic {
    Pic::free(
        Box::new(move |sn, _, w, h| {
            let cell = (w - 16.0) / roles.len().max(1) as f64;
            let s = 32.0f64.min(cell - 4.0);
            for (i, t) in roles.iter().enumerate() {
                let k = s / f64::from(t.height().max(t.width())).max(1.0);
                let (tw, th) = (f64::from(t.width()) * k, f64::from(t.height()) * k);
                sn.append_scaled_texture(t, gsk::ScalingFilter::Trilinear, &rect(8.0 + cell * (i as f64 + 0.5) - tw / 2.0, (h - th) / 2.0, tw, th));
            }
        }),
        CARD,
    )
}

/// A panel of glass over a picture: sharp behind it, soft, or softer.
pub fn blur_card(strength: &str) -> Pic {
    let blur = blur_of(strength);
    Pic::free(
        Box::new(move |sn, _, w, h| {
            let paper = node(|sn| wallpaper(&sn.append_cairo(&rect(0.0, 0.0, w, h)), w, h));
            if let Some(p) = &paper {
                sn.append_node(p);
            }
            let at = (w * 0.16, h * 0.18, w * 0.68, h * 0.64);
            glass(sn, paper.as_ref(), at, 8.0, blur * 0.7, (0.08, 0.09, 0.11), 0.42);
            let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
            preview::rounded(&cr, at.0 + 0.5, at.1 + 0.5, at.2 - 1.0, at.3 - 1.0, 8.0);
            line(&cr, WHITE, 0.35);
            preview::rounded(&cr, at.0 + 12.0, at.1 + 12.0, at.2 * 0.42, 6.0, 3.0);
            fill(&cr, WHITE, 0.95);
        }),
        CARD,
    )
}

/// A window half way into the panel.
pub fn minimize_card(genie: bool) -> Pic {
    Pic::free(
        Box::new(move |sn, _, w, h| {
            // (light by night, too: it lies on a dark picture)
            let (win, view, ink) = ((0.88, 0.89, 0.90), (0.98, 0.98, 0.98), (0.13, 0.14, 0.15));
            let (ww, wh) = (w * 0.56, h * 0.60);
            let (at, to) = ((w * 0.08, 7.0, ww, wh), (w * 0.72, h - 8.0));
            let bar = Bar { left: String::new(), right: "IAX".into(), style: Style::Breeze, margin: 4.0 };
            {
                let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
                preview::backdrop(&cr, w, h);
                cr.rectangle(0.0, h - 15.0, w, 15.0);
                fill(&cr, win, 1.0);
                preview::rounded(&cr, to.0 - 9.0, h - 12.0, 18.0, 9.0, 2.5);
                fill(&cr, (0.24, 0.68, 0.91), 1.0);
            }
            let Some(n) = node(|sn| preview::draw_window(&sn.append_cairo(&rect(0.0, 0.0, ww, wh)), &bar, (0.0, 0.0, ww, wh), None, (win, view, ink))) else { return };
            // where it came from
            sn.push_opacity(if genie { 0.30 } else { 0.40 });
            shift(sn, &n, at.0, at.1);
            sn.pop();
            if genie {
                lamp(sn, &n, at, (to.0, h - 15.0), 0.46);
            } else {
                squash(sn, &n, at, (to.0, h - 18.0), 0.55);
            }
        }),
        CARD,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_comes_all_the_way_back() {
        let [a, b, c, d, end] = PLAY;
        assert!(a < b && b < c && c < d && d < end);
        assert_eq!((ease(-1.0), ease(0.5), ease(2.0)), (0.0, 0.5, 1.0));
    }

    #[test]
    fn every_gtk_theme_can_be_read() {
        let p = [(0.13, 0.14, 0.15), (0.08, 0.09, 0.09), (0.16, 0.17, 0.19), (0.24, 0.68, 0.91), (0.99, 0.99, 0.99)];
        for t in ["adw-gtk3-dark", "adw-gtk3", "Breeze", "Adwaita", "Adwaita-dark", ""] {
            let g = gtk_look(t, &p);
            for ground in [g.look.win, g.look.view, g.head] {
                assert!((bright(ground) - bright(g.look.ink)).abs() > 0.5, "{t}");
            }
        }
    }
}
