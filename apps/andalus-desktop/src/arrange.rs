//! The arranging screen ("Widgets"): the person's page as it looks on the desktop, and beside it
//! the gallery of widgets. A widget is clicked or dragged onto the page, moved, resized, given its
//! options; "Done" keeps the page (page.rs) and shows it (layouts.rs). The presets are never
//! changed: "Start from a copy" puts one's widgets on the page. The panel's "Your pages" makes,
//! names, copies and removes pages, goes from one to another, and makes or opens files of them
//! (share.rs).
//!
//! The page is drawn by the same code as the desktop's (widgets.rs), with the same readings.
//! Everything is in one panel, which steps aside while something is dragged; choosing a widget
//! turns the panel to its options, in the same place and size.
use crate::i18n::{self, t};
use crate::page::{self, Page};
use crate::choices;
use crate::look::{self, Part};
use crate::screens::{self, Scope, Screen};
use crate::widgets::{self, Def, Frame, Group, Input, Item, Scene, DEFS};
use crate::{app, battery, cities, desk, edits, feed, layouts, noctalia, paths, share, todo};
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene, gsk, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const PANEL_W: i32 = 372;
/// How near (pixels) an edge has to come to a line to be drawn to it.
const SNAP: f64 = 9.0;
/// Free room kept at the screen's edges, as a line to snap to (design units).
const MARGIN: f64 = 40.0;
const UNDO: usize = 100;

pub const CSS: &str = r#"
window.andalus-arrange { background-color: black; font-family: "Inter Display", "Inter", sans-serif; font-size: 15px; }
.arrange-panel { background-color: alpha(@window_bg_color, 0.965); border-radius: 24px; border: 1px solid alpha(@window_fg_color, 0.12);
                 box-shadow: 0 16px 44px alpha(black, 0.5); color: @window_fg_color; transition: opacity 160ms ease; }
