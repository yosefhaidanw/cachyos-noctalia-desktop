//! The keyboard: a drawing of it that shows what is chosen, and under it the languages, the keys,
//! the shortcuts and the light. What KDE keeps itself works at once, as a run of its own with an
//! Undo; the settings that install something wait for the review like every tweak.
use super::home::{heading, room, short};
use super::tweaks::Shortcuts;
use crate::court::{Areas, Plan, Track, GAP};
use crate::engine::{self, Ctx};
use crate::glyph::Glyph;
use crate::i18n::{is_arabic, tr, trf};
use crate::pic::{desk, Pic};
use crate::shelf::{self, Head};
use crate::studio::Studio;
use crate::theme::{self, rem, rgba, Width};
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::hardware::Facts;
use andalus_core::keyboard::{self as kb, Family, Keyboard, Known, Layout, Share, SWITCH};
use andalus_core::keylight::{self, Light, Rgb};
use gtk::{gdk, glib, graphene, gsk, pango};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// The page's parts: what one opens it at, their name, and words the search knows them by.
pub const PLACES: &[(&str, &str, &str)] = &[
    ("languages", "kb.t_lang", "language layout arabic english switch per app window لغة عربي انجليزي تخطيط تبديل"),
    ("add", "kb.add", "add language layout new install إضافة لغة تخطيط جديد"),
    ("keys", "kb.easy", "caps lock ctrl esc swap alt win compose remap أزرار تبديل كابس"),
    ("repeat", "kb.repeat", "repeat speed delay hold تكرار سرعة تأخير"),
    ("shortcuts", "tk.keys", "shortcuts windows hotkeys اختصارات ويندوز"),
    ("light", "kb.t_light", "backlight light colour color brightness rgb إضاءة لون سطوع"),
];

const TABS: [(&str, &str); 4] = [("languages", "kb.t_lang"), ("keys", "kb.t_keys"), ("shortcuts", "kb.t_short"), ("light", "kb.t_light")];

fn tab_of(at: &str) -> &str {
    match at {
        "repeat" => "keys",
        "add" => "languages",
        "languages" | "keys" | "light" => at,
        // the group itself, and its other settings
        _ => "shortcuts",
    }
}

// ------------------------------------------------------------------------------- the drawing

/// (evdev code, width in quarters of a key, what is printed on it), row by row. 0: a gap.
const ROWS: [&[(u16, u8, &str)]; 6] = [
    &[(1, 4, "Esc"), (0, 4, ""), (59, 4, "F1"), (60, 4, "F2"), (61, 4, "F3"), (62, 4, "F4"), (0, 2, ""), (63, 4, "F5"), (64, 4, "F6"), (65, 4, "F7"), (66, 4, "F8"), (0, 2, ""), (67, 4, "F9"), (68, 4, "F10"), (87, 4, "F11"), (88, 4, "F12")],
    &[(41, 4, ""), (2, 4, ""), (3, 4, ""), (4, 4, ""), (5, 4, ""), (6, 4, ""), (7, 4, ""), (8, 4, ""), (9, 4, ""), (10, 4, ""), (11, 4, ""), (12, 4, ""), (13, 4, ""), (14, 8, "⌫")],
    &[(15, 6, "Tab"), (16, 4, ""), (17, 4, ""), (18, 4, ""), (19, 4, ""), (20, 4, ""), (21, 4, ""), (22, 4, ""), (23, 4, ""), (24, 4, ""), (25, 4, ""), (26, 4, ""), (27, 4, ""), (43, 6, "")],
    &[(CAPS, 7, "Caps"), (30, 4, ""), (31, 4, ""), (32, 4, ""), (33, 4, ""), (34, 4, ""), (35, 4, ""), (36, 4, ""), (37, 4, ""), (38, 4, ""), (39, 4, ""), (40, 4, ""), (28, 9, "Enter")],
    &[(LSHIFT, 9, "Shift"), (44, 4, ""), (45, 4, ""), (46, 4, ""), (47, 4, ""), (48, 4, ""), (49, 4, ""), (50, 4, ""), (51, 4, ""), (52, 4, ""), (53, 4, ""), (RSHIFT, 11, "Shift")],
    &[(LCTRL, 6, "Ctrl"), (LWIN, 5, "Win"), (LALT, 5, "Alt"), (SPACE, 24, ""), (RALT, 5, "Alt"), (RWIN, 5, "Win"), (MENU, 4, "☰"), (RCTRL, 6, "Ctrl")],
];
const CAPS: u16 = 58;
const LSHIFT: u16 = 42;
const RSHIFT: u16 = 54;
const LCTRL: u16 = 29;
const RCTRL: u16 = 97;
const LALT: u16 = 56;
const RALT: u16 = 100;
const LWIN: u16 = 125;
const RWIN: u16 = 126;
const MENU: u16 = 127;
const SPACE: u16 = 57;

/// What the changed keys are now.
fn renamed(k: &Keyboard, code: u16) -> Option<&'static str> {
    let caps = k.chosen(Family::Caps);
    let win = k.chosen(Family::AltWin);
    match code {
        CAPS if k.options.iter().any(|o| o == "grp:caps_toggle") => Some("A/ع"),
        CAPS => match caps {
            "ctrl:nocaps" | "ctrl:swapcaps" => Some("Ctrl"),
            "caps:escape" => Some("Esc"),
            "caps:backspace" => Some("⌫"),
            "caps:none" => Some("–"),
            _ => None,
        },
        LCTRL if caps == "ctrl:swapcaps" => Some("Caps"),
        LALT if win == "altwin:swap_alt_win" || win == "altwin:swap_lalt_lwin" => Some("Win"),
        LWIN if win == "altwin:swap_alt_win" || win == "altwin:swap_lalt_lwin" => Some("Alt"),
        RALT if k.chosen(Family::Compose) == "compose:ralt" => Some("´e"),
        RALT if win == "altwin:swap_alt_win" => Some("Win"),
        RWIN if win == "altwin:swap_alt_win" => Some("Alt"),
        MENU if k.chosen(Family::Compose) == "compose:menu" => Some("´e"),
        RCTRL if k.chosen(Family::Compose) == "compose:rctrl" => Some("´e"),
        _ => None,
    }
}

/// The keys that switch the language.
fn switchers(k: &Keyboard) -> Vec<u16> {
    let mut v = vec![];
    for (o, keys) in [("grp:alt_shift_toggle", &[LALT, LSHIFT][..]), ("grp:win_space_toggle", &[LWIN, SPACE]), ("grp:ctrl_shift_toggle", &[LCTRL, LSHIFT]), ("grp:rctrl_toggle", &[RCTRL]), ("grp:caps_toggle", &[CAPS])] {
        if k.switches(o) {
            v.extend(keys);
        }
    }
    v
}

