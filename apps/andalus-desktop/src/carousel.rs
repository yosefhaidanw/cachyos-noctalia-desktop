//! The slanted-card carousel (and grid) widget, drawn with GSK on the GPU.
//! Cards are parallelograms: only the outline is slanted, the picture inside is not. Straight
//! mode (the Taskbars tab) draws upright, rounded 16:9 cards instead: a whole miniature screen
//! each, so a taskbar on any edge is seen where it really is.
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, prelude::*};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;

#[derive(Clone, Debug)]
pub struct Item {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub thumb: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Slices,
    Grid,
}

// Geometry at 1440 px of height; scaled with the widget height.
const FOCUS_W: f64 = 960.0;
const STRIP_W: f64 = 150.0;
const CARD_H: f64 = 540.0;
const SKEW: f64 = 80.0;
const GAP: f64 = 12.0;
const GRID_W: f64 = 380.0;
const GRID_H: f64 = 214.0;
const GRID_SKEW: f64 = 36.0;
const GRID_GAP: f64 = 22.0;
const TEX_CACHE: usize = 64;

pub struct State {
    pub items: Vec<Item>,
    pub focus: usize,
    pub pos: f64,          // animated focus position (fractional index)
    pub scroll: f64,       // grid: animated vertical offset
    pub view: View,
    pub accent: gdk::RGBA,
    pub hover: Option<usize>,
    /// upright cards (no slant)
    pub straight: bool,
    textures: HashMap<PathBuf, gdk::Texture>,
    pending: std::collections::HashSet<PathBuf>,
    failed: std::collections::HashSet<PathBuf>,
    req_tx: Option<mpsc::Sender<PathBuf>>,
    res_rx: Option<mpsc::Receiver<(PathBuf, Option<gdk::Texture>)>>,
    last_frame: i64,
    wheel_acc: f64,
}