.arrange-panel.aside { opacity: 0.10; }
.arrange-panel .head { padding: 16px 16px 10px 20px; }
.arrange-panel .head label.title { font-size: 21px; font-weight: 750; }
.arrange-panel button.to-plasma { margin: 4px 16px 0 16px; padding: 4px 10px; font-size: 12.5px; font-weight: 500; color: alpha(@window_fg_color, 0.70); }
.arrange-panel .foot { padding: 12px 16px 16px 16px; border-top: 1px solid alpha(@window_fg_color, 0.09); }
.arrange-panel button { background-image: none; background-color: alpha(@window_fg_color, 0.08); color: @window_fg_color; border: 1px solid transparent; box-shadow: none; text-shadow: none; }
.arrange-panel button:hover { background-color: alpha(@window_fg_color, 0.14); }
.arrange-panel button:disabled { opacity: 0.4; }
.arrange-panel button.suggested-action { background-color: @accent_bg_color; color: @accent_fg_color; }
.arrange-panel button.suggested-action:hover { background-color: alpha(@accent_bg_color, 0.85); }
.arrange-panel button.destructive-action { background-color: #C6393F; color: white; }
.arrange-panel menubutton.copy > button { min-height: 40px; border-radius: 13px; font-weight: 600; }
.arrange-panel button.flat { background-color: transparent; }
.arrange-panel button.wide { min-height: 40px; border-radius: 13px; font-weight: 600; padding: 0 14px; }
.arrange-panel button.page { min-height: 56px; border-radius: 14px; padding: 5px 12px 5px 5px; font-weight: 600; background: alpha(@window_fg_color, 0.05); border: 1px solid transparent; }
.arrange-panel button.page:dir(rtl) { padding: 5px 5px 5px 12px; }
.arrange-panel button.page:hover { background: alpha(@window_fg_color, 0.11); }
.arrange-panel button.page.here { border-color: @accent_color; background: alpha(@accent_bg_color, 0.16); }
.arrange-panel button.page .small { background-color: #23262e; border-radius: 9px; }
.arrange-panel .quote { font-size: 13px; padding: 7px 11px; border-radius: 10px; background: alpha(@window_fg_color, 0.06); }
.arrange-panel .sight { border-radius: 12px; background-color: #23262e; }
.arrange-panel .count { font-size: 12.5px; font-weight: 500; color: alpha(@window_fg_color, 0.62); }
.arrange-panel button.flat:hover { background-color: alpha(@window_fg_color, 0.10); }
.arrange-panel button.flat { min-height: 34px; min-width: 26px; padding: 0 5px; border-radius: 12px; }
.arrange-panel .foot button {  min-height: 42px; border-radius: 14px; font-weight: 650; }
.arrange-panel .group { font-size: 13px; font-weight: 650; color: alpha(@window_fg_color, 0.66); margin: 14px 4px 8px 4px; }
.arrange-panel button.tile { background: alpha(@window_fg_color, 0.05); border: 1px solid alpha(@window_fg_color, 0.08); border-radius: 16px;
                 padding: 0; box-shadow: none; font-weight: 550; }
.arrange-panel button.tile:hover { background: alpha(@window_fg_color, 0.11); }
.arrange-panel button.tile:focus-visible { outline: 2px solid @accent_color; outline-offset: 1px; }
.arrange-panel button.tile label { font-size: 13px; margin: 0 6px 9px 6px; }
.arrange-panel .option { font-size: 13px; font-weight: 650; color: alpha(@window_fg_color, 0.70); margin-top: 14px; margin-bottom: 6px; }
.arrange-panel button.choice { min-height: 36px; padding: 0 12px; border-radius: 12px; background: alpha(@window_fg_color, 0.06); box-shadow: none; border: 1px solid transparent; font-weight: 550; }
.arrange-panel button.choice:hover { background: alpha(@window_fg_color, 0.12); }
.arrange-panel button.choice:checked { background: alpha(@accent_bg_color, 0.92); color: @accent_fg_color; }
.arrange-panel button.colour { min-width: 30px; min-height: 30px; padding: 0; border-radius: 99px; border: 2px solid alpha(@window_fg_color, 0.20); box-shadow: none; }
.arrange-panel button.colour:checked { border-color: @window_fg_color; box-shadow: 0 0 0 2px @window_bg_color inset; }
.arrange-panel entry, .arrange-panel textview { border-radius: 12px; min-height: 38px; }
.arrange-panel textview { padding: 10px; color: @window_fg_color; background: alpha(@window_fg_color, 0.07); }
.arrange-panel textview text { background: none; color: @window_fg_color; caret-color: @window_fg_color; }
.arrange-panel entry { background-color: alpha(@window_fg_color, 0.07); color: @window_fg_color; caret-color: @window_fg_color; border: 1px solid transparent; box-shadow: none; }
.arrange-panel calendar { background-color: alpha(@window_fg_color, 0.05); color: @window_fg_color; border: none; border-radius: 14px; }
.arrange-panel checkbutton { color: @window_fg_color; }
.arrange-panel selection { background-color: alpha(@window_fg_color, 0.28); color: @window_fg_color; }
.arrange-panel .note { font-size: 13px; color: alpha(@window_fg_color, 0.66); }
.arrange-panel dropdown popover > contents { background-color: @window_bg_color; color: @window_fg_color; border: 1px solid alpha(@window_fg_color, 0.14); border-radius: 14px; }
.arrange-panel dropdown.fonts popover listview > row { min-height: 40px; font-size: 17px; }
.arrange-panel dropdown.fonts popover .sample { color: alpha(@window_fg_color, 0.62); }
.arrange-panel dropdown popover listview { background: none; color: @window_fg_color; }
.arrange-panel dropdown popover listview > row { border-radius: 9px; color: @window_fg_color; }
.arrange-panel dropdown popover listview > row:hover, .arrange-panel dropdown popover listview > row:selected { background-color: alpha(@window_fg_color, 0.12); }
popover.arrange-pop > contents { background-color: @window_bg_color; color: @window_fg_color; border: 1px solid alpha(@window_fg_color, 0.14); border-radius: 16px; padding: 8px; }
popover.arrange-pop > arrow { background-color: @window_bg_color; }
popover.arrange-pop button { background: none; color: @window_fg_color; border: none; box-shadow: none; min-height: 36px; border-radius: 10px; font-weight: 550; }
popover.arrange-pop button:hover, popover.arrange-pop button:focus-visible { background-color: alpha(@window_fg_color, 0.10); }
popover.arrange-pop .note { font-size: 13px; color: alpha(@window_fg_color, 0.66); margin: 6px 8px; }
.arrange-empty-box { background-color: alpha(black, 0.46); border-radius: 22px; padding: 22px 34px; }
.arrange-empty { color: white; font-size: 24px; font-weight: 650; text-shadow: 0 2px 12px alpha(black, 0.8); }
.arrange-empty-sub { color: alpha(white, 0.84); font-size: 16px; text-shadow: 0 1px 8px alpha(black, 0.8); }
"#;

// ───────────────────────────── moving and fitting (no window needed)

/// How far a box moves so that one of its lines meets one of `lines`, and the line it meets.
/// `own`: the box's own lines (start, middle, end); all in the same units.
pub fn snap(own: [f64; 3], lines: &[f64], near: f64) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for o in own {
        for l in lines {
            let d = l - o;
            if d.abs() <= near && best.is_none_or(|b| d.abs() < b.0.abs() - 1e-9) {
                best = Some((d, *l));
            }
        }
    }
    best
}

/// The lines things are put at: the screen's middle and margins, the other widgets' edges and
/// middles (design units).
fn lines(items: &[Item], but: &str) -> (Vec<f64>, Vec<f64>) {
    let (mut x, mut y) = (vec![1280.0, MARGIN, 2560.0 - MARGIN], vec![720.0, MARGIN, 1440.0 - MARGIN]);
    for i in items.iter().filter(|i| i.id != but) {
        x.extend([i.cx - i.w / 2.0, i.cx, i.cx + i.w / 2.0]);
        y.extend([i.cy - i.h / 2.0, i.cy, i.cy + i.h / 2.0]);
    }
    (x, y)
}

/// Its middle stays on the screen, so that it can always be reached.
fn keep_in(i: &mut Item) {
    i.cx = i.cx.clamp(0.0, 2560.0);
    i.cy = i.cy.clamp(0.0, 1440.0);
}

/// The smallest size, and whether the shape is kept.
fn limits(i: &Item) -> ((f64, f64), bool) {
    (i.min(), widgets::def(&i.kind).is_some_and(|d| !d.free()))
}

/// `from` with the corner (sx, sy ∈ {-1, 1}) moved by (dx, dy); the opposite corner stays.
pub fn resized(from: &Item, (sx, sy): (f64, f64), (dx, dy): (f64, f64)) -> Item {
    let ((mw, mh), keep) = limits(from);
    let (mut w, mut h) = ((from.w + sx * dx).clamp(mw, 2560.0), (from.h + sy * dy).clamp(mh, 1440.0));
    if keep {
        let k = (w / from.w).max(h / from.h).max((mw / from.w).max(mh / from.h)).min((2560.0 / from.w).min(1440.0 / from.h));
        (w, h) = (from.w * k, from.h * k);
    }
    let mut i = from.clone();
    (i.cx, i.cy) = (from.cx + sx * (w - from.w) / 2.0, from.cy + sy * (h - from.h) / 2.0);
    (i.w, i.h) = (w, h);
    i
}

/// A free place for a box of this size: the middle, or the nearest place to it that covers
/// nothing; the middle, a little aside, when the page is full.
pub fn free_place(items: &[Item], w: f64, h: f64, avoid: Option<[f64; 4]>) -> (f64, f64) {
    let gap = 20.0;
    let clear = |cx: f64, cy: f64| {
        let hit = |x: f64, y: f64, ow: f64, oh: f64| (cx - x).abs() < (w + ow) / 2.0 + gap && (cy - y).abs() < (h + oh) / 2.0 + gap;
        !items.iter().any(|i| hit(i.cx, i.cy, i.w, i.h)) && avoid.is_none_or(|[x, y, aw, ah]| !hit(x + aw / 2.0, y + ah / 2.0, aw, ah))
    };
    let mut best: Option<(f64, (f64, f64))> = None;
    let (x0, x1) = (MARGIN + w / 2.0, 2560.0 - MARGIN - w / 2.0);
    let (y0, y1) = (MARGIN + h / 2.0, 1440.0 - MARGIN - h / 2.0);
    let step = 20.0;
    for a in -64..=64i32 {
        for b in -36..=36i32 {
            let (cx, cy) = (1280.0 + a as f64 * step, 720.0 + b as f64 * step);
            let d = (cx - 1280.0).hypot(cy - 720.0);
            if cx >= x0 && cx <= x1 && cy >= y0 && cy <= y1 && best.is_none_or(|b| d < b.0) && clear(cx, cy) {
                best = Some((d, (cx, cy)));
            }
        }
    }
    let n = items.len() as f64 % 8.0;
    best.map_or((1280.0 + n * 24.0, 720.0 + n * 24.0), |b| b.1)
}

// ───────────────────────────── the page being arranged

#[derive(Clone)]
struct Drag {
    from: Item,
    corner: Option<(f64, f64)>,
    /// it was chosen already: a click without moving goes on to what lies under it
    again: bool,
    moved: bool,
}

type Told = RefCell<Option<Rc<dyn Fn(Said)>>>;

/// What the page tells the panel.
#[derive(Clone, Copy, PartialEq)]
enum Said {
    Chosen,
    Changed,
    Dragging(bool),
}

#[derive(Default)]
pub struct BoardImp {
    items: RefCell<Vec<Item>>,
    chosen: RefCell<Option<String>>,
    drag: RefCell<Option<Drag>>,
    guides: RefCell<(Option<f64>, Option<f64>)>,
    scene: RefCell<Scene>,
    data: RefCell<feed::Data>,
    wall: RefCell<Option<crate::look::Wall>>,
    undo: RefCell<Vec<Vec<Item>>>,
    redo: RefCell<Vec<Vec<Item>>>,
    /// the option being changed: its steps (letters typed) are undone together
    step: RefCell<String>,
    /// a ready-made layout's widgets as they were made
    base: RefCell<Vec<Item>>,
    told: Told,
}

#[glib::object_subclass]
impl ObjectSubclass for BoardImp {
    const NAME: &'static str = "AndalusBoard";
    type Type = Board;
    type ParentType = gtk::Widget;
}
impl ObjectImpl for BoardImp {}
impl WidgetImpl for BoardImp {
    fn snapshot(&self, snap: &gtk::Snapshot) {
        let o = self.obj();
        let (mut w, mut h) = (o.width() as f64, o.height() as f64);
        if w < 1.0 || h < 1.0 {
            return;
        }
        // (the small sight of a file: drawn large and made smaller, letters have a smallest size)
        if w < 640.0 {
            let k = w / 2560.0;
            snap.scale(k as f32, k as f32);
            (w, h) = (2560.0, h / k);
        }
        let (data, now, wall) = (self.data.borrow(), desk::now(), self.wall.borrow());
        let f = Frame { widget: o.upcast_ref(), data: &data, now: &now, unit: desk::unit(w, h), screen: [0.0, 0.0, w, h], wall: wall.as_ref(), real: false };
        let accent = app::accent_from_theme();
        let line = |r: [f64; 4], c: &gdk::RGBA| snap.append_color(c, &graphene::Rect::new(r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32));
        for i in self.items.borrow().iter() {
            draw_item(&mut self.scene.borrow_mut(), snap, &f, i, desk::place(i, w, h));
        }
        let (gx, gy) = *self.guides.borrow();
        let fit = layouts::fit(w, h);
        if let Some(x) = gx {
            line([x * fit.sx - 0.5, 0.0, 1.5, h], &accent);
        }
        if let Some(y) = gy {
            line([0.0, fit.oy + y * fit.sy - 0.5, w, 1.5], &accent);
        }
        if let Some(i) = o.chosen() {
            let [x, y, bw, bh] = desk::place(&i, w, h);
            let r = gsk::RoundedRect::from_rect(graphene::Rect::new(x as f32 - 5.0, y as f32 - 5.0, bw as f32 + 10.0, bh as f32 + 10.0), 14.0);
            snap.append_border(&r, &[4.0; 4], &[gdk::RGBA::new(0.0, 0.0, 0.0, 0.35); 4]);
            snap.append_border(&r, &[2.0; 4], &[accent; 4]);
            for (sx, sy) in CORNERS {
                let (hx, hy) = handle([x, y, bw, bh], (sx, sy));
                let dot = |q: f64, c: &gdk::RGBA| {
                    let r = gsk::RoundedRect::from_rect(graphene::Rect::new((hx - q) as f32, (hy - q) as f32, 2.0 * q as f32, 2.0 * q as f32), q as f32);
                    snap.push_rounded_clip(&r);
                    snap.append_color(c, r.bounds());
                    snap.pop();
                };
                dot(8.0, &gdk::RGBA::WHITE);
                dot(5.5, &accent);
            }
        }
    }
}

glib::wrapper! {
    pub struct Board(ObjectSubclass<BoardImp>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

const CORNERS: [(f64, f64); 4] = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)];

fn handle([x, y, w, h]: [f64; 4], (sx, sy): (f64, f64)) -> (f64, f64) {
    (x + w / 2.0 + sx * (w / 2.0 + 4.0), y + h / 2.0 + sy * (h / 2.0 + 4.0))
}

/// One widget; those that Noctalia draws show as their picture, or as a card with their name.
pub fn draw_item(scene: &mut Scene, snap: &gtk::Snapshot, f: &Frame, i: &Item, r: [f64; 4]) {
    if i.ours() {
        scene.draw(snap, f, i, r);
    } else {
        scene.stand_in(snap, f, i, name_of(i), r);
    }
}

fn name_of(i: &Item) -> &'static str {
    match widgets::def(&i.kind) {
        Some(d) => d.name(),
        None => crate::others::name(&i.kind),
    }
}

impl Board {
    fn fresh() -> Board {
        let b: Board = glib::Object::new();
        b.set_direction(gtk::TextDirection::Ltr);
        b.set_focusable(true);
        b.set_hexpand(true);
        b.set_vexpand(true);
        let g = gtk::GestureDrag::new();
        let w = b.downgrade();
        g.connect_drag_begin(move |_, x, y| {
            if let Some(b) = w.upgrade() {
                b.grab_focus();
                b.press(x, y);
            }
        });
        let w = b.downgrade();
        g.connect_drag_update(move |g, dx, dy| {
            if let Some(b) = w.upgrade() {
                b.drag_to(dx, dy, g.current_event_state().contains(gdk::ModifierType::ALT_MASK));
            }
        });
        let w = b.downgrade();
        g.connect_drag_end(move |g, _, _| {
            if let (Some(b), Some((x, y))) = (w.upgrade(), g.start_point()) {
                b.release(x, y);
            }
        });
        b.add_controller(g);
        let m = gtk::EventControllerMotion::new();
        let w = b.downgrade();
        m.connect_motion(move |_, x, y| {
            let Some(b) = w.upgrade() else { return };
            if b.imp().drag.borrow().is_some() {
                return;
            }
            let c = match b.corner_at(x, y) {
                Some((a, c)) if a == c => "nwse-resize",
                Some(_) => "nesw-resize",
                None if b.under(x, y).is_empty() => "default",
                None => "grab",
            };
            b.set_cursor_from_name(Some(c));
        });
        b.add_controller(m);
        b
    }

    fn say(&self, s: Said) {
        let f = self.imp().told.borrow().clone();
        if let Some(f) = f {
            f(s);
        }
        self.queue_draw();
    }

    fn items(&self) -> Vec<Item> {
        self.imp().items.borrow().clone()
    }

    fn chosen(&self) -> Option<Item> {
        let id = self.imp().chosen.borrow().clone()?;
        self.imp().items.borrow().iter().find(|i| i.id == id).cloned()
    }

    fn choose(&self, id: Option<String>) {
        if self.imp().chosen.replace(id.clone()) != id {
            self.imp().step.replace(String::new());
            self.say(Said::Chosen);
        }
    }

    /// The widgets under a point, the uppermost first.
    fn under(&self, x: f64, y: f64) -> Vec<String> {
        let (w, h) = (self.width() as f64, self.height() as f64);
        let inside = |i: &&Item| {
            let [ix, iy, iw, ih] = desk::place(i, w, h);
            x >= ix && x < ix + iw && y >= iy && y < iy + ih
        };
        self.imp().items.borrow().iter().rev().filter(inside).map(|i| i.id.clone()).collect()
    }

    fn corner_at(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let r = desk::place(&self.chosen()?, self.width() as f64, self.height() as f64);
        CORNERS.into_iter().find(|c| {
            let (hx, hy) = handle(r, *c);
            (x - hx).hypot(y - hy) <= 15.0
        })
    }

    fn press(&self, x: f64, y: f64) {
        if let (Some(c), Some(i)) = (self.corner_at(x, y), self.chosen()) {
            self.imp().drag.replace(Some(Drag { from: i, corner: Some(c), again: false, moved: false }));
            return;
        }
        let under = self.under(x, y);
        // (what is chosen is moved, also when another one lies over it)
        let was = self.imp().chosen.borrow().clone().filter(|c| under.contains(c));
        let again = was.is_some();
        self.choose(was.or(under.first().cloned()));
        if let Some(i) = self.chosen() {
            self.imp().drag.replace(Some(Drag { from: i, corner: None, again, moved: false }));
        }
    }

    fn drag_to(&self, dx: f64, dy: f64, freely: bool) {
        let Some(mut d) = self.imp().drag.borrow().clone() else { return };
        if !d.moved {
            if dx.hypot(dy) < 4.0 {
                return;
            }
            d.moved = true;
            self.keep();
            self.imp().drag.replace(Some(d.clone()));
            self.say(Said::Dragging(true));
        }
        let f = layouts::fit(self.width() as f64, self.height() as f64);
        let (dx, dy) = (dx / f.sx, dy / f.sy);
        let (nx, ny) = (SNAP / f.sx, SNAP / f.sy);
        let (lx, ly) = lines(&self.imp().items.borrow(), &d.from.id);
        let mut guides = (None, None);
        let new = match d.corner {
            None => {
                let mut i = d.from.clone();
                (i.cx, i.cy) = (i.cx + dx, i.cy + dy);
                if !freely {
                    if let Some((by, l)) = snap([i.cx - i.w / 2.0, i.cx, i.cx + i.w / 2.0], &lx, nx) {
                        (i.cx, guides.0) = (i.cx + by, Some(l));
                    }
                    if let Some((by, l)) = snap([i.cy - i.h / 2.0, i.cy, i.cy + i.h / 2.0], &ly, ny) {
                        (i.cy, guides.1) = (i.cy + by, Some(l));
                    }
                }
                keep_in(&mut i);
                i
            }
            Some(c) => {
                let (mut dx, mut dy) = (dx, dy);
                // (one that keeps its shape is not drawn to lines: they would pull at each other)
                if !freely && !limits(&d.from).1 {
                    let (ex, ey) = (d.from.cx + c.0 * d.from.w / 2.0 + dx, d.from.cy + c.1 * d.from.h / 2.0 + dy);
                    if let Some((by, l)) = snap([ex; 3], &lx, nx) {
                        (dx, guides.0) = (dx + by, Some(l));
                    }
                    if let Some((by, l)) = snap([ey; 3], &ly, ny) {
                        (dy, guides.1) = (dy + by, Some(l));
                    }
                }
                resized(&d.from, c, (dx, dy))
            }
        };
        self.imp().guides.replace(guides);
        self.put(new);
    }

    fn release(&self, x: f64, y: f64) {
        self.imp().guides.replace((None, None));
        let Some(d) = self.imp().drag.take() else { return };
        if d.moved {
            self.say(Said::Dragging(false));
            self.say(Said::Changed);
        } else if d.again && d.corner.is_none() {
            // a second click: the next one under it
            let u = self.under(x, y);
            if let Some(k) = u.iter().position(|i| *i == d.from.id) {
                self.choose(u.get((k + 1) % u.len()).cloned());
            }
        }
        self.queue_draw();
    }

    fn put(&self, i: Item) {
        if let Some(o) = self.imp().items.borrow_mut().iter_mut().find(|o| o.id == i.id) {
            *o = i;
        }
        self.queue_draw();
    }

    /// Remember the page as it is, before a change.
    fn keep(&self) {
        let mut u = self.imp().undo.borrow_mut();
        u.push(self.imp().items.borrow().clone());
        if u.len() > UNDO {
            u.remove(0);
        }
        self.imp().redo.borrow_mut().clear();
        self.imp().step.replace(String::new());
    }

    /// A change that can be undone.
    fn change(&self, f: impl FnOnce(&mut Vec<Item>)) {
        self.keep();
        f(&mut self.imp().items.borrow_mut());
        self.say(Said::Changed);
    }

    fn undo(&self, back: bool) {
        let i = self.imp();
        let (from, to) = if back { (&i.undo, &i.redo) } else { (&i.redo, &i.undo) };
        let Some(was) = from.borrow_mut().pop() else { return };
        to.borrow_mut().push(i.items.replace(was));
        i.step.replace(String::new());
        if self.chosen().is_none() {
            i.chosen.replace(None);
        }
        self.say(Said::Chosen);
        self.say(Said::Changed);
    }

    fn add(&self, mut i: Item, at: Option<(f64, f64)>, avoid: Option<[f64; 4]>) {
        let there = self.items();
        // (what moves with the sound is there once: that one is chosen)
        if let Some(o) = there.iter().find(|o| i.live() && o.kind == i.kind) {
            self.choose(Some(o.id.clone()));
            return;
        }
        // (nor the name of one that was taken off a layout: that can come back)
        let taken: Vec<Item> = there.iter().chain(self.imp().base.borrow().iter()).cloned().collect();
        i.id = page::new_id(&taken, &i.kind);
        (i.cx, i.cy) = at.unwrap_or_else(|| free_place(&there, i.w, i.h, avoid));
        let id = i.id.clone();
        self.change(|l| l.push(i));
        self.choose(Some(id));
        // (the arrow keys move it at once)
        self.grab_focus();
    }

    fn remove(&self) {
        let Some(i) = self.chosen() else { return };
        self.change(|l| l.retain(|o| o.id != i.id));
        self.choose(None);
    }

    /// The chosen one as it was made, when it is not.
    fn as_made(&self) -> Option<Item> {
        let i = self.chosen()?;
        let base = self.imp().base.borrow();
        let n = i.fresh(base.iter().find(|b| b.id == i.id), &if i.ours() { vec![] } else { layouts::presets() })?;
        (n != i).then_some(n)
    }

    fn reset(&self) {
        let Some(n) = self.as_made() else { return };
        self.keep();
        self.put(n);
        self.say(Said::Chosen);
        self.say(Said::Changed);
    }

    fn duplicate(&self) {
        let Some(mut i) = self.chosen() else { return };
        i.id = String::new();
        let at = ((i.cx + 40.0).min(2560.0 - 20.0), (i.cy + 40.0).min(1440.0 - 20.0));
        self.add(i, Some(at), None);
    }

    /// Above or under all the others.
    fn raise(&self, up: bool) {
        let Some(i) = self.chosen() else { return };
        self.change(|l| {
            l.retain(|o| o.id != i.id);
            let at = if up { l.len() } else { 0 };
            l.insert(at, i);
        });
    }

    fn nudge(&self, dx: f64, dy: f64) {
        let Some(mut i) = self.chosen() else { return };
        // (a row of steps is undone at once)
        let step = format!("move {}", i.id);
        if *self.imp().step.borrow() != step {
            self.keep();
            self.imp().step.replace(step);
        }
        (i.cx, i.cy) = (i.cx + dx, i.cy + dy);
        keep_in(&mut i);
        self.put(i);
        self.say(Said::Changed);
    }

    fn set(&self, key: &str, v: Option<String>) {
        self.set_all(key, vec![(key, v)]);
    }

    /// Several settings that are one choice.
    fn set_all(&self, key: &str, all: Vec<(&str, Option<String>)>) {
        let Some(was) = self.chosen() else { return };
        // (what a plugin draws becomes ours with the first change)
        let mut i = crate::others::twin(&was).unwrap_or(was);
        let old = i.settings.clone();
        let (shape, size) = (i.shape(), (i.w, i.h));
        for (k, v) in all {
            match v {
                Some(v) => i.settings.insert(k.into(), v.into()),
                None => i.settings.remove(k),
            };
        }
        if i.settings == old {
            return;
        }
        // (a gauge in a line has another shape)
        if let Some((sw, sh)) = i.shape().filter(|n| key == "style" && Some(*n) != shape) {
            match shape {
                Some((ow, _)) if i.kind != "andalus:gauge" => {
                    // as large as it was, in its new shape, and all of it on the screen
                    let k = (size.0 / ow).min(2560.0 / sw).min(1440.0 / sh);
                    (i.w, i.h) = (sw * k, sh * k);
                    i.cx = i.cx.clamp(i.w / 2.0, 2560.0 - i.w / 2.0);
                    i.cy = i.cy.clamp(i.h / 2.0, 1440.0 - i.h / 2.0);
                }
                _ => i.h = i.w * sh / sw,
            }
        }
        let step = format!("{} {key}", i.id);
        if *self.imp().step.borrow() != step {
            self.keep();
            self.imp().step.replace(step);
        }
        self.put(i);
        self.say(Said::Changed);
    }

    /// The page with a part of the chosen one's look on every widget; None: it is so already.
    fn alike(&self, part: Part) -> Option<Vec<Item>> {
        let from = self.chosen()?;
        let from = crate::others::twin(&from).unwrap_or(from);
        let mut all = self.items();
        let mut any = false;
        for i in all.iter_mut().filter(|i| i.id != from.id) {
            let mut n = crate::others::twin(i).unwrap_or_else(|| i.clone());
            let was = n.settings.clone();
            for (k, v) in look::hand_on(part, &from, &n) {
                match v {
                    Some(v) => n.settings.insert(k.into(), v.into()),
                    None => n.settings.remove(k),
                };
            }
            if n.settings != was {
                *i = n;
                any = true;
            }
        }
        any.then_some(all)
    }

    fn next(&self, back: bool) {
        let l = self.items();
        if l.is_empty() {
            return;
        }
        let at = self.chosen().and_then(|c| l.iter().position(|i| i.id == c.id));
        let k = match at {
            Some(k) if back => (k + l.len() - 1) % l.len(),
            Some(k) => (k + 1) % l.len(),
            None => 0,
        };
        self.choose(Some(l[k].id.clone()));
    }

    /// The page without its wallpaper, for its card in the Layouts tab.
    fn picture(&self, out: &std::path::Path) -> Option<()> {
        let (w, h) = (960.0, 540.0);
        let s = gtk::Snapshot::new();
        let (data, now) = (self.imp().data.borrow(), desk::now());
        let f = Frame { widget: self.upcast_ref(), data: &data, now: &now, unit: desk::unit(w, h), screen: [0.0, 0.0, w, h], wall: None, real: false };
        // (a corner that is hardly there: the picture has its full size also when little is on it)
        s.append_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.004), &graphene::Rect::new(0.0, 0.0, w as f32, h as f32));
        let mut scene = self.imp().scene.borrow().again();
        for i in self.imp().items.borrow().iter() {
            draw_item(&mut scene, &s, &f, i, desk::place(i, w, h));
        }
        let t = self.native()?.renderer()?.render_texture(s.to_node()?, Some(&graphene::Rect::new(0.0, 0.0, w as f32, h as f32)));
        std::fs::create_dir_all(out.parent()?).ok()?;
        t.save_to_png(out).ok()
    }
}

// ───────────────────────────── the gallery's small pictures

#[derive(Default)]
pub struct TileImp {
    item: RefCell<Option<Item>>,
    scene: RefCell<Scene>,
    data: RefCell<Option<Rc<feed::Data>>>,
}