/// What the drawing shows.
#[derive(Default)]
struct Board {
    /// code, x and width in quarters, row, words on it, the second language's letter, lit
    keys: Vec<(u16, f64, f64, usize, String, String, bool)>,
    /// the light behind the keys: its colour and how bright (0 to 1)
    glow: Option<(gdk::RGBA, f32)>,
}

fn letter(d: &gdk::Display, code: u16, group: i32) -> String {
    d.map_keycode(u32::from(code) + 8)
        .and_then(|v| v.into_iter().find(|(k, _)| k.group() == group && k.level() == 0).map(|x| x.1))
        .and_then(|k| k.to_unicode())
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

impl Board {
    fn set(&mut self, d: &gdk::Display, k: &Keyboard, tab: &str) {
        let lit = if tab == "languages" && andalus_core::tweaks::plasma6() { switchers(k) } else { vec![] };
        self.keys.clear();
        for (y, row) in ROWS.iter().enumerate() {
            let mut x = 0.0;
            for &(code, w, printed) in *row {
                if code != 0 {
                    let new = renamed(k, code);
                    let text = new.map(String::from).unwrap_or_else(|| if printed.is_empty() { letter(d, code, 0) } else { printed.into() });
                    let second = if printed.is_empty() && k.layouts.len() > 1 { letter(d, code, 1) } else { String::new() };
                    let second = if second == text { String::new() } else { second };
                    self.keys.push((code, x, f64::from(w), y, text, second, lit.contains(&code) || (tab == "keys" && new.is_some())));
                }
                x += f64::from(w);
            }
        }
    }

    /// In a room of this size, in the middle of it.
    fn paint(&self, sn: &gtk::Snapshot, of: &gtk::Widget, w: f64, h: f64) {
        const Q: f64 = 6.0;
        const ROW: f64 = 23.0;
        const TOP: f64 = 16.0;
        const EDGE: f64 = 7.0;
        let k = desk();
        let (bw, bh) = (60.0 * Q + 2.0 * EDGE, TOP + 5.0 * ROW + 2.0 * EDGE);
        let by = ((w - 16.0) / bw).min((h - 12.0) / bh).max(0.05);
        let rect = |x: f64, y: f64, w: f64, h: f64, r: f64, c: &gdk::RGBA| {
            let p = gsk::PathBuilder::new();
            p.add_rounded_rect(&gsk::RoundedRect::from_rect(graphene::Rect::new(x as f32, y as f32, w as f32, h as f32), r as f32));
            sn.append_fill(&p.to_path(), gsk::FillRule::Winding, c);
        };
        let text = |x: f64, y: f64, t: &str, size: f64, most: f64, c: &gdk::RGBA| {
            let l = of.create_pango_layout(Some(t));
            let mut f = pango::FontDescription::new();
            f.set_family("IBM Plex Sans, IBM Plex Sans Arabic");
            f.set_weight(pango::Weight::Semibold);
            f.set_absolute_size(size * f64::from(pango::SCALE));
            l.set_font_description(Some(&f));
            let (tw, th) = l.pixel_size();
            let less = (most / f64::from(tw.max(1))).min(1.0);
            sn.save();
            sn.translate(&graphene::Point::new((x - f64::from(tw) * less / 2.0) as f32, (y - f64::from(th) * less / 2.0) as f32));
            sn.scale(less as f32, less as f32);
            sn.append_layout(&l, c);
            sn.restore();
        };
        sn.save();
        sn.translate(&graphene::Point::new(((w - bw * by) / 2.0) as f32, ((h - bh * by) / 2.0) as f32));
        sn.scale(by as f32, by as f32);
        // the case; the light shows between the keys
        rect(0.0, 3.0, bw, bh, 9.0, &rgba("rgba(20,30,34,.28)"));
        rect(0.0, 0.0, bw, bh, 9.0, &rgba("#2a2f33"));
        if let Some((c, part)) = &self.glow {
            rect(3.0, 3.0, bw - 6.0, bh - 6.0, 7.0, &c.with_alpha(part * 0.9));
        }
        let ink = rgba(k.key_ink);
        for (_, x, kw, row, t, second, lit) in &self.keys {
            let (y, h) = if *row == 0 { (EDGE, TOP - 3.0) } else { (EDGE + TOP + (*row as f64 - 1.0) * ROW, ROW - 3.0) };
            let (x, w) = (EDGE + x * Q + 1.2, kw * Q - 2.4);
            let (top, side, c) = if *lit { (rgba(k.lit), rgba(k.lit_side), rgba(k.lit_ink)) } else { (rgba(k.key), rgba(k.key_side), ink) };
            rect(x, y + 1.6, w, h - 1.0, 3.6, &side);
            rect(x, y, w, h - 1.0, 3.6, &top);
            let mid = y + (h - 1.0) / 2.0;
            let word = t.chars().count() > 1;
            if second.is_empty() {
                text(x + w / 2.0, mid, t, if *row == 0 { 7.0 } else if word { 8.5 } else { 10.0 }, w - 3.0, &c);
            } else {
                text(x + w * 0.33, mid - 2.5, t, 9.0, w * 0.5, &c);
                text(x + w * 0.7, mid + 3.0, second, 9.0, w * 0.5, &rgba(if *lit { k.lit_ink } else { "#17707c" }));
            }
        }
        sn.restore();
    }
}

// ------------------------------------------------------------------------------- the page

/// What is read before the page can be shown.
struct Found {
    keyboard: Keyboard,
    lights: Vec<Light>,
    facts: Facts,
    /// KDE colours the keys, and whether it can
    kde: (bool, bool),
    known: Vec<Known>,
}

fn look(lang: &str) -> Found {
    let root = andalus_core::live::root();
    let facts = andalus_core::hardware::read(&root);
    Found { keyboard: Keyboard::read(), lights: facts.lights.clone(), facts, kde: (keylight::kde_owns(), keylight::kde_can()), known: kb::known(lang) }
}

/// Something to do off the UI thread; what is asked for while one is under way comes after it, and
/// only the newest of its kind.
#[derive(Clone)]
enum Do {
    Keys(Keyboard),
    Colour(Rgb),
    Kde,
    Undo(String),
}

impl Do {
    fn same_kind(&self, o: &Do) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(o)
    }
}

/// Makes a control show the state again.
type Again = Box<dyn Fn(&Page)>;