impl Default for State {
    fn default() -> Self {
        State {
            items: vec![],
            focus: 0,
            pos: 0.0,
            scroll: 0.0,
            view: View::Slices,
            accent: gdk::RGBA::new(0.64, 0.6, 0.7, 1.0),
            hover: None,
            straight: false,
            textures: HashMap::new(),
            pending: Default::default(),
            failed: Default::default(),
            req_tx: None,
            res_rx: None,
            last_frame: 0,
            wheel_acc: 0.0,
        }
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Carousel {
        pub st: RefCell<State>,
        pub animating: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Carousel {
        const NAME: &'static str = "AndalusCarousel";
        type Type = super::Carousel;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Carousel {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_hexpand(true);
            obj.set_vexpand(true);
            obj.set_focusable(true);
            obj.set_overflow(gtk::Overflow::Hidden); // grid rows must not run under the caption
            obj.start_loader();
        }
    }

    impl WidgetImpl for Carousel {
        fn measure(&self, o: gtk::Orientation, _for: i32) -> (i32, i32, i32, i32) {
            match o {
                gtk::Orientation::Horizontal => (200, 1200, -1, -1),
                _ => (300, 700, -1, -1),
            }
        }
        fn snapshot(&self, snap: &gtk::Snapshot) {
            self.obj().draw(snap);
        }
    }
}

glib::wrapper! {
    pub struct Carousel(ObjectSubclass<imp::Carousel>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Carousel {
    fn default() -> Self {
        glib::Object::new()
    }
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> gdk::RGBA {
    gdk::RGBA::new(r, g, b, a)
}

/// A card's outline: the parallelogram, or (no slant) a rounded rectangle.
fn outline(x: f64, yb: f64, w: f64, h: f64, k: f64) -> gsk::Path {
    if k != 0.0 {
        return para(x, yb, w, h, k);
    }
    let r = (h * 0.035).clamp(4.0, 18.0) as f32;
    let rect = graphene::Rect::new(x as f32, (yb - h) as f32, w as f32, h as f32);
    let pb = gsk::PathBuilder::new();
    pb.add_rounded_rect(&gsk::RoundedRect::from_rect(rect, r));
    pb.to_path()
}

fn para(x: f64, yb: f64, w: f64, h: f64, k: f64) -> gsk::Path {
    let pb = gsk::PathBuilder::new();
    pb.move_to(x as f32, yb as f32);
    pb.line_to((x + w) as f32, yb as f32);
    pb.line_to((x + w + k) as f32, (yb - h) as f32);
    pb.line_to((x + k) as f32, (yb - h) as f32);
    pb.close();
    pb.to_path()
}

/// A drawn card: bottom-left x, bottom y, width (without slant), height, slant.
#[derive(Clone, Copy)]
struct Card {
    i: usize,
    x: f64,
    yb: f64,
    w: f64,
    h: f64,
    k: f64,
    t: f64, // 0 = focused, 1 = far
}

impl Card {
    fn contains(&self, px: f64, py: f64) -> bool {
        if py > self.yb || py < self.yb - self.h {
            return false;
        }
        let f = (self.yb - py) / self.h;
        px >= self.x + self.k * f && px <= self.x + self.w + self.k * f
    }
}

impl Carousel {
    pub fn state(&self) -> std::cell::RefMut<'_, State> {
        self.imp().st.borrow_mut()
    }

    fn start_loader(&self) {
        let (req_tx, req_rx) = mpsc::channel::<PathBuf>();
        let (res_tx, res_rx) = mpsc::channel::<(PathBuf, Option<gdk::Texture>)>();
        std::thread::spawn(move || {
            while let Ok(p) = req_rx.recv() {
                let tex = gdk::Texture::from_filename(&p).ok();
                if res_tx.send((p, tex)).is_err() {
                    break;
                }
            }
        });
        let mut st = self.state();
        st.req_tx = Some(req_tx);
        st.res_rx = Some(res_rx);
    }

    pub fn set_items(&self, items: Vec<Item>, focus: usize) {
        {
            let mut st = self.state();
            st.items = items;
            st.focus = focus.min(st.items.len().saturating_sub(1));
            st.pos = st.focus as f64;
            st.hover = None;
        }
        self.queue_draw();
    }

    pub fn update_items(&self, items: Vec<Item>) {
        let mut st = self.state();
        st.items = items;
        st.focus = st.focus.min(st.items.len().saturating_sub(1));
        drop(st);
        self.queue_draw();
    }

    pub fn focused(&self) -> Option<Item> {
        let st = self.imp().st.borrow();
        st.items.get(st.focus).cloned()
    }

    /// Shape of the focused card (x, bottom y, width, height, slant) in this widget's coordinates.
    pub fn focused_shape(&self) -> Option<[f64; 5]> {
        let st = self.imp().st.borrow();
        let f = st.focus;
        self.cards(&st).into_iter().find(|c| c.i == f).map(|c| [c.x, c.yb, c.w, c.h, c.k])
    }

    /// The thumbnail texture already on the GPU, if loaded.
    pub fn cached_texture(&self, p: &PathBuf) -> Option<gdk::Texture> {
        self.imp().st.borrow().textures.get(p).cloned()
    }

    pub fn focus_index(&self) -> usize {
        self.imp().st.borrow().focus
    }

    pub fn set_view(&self, v: View) {
        self.state().view = v;
        self.queue_draw();
    }

    /// Upright, rounded cards (true) or slanted ones.
    pub fn set_straight(&self, on: bool) {
        self.state().straight = on;
        self.queue_draw();
    }

    pub fn view(&self) -> View {
        self.imp().st.borrow().view
    }

    pub fn set_accent(&self, c: gdk::RGBA) {
        self.state().accent = c;
    }

    /// Free GPU memory while the overlay is hidden.
    pub fn drop_textures(&self) {
        let mut st = self.state();
        st.textures.clear();
        st.pending.clear();
        st.failed.clear();
    }

    fn grid_cols(&self) -> usize {
        let s = self.scale();
        (((self.width() as f64 - 120.0 * s) / ((GRID_W + GRID_GAP) * s)).floor() as usize).max(1)
    }

    pub fn move_by(&self, d: i64) {
        {
            let mut st = self.state();
            if st.items.is_empty() {
                return;
            }
            let n = st.items.len() as i64;
            st.focus = (st.focus as i64 + d).clamp(0, n - 1) as usize;
        }
        self.animate();
    }

    pub fn move_rows(&self, d: i64) {
        let step = if self.view() == View::Grid { self.grid_cols() as i64 } else { 1 };
        self.move_by(d * step);
    }

    pub fn set_focus(&self, i: usize) {
        self.state().focus = i;
        self.animate();
    }

    pub fn wheel(&self, dy: f64) {
        let step = {
            let mut st = self.state();
            st.wheel_acc += dy;
            let s = st.wheel_acc.trunc();
            st.wheel_acc -= s;
            s as i64
        };
        if step != 0 {
            self.move_by(step);
        }
    }

    fn scale(&self) -> f64 {
        (self.height() as f64 / 1000.0).clamp(0.5, 1.4)
    }

    /// Starts the frame clock until `pos`/`scroll` reach their targets.
    pub fn animate(&self) {
        if self.imp().animating.replace(true) {
            return;
        }
        self.state().last_frame = 0;
        self.add_tick_callback(|w, clock| {
            let now = clock.frame_time();
            let done = {
                let mut st = w.state();
                let dt = if st.last_frame == 0 { 1.0 / 120.0 } else { ((now - st.last_frame) as f64 / 1e6).min(0.05) };
                st.last_frame = now;
                let a = 1.0 - (-dt * 11.0).exp(); // ~350 ms ease-out
                let target = st.focus as f64;
                st.pos += (target - st.pos) * a;
                let done_pos = (target - st.pos).abs() < 0.002;
                if done_pos {
                    st.pos = target;
                }
                let starget = w.grid_target_scroll(&st);
                st.scroll += (starget - st.scroll) * a;
                let done_scroll = (starget - st.scroll).abs() < 0.5;
                if done_scroll {
                    st.scroll = starget;
                }
                done_pos && done_scroll
            };
            w.queue_draw();
            if done {
                w.imp().animating.set(false);
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    fn grid_target_scroll(&self, st: &State) -> f64 {
        if st.view != View::Grid {
            return st.scroll;
        }
        let s = self.scale();
        let cols = self.grid_cols();
        let row = (st.focus / cols) as f64;
        let rows = st.items.len().div_ceil(cols) as f64;
        let rh = (GRID_H + GRID_GAP) * s;
        let h = self.height() as f64;
        let max = (rows * rh - h + 60.0 * s).max(0.0);
        // keep the focused row in the middle third
        (row * rh - h / 2.0 + rh / 2.0).clamp(0.0, max)
    }

    fn cards(&self, st: &State) -> Vec<Card> {
        let (wd, ht) = (self.width() as f64, self.height() as f64);
        let s = self.scale();
        let n = st.items.len();
        let mut out = Vec::new();
        if n == 0 {
            return out;
        }
        match st.view {
            View::Slices => {
                let k = if st.straight { 0.0 } else { SKEW * s };
                let gap = if st.straight { GAP * 1.6 * s } else { GAP * s };
                let (fw, sw, h) = (FOCUS_W * s, STRIP_W * s, CARD_H * s);
                let width_of = |i: usize| {
                    let d = (i as f64 - st.pos).abs();
                    sw + (fw - sw) * (1.0 - d).clamp(0.0, 1.0)
                };
                // x of card i relative to card 0, computed lazily around the focus
                let lo = st.pos.floor().max(0.0) as usize;
                let hi = (lo + 1).min(n - 1);
                let frac = st.pos - lo as f64;
                // centre of card lo and hi in local coords where card lo starts at 0
                let w_lo = width_of(lo);
                let c_lo = w_lo / 2.0 + k / 2.0;
                let c_hi = w_lo + gap + width_of(hi) / 2.0 + k / 2.0;
                let c = c_lo + (c_hi - c_lo) * frac;
                let x_lo = wd / 2.0 - c;
                let yb = ht / 2.0 + h / 2.0;
                // walk right
                let mut x = x_lo;
                let mut i = lo;
                while i < n && x < wd + 10.0 {
                    let w = width_of(i);
                    out.push(Card { i, x, yb, w, h, k, t: (i as f64 - st.pos).abs().min(4.0) / 4.0 });
                    x += w + gap;
                    i += 1;
                }
                // walk left
                let mut x = x_lo;
                let mut i = lo;
                while i > 0 && x > -k - 10.0 {
                    i -= 1;
                    let w = width_of(i);
                    x -= w + gap;
                    out.push(Card { i, x, yb, w, h, k, t: (i as f64 - st.pos).abs().min(4.0) / 4.0 });
                }
            }
            View::Grid => {
                let cols = self.grid_cols();
                let k = if st.straight { 0.0 } else { GRID_SKEW * s };
                let (cw, ch, gap) = (GRID_W * s, GRID_H * s, GRID_GAP * s);
                let total = cols as f64 * (cw + gap) - gap + k;
                let x0 = (wd - total) / 2.0;
                let y0 = 30.0 * s - st.scroll;
                for i in 0..n {
                    let (r, c) = ((i / cols) as f64, (i % cols) as f64);
                    let yb = y0 + r * (ch + gap) + ch;
                    if yb < -10.0 || yb - ch > ht + 10.0 {
                        continue;
                    }
                    let t = if i == st.focus { 0.0 } else { 0.55 };
                    out.push(Card { i, x: x0 + c * (cw + gap), yb, w: cw, h: ch, k, t });
                }
            }
        }
        out
    }

    pub fn hit(&self, px: f64, py: f64) -> Option<usize> {
        let st = self.imp().st.borrow();
        self.cards(&st).into_iter().find(|c| c.contains(px, py)).map(|c| c.i)
    }

    pub fn set_hover(&self, i: Option<usize>) {
        let changed = {
            let mut st = self.state();
            let ch = st.hover != i;
            st.hover = i;
            ch
        };
        if changed {
            self.queue_draw();
        }
    }

    fn texture(&self, st: &mut State, p: &PathBuf) -> Option<gdk::Texture> {
        if let Some(t) = st.textures.get(p) {
            return Some(t.clone());
        }
        if !st.pending.contains(p) && !st.failed.contains(p) {
            if let Some(tx) = &st.req_tx {
                if tx.send(p.clone()).is_ok() {
                    st.pending.insert(p.clone());
                }
            }
        }
        None
    }

    fn pump_textures(&self, st: &mut State) -> bool {
        let mut got = false;
        if let Some(rx) = &st.res_rx {
            let mut recv = vec![];
            while let Ok(r) = rx.try_recv() {
                recv.push(r);
            }
            for (p, t) in recv {
                st.pending.remove(&p);
                match t {
                    Some(t) => {
                        st.textures.insert(p, t);
                        got = true;
                    }
                    None => {
                        st.failed.insert(p);
                    }
                }
            }
        }
        got
    }

    fn draw(&self, snap: &gtk::Snapshot) {
        let mut st = self.imp().st.borrow_mut();
        if self.pump_textures(&mut st) {
            // keep the cache bounded: evict textures of cards far from the focus
            if st.textures.len() > TEX_CACHE {
                let focus = st.focus as i64;
                let keep: std::collections::HashSet<PathBuf> = st
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| (*i as i64 - focus).abs() <= 24)
                    .filter_map(|(_, it)| it.thumb.clone())
                    .collect();
                st.textures.retain(|p, _| keep.contains(p));
            }
        }
        let cards = self.cards(&st);
        let accent = st.accent;
        let hover = st.hover;
        let mut waiting = false;
        // draw far cards first so the focused one sits on top
        let mut order = cards.clone();
        order.sort_by(|a, b| b.t.partial_cmp(&a.t).unwrap());
        for c in order {
            let item = st.items[c.i].clone();
            let path = outline(c.x, c.yb, c.w, c.h, c.k);
            let focused = c.t < 0.01;
            // soft shadow under the focused card
            if focused {
                snap.push_blur(26.0);
                snap.append_fill(&outline(c.x, c.yb + 14.0, c.w, c.h, c.k), gsk::FillRule::Winding, &rgba(0.0, 0.0, 0.0, 0.55));
                snap.pop();
            }
            snap.push_fill(&path, gsk::FillRule::Winding);
            let bx = c.x;
            let by = c.yb - c.h;
            let bw = c.w + c.k;
            let tex = item.thumb.as_ref().and_then(|p| self.texture(&mut st, p));
            match tex {
                Some(t) => {
                    let (tw, th) = (t.width() as f64, t.height() as f64);
                    let sc = (bw / tw).max(c.h / th);
                    let (dw, dh) = (tw * sc, th * sc);
                    let rect = graphene::Rect::new(
                        (bx + (bw - dw) / 2.0) as f32,
                        (by + (c.h - dh) / 2.0) as f32,
                        dw as f32,
                        dh as f32,
                    );
                    snap.append_scaled_texture(&t, gsk::ScalingFilter::Trilinear, &rect);
                }
                None => {
                    waiting |= item.thumb.as_ref().is_some_and(|p| !st.failed.contains(p));
                    snap.append_color(
                        &rgba(0.16, 0.15, 0.19, 1.0),
                        &graphene::Rect::new(bx as f32, by as f32, bw as f32, c.h as f32),
                    );
                }
            }
            // depth: dim cards away from the focus
            let dim = if hover == Some(c.i) && !focused { c.t * 0.25 } else { 0.12 + c.t * 0.45 };
            if !focused {
                snap.append_color(
                    &rgba(0.02, 0.02, 0.04, dim as f32),
                    &graphene::Rect::new(bx as f32, by as f32, bw as f32, c.h as f32),
                );
            }
            snap.pop();
            if focused {
                snap.append_stroke(&path, &gsk::Stroke::new(3.0), &accent);
            } else {
                snap.append_stroke(&path, &gsk::Stroke::new(1.0), &rgba(1.0, 1.0, 1.0, 0.10));
            }
        }
        drop(st);
        if waiting {
            // poll the loader until the visible textures arrive
            let w = self.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(30), move || w.queue_draw());
        }
    }
}