#[glib::object_subclass]
impl ObjectSubclass for TileImp {
    const NAME: &'static str = "AndalusTile";
    type Type = Tile;
    type ParentType = gtk::Widget;
}
impl ObjectImpl for TileImp {}
impl WidgetImpl for TileImp {
    fn snapshot(&self, snap: &gtk::Snapshot) {
        let o = self.obj();
        let (w, h) = (o.width() as f64, o.height() as f64);
        let (item, data) = (self.item.borrow(), self.data.borrow());
        let (Some(i), Some(data)) = (item.as_ref(), data.as_ref()) else { return };
        let pad = 10.0;
        let k = ((w - 2.0 * pad) / i.w).min((h - 2.0 * pad) / i.h);
        let (bw, bh) = (i.w * k, i.h * k);
        let now = desk::now();
        // (drawn at its real size and made small as a whole: letters keep their places)
        let r = [0.0, 0.0, i.w, i.h];
        let f = Frame { widget: o.upcast_ref(), data, now: &now, unit: 1.0, screen: r, wall: None, real: false };
        snap.save();
        snap.translate(&widgets::point((w - bw) / 2.0, (h - bh) / 2.0));
        snap.scale(k as f32, k as f32);
        draw_item(&mut self.scene.borrow_mut(), snap, &f, i, r);
        snap.restore();
    }
}