struct Page {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    head: Rc<Head>,
    /// the heading of Devices
    over: Weak<Head>,
    tabs: Vec<&'static str>,
    open: Cell<usize>,
    body: gtk::Box,
    pic: Pic,
    board: Rc<RefCell<Board>>,
    /// what the page shows, and what KDE has (they differ while a change is under way)
    want: RefCell<Keyboard>,
    has: RefCell<Keyboard>,
    lights: RefCell<Vec<Light>>,
    kde: Cell<(bool, bool)>,
    facts: Facts,
    known: Rc<Vec<Known>>,
    plasma: bool,
    again: RefCell<Vec<Again>>,
    /// the page moves a control, not the person
    quiet: Cell<bool>,
    busy: Cell<bool>,
    next: RefCell<Vec<Do>>,
    bright: Cell<Option<f64>>,
    bright_busy: Cell<bool>,
    shortcuts: RefCell<Option<Shortcuts>>,
}

/// A change of a slider is carried out when it has been still for this long.
const STILL: Duration = Duration::from_millis(500);

impl Page {
    /// Show the state in every control and in the drawing.
    fn sync(&self) {
        self.quiet.set(true);
        for f in self.again.borrow().iter() {
            f(self);
        }
        self.quiet.set(false);
        if let Some(s) = self.shortcuts.borrow().as_ref() {
            s.sync();
        }
        if let Some(st) = self.st.upgrade() {
            st.show_waiting();
        }
        self.draw();
    }

    fn draw(&self) {
        let k = self.want.borrow();
        let tab = self.tabs[self.open.get()];
        {
            let mut b = self.board.borrow_mut();
            b.set(&WidgetExt::display(&self.pic), &k, tab);
            let l = self.lights.borrow();
            b.glow = l.iter().find(|l| l.brightness > 0).map(|l| {
                let c = l.colour.unwrap_or([255, 244, 214]);
                (gdk::RGBA::new(f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0, 1.0), l.brightness as f32 / l.max as f32)
            });
        }
        let names: Vec<String> = k.layouts.iter().map(|l| self.name(l)).collect();
        self.pic.update_property(&[gtk::accessible::Property::Label(&trf("kb.board", &[&names.join(if is_arabic() { "، " } else { ", " })]))]);
        self.pic.queue_draw();
    }

    /// The letters on the drawing come from KWin's keymap, which arrives a moment after a change.
    fn draw_soon(self: &Rc<Self>) {
        for ms in [350, 1200] {
            let w = Rc::downgrade(self);
            glib::timeout_add_local_once(Duration::from_millis(ms), move || {
                if let Some(p) = w.upgrade() {
                    p.draw();
                }
            });
        }
    }

    fn name(&self, l: &Layout) -> String {
        self.known.iter().find(|k| k.code == l.code && k.variant == l.variant).map_or_else(|| if l.variant.is_empty() { l.code.clone() } else { format!("{} ({})", l.code, l.variant) }, |k| k.name.clone())
    }

    /// Change something in KDE's settings.
    fn change(self: &Rc<Self>, f: impl FnOnce(&mut Keyboard)) {
        if self.quiet.get() {
            return;
        }
        let new = {
            let mut k = self.want.borrow_mut();
            f(&mut k);
            k.clone()
        };
        self.ask(Do::Keys(new));
        // (not from inside the control's own signal)
        let w = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(p) = w.upgrade() {
                p.sync();
            }
        });
    }

    fn ask(self: &Rc<Self>, d: Do) {
        let Some(st) = self.st.upgrade() else { return };
        // (a run of the engine is one at a time)
        if st.running.get() {
            st.toast(tr("toast.busy"));
            let p = self.clone();
            st.spawn(async move {
                p.read_again(true).await;
                p.sync();
            });
            return;
        }
        {
            let mut n = self.next.borrow_mut();
            n.retain(|x| !x.same_kind(&d));
            n.push(d);
        }
        if self.busy.replace(true) {
            return;
        }
        let p = self.clone();
        st.spawn(async move {
            while let Some(d) = p.take_next() {
                p.carry_out(d).await;
            }
            p.busy.set(false);
        });
    }

    fn take_next(&self) -> Option<Do> {
        let mut n = self.next.borrow_mut();
        (!n.is_empty()).then(|| n.remove(0))
    }

    /// What KDE and the kernel have now.
    async fn read_again(&self, keys: bool) {
        let (k, l, o) = engine::bg(|| (Keyboard::read(), keylight::find(&andalus_core::live::root()), keylight::kde_owns())).await;
        self.has.replace(k.clone());
        if keys {
            self.want.replace(k);
        }
        self.lights.replace(l);
        self.kde.set((o, self.kde.get().1));
    }

    async fn carry_out(self: &Rc<Self>, d: Do) {
        let undo = matches!(d, Do::Undo(_));
        let was = self.has.borrow().clone();
        let d2 = d.clone();
        let r: Result<Option<String>, String> = engine::bg(move || match d2 {
            Do::Keys(k) => {
                let steps = k.steps(&was);
                if steps.is_empty() { Ok(None) } else { kb::change(&steps).map(Some) }
            }
            Do::Colour(c) => keylight::choose(c).map(Some),
            Do::Kde => keylight::give_to_kde().map(Some),
            Do::Undo(run) => kb::undo(&run).map(|done| done.then_some(run)),
        })
        .await;
        let ok = r.is_ok();
        match (&d, &r) {
            (Do::Keys(k), Ok(_)) => {
                self.has.replace(k.clone());
                // (after a failure before it, the controls may show less than this)
                if !self.next.borrow().iter().any(|d| matches!(d, Do::Keys(_))) {
                    self.want.replace(k.clone());
                }
            }
            // read again: what came back, or what is there after a failure
            _ => self.read_again(undo || !ok).await,
        }
        self.sync();
        self.draw_soon();
        let Some(st) = self.st.upgrade() else { return };
        match r {
            Ok(Some(_)) if undo => st.toast(tr("kb.undone")),
            Ok(None) if undo => st.toast(tr("kb.undo_none")),
            Ok(None) => {}
            Ok(Some(run)) => {
                let w = Rc::downgrade(self);
                st.toast_with(tr("kb.saved"), tr("kb.undo"), move |_| {
                    // (the page may be gone: History has it, too)
                    match w.upgrade() {
                        Some(p) => p.ask(Do::Undo(run.clone())),
                        None => {
                            let run = run.clone();
                            glib::spawn_future_local(engine::bg(move || drop(kb::undo(&run))));
                        }
                    }
                });
            }
            Err(e) => st.toast(&trf("kb.failed", &[&ltr(&e)])),
        }
    }

    fn set_brightness(self: &Rc<Self>, part: f64) {
        for l in self.lights.borrow_mut().iter_mut() {
            l.brightness = (part * f64::from(l.max)).round() as u32;
        }
        self.draw();
        self.bright.set(Some(part));
        let Some(st) = self.st.upgrade() else { return };
        if self.bright_busy.replace(true) {
            return;
        }
        let p = self.clone();
        st.clone().spawn(async move {
            while let Some(v) = p.bright.take() {
                if let Err(e) = engine::bg(move || keylight::set_brightness(v)).await {
                    st.toast(&trf("kb.failed", &[&ltr(&e)]));
                }
            }
            p.bright_busy.set(false);
        });
    }

    fn remember(&self, f: impl Fn(&Page) + 'static) {
        self.again.borrow_mut().push(Box::new(f));
    }
}

/// Three rooms under the drawing: beside each other where there is room.
fn three(w: Width) -> &'static Plan {
    use Track::{Auto, Fr};
    const P: Plan = Plan { cols: &[Fr(1.0), Fr(1.0)], rows: &[Auto, Auto], map: &[&["a", "b"], &["a", "c"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Fr(1.0), Fr(1.0)], rows: &[Auto], map: &[&["a", "b", "c"]] };
    match w {
        Width::Small => &P,
        _ => &W,
    }
}

fn two(_: Width) -> &'static Plan {
    use Track::{Auto, Fr};
    const P: Plan = Plan { cols: &[Fr(1.0), Fr(1.0)], rows: &[Auto], map: &[&["a", "b"]] };
    &P
}

pub(super) fn rooms(a: &gtk::Box, b: &gtk::Box, c: Option<&gtk::Box>) -> gtk::Widget {
    let g = Areas::new(GAP, if c.is_some() { three } else { two });
    for (n, w) in [("a", Some(a)), ("b", Some(b)), ("c", c)] {
        if let Some(w) = w {
            // (as high as each other: Tab goes through them in their order)
            g.put(n, w);
        }
    }
    g.upcast()
}

/// A row: words, and a control at its end.
pub(super) fn row(name: &str, what: &str, end: &impl IsA<gtk::Widget>) -> (gtk::Box, gtk::Label) {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    r.add_css_class("opt");
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.set_hexpand(true);
    v.set_valign(gtk::Align::Center);
    v.append(&label(name, &["opt-name"]));
    let d = label(what, &["opt-what"]);
    d.set_visible(!what.is_empty());
    v.append(&d);
    r.append(&v);
    end.set_valign(gtk::Align::Center);
    end.upcast_ref::<gtk::Widget>().update_property(&[gtk::accessible::Property::Label(name), gtk::accessible::Property::Description(what)]);
    r.append(end);
    (r, d)
}

pub(super) fn switch() -> gtk::Switch {
    let s = gtk::Switch::new();
    s.add_css_class("sw");
    s
}

/// A quiet button inside a room.
pub(super) fn link(text: &str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.add_css_class("flat");
    b.add_css_class("more-link");
    b.set_halign(gtk::Align::Start);
    b
}

pub(super) fn says(title: &str, text: &str) -> gtk::Box {
    let r = room();
    r.append(&heading(title));
    r.append(&label(text, &["know-d"]));
    r
}

// ---------------------------------------------------------------- languages

fn languages(p: &Rc<Page>) -> gtk::Widget {
    let list = room();
    list.append(&heading(tr("kb.t_lang")));
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.append(&rows);
    let add = gtk::Button::with_label(tr("kb.add"));
    add.add_css_class("ledge");
    add.add_css_class("room-end");
    let w = Rc::downgrade(p);
    add.connect_clicked(move |_| {
        if let Some(p) = w.upgrade() {
            add_dialog(&p);
        }
    });
    list.append(&add);
    let full = label(tr("kb.full"), &["opt-what"]);
    list.append(&full);
    let shown: RefCell<Option<Vec<Layout>>> = RefCell::new(None);
    let w = Rc::downgrade(p);
    p.remember(move |page| {
        let l = page.want.borrow().layouts.clone();
        add.set_sensitive(l.len() < kb::MOST);
        full.set_opacity(if l.len() < kb::MOST { 0.0 } else { 1.0 });
        if shown.borrow().as_ref() == Some(&l) {
            return;
        }
        let Some(p) = w.upgrade() else { return };
        // (always as many rows as there can be: nothing under them moves)
        widgets::clear(&rows);
        for i in 0..kb::MOST.max(l.len()) {
            rows.append(&language(&p, &l, i));
        }
        shown.replace(Some(l));
    });

    let sw = room();
    sw.append(&heading(tr("kb.switch")));
    for (o, name) in SWITCH.iter().zip(["kb.sw_alt_shift", "kb.sw_win_space", "kb.sw_ctrl_shift", "kb.sw_rctrl", "kb.sw_caps"]) {
        let s = switch();
        let (r, what) = row(&ltr_if_latin(tr(name)), "", &s);
        sw.append(&r);
        let w = Rc::downgrade(p);
        s.connect_active_notify(move |s| {
            if let Some(p) = w.upgrade() {
                p.change(|k| k.set_switch(o, s.is_active()));
            }
        });
        p.remember(move |page| {
            let k = page.want.borrow();
            let kde = k.by_shortcut(o);
            s.set_active(k.switches(o));
            s.set_sensitive(!kde);
            what.set_label(if kde { tr("kb.sw_kde") } else { "" });
            what.set_visible(kde);
        });
    }
    if glib::find_program_in_path("systemsettings").is_some() {
        let b = link(tr("kb.sw_change"));
        let st = p.st.clone();
        b.connect_clicked(move |_| {
            if let Some(st) = st.upgrade() {
                widgets::launch_with(&st, "systemsettings", &["kcm_keys"]);
            }
        });
        sw.append(&b);
    }

    let sh = room();
    sh.append(&heading(tr("kb.share")));
    let mut group: Option<gtk::CheckButton> = None;
    let mut all = vec![(Share::All, "kb.share_all", "kb.share_all_d"), (Share::App, "kb.share_app", "kb.share_app_d"), (Share::Window, "kb.share_win", "kb.share_win_d")];
    if p.has.borrow().share == Share::Desktop {
        all.push((Share::Desktop, "kb.share_desk", "kb.share_desk_d"));
    }
    for (s, name, what) in all {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.append(&label(tr(name), &["opt-name"]));
        v.append(&label(tr(what), &["opt-what"]));
        let c = gtk::CheckButton::builder().child(&v).build();
        c.add_css_class("opt");
        c.add_css_class("kb-one");
        c.set_group(group.as_ref());
        group.get_or_insert_with(|| c.clone());
        c.update_property(&[gtk::accessible::Property::Label(tr(name)), gtk::accessible::Property::Description(tr(what))]);
        let w = Rc::downgrade(p);
        c.connect_toggled(move |c| {
            if let (true, Some(p)) = (c.is_active(), w.upgrade()) {
                p.change(|k| k.share = s);
            }
        });
        sh.append(&c);
        p.remember(move |page| c.set_active(page.want.borrow().share == s));
    }
    rooms(&list, &sw, Some(&sh))
}