glib::wrapper! {
    pub struct Tile(ObjectSubclass<TileImp>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

// ───────────────────────────── the window

struct Arrange {
    win: gtk::Window,
    board: Board,
    panel: gtk::Box,
    stack: gtk::Stack,
    options: gtk::Box,
    options_for: RefCell<String>,
    /// their parts (one is shown), which was looked at last, and what follows a change made elsewhere
    tabs: gtk::Box,
    part: Cell<Part>,
    follow: RefCell<Vec<choices::Say>>,
    /// "for all widgets on this page"
    all_btn: gtk::Button,
    /// what can be done with the chosen widget, under its options
    acts: gtk::Box,
    /// the tasks of the chosen "To do", to tick, and the text they are from
    ticks: gtk::Box,
    ticks_for: RefCell<String>,
    /// "Your pages", made anew when it is shown
    pages: gtk::Box,
    /// a page on its way into a file, or out of one
    share: gtk::Box,
    /// the way there, with this page's name
    page_btn: gtk::Label,
    broken: gtk::Label,
    /// only for one's own pages: a copy of a layout, and "Clear"
    for_own: gtk::Box,
    clear: gtk::Button,
    /// only for a ready-made layout: all of it as it was made, and what was taken off it
    for_made: gtk::Box,
    all_back: gtk::Button,
    gone: gtk::Box,
    /// "As it was made", in the options of the chosen widget
    reset: gtk::Button,
    /// the question in the panel's foot, and what can be answered
    asked: gtk::Label,
    answers: gtk::Box,
    title: gtk::Label,
    undo: gtk::Button,
    redo: gtk::Button,
    foot: gtk::Stack,
    empty: gtk::Box,
    /// which of the own pages, as it is arranged and as it is kept
    id: RefCell<String>,
    page: RefCell<Page>,
    saved: RefCell<Page>,
    /// the screen it is on, when there are several
    screen: Option<Screen>,
    own: gtk::CheckButton,
    quiet: Cell<bool>,
    /// something is being pulled out of the gallery, which has to stay until it is let go
    pulling: Cell<bool>,
    left: Cell<bool>,
    layer: bool,
}

thread_local!(static OPEN: RefCell<Option<Rc<Arrange>>> = const { RefCell::new(None) });

pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

/// What the file chooser is for.
enum Ask {
    Save,
    Open,
    Folder,
}

/// A page (its id, as it is arranged, as it is kept) on its way to another screen's window.
type State = (String, Page, Page);
type Answer = Box<dyn FnOnce(&Rc<Arrange>)>;
type Click = Box<dyn Fn(&Rc<Arrange>)>;

/// One's own page, or a ready-made layout with what was changed on it.
fn load_page(id: &str) -> Result<Page, String> {
    match layouts::preset(id).filter(|_| edits::can(id)) {
        Some(l) => edits::page_of(&l),
        None => page::load(id),
    }
}

/// A ready-made layout's widgets as they were made; none for one's own page.
fn made(id: &str) -> Vec<Item> {
    layouts::preset(id).filter(|_| edits::can(id)).map(|l| crate::others::parts(&l).into_iter().map(|p| p.item).collect()).unwrap_or_default()
}

fn title_of(id: &str, p: &Page) -> String {
    if page::is_own(id) { page::title(id, p) } else { layouts::preset(id).map_or(id.into(), |l| l.name) }
}

/// Open it on the screen `on` (its connector), or the one in use, with the page or layout `id`, or
/// the one that is on that screen, or the page worked on last; asked again, it asks to close.
pub fn toggle(app: &gtk::Application, on: Option<String>, id: Option<String>) {
    match OPEN.with(|o| o.borrow().clone()) {
        Some(a) => a.leave(),
        None => {
            crate::editmode::only_ours();
            let state = id.map(|id| {
                let p = load_page(&id).unwrap_or_else(|_| Page { all: made(&id), ..Page::default() });
                (id, p.clone(), p)
            });
            let a = Arrange::new(app, on, true, state);
            a.win.present();
            OPEN.with(|o| o.borrow_mut().replace(a));
        }
    }
}

fn button(icon: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.add_css_class("flat");
    b.set_tooltip_text(Some(tip));
    b.update_property(&[gtk::accessible::Property::Label(tip)]);
    b.set_valign(gtk::Align::Center);
    b
}

fn wide(text: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.add_css_class("wide");
    if !tip.is_empty() {
        b.set_tooltip_text(Some(tip));
    }
    b
}

fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class(class);
    l.set_xalign(0.0);
    l.set_wrap(true);
    l
}

/// The widgets' picture of a page, as its card in the Layouts tab shows it.
fn card_of(id: &str) -> PathBuf {
    paths::own_overlays_dir().join(format!("{id}.png"))
}

impl Arrange {
    fn new(app: &gtk::Application, on: Option<String>, layer: bool, state: Option<State>) -> Rc<Arrange> {
        let p = gtk::CssProvider::new();
        p.load_from_string(&format!("{CSS}{}", choices::CSS));
        if let Some(d) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        let list = screens::list();
        let here = on.as_ref().and_then(|c| list.iter().find(|s| s.connector == *c)).or(screens::main_of(&list)).cloned();
        let win = gtk::Window::new();
        win.set_application(Some(app));
        win.add_css_class("andalus-arrange");
        win.set_title(Some(t("Widgets", "الودجتس")));
        win.set_direction(i18n::direction());
        if layer {
            win.init_layer_shell();
            if let Some(m) = here.as_ref().and_then(|s| screens::monitor(&s.connector)) {
                win.set_monitor(Some(&m));
            }
            win.set_layer(Layer::Overlay);
            win.set_namespace(Some("andalus-arrange"));
            for e in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
                win.set_anchor(e, true);
            }
            win.set_exclusive_zone(-1);
            win.set_keyboard_mode(KeyboardMode::Exclusive);
        }
        let over = gtk::Overlay::new();
        let wall = gtk::Picture::new();
        wall.set_content_fit(gtk::ContentFit::Cover);
        wall.set_can_shrink(true);
        over.set_child(Some(&wall));
        let board = Board::fresh();
        over.add_overlay(&board);
        // an empty page says what to do
        let empty = gtk::Box::new(gtk::Orientation::Vertical, 8);
        empty.set_halign(gtk::Align::Center);
        empty.set_valign(gtk::Align::Center);
        empty.set_can_target(false);
        empty.add_css_class("arrange-empty-box");
        for (text, class) in [
            (t("Your page is empty", "صفحتك فارغة"), "arrange-empty"),
            (t("Choose a widget from the list, or drag it to where you want it", "اختر ودجت من القائمة، أو اسحبه إلى المكان الذي تريده"), "arrange-empty-sub"),
        ] {
            let l = gtk::Label::new(Some(text));
            l.add_css_class(class);
            empty.append(&l);
        }
        over.add_overlay(&empty);

        // ── the panel
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        panel.add_css_class("arrange-panel");
        panel.set_width_request(PANEL_W);
        panel.set_halign(gtk::Align::Start);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        head.add_css_class("head");
        let title = gtk::Label::new(None);
        title.add_css_class("title");
        title.set_xalign(0.0);
        title.set_hexpand(true);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let back = button("go-previous-symbolic", t("All widgets  (Esc)", "كل الودجتس  (Esc)"));
        let undo = button("edit-undo-symbolic", t("Undo  (Ctrl+Z)", "تراجع  (Ctrl+Z)"));
        let redo = button("edit-redo-symbolic", t("Redo  (Ctrl+Shift+Z)", "إعادة  (Ctrl+Shift+Z)"));
        let side = button("object-flip-horizontal-symbolic", t("Panel to the other side", "انقل اللوحة إلى الجهة الأخرى"));
        head.append(&back);
        head.append(&title);
        for b in [&undo, &redo, &side] {
            head.append(b);
        }
        panel.append(&head);
        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        stack.set_transition_duration(140);
        stack.set_vexpand(true);
        let scroll = |child: &gtk::Box| {
            child.set_margin_start(16);
            child.set_margin_end(16);
            child.set_margin_bottom(16);
            let s = gtk::ScrolledWindow::new();
            s.set_hscrollbar_policy(gtk::PolicyType::Never);
            s.set_child(Some(child));
            s
        };
        let gallery = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let options = gtk::Box::new(gtk::Orientation::Vertical, 0);
        stack.add_named(&scroll(&gallery), Some("gallery"));
        // (the parts and the buttons stay in sight, what is between them scrolls)
        let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        tabs.add_css_class("tabs");
        let acts = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        acts.add_css_class("acts");
        let of_one = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let inner = scroll(&options);
        inner.set_vexpand(true);
        of_one.append(&tabs);
        of_one.append(&inner);
        of_one.append(&acts);
        stack.add_named(&of_one, Some("options"));
        let pages = gtk::Box::new(gtk::Orientation::Vertical, 0);
        stack.add_named(&scroll(&pages), Some("pages"));
        let share = gtk::Box::new(gtk::Orientation::Vertical, 8);
        stack.add_named(&scroll(&share), Some("share"));
        panel.append(&stack);
        // Plasma's own Edit Mode, this once (editmode.rs)
        let plasma = gtk::Button::with_label(crate::editmode::plasma_words());
        plasma.add_css_class("flat");
        plasma.add_css_class("to-plasma");
        plasma.set_halign(gtk::Align::Start);
        plasma.set_visible(!layer || crate::editmode::plasma_there());
        panel.append(&plasma);

        // ── cancel and done; or the question about what is not saved
        let foot = gtk::Stack::new();
        foot.add_css_class("foot");
        foot.set_transition_type(gtk::StackTransitionType::Crossfade);
        foot.set_vhomogeneous(false);
        let two = |a: &gtk::Button, b: &gtk::Button| {
            let r = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            r.set_homogeneous(true);
            r.set_valign(gtk::Align::End);
            r.append(a);
            r.append(b);
            r
        };
        let cancel = gtk::Button::with_label(t("Cancel", "إلغاء"));
        let done = gtk::Button::with_label(t("Done", "تم"));
        done.add_css_class("suggested-action");
        done.set_tooltip_text(Some(t("Keep the page and show it  (Ctrl+Enter)", "احفظ الصفحة واعرضها  (Ctrl+Enter)")));
        foot.add_named(&two(&cancel, &done), Some("done"));
        let ask = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let asked = label("", "asked");
        let answers = gtk::Box::new(gtk::Orientation::Vertical, 8);
        ask.append(&asked);
        ask.append(&answers);
        foot.add_named(&ask, Some("ask"));
        panel.append(&foot);
        over.add_overlay(&panel);
        // (one width, whatever is in it)
        let pn = panel.downgrade();
        over.connect_get_child_position(move |o, w| {
            let p = pn.upgrade().filter(|p| p.upcast_ref::<gtk::Widget>() == w)?;
            let left = (p.halign() == gtk::Align::Start) == (i18n::direction() != gtk::TextDirection::Rtl);
            let (pw, m) = (PANEL_W.max(p.measure(gtk::Orientation::Horizontal, -1).0), 28);
            Some(gdk::Rectangle::new(if left { m } else { o.width() - pw - m }, m, pw, (o.height() - 2 * m).max(1)))
        });
        win.set_child(Some(&over));

        let (id, page, saved) = state.unwrap_or_else(|| {
            let on = here.as_ref().map(|s| layouts::shown_on(&screens::load(), s, &layouts::current()));
            let ids = page::shelf().ids();
            let id = on.filter(|i| ids.contains(i) || edits::can(i) && layouts::preset(i).is_some()).unwrap_or_else(|| page::shelf().latest());
            let p = load_page(&id).unwrap_or_else(|_| Page { all: made(&id), ..Page::default() });
            (id, p.clone(), p)
        });
        let page_btn = gtk::Label::new(None);
        let broken = label(t("This page's file could not be read. It is kept aside when you press Done.", "تعذرت قراءة ملف هذه الصفحة. سيُحفظ جانبًا عند الضغط على «تم»."), "note");
        let several = list.len() > 1;
        let own = gtk::CheckButton::with_label(t("A page of its own for this screen", "صفحة خاصة بهذه الشاشة"));
        let a = Rc::new(Arrange {
            win,
            board,
            panel,
            stack,
            options,
            options_for: RefCell::default(),
            tabs,
            part: Cell::new(Part::Content),
            follow: RefCell::default(),
            all_btn: gtk::Button::new(),
            acts,
            ticks: gtk::Box::new(gtk::Orientation::Vertical, 4),
            ticks_for: RefCell::default(),
            pages,
            share,
            page_btn,
            broken,
            for_own: gtk::Box::new(gtk::Orientation::Vertical, 8),
            clear: gtk::Button::with_label(t("Clear the page…", "أفرغ الصفحة…")),
            for_made: gtk::Box::new(gtk::Orientation::Vertical, 8),
            all_back: gtk::Button::with_label(t("Reset the whole layout…", "أعد التخطيط كله إلى الأصل…")),
            gone: gtk::Box::new(gtk::Orientation::Vertical, 6),
            reset: gtk::Button::with_label(t("Reset", "إلى الأصل")),
            asked,
            answers,
            id: RefCell::new(id),
            title,
            undo,
            redo,
            foot,
            empty,
            saved: RefCell::new(saved),
            page: RefCell::new(page),
            screen: here.clone().filter(|_| several),
            own,
            quiet: Cell::new(false),
            pulling: Cell::new(false),
            left: Cell::new(false),
            layer,
        });
        let items = here.as_ref().map(|s| a.page.borrow().of(s).clone()).unwrap_or_else(|| a.page.borrow().all.clone());
        a.board.imp().items.replace(items);
        a.board.imp().scene.borrow_mut().page = a.id.borrow().clone();
        a.board.imp().base.replace(made(&a.id.borrow()));
        a.fill_gallery(&gallery);
        a.fill_tabs();
        a.fill_acts();
        a.named();
        a.told(Said::Chosen);
        // (the empty page's words too; the pictures of widgets stay left to right)
        for w in [a.panel.upcast_ref::<gtk::Widget>(), a.empty.upcast_ref()] {
            crate::panels::set_direction_deep(w);
        }

        let on_click = |b: &gtk::Button, f: fn(&Rc<Arrange>)| {
            let w = Rc::downgrade(&a);
            b.connect_clicked(move |_| {
                if let Some(a) = w.upgrade() {
                    f(&a);
                }
            });
        };
        on_click(&a.clear, |a| a.ask_clear());
        on_click(&a.all_back, |a| a.ask_all_back());
        on_click(&a.reset, |a| a.board.reset());
        on_click(&a.undo, |a| a.board.undo(true));
        on_click(&a.redo, |a| a.board.undo(false));
        on_click(&back, |a| a.go_back());
        on_click(&side, |a| a.panel.set_halign(if a.panel.halign() == gtk::Align::Start { gtk::Align::End } else { gtk::Align::Start }));
        on_click(&cancel, |a| a.leave());
        on_click(&plasma, |a| a.over_to_plasma());
        on_click(&done, |a| a.done());
        a.stack.bind_property("visible-child-name", &back, "visible").transform_to(|_, n: Option<String>| Some(n.as_deref() != Some("gallery"))).sync_create().build();
        let w = Rc::downgrade(&a);
        a.board.imp().told.replace(Some(Rc::new(move |s| {
            if let Some(a) = w.upgrade() {
                a.told(s);
            }
        })));
        // from the page, Tab goes to the panel's first control, not to the one after the last used
        let fc = gtk::EventControllerFocus::new();
        let w = a.panel.downgrade();
        fc.connect_enter(move |_| {
            let mut at = w.upgrade().map(|p| p.upcast::<gtk::Widget>());
            while let Some(x) = at {
                at = x.focus_child();
                x.set_focus_child(None::<&gtk::Widget>);
            }
        });
        a.board.add_controller(fc);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let w = Rc::downgrade(&a);
        keys.connect_key_pressed(move |c, key, code, mods| w.upgrade().map_or(glib::Propagation::Proceed, |a| a.key(app::latin_key(c, key, code, mods), mods)));
        a.win.add_controller(keys);
        // its screen went, or the compositor closed it
        let w = Rc::downgrade(&a);
        a.win.connect_close_request(move |_| {
            if let Some(a) = w.upgrade() {
                a.close();
            }
            glib::Propagation::Proceed
        });
        a.see_wall(here, &wall);
        a.read();
        a
    }

    /// The wallpaper as it is on this screen, and its blurred copy for the glass.
    fn see_wall(self: &Rc<Self>, s: Option<Screen>, pic: &gtk::Picture) {
        let (w, pic) = (Rc::downgrade(self), pic.clone());
        glib::spawn_future_local(async move {
            let got = gio::spawn_blocking(move || {
                let demo = std::env::var_os("ANDALUS_ARRANGE_WALL").map(PathBuf::from);
                let path = demo.or_else(|| s.and_then(|s| noctalia::wallpapers(&screens::list()).remove(&s.connector)).or_else(noctalia::current_wallpaper).map(PathBuf::from))?;
                Some((gdk::Texture::from_filename(&path).ok(), crate::stage::blurred(&path)))
            });
            let Ok(Some((full, soft))) = got.await else { return };
            pic.set_paintable(full.as_ref());
            if let Some(a) = w.upgrade() {
                a.board.imp().wall.replace(soft.map(crate::look::Wall::new));
                a.board.queue_draw();
            }
        });
    }

    /// Readings for the page while it is arranged: all of them, so that a widget is alive as soon
    /// as it is put down.
    fn read(self: &Rc<Self>) {
        let demo = std::env::var_os("ANDALUS_VISUAL_DEMO").is_some();
        if demo {
            self.board.imp().data.replace(feed::demo());
            return;
        }
        feed::start();
        desk::hold(true);
        feed::want([feed::Need::Stats, feed::Need::Gpu, feed::Need::Apps, feed::Need::Disks, feed::Need::Net, feed::Need::Sound, feed::Need::Music].into());
        self.board.imp().data.replace(feed::data());
        let w = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(500), move || {
            let Some(a) = w.upgrade().filter(|a| !a.left.get()) else { return glib::ControlFlow::Break };
            if a.board.imp().data.borrow().n != feed::count() {
                a.board.imp().data.replace(feed::data());
                a.board.queue_draw();
            }
            glib::ControlFlow::Continue
        });
    }

    fn told(self: &Rc<Self>, s: Said) {
        match s {
            Said::Dragging(on) => {
                // the panel steps aside, and nothing under the pointer goes to it
                if on {
                    self.panel.add_css_class("aside");
                } else {
                    self.panel.remove_css_class("aside");
                }
                self.panel.set_can_target(!on);
                return;
            }
            Said::Chosen if self.pulling.get() => {}
            Said::Chosen => {
                if let Some(i) = self.board.chosen() {
                    self.title.set_text(name_of(&i));
                    self.fill_options(&i);
                    self.stack.set_visible_child_name("options");
                } else if ["options", "gallery"].contains(&self.view().as_str()) {
                    self.title.set_text(t("Widgets", "الودجتس"));
                    self.stack.set_visible_child_name("gallery");
                }
            }
            Said::Changed => {
                self.foot.set_visible_child_name("done");
                // (other tasks: other boxes to tick)
                if let Some(i) = self.board.chosen().filter(|i| i.kind == "andalus:todo" && *self.ticks_for.borrow() != i.get("text")) {
                    self.fill_ticks(&i);
                }
            }
        }
        self.undo.set_sensitive(!self.board.imp().undo.borrow().is_empty());
        self.redo.set_sensitive(!self.board.imp().redo.borrow().is_empty());
        self.empty.set_visible(self.board.imp().items.borrow().is_empty());
        self.reset.set_sensitive(self.board.as_made().is_some());
        self.all_btn.set_sensitive(self.board.alike(self.part.get()).is_some());
        if let Some(i) = self.board.chosen() {
            let i = crate::others::twin(&i).unwrap_or(i);
            self.follow.borrow().iter().for_each(|f| f(&i));
        }
        self.clear.set_sensitive(!self.board.imp().items.borrow().is_empty());
        self.see_gone();
    }

    /// What was taken off a ready-made layout, each with its way back.
    fn see_gone(self: &Rc<Self>) {
        let (now, base) = (self.board.items(), self.board.imp().base.borrow().clone());
        self.all_back.set_sensitive(now != base);
        while let Some(c) = self.gone.first_child() {
            self.gone.remove(&c);
        }
        let off: Vec<Item> = base.into_iter().filter(|b| !now.iter().any(|i| i.id == b.id)).collect();
        if off.is_empty() {
            return;
        }
        self.gone.append(&label(t("Taken off this layout", "أُزيل من هذا التخطيط"), "group"));
        for i in off {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let l = label(name_of(&i), "name");
            l.set_hexpand(true);
            row.append(&l);
            let b = gtk::Button::with_label(t("Bring back", "أعده"));
            b.add_css_class("choice");
            b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", t("Bring back", "أعده"), name_of(&i)))]);
            let w = self.board.downgrade();
            b.connect_clicked(move |_| {
                if let Some(b) = w.upgrade() {
                    let id = i.id.clone();
                    b.change(|l| l.push(i.clone()));
                    b.choose(Some(id));
                }
            });
            row.append(&b);
            self.gone.append(&row);
        }
        crate::panels::set_direction_deep(self.gone.upcast_ref());
    }

    /// An empty page again, once that is confirmed.
    fn ask_clear(self: &Rc<Self>) {
        let name = title_of(&self.id.borrow(), &self.page.borrow());
        self.ask(
            &t("Take everything off “{}”? Ctrl+Z brings it back while you are here.", "هل تزيل كل ما على «{}»؟ يعيده Ctrl+Z ما دمت هنا.").replace("{}", &name),
            vec![
                (t("Clear", "أفرغها"), "destructive-action", Box::new(|a| {
                    a.board.choose(None);
                    a.board.change(|i| i.clear());
                })),
                (t("Cancel", "إلغاء"), "", Box::new(|_| {})),
            ],
        );
    }

    /// The whole layout as it was made, once that is confirmed.
    fn ask_all_back(self: &Rc<Self>) {
        let name = title_of(&self.id.borrow(), &self.page.borrow());
        self.ask(
            &t("Put all of “{}” back as it was made? Your changes on it go; Ctrl+Z brings them back while you are here.", "هل تعيد «{}» كله كما صُنع؟ ستزول تغييراتك عليه، ويعيدها Ctrl+Z ما دمت هنا.").replace("{}", &name),
            vec![
                (t("Reset", "أعده"), "destructive-action", Box::new(|a| {
                    a.board.choose(None);
                    let base = a.board.imp().base.borrow().clone();
                    a.board.change(|i| *i = base);
                })),
                (t("Cancel", "إلغاء"), "", Box::new(|_| {})),
            ],
        );
    }

    fn view(&self) -> String {
        self.stack.visible_child_name().map(|n| n.to_string()).unwrap_or_default()
    }

    /// From a widget's options, or the pages, to the list of widgets; from a file to the pages.
    fn go_back(self: &Rc<Self>) {
        if self.view() == "share" {
            self.show_pages();
            return;
        }
        self.stack.set_visible_child_name("gallery");
        self.title.set_text(t("Widgets", "الودجتس"));
        self.board.choose(None);
        self.board.grab_focus();
    }

    /// Ask in the panel's foot. The answers stand two in a row; Esc is "none of them".
    fn ask(self: &Rc<Self>, text: &str, answers: Vec<(&str, &str, Answer)>) {
        self.asked.set_text(text);
        while let Some(c) = self.answers.first_child() {
            self.answers.remove(&c);
        }
        let mut row: Option<gtk::Box> = None;
        for (n, (label, class, f)) in answers.into_iter().enumerate() {
            let b = gtk::Button::with_label(label);
            if !class.is_empty() {
                b.add_css_class(class);
            }
            let (w, f) = (Rc::downgrade(self), RefCell::new(Some(f)));
            b.connect_clicked(move |_| {
                if let (Some(a), Some(f)) = (w.upgrade(), f.take()) {
                    a.foot.set_visible_child_name("done");
                    f(&a);
                }
            });
            if n % 2 == 0 {
                let r = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                r.set_homogeneous(true);
                self.answers.append(&r);
                row = Some(r);
            }
            if let Some(r) = &row {
                r.append(&b);
            }
        }
        crate::panels::set_direction_deep(self.foot.upcast_ref());
        self.foot.set_visible_child_name("ask");
        // (the keyboard is at the answers at once, at the one that changes nothing)
        if let Some(b) = self.answers.last_child().and_then(|r| r.last_child()) {
            b.grab_focus();
        }
    }

    // ── the pages

    /// This page's name on the way to "Your pages", and whether its file can be read.
    fn named(&self) {
        let id = self.id.borrow();
        self.page_btn.set_text(&title_of(&id, &self.page.borrow()));
        let own = page::is_own(&id);
        self.for_own.set_visible(own);
        self.for_made.set_visible(!own);
        self.own.set_visible(own);
        let bad = load_page(&id).err();
        if let Some(e) = &bad {
            eprintln!("andalus-desktop: my page: {e}");
        }
        self.broken.set_visible(bad.is_some());
    }

    fn show_pages(self: &Rc<Self>) {
        self.board.choose(None);
        self.fill_pages();
        self.title.set_text(t("Pages", "الصفحات"));
        self.stack.set_visible_child_name("pages");
        // (the keyboard goes on from this page's row)
        let mut c = self.pages.first_child();
        while let Some(w) = c {
            if w.has_css_class("here") {
                w.grab_focus();
            }
            c = w.next_sibling();
        }
    }

    /// Go on with `f` once this page's changes are kept or dropped.
    fn settled(self: &Rc<Self>, f: impl FnOnce(&Rc<Self>) + 'static) {
        self.store();
        if *self.page.borrow() == *self.saved.borrow() {
            f(self);
            return;
        }
        let f = Rc::new(RefCell::new(Some(f)));
        let g = f.clone();
        self.ask(
            &t("Keep your changes on “{}”?", "هل تحفظ تغييراتك على «{}»؟").replace("{}", &title_of(&self.id.borrow(), &self.page.borrow())),
            vec![
                (t("Keep", "احفظها"), "suggested-action", Box::new(move |a| {
                    if let Some(f) = f.take().filter(|_| a.keep()) {
                        layouts::replace_shown(&a.id.borrow(), &a.id.borrow());
                        f(a);
                    }
                })),
                (t("Discard", "تجاهلها"), "destructive-action", Box::new(move |a| {
                    let p = a.saved.borrow().clone();
                    a.page.replace(p);
                    if let Some(f) = g.take() {
                        f(a);
                    }
                })),
                (t("Go on arranging", "متابعة الترتيب"), "", Box::new(|_| {})),
            ],
        );
    }

    /// Another page into this window.
    fn open_page(self: &Rc<Self>, id: &str) {
        let p = load_page(id).unwrap_or_else(|_| Page { all: made(id), ..Page::default() });
        self.board.imp().base.replace(made(id));
        self.id.replace(id.into());
        self.saved.replace(p.clone());
        self.board.imp().scene.borrow_mut().page = id.into();
        let items = self.screen.as_ref().map_or(&p.all, |s| p.of(s)).clone();
        self.quiet.set(true);
        self.own.set_active(self.screen.as_ref().is_some_and(|s| p.own.contains_key(&s.id)));
        self.quiet.set(false);
        self.page.replace(p);
        self.put_items(items);
        self.named();
        self.fill_pages();
    }

    fn put_items(&self, items: Vec<Item>) {
        self.board.choose(None);
        // (undo stays within one page)
        self.board.imp().undo.borrow_mut().clear();
        self.board.imp().redo.borrow_mut().clear();
        self.board.imp().items.replace(items);
        self.board.say(Said::Changed);
    }

    fn failed(&self, what: &str, e: &str) {
        eprintln!("andalus-desktop: {what}: {e}");
        noctalia::notify("dialog-error", what, e);
    }

    fn fill_pages(self: &Rc<Self>) {
        let o = &self.pages;
        while let Some(c) = o.first_child() {
            o.remove(&c);
        }
        let shelf = page::shelf();
        let (ids, here) = (shelf.ids(), self.id.borrow().clone());
        let on_click = |b: &gtk::Button, f: Click| {
            let w = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(a) = w.upgrade() {
                    f(&a);
                }
            });
        };
        o.append(&label(t("Your pages", "صفحاتك"), "group"));
        let go = |b: &gtk::Button, id: String| {
            on_click(b, Box::new(move |a| {
                if *a.id.borrow() != id {
                    let id = id.clone();
                    a.settled(move |a| a.open_page(&id));
                }
            }));
        };
        for id in &ids {
            let p = if *id == here { Ok(self.page.borrow().clone()) } else { shelf.load(id) };
            let count = match &p {
                Ok(p) if p.is_empty() => t("Empty", "فارغة").to_string(),
                Ok(p) => widget_count(p.all.len().max(p.own.values().map(Vec::len).max().unwrap_or(0))),
                Err(_) => t("Its file could not be read", "تعذرت قراءة ملفها").to_string(),
            };
            let name = page::title(id, &p.unwrap_or_default());
            let b = page_row(&name, &count, Some(&card_of(id)));
            if *id == here {
                b.add_css_class("here");
                b.update_state(&[gtk::accessible::State::Selected(Some(true))]);
            }
            go(&b, id.clone());
            b.set_margin_bottom(6);
            o.append(&b);
        }
        let new = wide(t("New page", "صفحة جديدة"), "");
        new.set_sensitive(ids.len() < page::PAGES);
        on_click(&new, Box::new(|a| a.settled(|a| a.add_page(Page::default()))));
        o.append(&new);
        if page::is_own(&here) {
            self.fill_this_page(&ids, &here);
        }

        // ── the ready-made layouts, each with what was changed on it
        o.append(&label(t("Ready-made layouts", "التخطيطات الجاهزة"), "group"));
        for l in layouts::presets().into_iter().filter(|l| edits::can(&l.id)) {
            let changed = match l.id == here {
                true => self.board.items() != *self.board.imp().base.borrow(),
                false => edits::load(&l.id).is_ok_and(|e| !e.is_empty()),
            };
            let b = page_row(&l.name, if changed { t("Changed by you", "عدّلتَ عليه") } else { t("As it was made", "كما صُنع") }, paths::overlays_dirs().iter().map(|d| d.join(format!("{}.png", l.id))).find(|p| p.exists()).as_deref());
            if l.id == here {
                b.add_css_class("here");
                b.update_state(&[gtk::accessible::State::Selected(Some(true))]);
            }
            go(&b, l.id);
            b.set_margin_bottom(6);
            o.append(&b);
        }

        // ── those that were removed
        let removed = shelf.removed();
        if !removed.is_empty() {
            o.append(&label(t("Removed pages", "صفحات أُزيلت"), "group"));
            for r in removed {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                row.set_margin_bottom(6);
                let when = glib::DateTime::from_unix_local(r.at as i64).ok().map(|d| widgets::date_text("short", i18n::is_arabic(), &d)).unwrap_or_default();
                let l = two_lines(&r.name, &when);
                l.set_hexpand(true);
                row.append(&l);
                let b = wide(t("Bring back", "أعدها"), "");
                b.set_sensitive(ids.len() < page::PAGES);
                let says = format!("{}: {}", t("Bring back", "أعدها"), r.name);
                b.update_property(&[gtk::accessible::Property::Label(&says)]);
                on_click(&b, Box::new(move |a| {
                    let r = r.clone();
                    a.settled(move |a| match page::shelf().bring_back(&r) {
                        Ok(id) => a.open_page(&id),
                        Err(e) => a.failed(t("The page could not be brought back", "تعذّرت إعادة الصفحة"), &e),
                    });
                }));
                row.append(&b);
                o.append(&row);
            }
        }
        crate::panels::set_direction_deep(o.upcast_ref());
    }

    /// The part for the page of one's own that is arranged now: its name, a copy, away, as a file.
    fn fill_this_page(self: &Rc<Self>, ids: &[String], here: &str) {
        let (o, shelf) = (&self.pages, page::shelf());
        let on_click = |b: &gtk::Button, f: Click| {
            let w = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(a) = w.upgrade() {
                    f(&a);
                }
            });
        };
        o.append(&label(t("This page", "هذه الصفحة"), "group"));
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let name = gtk::Entry::new();
        name.set_text(&page::title(here, &self.page.borrow()));
        name.set_max_length(page::NAME as i32);
        name.set_hexpand(true);
        name.set_width_chars(8);
        name.update_property(&[gtk::accessible::Property::Label(t("The page's name", "اسم الصفحة"))]);
        let ok = wide(t("Rename", "غيّر الاسم"), "Enter");
        ok.set_sensitive(false);
        {
            let (ok, was) = (ok.clone(), name.text());
            name.connect_changed(move |e| ok.set_sensitive(e.text() != was));
        }
        let e = name.clone();
        on_click(&ok, Box::new(move |a| a.rename(&e.text())));
        let w = Rc::downgrade(self);
        name.connect_activate(move |e| {
            if let Some(a) = w.upgrade() {
                a.rename(&e.text());
            }
        });
        row.append(&name);
        row.append(&ok);
        o.append(&row);
        let readable = shelf.load(here).is_ok();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.set_homogeneous(true);
        row.set_margin_top(8);
        let copy = wide(t("Duplicate", "كرّرها"), t("A second page with the same widgets", "صفحة ثانية بالودجتس نفسها"));
        copy.set_sensitive(readable && ids.len() < page::PAGES);
        on_click(&copy, Box::new(|a| {
            a.settled(|a| {
                let id = a.id.borrow().clone();
                let mut p = a.page.borrow().clone();
                p.name = page::shelf().free_name(&page::title(&id, &p), None);
                let picture = card_of(&id);
                a.add_page(p);
                let _ = std::fs::copy(picture, card_of(&a.id.borrow()));
                a.fill_pages();
            })
        }));
        let gone = wide(t("Remove…", "أزلها…"), if ids.len() < 2 { t("The last page stays: it can be emptied instead", "الصفحة الأخيرة تبقى: يمكنك إفراغها بدلًا من ذلك") } else { "" });
        gone.set_sensitive(ids.len() > 1);
        on_click(&gone, Box::new(|a| a.ask_remove()));
        row.append(&copy);
        row.append(&gone);
        o.append(&row);

        // ── as a file
        o.append(&label(t("Share", "المشاركة"), "group"));
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.set_homogeneous(true);
        let out = wide(t("Save as a file…", "احفظها ملفًا…"), t("This page as one file, to give to someone", "هذه الصفحة في ملف واحد لتعطيه لغيرك"));
        out.set_sensitive(!self.board.items().is_empty());
        on_click(&out, Box::new(|a| a.show_export()));
        let come = wide(t("Open a file…", "افتح ملفًا…"), t("A page that someone gave you: you see what is in it first", "صفحة أعطاك إياها غيرك: ترى ما فيها أولًا"));
        on_click(&come, Box::new(|a| a.ask_file()));
        row.append(&out);
        row.append(&come);
        o.append(&row);
    }

    /// A new page with this on it, and on to it; its name can be typed at once.
    fn add_page(self: &Rc<Self>, p: Page) {
        match page::shelf().create(&p) {
            Ok(id) => {
                self.open_page(&id);
                self.show_pages();
                let mut c = self.pages.first_child();
                while let Some(w) = c {
                    if let Some(e) = w.first_child().and_downcast::<gtk::Entry>() {
                        e.grab_focus();
                    }
                    c = w.next_sibling();
                }
            }
            Err(e) => self.failed(t("The page could not be made", "تعذّر إنشاء الصفحة"), &e),
        }
    }

    /// The name is kept at once; what is being arranged stays as it is.
    fn rename(self: &Rc<Self>, name: &str) {
        let id = self.id.borrow().clone();
        if let Err(e) = page::shelf().rename(&id, name) {
            self.failed(t("The name could not be kept", "تعذّر حفظ الاسم"), &e);
            return;
        }
        let name = page::clean_name(name);
        self.page.borrow_mut().name = name.clone();
        self.saved.borrow_mut().name = name;
        self.named();
        self.fill_pages();
        self.board.grab_focus();
    }

    fn ask_remove(self: &Rc<Self>) {
        let id = self.id.borrow().clone();
        let shelf = page::shelf();
        let Some(next) = shelf.ids().into_iter().find(|i| *i != id) else { return };
        let title = |id: &str| page::title(id, &page::load(id).unwrap_or_default());
        let mut text = t("Remove “{}”? It can be brought back from “Removed pages”.", "هل تزيل «{}»؟ يمكنك إعادتها من «صفحات أُزيلت».").replace("{}", &title(&id));
        let (st, cur) = (screens::load(), layouts::current());
        if screens::list().iter().any(|s| layouts::shown_on(&st, s, &cur) == id) {
            text.push(' ');
            text.push_str(&t("It is on your desktop now: “{}” takes its place there.", "وهي معروضة على سطح المكتب الآن: ستحل محلها «{}».").replace("{}", &title(&next)));
        }
        self.ask(
            &text,
            vec![
                (t("Remove", "أزلها"), "destructive-action", Box::new(move |a| {
                    if let Err(e) = page::shelf().remove(&id) {
                        a.failed(t("The page could not be removed", "تعذّرت إزالة الصفحة"), &e);
                        return;
                    }
                    if a.layer {
                        layouts::replace_shown(&id, &next);
                    }
                    a.open_page(&next);
                })),
                (t("Cancel", "إلغاء"), "", Box::new(|_| {})),
            ],
        );
    }

    // ── files (share.rs)

    fn show_share(&self, title: &str) -> gtk::Box {
        while let Some(c) = self.share.first_child() {
            self.share.remove(&c);
        }
        self.title.set_text(title);
        self.stack.set_visible_child_name("share");
        self.share.clone()
    }

    /// What will be in the file, said before it is made.
    fn show_export(self: &Rc<Self>) {
        let items = self.board.items();
        let name = page::title(&self.id.borrow(), &self.page.borrow());
        let i = share::inside(&items);
        let o = self.show_share(t("Save as a file", "احفظها ملفًا"));
        o.append(&label(&name, "group"));
        o.append(&label(&widget_count(items.len() - i.left_out), "option"));
        if i.left_out > 0 {
            o.append(&label(&t("Left out, as only Noctalia knows them: {}", "متروكة لأن Noctalia وحده يعرفها: {}").replace("{}", &i.left_out.to_string()), "note"));
        }
        let tick = |text: &str, on: bool| {
            let b = gtk::CheckButton::with_label(text);
            if let Some(l) = b.last_child().and_downcast::<gtk::Label>() {
                l.set_wrap(true);
                l.set_xalign(0.0);
            }
            b.set_active(on);
            o.append(&b);
            b
        };
        let texts = (!i.texts.is_empty()).then(|| {
            let b = tick(t("With what you wrote. Whoever gets the file can read this:", "مع ما كتبته. كل من يحصل على الملف يستطيع قراءة هذا:"), true);
            for s in i.texts.iter().take(12) {
                let short: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(140).collect();
                o.append(&label(&format!("“{short}”"), "quote"));
            }
            if i.texts.len() > 12 {
                o.append(&label(&t("and {} more", "و{} غيرها").replace("{}", &(i.texts.len() - 12).to_string()), "note"));
            }
            b
        });
        let pictures = (i.pictures > 0).then(|| {
            let b = tick(&t("With your pictures ({})", "مع صورك ({})").replace("{}", &i.pictures.to_string()), false);
            o.append(&label(t("Without them their places stay empty. Where they are on your computer is never in the file.", "بدونها تبقى أماكنها فارغة. ومكانها على جهازك لا يُكتب في الملف أبدًا."), "note"));
            b
        });
        let save = gtk::Button::with_label(t("Save the file…", "احفظ الملف…"));
        save.add_css_class("wide");
        save.add_css_class("suggested-action");
        save.set_margin_top(8);
        let w = Rc::downgrade(self);
        save.connect_clicked(move |_| {
            let Some(a) = w.upgrade() else { return };
            let on = |b: &Option<gtk::CheckButton>| b.as_ref().is_some_and(|b| b.is_active());
            let (items, name, texts, pictures) = (items.clone(), name.clone(), on(&texts), on(&pictures));
            let f = gtk::FileDialog::new();
            f.set_title(t("Save the page as a file", "احفظ الصفحة ملفًا"));
            f.set_initial_name(Some(&share::file_name(&name)));
            a.choose(f, Ask::Save, move |a, to| {
                let w = Rc::downgrade(a);
                glib::spawn_future_local(async move {
                    // (pictures are made anew: not on the UI thread)
                    let r = gio::spawn_blocking(move || share::pack(&name, &items, texts, pictures).and_then(|t| share::write(&to, &t))).await;
                    let Some(a) = w.upgrade() else { return };
                    match r {
                        Ok(Ok(())) => {
                            let o = a.show_share(t("Save as a file", "احفظها ملفًا"));
                            o.append(&label(t("The file is saved.", "حُفظ الملف."), "group"));
                            crate::panels::set_direction_deep(o.upcast_ref());
                        }
                        Ok(Err(e)) => a.failed(t("The file could not be saved", "تعذّر حفظ الملف"), &e),
                        Err(_) => a.failed(t("The file could not be saved", "تعذّر حفظ الملف"), ""),
                    }
                });
            });
        });
        o.append(&save);
        crate::panels::set_direction_deep(o.upcast_ref());
        save.grab_focus();
    }

    fn ask_file(self: &Rc<Self>) {
        let f = gtk::FileDialog::new();
        f.set_title(t("Open a page's file", "افتح ملف صفحة"));
        let filter = gtk::FileFilter::new();
        filter.add_suffix("toml");
        let l = gio::ListStore::new::<gtk::FileFilter>();
        l.append(&filter);
        f.set_filters(Some(&l));
        self.choose(f, Ask::Open, |a, p| a.open_file(p));
    }

    /// Read it, and show what is in it.
    fn open_file(self: &Rc<Self>, p: PathBuf) {
        let w = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let r = gio::spawn_blocking(move || {
                let a = share::read(&p, &layouts::load().map(|d| d.layouts).unwrap_or_default())?;
                let missing = a.missing(&if a.items.iter().any(|i| i.kind.contains('/')) { noctalia::plugins(false) } else { vec![] }, battery::present());
                Ok::<_, String>((a, missing))
            })
            .await;
            let Some(a) = w.upgrade() else { return };
            match r {
                Ok(Ok((page, missing))) => a.show_arrived(page, missing),
                Ok(Err(e)) => a.failed(t("The file could not be opened", "تعذّر فتح الملف"), &e),
                Err(_) => a.failed(t("The file could not be opened", "تعذّر فتح الملف"), ""),
            }
        });
    }

    fn show_arrived(self: &Rc<Self>, page: share::Arrived, missing: Vec<String>) {
        let o = self.show_share(t("From a file", "من ملف"));
        o.append(&label(&page.title(), "group"));
        // as it will look, small, with invented readings
        let small: Board = glib::Object::new();
        small.set_direction(gtk::TextDirection::Ltr);
        small.set_can_target(false);
        small.imp().items.replace(page.items.clone());
        small.imp().data.replace(feed::demo());
        small.imp().wall.replace(self.board.imp().wall.borrow().clone());
        let f = gtk::AspectFrame::new(0.5, 0.0, 16.0 / 9.0, false);
        f.add_css_class("sight");
        f.set_overflow(gtk::Overflow::Hidden);
        f.set_child(Some(&small));
        f.set_size_request(-1, 186);
        o.append(&f);
        o.append(&label(&page.list(), "count"));
        let i = share::inside(&page.items);
        if !i.texts.is_empty() {
            o.append(&label(t("Texts in it", "نصوص فيها"), "option"));
            for s in i.texts.iter().take(6) {
                let short: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(140).collect();
                o.append(&label(&format!("“{short}”"), "quote"));
            }
        }
        if !missing.is_empty() {
            o.append(&label(t("What is missing", "ما الناقص"), "option"));
            missing.iter().for_each(|m| o.append(&label(m, "note")));
        }
        let add = gtk::Button::with_label(t("Add as a new page", "أضفها صفحة جديدة"));
        add.add_css_class("wide");
        add.add_css_class("suggested-action");
        add.set_margin_top(8);
        add.set_sensitive(!page.items.is_empty());
        o.append(&label(t("Your other pages stay as they are.", "صفحاتك الأخرى تبقى كما هي."), "note"));
        o.append(&add);
        let (w, page) = (Rc::downgrade(self), Rc::new(page));
        add.connect_clicked(move |_| {
            let Some(a) = w.upgrade() else { return };
            let page = page.clone();
            a.settled(move |a| match page.add(&page::shelf(), &share::pictures_dir()) {
                Ok(id) => {
                    a.open_page(&id);
                    a.board.picture(&card_of(&id));
                    a.show_pages();
                }
                Err(e) => a.failed(t("The page could not be added", "تعذّرت إضافة الصفحة"), &e),
            });
        });
        crate::panels::set_direction_deep(o.upcast_ref());
        small.set_direction(gtk::TextDirection::Ltr);
        add.grab_focus();
    }

    // ── the gallery

    fn fill_gallery(self: &Rc<Self>, g: &gtk::Box) {
        // which page this is, and the way to the others
        let to = gtk::Button::new();
        to.add_css_class("wide");
        to.set_tooltip_text(Some(t("Your pages, and the ready-made layouts to change", "صفحاتك، والتخطيطات الجاهزة لتعدّلها")));
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        self.page_btn.set_ellipsize(gtk::pango::EllipsizeMode::End);
        self.page_btn.set_xalign(0.0);
        self.page_btn.set_hexpand(true);
        let more = gtk::Label::new(Some(t("Change", "تغيير")));
        more.add_css_class("count");
        row.append(&self.page_btn);
        row.append(&more);
        row.append(&gtk::Image::from_icon_name("go-next-symbolic"));
        to.set_child(Some(&row));
        to.set_margin_bottom(8);
        let w = Rc::downgrade(self);
        to.connect_clicked(move |_| {
            if let Some(a) = w.upgrade() {
                a.show_pages();
            }
        });
        g.append(&to);
        self.broken.set_margin_bottom(8);
        g.append(&self.broken);
        if self.screen.is_some() {
            self.own.set_active(self.screen.as_ref().is_some_and(|s| self.page.borrow().own.contains_key(&s.id)));
            let w = Rc::downgrade(self);
            self.own.connect_toggled(move |b| {
                if let Some(a) = w.upgrade().filter(|a| !a.quiet.get()) {
                    a.own_page(b.is_active());
                }
            });
            // another screen: the arranging goes on there, with what was done so far
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.set_margin_bottom(6);
            for (n, s) in screens::list().into_iter().enumerate() {
                let b = gtk::ToggleButton::with_label(&t("Screen {}", "الشاشة {}").replace("{}", &(n + 1).to_string()));
                b.add_css_class("choice");
                b.set_tooltip_text(Some(&s.connector));
                let here = self.screen.as_ref().is_some_and(|x| x.id == s.id);
                b.set_active(here);
                let w = Rc::downgrade(self);
                b.connect_clicked(move |b| {
                    b.set_active(here);
                    if let Some(a) = w.upgrade().filter(|_| !here) {
                        a.go_to(s.connector.clone());
                    }
                });
                row.append(&b);
            }
            g.append(&row);
            self.own.set_margin_top(4);
            self.own.set_margin_bottom(4);
            g.append(&self.own);
        }
        // a copy of a preset to start from
        let copy = gtk::MenuButton::new();
        copy.set_label(t("Start from a copy of a layout", "ابدأ من نسخة من تخطيط جاهز"));
        copy.set_direction(gtk::ArrowType::Down);
        copy.add_css_class("copy");
        copy.set_tooltip_text(Some(t("To change a layout itself, open it from the list above", "لتعديل التخطيط نفسه، افتحه من القائمة في الأعلى")));
        let pop = gtk::Popover::new();
        pop.add_css_class("arrange-pop");
        let names = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for l in layouts::load().map(|d| d.layouts).unwrap_or_default().into_iter().filter(|l| !page::is_own(&l.id) && l.id != "clean") {
            let b = gtk::Button::with_label(&l.name);
            b.add_css_class("flat");
            let (w, p) = (Rc::downgrade(self), pop.downgrade());
            b.connect_clicked(move |_| {
                if let Some(p) = p.upgrade() {
                    p.popdown();
                }
                if let Some(a) = w.upgrade() {
                    let copy = crate::others::copy_of(&l);
                    a.board.choose(None);
                    a.board.change(|i| *i = copy);
                }
            });
            names.append(&b);
        }
        let n = label(t("It takes the place of what is on your page now (Ctrl+Z brings it back).", "تحل محل ما على صفحتك الآن (Ctrl+Z يعيده)."), "note");
        n.set_max_width_chars(34);
        names.append(&n);
        pop.set_child(Some(&names));
        copy.set_popover(Some(&pop));
        self.for_own.append(&copy);
        self.clear.add_css_class("wide");
        self.for_own.append(&self.clear);
        g.append(&self.for_own);
        self.for_made.append(&label(t("A ready-made layout: change what you like. Press a widget for its font, colour and the rest. The arrows above move this panel to the other side.", "تخطيط جاهز: غيّر فيه ما تحب. اضغط على أي ودجت لتغيّر خطه ولونه وغيرهما. السهمان في الأعلى ينقلان هذه اللوحة إلى الجهة الأخرى."), "note"));
        self.all_back.add_css_class("wide");
        self.for_made.append(&self.all_back);
        self.for_made.append(&self.gone);
        g.append(&self.for_made);

        let presets = layouts::load().map(|d| d.layouts).unwrap_or_default();
        let demo = Rc::new(feed::demo());
        for group in Group::ALL {
            g.append(&label(group.name(), "group"));
            let grid = gtk::Grid::new();
            grid.set_row_spacing(10);
            grid.set_column_spacing(10);
            grid.set_column_homogeneous(true);
            let ours = DEFS.iter().filter(|d| d.group == group).map(|d| d.item(String::new(), 0.0, 0.0));
            let others = crate::others::gallery(group, &presets);
            for (n, i) in ours.chain(others).enumerate() {
                let tile = self.tile(i.clone(), &demo);
                if i.kind == "andalus:battery" {
                    tile.set_visible(false);
                    let tile = tile.clone();
                    glib::spawn_future_local(async move { tile.set_visible(gio::spawn_blocking(battery::present).await.unwrap_or(false)) });
                }
                grid.attach(&tile, n as i32 % 2, n as i32 / 2, 1, 1);
            }
            g.append(&grid);
        }
    }

    fn tile(self: &Rc<Self>, i: Item, demo: &Rc<feed::Data>) -> gtk::Button {
        let pic: Tile = glib::Object::new();
        pic.add_css_class("ltr");
        pic.set_direction(gtk::TextDirection::Ltr);
        pic.set_size_request(-1, 104);
        pic.imp().item.replace(Some(i.clone()));
        pic.imp().data.replace(Some(demo.clone()));
        let name = name_of(&i);
        let l = gtk::Label::new(Some(name));
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
        b.append(&pic);
        b.append(&l);
        let tile = gtk::Button::new();
        tile.add_css_class("tile");
        tile.set_child(Some(&b));
        tile.set_tooltip_text(Some(name));
        tile.update_property(&[gtk::accessible::Property::Label(name)]);
        // a click puts it on a free place …
        let (w, it) = (Rc::downgrade(self), i.clone());
        tile.connect_clicked(move |_| {
            if let Some(a) = w.upgrade() {
                let avoid = a.panel_box();
                a.board.add(it.clone(), None, avoid);
            }
        });
        // … a drag puts it where it is let go
        let g = gtk::GestureDrag::new();
        g.set_propagation_phase(gtk::PropagationPhase::Capture);
        let start: Rc<Cell<Option<(f64, f64)>>> = Rc::default();
        let (w, st, tl) = (Rc::downgrade(self), start.clone(), tile.downgrade());
        g.connect_drag_update(move |g, dx, dy| {
            let (Some(a), Some(tile), Some((sx, sy))) = (w.upgrade(), tl.upgrade(), g.start_point()) else { return };
            if st.get().is_none() {
                if dx.hypot(dy) < 10.0 {
                    return;
                }
                g.set_state(gtk::EventSequenceState::Claimed);
                a.pulling.set(true);
                let Some(p) = tile.compute_point(&a.board, &graphene::Point::new((sx + dx) as f32, (sy + dy) as f32)) else { return };
                let f = layouts::fit(a.board.width() as f64, a.board.height() as f64);
                a.board.add(i.clone(), Some((p.x() as f64 / f.sx, (p.y() as f64 - f.oy) / f.sy)), None);
                let Some(from) = a.board.chosen() else { return };
                a.board.imp().drag.replace(Some(Drag { from, corner: None, again: false, moved: true }));
                a.told(Said::Dragging(true));
                st.set(Some((dx, dy)));
            }
            if let Some((ox, oy)) = st.get() {
                a.board.drag_to(dx - ox, dy - oy, g.current_event_state().contains(gdk::ModifierType::ALT_MASK));
            }
        });
        let w = Rc::downgrade(self);
        g.connect_drag_end(move |_, _, _| {
            if let Some(a) = w.upgrade().filter(|_| start.take().is_some()) {
                a.board.release(-1.0, -1.0);
                a.pulling.set(false);
                a.told(Said::Chosen);
                a.board.grab_focus();
            }
        });
        tile.add_controller(g);
        tile
    }

    /// The panel's place on the page (design units): new widgets are not put under it.
    fn panel_box(&self) -> Option<[f64; 4]> {
        let r = self.panel.compute_bounds(&self.board)?;
        let f = layouts::fit(self.board.width() as f64, self.board.height() as f64);
        Some([r.x() as f64 / f.sx, (r.y() as f64 - f.oy) / f.sy, r.width() as f64 / f.sx, r.height() as f64 / f.sy])
    }

    // ── a widget's options

    fn fill_tabs(self: &Rc<Self>) {
        let mut first: Option<gtk::ToggleButton> = None;
        for part in Part::ALL {
            let b = gtk::ToggleButton::with_label(part.name());
            if let Some(l) = b.child().and_downcast::<gtk::Label>() {
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            b.set_hexpand(true);
            b.set_tooltip_text(Some(part.name()));
            b.set_group(first.as_ref());
            first.get_or_insert_with(|| b.clone());
            let w = Rc::downgrade(self);
            b.connect_toggled(move |b| {
                let Some(a) = w.upgrade().filter(|a| b.is_active() && !a.quiet.get()) else { return };
                a.part.set(part);
                if let Some(i) = a.board.chosen() {
                    a.fill_options(&i);
                }
            });
            self.tabs.append(&b);
        }
        let w = Rc::downgrade(self);
        self.all_btn.connect_clicked(move |_| {
            let Some(a) = w.upgrade() else { return };
            if let Some(all) = a.board.alike(a.part.get()) {
                a.board.change(|i| *i = all);
            }
        });
        self.all_btn.add_css_class("wide");
    }

    fn fill_acts(self: &Rc<Self>) {
        self.reset.add_css_class("choice");
        self.reset.set_hexpand(true);
        self.acts.append(&self.reset);
        for (icon, tip, f) in [
            ("edit-copy-symbolic", t("Duplicate  (Ctrl+D)", "نسخة أخرى  (Ctrl+D)"), (|b: &Board| b.duplicate()) as fn(&Board)),
            ("go-top-symbolic", t("To the front  (Page Up)", "إلى الأمام  (Page Up)"), |b| b.raise(true)),
            ("go-bottom-symbolic", t("To the back  (Page Down)", "إلى الخلف  (Page Down)"), |b| b.raise(false)),
            ("user-trash-symbolic", t("Remove  (Delete)", "إزالة  (Delete)"), |b| b.remove()),
        ] {
            let b = gtk::Button::from_icon_name(icon);
            b.add_css_class("choice");
            b.set_tooltip_text(Some(tip));
            b.update_property(&[gtk::accessible::Property::Label(tip)]);
            let w = self.board.downgrade();
            b.connect_clicked(move |_| {
                if let Some(b) = w.upgrade() {
                    f(&b);
                }
            });
            self.acts.append(&b);
        }
    }

    fn fill_options(self: &Rc<Self>, i: &Item) {
        let o = &self.options;
        // (the same widget and part: an undone choice shows in its options too, where one was)
        let scroller = o.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>();
        let plugin = crate::others::twin(i).is_some();
        let i = &crate::others::twin(i).unwrap_or_else(|| i.clone());
        let all: Vec<&'static widgets::Opt> = widgets::opts_of(&i.kind).into_iter().flat_map(|d| d.all()).collect();
        let has = |p: Part| p == Part::Content && !i.ours() || i.kind == "andalus:todo" && p == Part::Content || all.iter().any(|o| Part::of(o) == p);
        let part = Some(self.part.get()).filter(|p| has(*p)).or_else(|| Part::ALL.into_iter().find(|p| has(*p))).unwrap_or(Part::Content);
        // (a part this one does not have is looked at again with the next that has it)
        self.quiet.set(true);
        let mut c = self.tabs.first_child();
        for p in Part::ALL {
            let Some(b) = c.and_downcast::<gtk::ToggleButton>() else { break };
            b.set_sensitive(has(p));
            b.set_active(p == part);
            c = b.next_sibling();
        }
        self.quiet.set(false);
        let id = format!("{} {part:?}", i.id);
        let back = if *self.options_for.borrow() == id { scroller.as_ref().map(|s| s.vadjustment().value()) } else { None };
        while let Some(c) = o.first_child() {
            o.remove(&c);
        }
        self.options_for.replace(id);
        self.follow.borrow_mut().clear();
        if part == Part::Content && plugin {
            o.append(&label(t("A plugin of Noctalia draws this one. When you change something of it, the Studio draws it instead.", "ترسم هذا الودجت إضافة لـ Noctalia. حين تغيّر فيه شيئًا يرسمه الاستوديو بدلًا منها."), "note"));
        } else if part == Part::Content && !i.ours() {
            o.append(&label(t("Noctalia draws this one on the desktop; here you see its picture.", "يرسم Noctalia هذا الودجت على سطح المكتب، وتظهر هنا صورته."), "note"));
            if i.kind == "weather" {
                o.append(&label(t("The place is set in Noctalia's settings, under Weather.", "المكان يُضبط في إعدادات Noctalia، في قسم الطقس."), "note"));
            }
        }
        if let Some(d) = widgets::opts_of(&i.kind) {
            // (the looks of "style" are in the list of fonts, where there is one with them)
            let listed = all.iter().any(|o| matches!(o.input, Input::Font(true)));
            let mut here: Vec<_> = all.iter().copied().filter(|o| Part::of(o) == part && !(listed && o.key == "style")).collect();
            if part == Part::Text {
                here.sort_by_key(|o| ["font", "weight", "size", "align", "digits", "lang"].iter().position(|k| *k == o.key).unwrap_or(9));
            }
            for opt in here {
                // (a slider has its name and its value in one line)
                let name = (!matches!(opt.input, Input::Scale(..))).then(|| label(t(opt.en, opt.ar), "option"));
                let c = self.control(i, d, opt);
                let (n, w, key) = (name.clone(), c.clone(), opt.key);
                let usable = move |i: &Item| {
                    let on = look::counts(i, key);
                    w.set_sensitive(on);
                    if let Some(n) = &n {
                        n.set_sensitive(on);
                    }
                };
                usable(i);
                self.follow.borrow_mut().push(Box::new(usable));
                if let Some(n) = name {
                    o.append(&n);
                }
                o.append(&c);
            }
        }
        if i.kind == "andalus:todo" && part == Part::Content {
            self.fill_ticks(i);
            o.append(&self.ticks);
        }
        let everywhere = match part {
            Part::Content => None,
            Part::Text => Some((t("This font for all widgets", "هذا الخط لكل الودجتس"), t("Font, thickness and shadow, on every widget of this page", "الخط والسماكة والظل، على كل ودجت في هذه الصفحة"))),
            Part::Colours => Some((t("These colours for all widgets", "هذه الألوان لكل الودجتس"), t("On every widget of this page", "على كل ودجت في هذه الصفحة"))),
            Part::Background => Some((t("This background for all widgets", "هذه الخلفية لكل الودجتس"), t("On every widget of this page", "على كل ودجت في هذه الصفحة"))),
        };
        match everywhere {
            Some((text, tip)) => {
                self.all_btn.set_label(text);
                self.all_btn.set_tooltip_text(Some(tip));
                self.all_btn.set_margin_top(18);
                self.all_btn.set_sensitive(self.board.alike(part).is_some());
                o.append(&self.all_btn);
            }
            None => {
                let hint = label(t("Arrow keys move it, Shift makes the steps larger. Hold Alt to place it freely.", "الأسهم تحركه، ومع Shift تكون الخطوة أكبر. اضغط Alt لوضعه بحرية بلا محاذاة."), "note");
                hint.set_margin_top(14);
                o.append(&hint);
            }
        }
        self.reset.set_tooltip_text(Some(if self.board.imp().base.borrow().iter().any(|b| b.id == i.id) {
            t("Its font, colour, size and place as the layout was made  (Ctrl+R)", "خطه ولونه وحجمه ومكانه كما صُنع في التخطيط  (Ctrl+R)")
        } else {
            t("Its look and size as in the list; what you wrote in it stays  (Ctrl+R)", "شكله وحجمه كما في القائمة، ويبقى ما كتبته فيه  (Ctrl+R)")
        }));
        self.reset.set_sensitive(self.board.as_made().is_some());
        crate::panels::set_direction_deep(o.upcast_ref());
        if let Some(s) = scroller {
            let v = back.unwrap_or(0.0);
            glib::idle_add_local_once(move || s.vadjustment().set_value(v));
        }
    }

    /// The tasks to tick here too (the desktop takes no keys), and the ticked ones away.
    fn fill_ticks(self: &Rc<Self>, i: &Item) {
        let page = self.id.borrow().clone();
        while let Some(c) = self.ticks.first_child() {
            self.ticks.remove(&c);
        }
        self.ticks_for.replace(i.get("text").into());
        let all = todo::tasks(i.get("text"));
        if all.is_empty() {
            return;
        }
        self.ticks.append(&label(t("Done", "ما أُنجز"), "option"));
        let away = gtk::Button::with_label(t("Take the ticked ones off the list", "احذف المنجزة من القائمة"));
        away.add_css_class("choice");
        away.set_sensitive(all.iter().any(|(k, _)| todo::is_ticked(&page, &i.id, k)));
        for (key, words) in all.iter().take(60) {
            let b = gtk::CheckButton::with_label(words);
            if let Some(l) = b.last_child().and_downcast::<gtk::Label>() {
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            b.set_active(todo::is_ticked(&page, &i.id, key));
            let (page, i, key, all, board, away) = (page.clone(), i.clone(), key.clone(), all.clone(), self.board.downgrade(), away.clone());
            b.connect_toggled(move |_| {
                todo::toggle(&page, &i.id, i.get("text"), &key);
                away.set_sensitive(all.iter().any(|(k, _)| todo::is_ticked(&page, &i.id, k)));
                if let Some(b) = board.upgrade() {
                    b.queue_draw();
                }
            });
            self.ticks.append(&b);
        }
        let w = Rc::downgrade(self);
        let id = i.id.clone();
        away.connect_clicked(move |_| {
            let Some(a) = w.upgrade() else { return };
            let Some(i) = a.board.chosen().filter(|i| i.id == id) else { return };
            a.board.set("text", Some(todo::without_ticked(&a.id.borrow(), &id, i.get("text"))));
            if let Some(i) = a.board.chosen() {
                a.fill_options(&i);
            }
        });
        self.ticks.append(&away);
        crate::panels::set_direction_deep(self.ticks.upcast_ref());
    }

    fn control(self: &Rc<Self>, i: &Item, d: &'static Def, opt: &'static widgets::Opt) -> gtk::Widget {
        let key = opt.key;
        let w = self.board.downgrade();
        let set = move |v: Option<String>| {
            if let Some(b) = w.upgrade() {
                b.set(key, v);
            }
        };
        let told = |(c, say): (gtk::Widget, choices::Say)| {
            say(i);
            self.follow.borrow_mut().push(say);
            c
        };
        match &opt.input {
            Input::Pick(of) => told(choices::picks(of, key, Rc::new(set))),
            Input::Color(of) => told(choices::colours(of, key, Rc::new(set))),
            Input::Scale(from, to, step) => told(choices::scale(opt, (*from, *to, *step), Rc::new(set))),
            Input::Apps => told(choices::apps(key, Rc::new(set))),
            Input::Card(usual) => {
                let w = self.board.downgrade();
                // (each has its own strength)
                told(choices::cards(Rc::new(move |v| {
                    if let Some(b) = w.upgrade() {
                        let same = v.as_deref().is_some_and(look::is_hex) && b.chosen().is_some_and(|i| look::is_hex(i.get("card")));
                        let mut all = vec![(key, v.filter(|v| v != usual))];
                        if !same {
                            all.push(("strength", None));
                        }
                        b.set_all(key, all);
                    }
                })))
            }
            Input::Folder => {
                let o = gtk::Box::new(gtk::Orientation::Vertical, 6);
                let b = gtk::Button::with_label(t("Choose a folder…", "اختر مجلدًا…"));
                b.add_css_class("choice");
                b.set_halign(gtk::Align::Start);
                let now = label("", "note");
                now.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                now.set_wrap(false);
                o.append(&b);
                o.append(&now);
                let w = Rc::downgrade(self);
                b.connect_clicked(move |_| {
                    if let Some(a) = w.upgrade() {
                        a.pick_folder(key);
                    }
                });
                told((o.upcast(), Box::new(move |i: &Item| now.set_text(&std::path::Path::new(i.get(key)).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))))
            }
            Input::Text(_, _, false) => {
                let e = gtk::Entry::new();
                e.set_text(i.get(key));
                e.set_max_length(80);
                e.connect_changed(move |e| set(Some(e.text().to_string())));
                e.upcast()
            }
            Input::Text(_, _, true) => {
                let v = gtk::TextView::new();
                v.set_wrap_mode(gtk::WrapMode::WordChar);
                v.set_size_request(-1, 110);
                v.set_accepts_tab(false);
                v.buffer().set_text(i.get(key));
                v.buffer().connect_changed(move |b| {
                    let (a, z) = b.bounds();
                    set(Some(b.text(&a, &z, false).chars().take(4000).collect()));
                });
                v.upcast()
            }
            Input::Date => {
                let c = gtk::Calendar::new();
                if let Some(d) = widgets::parse_day(i.get(key)).and_then(|d| glib::DateTime::from_local(d.year() as i32, glib::translate::IntoGlib::into_glib(d.month()), d.day() as i32, 0, 0, 0.0).ok()) {
                    c.set_date(Some(&d));
                }
                c.connect_day_selected(move |c| set(c.date().format("%Y-%m-%d").ok().map(|s| s.to_string())));
                c.upcast()
            }
            Input::Font(looks) => self.fonts(i, d, opt, *looks),
            Input::City(_, none) => {
                let mut of: Vec<(&str, &str)> = cities::CITIES.iter().map(|c| (c.0, t(c.2, c.3))).collect();
                of.sort_by_key(|c| c.1);
                if *none {
                    of.insert(0, ("", t("None", "بلا")));
                }
                let names: Vec<&str> = of.iter().map(|c| c.1).collect();
                let list = gtk::StringList::new(&names);
                let d = gtk::DropDown::new(Some(list), Some(gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string")));
                d.set_enable_search(true);
                d.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
                d.set_selected(of.iter().position(|c| c.0 == i.get(key)).unwrap_or(0) as u32);
                d.update_property(&[gtk::accessible::Property::Label(t(opt.en, opt.ar))]);
                d.connect_selected_notify(move |d| set(of.get(d.selected() as usize).map(|c| c.0.to_string())));
                d.upcast()
            }
            Input::Picture => {
                let b = gtk::Button::with_label(t("Choose a picture…", "اختر صورة…"));
                b.add_css_class("choice");
                let w = Rc::downgrade(self);
                b.connect_clicked(move |_| {
                    if let Some(a) = w.upgrade() {
                        a.pick_picture(key);
                    }
                });
                let _ = d;
                b.upcast()
            }
        }
    }

    /// The list of fonts, each written in itself; with `looks`, first those of the option "style".
    fn fonts(self: &Rc<Self>, i: &Item, d: &'static Def, opt: &'static widgets::Opt, looks: bool) -> gtk::Widget {
        let styles: &[(&str, &str, &str)] = match d.all().find(|o| o.key == "style").map(|o| &o.input) {
            Some(Input::Pick(of)) if looks => of,
            _ => &[("", "The widget's own", "خط الودجت")],
        };
        let mut names = crate::fonts::installed(self.board.upcast_ref());
        let now = i.get("font").to_string();
        // (one that is not installed is still what was chosen)
        if !now.is_empty() && !names.contains(&now) {
            names.insert(0, now.clone());
        }
        let shown: Vec<&str> = styles.iter().map(|s| t(s.1, s.2)).chain(names.iter().map(String::as_str)).collect();
        let list = gtk::StringList::new(&shown);
        let dd = gtk::DropDown::new(Some(list), Some(gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string")));
        dd.add_css_class("fonts");
        dd.set_enable_search(true);
        dd.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
        let n = styles.len();
        let at = if now.is_empty() { styles.iter().position(|s| s.0 == i.get("style")).unwrap_or(0) } else { n + names.iter().position(|f| *f == now).unwrap_or(0) };
        dd.set_selected(at as u32);
        dd.update_property(&[gtk::accessible::Property::Label(t(opt.en, opt.ar))]);
        // a row: the name in its font, and how digits (and Arabic letters) look in it
        let faces: Vec<(String, String)> = styles.iter().filter(|_| looks).map(|s| (t(s.1, s.2).to_string(), widgets::face(s.0, false).to_string())).collect();
        let rows = |sample: bool| {
            let f = gtk::SignalListItemFactory::new();
            f.connect_setup(move |_, x| {
                let Some(x) = x.downcast_ref::<gtk::ListItem>() else { return };
                let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                let name = gtk::Label::new(None);
                name.set_xalign(0.0);
                name.set_hexpand(true);
                name.set_ellipsize(gtk::pango::EllipsizeMode::End);
                b.append(&name);
                if sample {
                    let s = gtk::Label::new(None);
                    s.add_css_class("sample");
                    b.append(&s);
                }
                x.set_child(Some(&b));
            });
            let faces = faces.clone();
            f.connect_bind(move |_, x| {
                let Some(x) = x.downcast_ref::<gtk::ListItem>() else { return };
                let (Some(b), Some(s)) = (x.child(), x.item().and_downcast::<gtk::StringObject>()) else { return };
                let text = s.string();
                let look = faces.iter().find(|f| f.0 == text);
                let fd = match look {
                    Some((_, f)) => gtk::pango::FontDescription::from_string(f),
                    None => crate::fonts::Own::of(&text, "").over("Inter Display"),
                };
                let attrs = gtk::pango::AttrList::new();
                attrs.insert(gtk::pango::AttrFontDesc::new(&fd));
                attrs.insert(gtk::pango::AttrInt::new_fallback(true));
                if let Some(l) = b.first_child().and_downcast::<gtk::Label>() {
                    l.set_text(&text);
                    l.set_attributes(Some(&attrs));
                }
                if let Some(l) = b.last_child().filter(|_| sample).and_downcast::<gtk::Label>() {
                    let ar = look.is_none() && crate::fonts::arabic(&b.pango_context(), &text);
                    l.set_text(if ar { "أبجد 12:30" } else { "12:30" });
                    l.set_attributes(Some(&attrs));
                }
            });
            f
        };
        dd.set_factory(Some(&rows(false)));
        dd.set_list_factory(Some(&rows(true)));
        let w = self.board.downgrade();
        dd.connect_selected_notify(move |dd| {
            let Some(b) = w.upgrade() else { return };
            let k = dd.selected() as usize;
            match k.checked_sub(n) {
                Some(k) => b.set_all("font", vec![("font", names.get(k).cloned())]),
                // (the first is the default: nothing to keep)
                None if looks => b.set_all("font", vec![("font", None), ("style", (k > 0).then(|| styles[k].0.to_string()))]),
                None => b.set_all("font", vec![("font", None)]),
            }
        });
        dd.upcast()
    }

    /// The file chooser is a window of its own: the arranging screen, which lies above all
    /// windows, makes room for it and comes back.
    fn choose(self: &Rc<Self>, f: gtk::FileDialog, ask: Ask, then: impl FnOnce(&Rc<Self>, PathBuf) + 'static) {
        self.win.set_visible(false);
        let a = self.clone();
        let back = move |r: Result<gio::File, glib::Error>| {
            if a.left.get() {
                return;
            }
            a.win.present();
            if let Some(p) = r.ok().and_then(|f| f.path()) {
                then(&a, p);
            }
        };
        let (no_win, no_end) = (None::<&gtk::Window>, None::<&gio::Cancellable>);
        match ask {
            Ask::Save => f.save(no_win, no_end, back),
            Ask::Open => f.open(no_win, no_end, back),
            Ask::Folder => f.select_folder(no_win, no_end, back),
        }
    }

    fn pick_folder(self: &Rc<Self>, key: &'static str) {
        let f = gtk::FileDialog::new();
        f.set_title(t("Choose a folder with pictures", "اختر مجلدًا فيه صور"));
        if let Some(d) = glib::user_special_dir(glib::UserDirectory::Pictures) {
            f.set_initial_folder(Some(&gio::File::for_path(d)));
        }
        self.choose(f, Ask::Folder, move |a, p| a.board.set(key, Some(p.display().to_string())));
    }

    fn pick_picture(self: &Rc<Self>, key: &'static str) {
        let f = gtk::FileDialog::new();
        f.set_title(t("Choose a picture", "اختر صورة"));
        let filter = gtk::FileFilter::new();
        filter.add_mime_type("image/*");
        let l = gio::ListStore::new::<gtk::FileFilter>();
        l.append(&filter);
        f.set_filters(Some(&l));
        if let Some(d) = glib::user_special_dir(glib::UserDirectory::Pictures) {
            f.set_initial_folder(Some(&gio::File::for_path(d)));
        }
        self.choose(f, Ask::Open, move |a, p| a.board.set(key, Some(p.display().to_string())));
    }

    // ── keeping and leaving

    /// This screen gets a page of its own (a copy to start with), or goes back to the shared one.
    fn own_page(&self, own: bool) {
        let Some(s) = &self.screen else { return };
        self.store();
        let mut p = self.page.borrow_mut();
        if own {
            let copy = p.of(s).clone();
            p.own.insert(s.id.clone(), copy);
        } else {
            p.own.remove(&s.id);
        }
        let items = p.of(s).clone();
        drop(p);
        self.put_items(items);
    }

    /// The arranged widgets into the page.
    fn store(&self) {
        let items = self.board.items();
        let mut p = self.page.borrow_mut();
        match self.screen.as_ref().filter(|s| p.own.contains_key(&s.id)) {
            Some(s) => {
                p.own.insert(s.id.clone(), items);
            }
            None => p.all = items,
        }
    }

    fn go_to(self: &Rc<Self>, connector: String) {
        let Some(app) = self.win.application() else { return };
        self.store();
        let state = (self.id.borrow().clone(), self.page.borrow().clone(), self.saved.borrow().clone());
        self.close();
        let a = Arrange::new(&app, Some(connector), self.layer, Some(state));
        a.win.present();
        OPEN.with(|o| o.borrow_mut().replace(a));
    }

    /// The page into its file, and its card's picture; false when that failed.
    fn keep(&self) -> bool {
        self.store();
        let p = self.page.borrow().clone();
        let id = self.id.borrow().clone();
        let kept = match layouts::preset(&id).filter(|_| edits::can(&id)) {
            Some(l) => edits::save(&l, &p).map(|e| e.is_empty()),
            None => page::shelf().save(&id, &p).map(|_| self.board.items().is_empty()),
        };
        let plain = match kept {
            Ok(p) => p,
            Err(e) => {
                self.failed(t("The page could not be kept", "تعذّر حفظ الصفحة"), &e);
                return false;
            }
        };
        // (an unchanged layout has its own picture)
        let card = card_of(&id);
        if plain {
            let _ = std::fs::remove_file(card);
        } else {
            self.board.picture(&card);
        }
        self.saved.replace(p);
        true
    }

    fn done(self: &Rc<Self>) {
        if !self.keep() {
            return;
        }
        let p = self.page.borrow();
        // shown on all screens; on this one alone when the screens differ, or it has its own page
        let l = screens::list();
        let scope = match &self.screen {
            Some(s) if p.own.contains_key(&s.id) || screens::load().layout.differs(&l) => Scope::One(s.id.clone()),
            _ => Scope::All,
        };
        crate::settings::touch("layout");
        if self.layer {
            layouts::apply_async(self.id.borrow().clone(), scope);
        }
        drop(p);
        self.close();
    }

    /// Close; with changes that are not kept, ask first.
    fn leave(self: &Rc<Self>) {
        self.store();
        if *self.page.borrow() == *self.saved.borrow() {
            self.close();
        } else {
            self.ask(
                t("Leave without keeping your changes?", "هل تخرج بلا حفظ تغييراتك؟"),
                vec![
                    (t("Discard", "تجاهلها"), "destructive-action", Box::new(|a| a.close())),
                    (t("Go on arranging", "متابعة الترتيب"), "", Box::new(|_| {})),
                ],
            );
        }
    }

    /// Plasma's Edit Mode instead of this screen.
    fn over_to_plasma(self: &Rc<Self>) {
        let go = |a: &Rc<Arrange>| {
            a.close();
            crate::editmode::to_plasma();
        };
        self.store();
        if *self.page.borrow() == *self.saved.borrow() {
            return go(self);
        }
        self.ask(
            t("Go to Plasma without keeping your changes?", "هل تنتقل إلى بلازما بلا حفظ تغييراتك؟"),
            vec![(t("Discard and go", "تجاهلها وانتقل"), "destructive-action", Box::new(go)), (t("Go on arranging", "متابعة الترتيب"), "", Box::new(|_| {}))],
        );
    }

    fn close(self: &Rc<Self>) {
        if self.left.replace(true) {
            return;
        }
        desk::hold(false);
        OPEN.with(|o| {
            if o.borrow().as_ref().is_some_and(|x| Rc::ptr_eq(x, self)) {
                o.borrow_mut().take();
            }
        });
        // (not from within its own signal)
        let win = self.win.clone();
        glib::idle_add_local_once(move || win.destroy());
    }

    fn key(self: &Rc<Self>, key: gdk::Key, mods: gdk::ModifierType) -> glib::Propagation {
        use gdk::Key;
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        let focus = gtk::prelude::GtkWindowExt::focus(&self.win);
        let typing = focus.as_ref().is_some_and(|f| f.is::<gtk::Text>() || f.is::<gtk::TextView>());
        let on_board = focus.is_none() || focus.as_ref().is_some_and(|f| f == self.board.upcast_ref::<gtk::Widget>());
        let b = &self.board;
        let step = if shift { 40.0 } else { 4.0 };
        match key {
            Key::Return | Key::KP_Enter if ctrl => self.done(),
            Key::Escape if self.foot.visible_child_name().as_deref() == Some("ask") => self.foot.set_visible_child_name("done"),
            Key::Escape if b.chosen().is_some() => {
                b.choose(None);
                b.grab_focus();
            }
            Key::Escape if self.view() != "gallery" => self.go_back(),
            Key::Escape => self.leave(),
            // (a text field undoes its own letters)
            _ if typing => return glib::Propagation::Proceed,
            Key::z | Key::Z if ctrl => b.undo(!shift),
            Key::y if ctrl => b.undo(false),
            Key::r | Key::R if ctrl => b.reset(),
            Key::d if ctrl => b.duplicate(),
            Key::Delete | Key::BackSpace | Key::KP_Delete => b.remove(),
            Key::Page_Up if b.chosen().is_some() && on_board => b.raise(true),
            Key::Page_Down if b.chosen().is_some() && on_board => b.raise(false),
            Key::Left if on_board => b.nudge(-step, 0.0),
            Key::Right if on_board => b.nudge(step, 0.0),
            Key::Up if on_board => b.nudge(0.0, -step),
            Key::Down if on_board => b.nudge(0.0, step),
            Key::Tab | Key::ISO_Left_Tab if on_board && ctrl => b.next(shift || key == Key::ISO_Left_Tab),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }
}

/// "7 widgets"
fn widget_count(n: usize) -> String {
    if i18n::is_arabic() {
        return match n {
            1 => "ودجت واحد".into(),
            2 => "ودجتان".into(),
            3..=10 => format!("{n} ودجتس"),
            _ => format!("{n} ودجت"),
        };
    }
    if n == 1 { "1 widget".into() } else { format!("{n} widgets") }
}

fn two_lines(name: &str, below: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 1);
    b.set_valign(gtk::Align::Center);
    for (text, class) in [(name, "name"), (below, "count")] {
        let l = gtk::Label::new(Some(text));
        l.add_css_class(class);
        l.set_xalign(0.0);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        b.append(&l);
    }
    b
}

/// A page in the list: its picture, name and what is on it.
fn page_row(name: &str, below: &str, picture: Option<&std::path::Path>) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    // (over a box of a fixed size: a picture alone asks for as much as it has)
    let small = gtk::Overlay::new();
    small.add_css_class("small");
    small.set_size_request(84, 47);
    small.set_valign(gtk::Align::Center);
    small.set_overflow(gtk::Overflow::Hidden);
    small.set_child(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
    // (read small: the file is as large as a screen)
    if let Some(p) = picture.and_then(|p| gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(p, 168, 94, true).ok()) {
        small.add_overlay(&gtk::Picture::for_paintable(&gdk::Texture::for_pixbuf(&p)));
    }
    row.append(&small);
    row.append(&two_lines(name, below));
    let b = gtk::Button::new();
    b.add_css_class("page");
    b.set_child(Some(&row));
    b.update_property(&[gtk::accessible::Property::Label(&format!("{name}, {below}"))]);
    b
}

/// `render-arrange <W>x<H> <out.png> [chosen widget's id]`: the arranging screen in a plain
/// window, for checking its look (in a headless compositor; ANDALUS_ARRANGE_WALL = a wallpaper).
pub fn render(w: i32, h: i32, out: PathBuf, chosen: Option<String>) -> Result<(), String> {
    std::env::set_var("ANDALUS_VISUAL_DEMO", "1");
    let app = gtk::Application::builder().application_id("org.andalus.Desktop.RenderArrange").flags(gio::ApplicationFlags::NON_UNIQUE).build();
    crate::ember::watch(&app);
    let result = Rc::new(RefCell::new(Err("not rendered".to_string())));
    let r2 = result.clone();
    app.connect_activate(move |app| {
        // (ANDALUS_ARRANGE_PAGE: another page or layout than the one in use)
        let state = std::env::var("ANDALUS_ARRANGE_PAGE").ok().map(|id| {
            let p = load_page(&id).unwrap_or_default();
            (id, p.clone(), p)
        });
        let a = Arrange::new(app, None, false, state);
        // (ANDALUS_ARRANGE_PART=text|colours|background: that part of the options)
        let part = std::env::var("ANDALUS_ARRANGE_PART").unwrap_or_default();
        a.part.set(Part::ALL.into_iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(&part)).unwrap_or(Part::Content));
        a.win.set_decorated(false);
        a.win.set_default_size(w, h);
        a.win.present();
        match chosen.as_deref() {
            // (not a widget's id: the panel's "Your pages", a page to save, a file to open)
            Some("@pages") => a.show_pages(),
            Some("@save") => a.show_export(),
            Some("@clear") => a.ask_clear(),
            Some("@reset") => a.ask_all_back(),
            Some(f) if f.starts_with("@open:") => a.open_file(PathBuf::from(&f[6..])),
            _ => a.board.choose(chosen.clone()),
        }
        // (ANDALUS_ARRANGE_OWN: with the panel for a colour of one's own open)
        let own: Rc<RefCell<Option<gtk::MenuButton>>> = Rc::default();
        if std::env::var_os("ANDALUS_ARRANGE_OWN").is_some() {
            let (o, own) = (a.options.clone(), own.clone());
            glib::timeout_add_local_once(Duration::from_millis(600), move || {
                fn first(w: &gtk::Widget) -> Option<gtk::MenuButton> {
                    let mut c = w.first_child();
                    while let Some(x) = c {
                        if let Some(m) = x.downcast_ref::<gtk::MenuButton>().cloned().or_else(|| first(&x)) {
                            return Some(m);
                        }
                        c = x.next_sibling();
                    }
                    None
                }
                if let Some(m) = first(o.upcast_ref()) {
                    m.popup();
                    own.replace(Some(m));
                }
            });
        }
        let (app, out, r3) = (app.clone(), out.clone(), r2.clone());
        glib::timeout_add_local_once(Duration::from_millis(1800), move || {
            // (what opens over the panel is a surface of its own: its picture alone)
            let own = std::env::var_os("ANDALUS_ARRANGE_OWN").and_then(|_| own.borrow().as_ref().and_then(|m| m.popover()?.child()));
            *r3.borrow_mut() = app::capture(own.as_ref().unwrap_or(a.win.upcast_ref()), &out);
            a.close();
            app.quit();
        });
    });
    app.run_with_args(&[std::env::args().next().unwrap_or_default()]);
    let r = result.borrow().clone();
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(kind: &str, cx: f64, cy: f64, w: f64, h: f64) -> Item {
        Item { id: format!("{kind}{cx}"), kind: kind.into(), cx, cy, w, h, settings: toml::Table::new() }
    }

    #[test]
    fn edges_meet_lines() {
        assert_eq!(snap([100.0, 150.0, 200.0], &[205.0, 146.0], 9.0), Some((-4.0, 146.0)));
        assert_eq!(snap([100.0, 150.0, 200.0], &[300.0], 9.0), None);
        let (x, y) = lines(&[at("a", 500.0, 500.0, 100.0, 50.0)], "none");
        assert!(x.contains(&450.0) && x.contains(&1280.0) && y.contains(&525.0));
        assert_eq!(lines(&[at("a", 500.0, 500.0, 100.0, 50.0)], "a500").0.len(), 3);
    }

    #[test]
    fn a_corner_moves_and_the_other_stays() {
        let i = at("andalus:note", 500.0, 400.0, 400.0, 200.0);
        let r = resized(&i, (1.0, 1.0), (100.0, 50.0));
        assert_eq!((r.w, r.h, r.cx - r.w / 2.0, r.cy - r.h / 2.0), (500.0, 250.0, 300.0, 300.0));
        let r = resized(&i, (-1.0, -1.0), (-100.0, 0.0));
        assert_eq!((r.w, r.cx + r.w / 2.0), (500.0, 700.0));
        // never smaller than it can be read, and one with a shape keeps it
        let r = resized(&i, (1.0, 1.0), (-1000.0, -1000.0));
        assert_eq!((r.w, r.h), widgets::def("andalus:note").unwrap().min);
        let g = at("andalus:gauge", 500.0, 400.0, 180.0, 200.0);
        for by in [(90.0, 0.0), (0.0, 77.0), (-900.0, -900.0), (9000.0, 9000.0)] {
            let r = resized(&g, (1.0, 1.0), by);
            assert!((r.w / r.h - 0.9).abs() < 1e-9 && r.w >= 90.0 && r.h <= 1440.0, "{by:?}");
        }
    }

    /// Presses every button and moves every slider of every widget's options, on a display of its own:
    /// `dbus-run-session kwin_wayland --virtual …`, then `cargo test -- --ignored every_choice`.
    #[test]
    #[ignore = "needs a display that is not one's own desktop"]
    fn every_choice_works_and_can_be_undone() {
        std::env::set_var("ANDALUS_VISUAL_DEMO", "1");
        gtk::init().unwrap();
        let app = gtk::Application::builder().application_id("org.andalus.Desktop.TestArrange").flags(gio::ApplicationFlags::NON_UNIQUE).build();
        app.register(None::<&gio::Cancellable>).unwrap();
        let pump = || (0..200).take_while(|_| glib::MainContext::default().iteration(false)).count();
        fn below(w: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
            let mut c = w.first_child();
            while let Some(x) = c {
                // (what a menu holds is looked at when it is open)
                if !x.is::<gtk::Popover>() {
                    out.push(x.clone());
                    below(&x, out);
                }
                c = x.next_sibling();
            }
        }
        let all = |w: &gtk::Widget| {
            let mut v = vec![];
            below(w, &mut v);
            v
        };
        let mut kinds: Vec<String> = widgets::DEFS.iter().map(|d| format!("andalus:{}", d.id)).collect();
        kinds.extend(crate::others::PLUGINS.iter().map(|o| o.id.to_string()));
        let mut pressed = 0;
        for kind in &kinds {
            let size = widgets::def(kind).map_or((620.0, 300.0), |d| d.size);
            let i = Item { id: "w1".into(), ..at(kind, 1700.0, 720.0, size.0, size.1) };
            let other = widgets::def("andalus:note").unwrap().item("w2".into(), 1500.0, 300.0);
            let page = Page { all: vec![i.clone(), other], ..Page::default() };
            let a = Arrange::new(&app, None, false, Some(("mine-77".into(), page.clone(), page)));
            a.win.set_default_size(1366, 768);
            a.win.present();
            a.board.choose(Some("w1".into()));
            pump();
            let start = a.board.items();
            let mut changes = 0;
            for part in Part::ALL {
                a.part.set(part);
                a.fill_options(&a.board.chosen().unwrap());
                pump();
                let tall = |a: &Arrange| a.options.measure(gtk::Orientation::Vertical, 300);
                let was = tall(&a);
                for w in all(a.options.upcast_ref()) {
                    if !w.is_sensitive() || w.root().is_none() {
                        continue;
                    }
                    let before = a.board.items();
                    let what = format!("{kind} {part:?} {:?}", w.tooltip_text());
                    let inside = w.ancestor(gtk::MenuButton::static_type()).is_some() || w.ancestor(gtk::DropDown::static_type()).is_some();
                    if let Some(b) = w.downcast_ref::<gtk::ToggleButton>().filter(|_| !inside) {
                        b.emit_clicked();
                        assert!(b.is_active(), "{what}: pressed and not on");
                    } else if let Some(s) = w.downcast_ref::<gtk::Scale>() {
                        s.set_value(if s.value() > 40.0 { 20.0 } else { 60.0 });
                        assert_ne!(a.board.items(), before, "{what}: a slider that does nothing");
                    } else if let Some(m) = w.downcast_ref::<gtk::MenuButton>() {
                        m.popup();
                        pump();
                        let p = m.popover().unwrap();
                        let e = all(p.upcast_ref()).into_iter().find_map(|w| w.downcast::<gtk::Entry>().ok()).unwrap_or_else(|| panic!("{what}: nothing to write a colour in"));
                        e.set_text("#336699");
                        assert!(a.board.chosen().unwrap().settings.values().any(|v| v.as_str() == Some("#336699")), "{what}");
                        // half a number changes nothing
                        let now = a.board.items();
                        e.set_text("#3366");
                        assert!(e.has_css_class("error") && a.board.items() == now, "{what}");
                        let s = all(p.upcast_ref()).into_iter().find_map(|w| w.downcast::<gtk::Scale>().ok()).unwrap();
                        s.set_value(10.0);
                        assert_ne!(a.board.items(), now, "{what}: the mixer's slider");
                        m.popdown();
                    } else {
                        continue;
                    }
                    pump();
                    pressed += 1;
                    changes += usize::from(a.board.items() != before);
                    assert_eq!(tall(&a), was, "{what}: the options moved");
                    let n = a.board.chosen().unwrap();
                    assert!(n.w > 0.0 && n.cx - n.w / 2.0 >= -1.0 && n.cx + n.w / 2.0 <= 2561.0 && n.cy - n.h / 2.0 >= -1.0 && n.cy + n.h / 2.0 <= 1441.0, "{what}: off the screen {n:?}");
                }
                // the same for all: one step
                if part != Part::Content && a.all_btn.is_sensitive() {
                    let was = a.board.items();
                    a.all_btn.emit_clicked();
                    assert!(a.board.items() != was && !a.all_btn.is_sensitive(), "{kind} {part:?}");
                    a.board.undo(true);
                    assert_eq!(a.board.items(), was);
                }
            }
            assert!(changes > 0, "{kind} has nothing to change");
            let end = a.board.items();
            for _ in 0..500 {
                a.board.undo(true);
            }
            assert_eq!(a.board.items(), start, "{kind}: undone");
            // (after it lies the "same for all" that was taken back)
            let again = (0..500).any(|_| {
                a.board.undo(false);
                a.board.items() == end
            });
            assert!(again, "{kind}: done again");
            a.board.reset();
            pump();
            let n = a.board.chosen().unwrap();
            assert!(!n.settings.contains_key("card") && !n.settings.contains_key("color"), "{kind}: reset {n:?}");
            a.close();
            pump();
        }
        eprintln!("{pressed} controls of {} widgets", kinds.len());
    }

    #[test]
    fn new_ones_do_not_cover_others() {
        let mut l: Vec<Item> = vec![];
        for n in 0..6 {
            let (cx, cy) = free_place(&l, 400.0, 300.0, Some([0.0, 0.0, 420.0, 1440.0]));
            assert!(cx - 200.0 >= 420.0);
            for o in &l {
                assert!((o.cx - cx).abs() >= 400.0 || (o.cy - cy).abs() >= 300.0, "{n}");
            }
            l.push(at(&format!("n{n}"), cx, cy, 400.0, 300.0));
        }
        assert_eq!(free_place(&[], 100.0, 100.0, None), (1280.0, 720.0));
        // a full page: still on the screen
        let (cx, cy) = free_place(&[at("x", 1280.0, 720.0, 2560.0, 1440.0)], 400.0, 300.0, None);
        assert!((0.0..=2560.0).contains(&cx) && (0.0..=1440.0).contains(&cy));
    }
}