/// The `i`th place of the list: a language, or room for one.
fn language(p: &Rc<Page>, all: &[Layout], i: usize) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    r.add_css_class("opt");
    r.add_css_class("kb-lang");
    let tag = gtk::Label::new(all.get(i).map(Layout::short).as_deref());
    tag.add_css_class("kb-tag");
    tag.set_valign(gtk::Align::Center);
    tag.set_ellipsize(pango::EllipsizeMode::End);
    tag.set_max_width_chars(4);
    r.append(&tag);
    let Some(l) = all.get(i) else {
        tag.add_css_class("free");
        let f = short(tr("kb.free"), "opt-what");
        f.set_hexpand(true);
        r.append(&f);
        return r;
    };
    let name = p.name(l);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.set_hexpand(true);
    v.set_valign(gtk::Align::Center);
    v.append(&short(&name, "opt-name"));
    if i == 0 {
        v.append(&short(tr("kb.first"), "opt-what"));
    }
    r.append(&v);
    let small = |sign: &str, text: String, on: bool| {
        let b = gtk::Button::builder().child(&Glyph::new(sign, 18)).tooltip_text(&text).sensitive(on).valign(gtk::Align::Center).build();
        b.add_css_class("flat");
        b.add_css_class("kb-small");
        b.update_property(&[gtk::accessible::Property::Label(&text)]);
        b
    };
    let up = small("up", trf("kb.up", &[&name]), i > 0);
    if i == 0 {
        up.set_opacity(0.0);
    }
    let w = Rc::downgrade(p);
    up.connect_clicked(move |_| {
        if let Some(p) = w.upgrade() {
            p.change(|k| {
                let _ = k.earlier(i);
            });
        }
    });
    r.append(&up);
    let out = small("win-close", trf("kb.remove", &[&name]), all.len() > 1);
    let w = Rc::downgrade(p);
    out.connect_clicked(move |_| {
        if let Some(p) = w.upgrade() {
            p.change(|k| {
                let _ = k.remove(i);
            });
        }
    });
    r.append(&out);
    r
}

/// At most so many answers to a search.
const MOST_SHOWN: usize = 60;

fn add_dialog(p: &Rc<Page>) {
    let Some(st) = p.st.upgrade() else { return };
    let d = adw::Dialog::builder().title(tr("kb.add")).content_width(rem(28.0)).content_height(rem(32.0)).build();
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("find-box");
    let e = gtk::SearchEntry::builder().placeholder_text(tr("kb.add_find")).build();
    e.add_css_class("find-entry");
    e.update_property(&[gtk::accessible::Property::Label(tr("kb.add"))]);
    b.append(&e);
    let list = gtk::ListBox::new();
    list.add_css_class("find-list");
    list.set_selection_mode(gtk::SelectionMode::Browse);
    let note = label("", &["find-place"]);
    b.append(&note);
    b.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&list).build());
    let shown: Rc<RefCell<Vec<Known>>> = Rc::default();
    let fill = {
        let (p, list, note, shown) = (Rc::downgrade(p), list.clone(), note.clone(), shown.clone());
        move |text: &str| {
            let Some(p) = p.upgrade() else { return };
            let have = p.want.borrow().layouts.clone();
            let free = |k: &&Known| !have.iter().any(|l| l.code == k.code && l.variant == k.variant);
            let v = matching(&p.known, text).into_iter().filter(free).take(MOST_SHOWN).cloned().collect::<Vec<_>>();
            list.remove_all();
            for k in &v {
                let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                let n = short(&k.name, "find-title");
                n.set_hexpand(true);
                r.append(&n);
                let c = label(&ltr(&if k.variant.is_empty() { k.code.clone() } else { format!("{} {}", k.code, k.variant) }), &["find-kind"]);
                c.set_wrap(false);
                r.append(&c);
                let row = gtk::ListBoxRow::builder().child(&r).build();
                row.update_property(&[gtk::accessible::Property::Label(&k.name)]);
                list.append(&row);
            }
            list.select_row(list.row_at_index(0).as_ref());
            note.set_label(if v.is_empty() { tr("kb.add_none") } else { tr("kb.add_more") });
            shown.replace(v);
        }
    };
    fill("");
    e.connect_search_changed(move |e| fill(&e.text()));
    let pick = {
        let (p, d) = (Rc::downgrade(p), d.downgrade());
        Rc::new(move |i: i32| {
            let k = usize::try_from(i).ok().and_then(|i| shown.borrow().get(i).cloned());
            if let (Some(p), Some(d), Some(k)) = (p.upgrade(), d.upgrade(), k) {
                d.close();
                p.change(|x| {
                    let _ = x.add(Layout::new(&k.code, &k.variant));
                });
            }
        })
    };
    let f = pick.clone();
    list.connect_row_activated(move |_, r| f(r.index()));
    let l = list.downgrade();
    e.connect_activate(move |_| {
        if let Some(r) = l.upgrade().and_then(|l| l.selected_row()) {
            pick(r.index());
        }
    });
    d.set_child(Some(&b));
    d.set_focus(Some(&e));
    d.present(Some(&st.host));
}

/// The keyboards for these words: without any, one for each language; else every variant, the ones
/// whose name begins so first.
fn matching<'a>(all: &'a [Known], text: &str) -> Vec<&'a Known> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return all.iter().filter(|k| k.variant.is_empty()).collect();
    }
    let mut v: Vec<(u8, &Known)> = all
        .iter()
        .filter_map(|k| {
            let n = k.name.to_lowercase();
            // (Arabic names with their article, too: "عربية" finds "العربية")
            let begins = n.starts_with(&t) || n.strip_prefix("ال").is_some_and(|n| n.starts_with(&t));
            let rank = if k.code == t && k.variant.is_empty() || begins && k.variant.is_empty() { 0 } else if begins { 1 } else if n.contains(&t) { 2 } else { return None };
            Some((rank, k))
        })
        .collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

// ---------------------------------------------------------------- keys

fn choice(p: &Rc<Page>, into: &gtk::Box, family: Family, name: &str, what: &str, names: &[&'static str]) {
    let mut options: Vec<String> = family.choices().iter().map(|o| o.to_string()).collect();
    let mut words: Vec<String> = names.iter().map(|n| tr(n).to_string()).collect();
    // an option of the person's own that is not offered here is shown, not lost
    let own = p.has.borrow().chosen(family).to_string();
    if !options.contains(&own) {
        words.push(trf("kb.own", &[&ltr(&own)]));
        options.push(own);
    }
    let d = gtk::DropDown::from_strings(&words.iter().map(String::as_str).collect::<Vec<_>>());
    d.set_size_request(rem(9.5), -1);
    into.append(&row(&ltr_if_latin(name), what, &d).0);
    let o2 = options.clone();
    let w = Rc::downgrade(p);
    d.connect_selected_notify(move |d| {
        if let (Some(p), Some(o)) = (w.upgrade(), o2.get(d.selected() as usize)) {
            p.change(|k| k.choose(family, o));
        }
    });
    p.remember(move |page| {
        let k = page.want.borrow();
        let now = options.iter().position(|o| o == k.chosen(family)).unwrap_or(0) as u32;
        if d.selected() != now {
            d.set_selected(now);
        }
    });
}

fn ltr_if_latin(s: &str) -> String {
    if s.is_ascii() { ltr(s) } else { s.to_string() }
}

/// A slider with its name and value over it; `set` runs when it has been still for a moment.
fn slider(p: &Rc<Page>, into: &gtk::Box, name: &str, range: (f64, f64, f64), say: fn(f64) -> String, get: fn(&Keyboard) -> f64, set: fn(&mut Keyboard, f64)) {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    h.add_css_class("kb-slide");
    let n = label(name, &["opt-name"]);
    n.set_hexpand(true);
    let v = label("", &["row-word"]);
    v.set_wrap(false);
    h.append(&n);
    h.append(&v);
    into.append(&h);
    let now = get(&p.has.borrow());
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, range.0.min(now), range.1.max(now), range.2);
    s.set_draw_value(false);
    s.update_property(&[gtk::accessible::Property::Label(name)]);
    into.append(&s);
    let wait: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let wait3 = wait.clone();
    let (w, v2) = (Rc::downgrade(p), v.downgrade());
    s.connect_value_changed(move |s| {
        let x = s.value().round();
        if let Some(v) = v2.upgrade() {
            v.set_label(&say(x));
        }
        s.update_property(&[gtk::accessible::Property::ValueText(&say(x))]);
        let Some(p) = w.upgrade() else { return };
        if p.quiet.get() {
            return;
        }
        if let Some(t) = wait.take() {
            t.remove();
        }
        let (w, wait2) = (Rc::downgrade(&p), wait.clone());
        wait.replace(Some(glib::timeout_add_local_once(STILL, move || {
            wait2.take();
            if let Some(p) = w.upgrade() {
                p.change(|k| set(k, x));
            }
        })));
    });
    p.remember(move |page| {
        // (moved a moment ago: its own turn comes)
        if wait3.borrow().is_some() {
            return;
        }
        let x = get(&page.want.borrow());
        if (s.value().round() - x.round()).abs() >= 1.0 {
            s.set_value(x);
        }
        v.set_label(&say(x));
    });
}

fn keys(p: &Rc<Page>) -> gtk::Widget {
    let easy = room();
    easy.append(&heading(tr("kb.easy")));
    easy.append(&label(tr("kb.easy_d"), &["know-d"]));
    choice(p, &easy, Family::Caps, tr("kb.caps"), tr("kb.caps_d"), &["kb.caps_0", "kb.caps_ctrl", "kb.caps_swap", "kb.caps_esc", "kb.caps_back", "kb.caps_none"]);
    choice(p, &easy, Family::AltWin, tr("kb.alt"), tr("kb.alt_d"), &["kb.caps_0", "kb.alt_both", "kb.alt_left"]);
    choice(p, &easy, Family::Compose, tr("kb.comp"), tr("kb.comp_d"), &["kb.comp_0", "kb.comp_ralt", "kb.comp_menu", "kb.comp_rctrl"]);

    let rep = room();
    rep.append(&heading(tr("kb.repeat")));
    if p.has.borrow().repeats {
        slider(p, &rep, tr("kb.delay"), (150.0, 1000.0, 10.0), |v| trf("kb.ms", &[&(v as i64)]), |k| f64::from(k.delay), |k, v| k.delay = v as u32);
        slider(p, &rep, tr("kb.rate"), (5.0, 60.0, 1.0), |v| trf("kb.per_s", &[&(v as i64)]), |k| k.rate, |k, v| k.rate = v);
        let e = gtk::Entry::builder().placeholder_text(tr("kb.try")).max_length(200).build();
        e.add_css_class("kb-try");
        e.update_property(&[gtk::accessible::Property::Label(tr("kb.try"))]);
        rep.append(&e);
        let usual = link(tr("kb.usual"));
        let w = Rc::downgrade(p);
        usual.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                p.change(|k| (k.delay, k.rate) = (kb::DELAY, kb::RATE));
            }
        });
        rep.append(&usual);
        p.remember(move |page| {
            let k = page.want.borrow();
            usual.set_sensitive(k.delay != kb::DELAY || k.rate != kb::RATE);
        });
    } else {
        rep.append(&label(tr("kb.no_repeat"), &["know-d"]));
        let b = gtk::Button::with_label(tr("kb.no_repeat_on"));
        b.add_css_class("ledge");
        b.add_css_class("room-end");
        let w = Rc::downgrade(p);
        b.connect_clicked(move |b| {
            if let Some(p) = w.upgrade() {
                b.set_sensitive(false);
                p.change(|k| k.repeats = true);
            }
        });
        rep.append(&b);
    }

    easy.append(&tester(p));
    rooms(&easy, &rep, None)
}

fn tester(p: &Rc<Page>) -> gtk::Button {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.append(&label(tr("kb.test"), &["need-title"]));
    t.append(&label(tr("kb.test_d"), &["need-sub"]));
    b.append(&t);
    b.append(&Glyph::new("chev", 18));
    let r = gtk::Button::builder().child(&b).build();
    r.add_css_class("way-row");
    r.update_property(&[gtk::accessible::Property::Label(tr("kb.test")), gtk::accessible::Property::Description(tr("kb.test_d"))]);
    let st = p.st.clone();
    r.connect_clicked(move |_| {
        if let Some(st) = st.upgrade() {
            st.go_at("troubleshoot", Some("input".into()));
        }
    });
    r
}

// ---------------------------------------------------------------- light

const COLOURS: [(&str, Rgb); 8] = [
    ("kb.c_white", [255, 255, 255]),
    ("kb.c_warm", [255, 180, 90]),
    ("kb.c_red", [255, 0, 0]),
    ("kb.c_orange", [255, 90, 0]),
    ("kb.c_green", [0, 255, 40]),
    ("kb.c_teal", [0, 220, 200]),
    ("kb.c_blue", [0, 70, 255]),
    ("kb.c_violet", [150, 0, 255]),
];

fn light(p: &Rc<Page>) -> gtk::Widget {
    let lights = p.lights.borrow().clone();
    let hp = p.facts.colours_out_of_reach();
    if lights.is_empty() {
        let r = if hp { says(tr("kb.hp"), tr("kb.hp_d")) } else { says(tr("kb.no_light"), tr("kb.no_light_d")) };
        r.set_valign(gtk::Align::Start);
        return r.upcast();
    }
    let bright = room();
    bright.append(&heading(tr("kb.bright")));
    let most = lights.iter().map(|l| l.max).max().unwrap_or(1);
    let v = label("", &["row-word"]);
    bright.append(&v);
    // as many steps as the light has, at most a hundred
    let steps = f64::from(most.min(100));
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, steps, 1.0);
    s.set_draw_value(false);
    s.update_property(&[gtk::accessible::Property::Label(tr("kb.bright"))]);
    if steps <= 10.0 {
        for i in 0..=steps as i32 {
            s.add_mark(f64::from(i), gtk::PositionType::Bottom, None);
        }
    }
    let say = move |x: f64| if x < 0.5 { tr("kb.light_off").to_string() } else { ltr(&format!("{:.0} %", x / steps * 100.0)) };
    let (w, v2) = (Rc::downgrade(p), v.downgrade());
    s.connect_value_changed(move |s| {
        let x = s.value().round();
        if let Some(v) = v2.upgrade() {
            v.set_label(&say(x));
        }
        s.update_property(&[gtk::accessible::Property::ValueText(&say(x))]);
        if let Some(p) = w.upgrade().filter(|p| !p.quiet.get()) {
            p.set_brightness(x / steps);
        }
    });
    bright.append(&s);
    p.remember(move |page| {
        let x = page.lights.borrow().first().map_or(0.0, |l| (f64::from(l.brightness) / f64::from(l.max) * steps).round());
        s.set_value(x);
        v.set_label(&say(x));
    });

    if !lights.iter().any(|l| l.colour.is_some()) {
        let r = if hp { says(tr("kb.hp"), tr("kb.hp_d")) } else { says(tr("kb.one_colour"), tr("kb.one_colour_d")) };
        return rooms(&bright, &r, None);
    }
    let c = room();
    c.append(&heading(tr("kb.colour")));
    c.append(&label(tr("kb.colour_d"), &["know-d"]));
    let wrap = adw::WrapBox::new();
    wrap.add_css_class("kb-colours");
    let mut dots = vec![];
    for (name, rgb) in COLOURS {
        let dot = Pic::free(
            Box::new(move |sn, _, w, h| sn.append_color(&gdk::RGBA::new(f32::from(rgb[0]) / 255.0, f32::from(rgb[1]) / 255.0, f32::from(rgb[2]) / 255.0, 1.0), &graphene::Rect::new(0.0, 0.0, w as f32, h as f32))),
            10.0,
        )
        .sized(2.6, 2.0);
        dot.add_css_class("kb-dot");
        let b = gtk::ToggleButton::builder().child(&dot).tooltip_text(tr(name)).build();
        b.add_css_class("flat");
        b.add_css_class("kb-colour");
        b.update_property(&[gtk::accessible::Property::Label(tr(name))]);
        let w = Rc::downgrade(p);
        b.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                p.paint(rgb);
            }
        });
        wrap.append(&b);
        dots.push((rgb, b));
    }
    c.append(&wrap);
    p.remember(move |page| {
        let now = page.lights.borrow().iter().find_map(|l| l.colour).filter(|_| !page.kde.get().0);
        for (rgb, b) in &dots {
            b.set_active(now == Some(*rgb));
        }
    });
    let more = link(tr("kb.more"));
    let w = Rc::downgrade(p);
    more.connect_clicked(move |_| {
        let Some((p, st)) = w.upgrade().and_then(|p| p.st.upgrade().map(|st| (p, st))) else { return };
        let now = p.lights.borrow().iter().find_map(|l| l.colour).unwrap_or([255; 3]);
        let first = gdk::RGBA::new(f32::from(now[0]) / 255.0, f32::from(now[1]) / 255.0, f32::from(now[2]) / 255.0, 1.0);
        glib::spawn_future_local(async move {
            let d = gtk::ColorDialog::builder().title(tr("kb.more")).with_alpha(false).modal(true).build();
            if let Ok(c) = d.choose_rgba_future(Some(&st.win), Some(&first)).await {
                p.paint([c.red(), c.green(), c.blue()].map(|x| (x * 255.0).round() as u8));
            }
        });
    });
    c.append(&more);
    if p.kde.get().1 || p.kde.get().0 {
        let s = switch();
        c.append(&row(tr("kb.colour_kde"), tr("kb.colour_kde_d"), &s).0);
        let w = Rc::downgrade(p);
        s.connect_active_notify(move |s| {
            let Some(p) = w.upgrade().filter(|p| !p.quiet.get()) else { return };
            if s.is_active() {
                p.kde.set((true, p.kde.get().1));
                p.ask(Do::Kde);
            } else {
                // the keys keep the colour they have, now as the person's own
                let now = p.lights.borrow().iter().find_map(|l| l.colour).unwrap_or([255; 3]);
                p.paint(now);
            }
        });
        p.remember(move |page| s.set_active(page.kde.get().0));
    }
    rooms(&bright, &c, None)
}

impl Page {
    fn paint(self: &Rc<Self>, c: Rgb) {
        for l in self.lights.borrow_mut().iter_mut() {
            l.colour = l.colour.map(|_| c);
        }
        self.kde.set((false, self.kde.get().1));
        self.ask(Do::Colour(c));
        let w = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(p) = w.upgrade() {
                p.sync();
            }
        });
    }
}

// ---------------------------------------------------------------- putting it together

fn open(p: &Rc<Page>, i: usize) {
    let Some(st) = p.st.upgrade() else { return };
    p.open.set(i);
    p.again.borrow_mut().clear();
    p.shortcuts.replace(None);
    widgets::clear(&p.body);
    let tab = p.tabs[i];
    let own = matches!(tab, "languages" | "keys");
    p.pic.set_visible(tab != "shortcuts");
    // (what works at once has nothing to do with the bar for what waits)
    st.set_sill(tab == "shortcuts");
    if let Some(over) = p.over.upgrade() {
        over.say(tr("dev.keyboard"), tr(if tab == "shortcuts" { "kb.now_short" } else { "kb.now" }));
    }
    match tab {
        _ if own && !p.plasma => p.body.append(&says(tr("kb.no_kde"), tr("kb.no_kde_d"))),
        "languages" => p.body.append(&languages(p)),
        "keys" => p.body.append(&keys(p)),
        "light" => p.body.append(&light(p)),
        _ => {
            let s = Shortcuts::new(&st, &p.ctx);
            s.shelf.set_vexpand(true);
            p.body.append(&s.shelf);
            p.shortcuts.replace(Some(s));
        }
    }
    p.sync();
}

/// The tab of Devices: `over` is the heading of that page, which says what this tab says.
pub fn build(st: &Rc<Studio>, over: &Rc<Head>, at: Option<&str>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let (over, at) = (Rc::downgrade(over), at.map(str::to_string));
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        st.waiting_from_env(ctx);
        let spin = widgets::spinner_box(tr("common.loading"));
        holder.append(&spin);
        let (w, ctx, holder) = (Rc::downgrade(st), ctx.clone(), holder.downgrade());
        st.spawn(async move {
            let lang = if is_arabic() { "ar" } else { "en" };
            let f = engine::bg(move || look(lang)).await;
            let (Some(st), Some(holder)) = (w.upgrade(), holder.upgrade()) else { return };
            // (another page may be open by now)
            if holder.root().is_none() {
                return;
            }
            holder.remove(&spin);
            fill(&st, &ctx, &holder, f, over, at.as_deref());
        });
    });
    holder.upcast()
}

fn fill(st: &Rc<Studio>, ctx: &Rc<Ctx>, holder: &gtk::Box, f: Found, over: Weak<Head>, at: Option<&str>) {
    // a PC without a light and without a word to say about one has no such tab, unless it is asked for
    let lit = !f.lights.is_empty() || f.facts.colours_out_of_reach() || at == Some("light");
    let tabs: Vec<&'static str> = TABS.iter().map(|t| t.0).filter(|t| *t != "light" || lit).collect();
    let names: Vec<(String, Option<usize>)> = TABS.iter().filter(|t| tabs.contains(&t.0)).map(|t| (tr(t.1).to_string(), None)).collect();
    let first = at.and_then(|a| tabs.iter().position(|t| *t == tab_of(a))).unwrap_or(0);
    let slot: Rc<RefCell<Weak<Page>>> = Rc::default();
    let s2 = slot.clone();
    let head = Head::new(&names, move |i| {
        if let Some(p) = s2.borrow().upgrade() {
            open(&p, i);
        }
    });
    // (the title stands above, once)
    head.only_tabs();
    let board: Rc<RefCell<Board>> = Rc::default();
    let b2 = board.clone();
    let pic = Pic::free(Box::new(move |sn, of, w, h| b2.borrow().paint(sn, of, w, h)), 150.0);
    pic.set_accessible_role(gtk::AccessibleRole::Img);
    pic.add_css_class("kb-board");
    let p2 = pic.downgrade();
    theme::follow(&pic, move |w| {
        if let Some(p) = p2.upgrade() {
            p.set_size_request(-1, rem(match w {
                Width::Small => 10.0,
                Width::Normal => 13.5,
                Width::Wide | Width::Widest => 16.0,
            }));
        }
    });
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_vexpand(true);
    let all = gtk::Box::new(gtk::Orientation::Vertical, 0);
    all.append(&pic);
    all.append(&body);
    let page = shelf::page(&head.root, &all);
    page.set_vexpand(true);
    holder.append(&page);
    let p = Rc::new(Page {
        st: Rc::downgrade(st),
        ctx: ctx.clone(),
        head,
        over,
        tabs,
        open: Cell::new(first),
        body,
        pic,
        board,
        want: RefCell::new(f.keyboard.clone()),
        has: RefCell::new(f.keyboard),
        lights: RefCell::new(f.lights),
        kde: Cell::new(f.kde),
        facts: f.facts,
        known: Rc::new(f.known),
        plasma: andalus_core::tweaks::plasma6(),
        again: RefCell::default(),
        quiet: Cell::new(false),
        busy: Cell::new(false),
        next: RefCell::default(),
        bright: Cell::new(None),
        bright_busy: Cell::new(false),
        shortcuts: RefCell::default(),
    });
    slot.replace(Rc::downgrade(&p));
    let w = Rc::downgrade(&p);
    st.waits(move || {
        if let Some(p) = w.upgrade() {
            p.sync();
        }
    });
    p.head.light(first);
    open(&p, first);
    if let (Some(s), Some(id)) = (p.shortcuts.borrow().as_ref(), at) {
        s.find(id);
    }
    // (from the search: "Add a language")
    if at == Some("add") && p.plasma {
        let w = Rc::downgrade(&p);
        glib::idle_add_local_once(move || {
            if let Some(p) = w.upgrade().filter(|p| p.want.borrow().layouts.len() < kb::MOST) {
                add_dialog(&p);
            }
        });
    }
    st.keep(p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_has_a_tab() {
        for (at, ..) in PLACES {
            assert!(TABS.iter().any(|t| t.0 == tab_of(at)), "{at}");
        }
        assert_eq!((tab_of("numlock-on"), tab_of("input"), tab_of("alt-f4-power")), ("shortcuts", "shortcuts", "shortcuts"));
    }

    #[test]
    fn the_rows_are_as_wide_as_each_other() {
        let mut seen = std::collections::HashSet::new();
        for r in ROWS {
            assert_eq!(r.iter().map(|k| u32::from(k.1)).sum::<u32>(), 60);
            assert!(r.iter().filter(|k| k.0 != 0).all(|k| seen.insert(k.0)));
        }
        // every key a change can touch is drawn
        assert!([CAPS, LSHIFT, RSHIFT, LCTRL, RCTRL, LALT, RALT, LWIN, RWIN, MENU, SPACE].iter().all(|c| seen.contains(c)));
    }

    #[test]
    fn languages_are_found_by_name_and_code() {
        let k = |c: &str, v: &str, n: &str| Known { code: c.into(), variant: v.into(), name: n.into() };
        let all = [k("us", "", "English (US)"), k("us", "ara", "Arabic letters on US"), k("ara", "", "العربية"), k("fr", "", "French")];
        let names = |t: &str| matching(&all, t).iter().map(|k| k.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(""), ["English (US)", "العربية", "French"]);
        assert_eq!(names("عربية"), ["العربية"]);
        assert_eq!(names("ara")[0], "العربية", "its code before a name that begins so");
        assert!(names("zzz").is_empty());
    }
}
