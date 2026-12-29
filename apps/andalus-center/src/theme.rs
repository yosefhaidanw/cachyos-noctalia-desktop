//! The courtyard's colours, by day and by night, and the one scale everything follows: letters,
//! rooms and gaps grow with the window ([`scale_for`]), so a page is the same page in a small window
//! and on a 4K screen. The stylesheets are written once, in rem, pt and px; [`sheet`] loads them
//! with their lengths multiplied by the scale. Colours only from the tokens here.
use gtk::{gdk, prelude::*};
use std::cell::{Cell, RefCell};

/// One brightness of the house.
#[derive(Debug, Clone, Copy)]
pub struct Colors {
    /// the floor in the light of the sky and away from it, and what the sun (or moon) lays on it
    pub floor: &'static str,
    pub floor2: &'static str,
    pub sun: &'static str,
    pub wall: &'static str,
    pub rail: &'static str,
    /// a room: its back wall above and below
    pub room0: &'static str,
    pub room1: &'static str,
    /// shadows inside a room, strong and light, and the lit edge under it
    pub dim: &'static str,
    pub dim2: &'static str,
    pub rim: &'static str,
    pub ink: &'static str,
    pub ink2: &'static str,
    pub ink3: &'static str,
    /// what is raised: everything that can be pressed
    pub ledge0: &'static str,
    pub ledge1: &'static str,
    pub ledge_sh: &'static str,
    /// water: everything that is measured
    pub water0: &'static str,
    pub water1: &'static str,
    pub water2: &'static str,
    pub line: &'static str,
    pub line2: &'static str,
    pub on_water: &'static str,
    pub act: &'static str,
    pub act_ink: &'static str,
    pub need: &'static str,
    pub need_soft: &'static str,
    pub need_ink: &'static str,
    pub error: &'static str,
    pub ok: &'static str,
    pub hot: &'static str,
    pub warm: &'static str,
    /// cards, popovers and fields of the pages that have no rooms yet
    pub card: &'static str,
    pub pop: &'static str,
    pub well: &'static str,
    /// a temperature's scale (measure::Gauge): normal, high, limit; one hue
    pub heat: [&'static str; 3],
    /// the disk's bar (measure::Shares): games; pictures, videos, music; your files; apps; temporary;
    /// not counted. Chosen so that no two are taken for each other, also by eyes that see fewer colours.
    pub family: [&'static str; 6],
}

/// Letters on a ledge: the ledges are light by night too.
pub const LEDGE_INK: &str = "#2b1d12";
pub const LEDGE_INK2: &str = "#4a3428";

const DAY: Colors = Colors {
    floor: "#e4cdb7",
    floor2: "#d7bea7",
    sun: "#fff4df",
    wall: "#cdb29c",
    rail: "#c9ad96",
    room0: "#c3a78f",
    room1: "#ddc6b1",
    dim: "rgba(74, 36, 30, 0.44)",
    dim2: "rgba(74, 36, 30, 0.17)",
    rim: "rgba(255, 250, 240, 0.75)",
    ink: "#2b1d12",
    ink2: "#4a3428",
    ink3: "#523b2e",
    ledge0: "#fffaf0",
    ledge1: "#f4e5cf",
    ledge_sh: "rgba(84, 48, 18, 0.30)",
    water0: "#21737d",
    water1: "#0f4e5a",
    water2: "#0a3943",
    line: "#f4fffe",
    line2: "#d8fbf7",
    on_water: "#f2fbfa",
    act: "#125763",
    act_ink: "#fffaf0",
    need: "#852d14",
    need_soft: "#f3d3bf",
    need_ink: "#fffaf0",
    error: "#8c1f14",
    ok: "#17542a",
    hot: "#b4441d",
    warm: "#b57727",
    card: "#dcc6b1",
    pop: "#f7ebdb",
    well: "#cfb6a0",
    heat: ["#f1dcc4", "#d99a63", "#a5502c"],
    family: ["#4e9db0", "#c97446", "#d6bf84", "#6e3b50", "#f1ead4", "#786559"],
};

const NIGHT: Colors = Colors {
    floor: "#172132",
    floor2: "#121a28",
    sun: "#2c3f5e",
    wall: "#101724",
    rail: "#0f1622",
    room0: "#241a12",
    room1: "#4a3421",
    dim: "rgba(0, 0, 0, 0.62)",
    dim2: "rgba(0, 0, 0, 0.35)",
    rim: "rgba(160, 185, 225, 0.16)",
    ink: "#f3eee6",
    ink2: "#d4cdc4",
    ink3: "#c4bcb1",
    ledge0: "#f3d9ae",
    ledge1: "#dfb983",
    ledge_sh: "rgba(0, 0, 0, 0.5)",
    water0: "#1d6673",
    water1: "#0c3441",
    water2: "#08232e",
    line: "#c9f6f6",
    line2: "#c4f1ef",
    on_water: "#eefafa",
    act: "#a5e1e2",
    act_ink: "#0c2830",
    need: "#ffb596",
    need_soft: "#55291a",
    need_ink: "#2b120a",
    error: "#ffa796",
    ok: "#8fdcae",
    hot: "#f98455",
    warm: "#e6b374",
    card: "#33261b",
    pop: "#2f241a",
    well: "#1c1510",
    heat: ["#64493a", "#b36d3e", "#fba877"],
    family: ["#529eab", "#b76328", "#cdb57b", "#87566d", "#e1dbc0", "#463f39"],
};

pub fn colors(dark: bool) -> &'static Colors {
    if dark { &NIGHT } else { &DAY }
}

/// The colours the window has now.
pub fn now() -> &'static Colors {
    colors(adw::StyleManager::default().is_dark())
}

/// Every colour by day with the same one by night; true: that of letters and signs (some have the
/// same value as a surface by day, and another one by night).
pub fn pairs() -> Vec<(bool, gdk::RGBA, gdk::RGBA)> {
    let surfaces = |k: &Colors| {
        [k.floor, k.floor2, k.wall, k.rail, k.room0, k.room1, k.dim, k.dim2, k.rim, k.ledge0, k.ledge1, k.ledge_sh, k.water0, k.water1, k.water2, k.act, k.need, k.need_soft, k.error, k.ok, k.hot, k.warm, k.card, k.pop, k.well]
    };
    let letters = |k: &Colors| [k.ink, k.ink2, k.ink3, k.line, k.line2, k.on_water, k.act, k.act_ink, k.need, k.need_ink, k.error, k.ok, k.hot, k.warm];
    let one = |ink: bool| move |(d, n): (&'static str, &'static str)| (ink, rgba(d), rgba(n));
    let rooms = in_room(false).into_iter().zip(in_room(true));
    let measures = |k: &Colors| k.heat.into_iter().chain(k.family);
    surfaces(&DAY).into_iter().chain(measures(&DAY)).zip(surfaces(&NIGHT).into_iter().chain(measures(&NIGHT))).map(one(false)).chain(letters(&DAY).into_iter().zip(letters(&NIGHT)).chain(rooms).map(one(true))).collect()
}

pub fn rgba(c: &str) -> gdk::RGBA {
    gdk::RGBA::parse(c).unwrap_or(gdk::RGBA::BLACK)
}

/// The window's tokens.
const IN_ROOM: [&str; 4] = ["act-room", "need-room", "error-room", "ok-room"];

/// `act`, `need`, `error` and `ok` for words in a room.
fn in_room(dark: bool) -> [&'static str; 4] {
    let k = colors(dark);
    if dark { [k.act, k.need, k.error, k.ok] } else { ["#0b3c46", "#64200d", "#6f150d", "#0e3d1e"] }
}

fn css(dark: bool) -> String {
    let k = colors(dark);
    let mut s = String::from(":root {\n");
    let mut t = |n: &str, v: &str| s.push_str(&format!("  --{n}: {v};\n"));
    for (n, v) in [("floor", k.floor), ("floor2", k.floor2), ("sun", k.sun), ("wall", k.wall), ("rail", k.rail), ("room0", k.room0), ("room1", k.room1), ("in", k.dim), ("in2", k.dim2), ("rim", k.rim)] {
        t(n, v);
    }
    for (n, v) in [("ledge0", k.ledge0), ("ledge1", k.ledge1), ("ledge-sh", k.ledge_sh), ("ledge-ink", LEDGE_INK), ("ledge-ink2", LEDGE_INK2), ("act", k.act), ("act-ink", k.act_ink), ("on-water", k.on_water), ("water0", k.water0), ("water1", k.water1), ("water2", k.water2), ("line", k.line), ("line2", k.line2)] {
        t(n, v);
    }
    // a room's back wall: by night a lamp stands low in it
    t("room", if dark { "radial-gradient(120% 95% at 50% 112%, #694726, transparent 72%), linear-gradient(#22180f, #38271a)" } else { "linear-gradient(165deg, var(--room0), var(--room1) 78%)" });
    // (a card is a small room; its picture lies at the top, so the lamp would only blur the words)
    t("tile-bg", if dark { "linear-gradient(#22180f, #46311d)" } else { "linear-gradient(165deg, var(--room0), var(--room1) 78%)" });
    let soft = format!("color-mix(in srgb, {} 14%, transparent)", k.act);
    let strong = format!("color-mix(in srgb, {} 30%, transparent)", k.ink);
    let hair = format!("color-mix(in srgb, {} 17%, transparent)", k.ink);
    for (n, v) in [("ground", k.floor), ("canvas", k.floor), ("surface", k.card), ("tile", k.well), ("track", k.well), ("well", k.well), ("ink", k.ink), ("ink-2", k.ink2), ("ink-3", k.ink3)] {
        t(n, v);
    }
    for (n, v) in [("hairline", hair.as_str()), ("hairline-strong", &strong), ("subtle", &soft), ("acc", k.act), ("acc-ink", k.act_ink), ("acc-soft", &soft)] {
        t(n, v);
    }
    for (n, v) in [("need", k.need), ("need-soft", k.need_soft), ("need-ink", k.need_ink), ("hot", k.hot), ("warm", k.warm)] {
        t(n, v);
    }
    // words in a room: its wall is darker than the floor by day
    for (n, v) in IN_ROOM.iter().zip(in_room(dark)) {
        t(n, v);
    }
    for (i, v) in k.family.iter().enumerate() {
        t(&format!("family-{i}"), v);
    }
    // libadwaita's names
    for n in ["accent-bg-color", "accent-color", "active-toggle-bg-color"] {
        t(n, k.act);
    }
    for n in ["accent-fg-color", "active-toggle-fg-color"] {
        t(n, k.act_ink);
    }
    for n in ["window", "view", "headerbar", "sidebar", "secondary-sidebar", "overview", "thumbnail"] {
        t(&format!("{n}-bg-color"), k.floor);
        t(&format!("{n}-fg-color"), k.ink);
        t(&format!("{n}-backdrop-color"), k.floor);
    }
    for (n, v) in [("card", k.card), ("popover", k.pop), ("dialog", k.pop)] {
        t(&format!("{n}-bg-color"), v);
        t(&format!("{n}-fg-color"), k.ink);
    }
    t("success-color", k.ok);
    t("warning-color", k.need);
    t("error-color", k.error);
    t("destructive-color", k.error);
    s.push('}');
    s
}

// ------------------------------------------------------------------------------------- the scale

/// A window of this size is drawn at 1.
const BASE: (f64, f64) = (1440.0, 900.0);
/// The pages that still have their old measures (pt and px) were made for a smaller window.
const OLD: f64 = 1.08;

/// How large everything is in a window of this size, in small steps (each step is a new layout).
pub fn scale_for(w: i32, h: i32) -> f64 {
    let v = (f64::from(w) / BASE.0).min(f64::from(h) / BASE.1).max(0.01).powf(0.75);
    ((v * 50.0).round() / 50.0).clamp(0.86, 2.0)
}

/// How much room there is for the letters' size: which arrangement a page takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Width {
    Small,
    Normal,
    Wide,
    Widest,
}

impl Width {
    pub const ALL: [Width; 4] = [Width::Small, Width::Normal, Width::Wide, Width::Widest];

    pub fn of(w: i32, u: f64) -> Width {
        match f64::from(w) / u {
            v if v < 1180.0 => Width::Small,
            v if v < 1640.0 => Width::Normal,
            v if v < 2250.0 => Width::Wide,
            _ => Width::Widest,
        }
    }

    /// Its class on the window's root.
    pub fn class(self) -> &'static str {
        ["small", "normal", "wide", "widest"][self as usize]
    }
}

thread_local! {
    static SCALE: Cell<f64> = const { Cell::new(1.0) };
    /// the loaded stylesheets, to load again at another scale
    static SHEETS: RefCell<Vec<(gtk::CssProvider, &'static str)>> = const { RefCell::new(vec![]) };
    static TOKENS: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

/// Told when the arrangement changes, as long as its widget lives.
type Follower = (gtk::glib::WeakRef<gtk::Widget>, std::rc::Rc<dyn Fn(Width)>);

thread_local! {
    static WIDTH: Cell<Width> = const { Cell::new(Width::Normal) };
    static SHORT: Cell<bool> = const { Cell::new(false) };
    static FOLLOW: RefCell<Vec<Follower>> = const { RefCell::new(vec![]) };
}

/// The window's arrangement now.
pub fn width() -> Width {
    WIDTH.get()
}

/// Whether the window is low for its letters: rows stand closer then.
pub fn short() -> bool {
    SHORT.get()
}

pub fn is_short(h: i32, u: f64) -> bool {
    f64::from(h) / u < 880.0
}

pub fn set_room(w: Width, short: bool) -> bool {
    if (WIDTH.replace(w), SHORT.replace(short)) == (w, short) {
        return false;
    }
    FOLLOW.with_borrow_mut(|l| l.retain(|(x, _)| x.upgrade().is_some()));
    let l: Vec<_> = FOLLOW.with_borrow(|l| l.iter().map(|x| x.1.clone()).collect());
    for f in l {
        f(w);
    }
    true
}

/// Call `f` now and whenever the arrangement changes, while `w` lives. It must hold its widgets weakly.
pub fn follow(w: &impl IsA<gtk::Widget>, f: impl Fn(Width) + 'static) {
    f(width());
    FOLLOW.with_borrow_mut(|l| l.push((w.as_ref().downgrade(), std::rc::Rc::new(f))));
}

/// The scale now.
pub fn u() -> f64 {
    SCALE.get()
}

/// rem in pixels: the design's measure (16 pixels at scale 1).
pub fn rem(v: f64) -> i32 {
    (v * 16.0 * u()).round() as i32
}

/// A length of the old measures, in pixels now.
pub fn px(v: i32) -> i32 {
    (f64::from(v) * OLD * u()).round() as i32
}

/// Another scale: every stylesheet again. True when it changed (the layouts follow then).
pub fn set_scale(v: f64) -> bool {
    if SCALE.replace(v) == v {
        return false;
    }
    SHEETS.with_borrow(|l| {
        for (p, text) in l {
            p.load_from_string(&scaled(text, v));
        }
    });
    true
}

/// Load a stylesheet whose lengths follow the scale.
pub fn sheet(text: &'static str, priority: u32) {
    let Some(d) = gdk::Display::default() else { return };
    let p = gtk::CssProvider::new();
    p.load_from_string(&scaled(text, u()));
    gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + priority);
    SHEETS.with_borrow_mut(|l| l.push((p, text)));
}

/// The stylesheet with its lengths at scale `u`: rem is the design's measure (letters in points, so
/// that they still follow the desktop's text size), pt and px the old one. Lines up to 2 px stay.
fn scaled(css: &str, u: f64) -> String {
    let b = css.as_bytes();
    let mut out = String::with_capacity(css.len() + css.len() / 8);
    // the property a value belongs to
    let (mut prop, mut i, mut from) = ("", 0, 0);
    let mut name = 0;
    while i < b.len() {
        match b[i] {
            b'{' | b';' | b'}' => name = i + 1,
            b':' if css.is_char_boundary(name) => prop = css[name..i].trim(),
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = css[i..].find("*/").map_or(b.len(), |n| i + n + 2);
                name = i;
                continue;
            }
            c if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                    i += 1;
                }
                let end = i;
                while i < b.len() && b[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let alone = start == 0 || !(b[start - 1].is_ascii_alphanumeric() || matches!(b[start - 1], b'_' | b'#')) && !(b[start - 1] == b'-' && start > 1 && (b[start - 2].is_ascii_alphanumeric() || b[start - 2] == b'-'));
                let letters = prop.ends_with("font-size") || prop.starts_with("--fs-");
                let new = match (&css[end..i], css[start..end].parse::<f64>()) {
                    ("rem", Ok(v)) if letters => Some((v * 12.0 * u, "pt")),
                    ("rem", Ok(v)) => Some((v * 16.0 * u, "px")),
                    ("pt", Ok(v)) => Some((v * OLD * u, "pt")),
                    ("px", Ok(v)) if v > 2.0 => Some((v * OLD * u, "px")),
                    _ => None,
                };
                if let Some((v, unit)) = new.filter(|_| alone) {
                    out.push_str(&css[from..start]);
                    out.push_str(&format!("{v:.2}{unit}"));
                    from = i;
                }
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out.push_str(&css[from..]);
    out
}

/// Put the colours on and follow day and night.
pub fn start() {
    let sm = adw::StyleManager::default();
    let put = |dark: bool| {
        let Some(d) = gdk::Display::default() else { return };
        TOKENS.with_borrow_mut(|c| {
            let p = c.get_or_insert_with(|| {
                let p = gtk::CssProvider::new();
                // above style.css and style-dark.css
                gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 13);
                p
            });
            p.load_from_string(&css(dark));
        });
    };
    put(sm.is_dark());
    sm.connect_dark_notify(move |sm| {
        // (what the window looks like now is still to be had)
        if let Some(f) = BEFORE.with_borrow(Clone::clone) {
            f(sm.is_dark());
        }
        put(sm.is_dark());
    });
}

type Turn = std::rc::Rc<dyn Fn(bool)>;
thread_local! {
    static BEFORE: std::cell::RefCell<Option<Turn>> = const { std::cell::RefCell::new(None) };
}

/// Hear that day and night change (true: to the night) before the colours do.
pub fn before_turn(f: impl Fn(bool) + 'static) {
    BEFORE.set(Some(std::rc::Rc::new(f)));
}

/// Lay everything under `w` out again (another scale: some widgets ask it for their size).
pub fn again(w: &gtk::Widget) {
    w.queue_resize();
    let mut c = w.first_child();
    while let Some(x) = c {
        again(&x);
        c = x.next_sibling();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lum(hex: &str) -> f64 {
        let v = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0;
        let f = |x: f64| if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(v(1)) + 0.7152 * f(v(3)) + 0.0722 * f(v(5))
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let (a, b) = (lum(a), lum(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn day_and_night_are_readable() {
        for dark in [true, false] {
            let k = colors(dark);
            for (g, ground) in [("floor", k.floor), ("floor2", k.floor2), ("sun", k.sun), ("rail", k.rail), ("room0", k.room0), ("room1", k.room1), ("card", k.card), ("pop", k.pop), ("well", k.well)] {
                for (n, ink) in [("ink", k.ink), ("ink2", k.ink2), ("ink3", k.ink3)] {
                    let c = contrast(ink, ground);
                    assert!(c >= 4.5, "dark={dark}: {n} {ink} on {g} {ground}: {c:.2}");
                }
            }
            for (g, ground) in [("floor", k.floor), ("sun", k.sun), ("room1", k.room1), ("card", k.card), ("pop", k.pop)] {
                for (n, ink) in [("act", k.act), ("need", k.need), ("error", k.error), ("ok", k.ok)] {
                    let c = contrast(ink, ground);
                    assert!(c >= 4.5, "dark={dark}: {n} {ink} on {g} {ground}: {c:.2}");
                }
            }
            for (n, ink) in IN_ROOM.iter().zip(in_room(dark)) {
                for ground in [k.room0, k.room1, k.well] {
                    let c = contrast(ink, ground);
                    assert!(c >= 4.5, "dark={dark}: {n} {ink} on {ground}: {c:.2}");
                }
            }
            for w in [k.water0, k.water1, k.water2] {
                assert!(contrast(k.line2, w) >= 4.5, "line2 on {w}");
            }
            for l in [k.ledge0, k.ledge1] {
                assert!(contrast(LEDGE_INK2, l) >= 4.5);
            }
            for w in [k.water0, k.water1, k.water2] {
                assert!(contrast(k.on_water, w) >= 4.5, "{w}");
            }
            assert!(contrast(k.act_ink, k.act) >= 4.5 && contrast(k.need_ink, k.need) >= 4.5);
        }
    }

    type M = [[f64; 3]; 3];
    /// How eyes without one kind of cone see (Machado and others 2009, on linear light); the first: all.
    const EYES: [M; 4] = [
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
        [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]],
        [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]],
    ];

    fn times(m: &M, v: [f64; 3]) -> [f64; 3] {
        m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
    }

    /// The colour in OKLab, as these eyes see it.
    fn lab(hex: &str, eyes: &M) -> [f64; 3] {
        let v = [1, 3, 5].map(|i| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0);
        let l = v.map(|x| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) });
        let l = times(eyes, l).map(|x| x.clamp(0.0, 1.0));
        let c = times(&[[0.4122214708, 0.5363325363, 0.0514459929], [0.2119034982, 0.6806995451, 0.1073969566], [0.0883024619, 0.2817188376, 0.6299787005]], l).map(f64::cbrt);
        times(&[[0.2104542553, 0.7936177850, -0.0040720468], [1.9779984951, -2.4285922050, 0.4505937099], [0.0259040371, 0.7827717662, -0.8086757660]], c)
    }

    fn apart(a: &str, b: &str) -> f64 {
        let one = |e: &M| lab(a, e).iter().zip(lab(b, e)).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt() * 100.0;
        EYES.iter().map(one).fold(f64::MAX, f64::min)
    }

    #[test]
    fn the_families_of_files_are_told_apart_by_all_eyes() {
        for dark in [false, true] {
            let k = colors(dark);
            for (i, a) in k.family.iter().enumerate() {
                for (j, b) in k.family.iter().enumerate().skip(i + 1) {
                    let least = if j == i + 1 { 15.0 } else { 9.95 };
                    let d = apart(a, b);
                    assert!(d >= least, "dark={dark}: {a} and {b}: {d:.1}");
                }
            }
            // the fields of a temperature's scale lie beside each other
            for w in k.heat.windows(2) {
                assert!(apart(w[0], w[1]) >= 12.0, "dark={dark}: {} and {}: {:.1}", w[0], w[1], apart(w[0], w[1]));
            }
        }
    }

    #[test]
    fn lengths_follow_the_scale() {
        assert_eq!(scaled("a { padding: 1rem .5rem; }", 2.0), "a { padding: 32.00px 16.00px; }");
        assert_eq!(scaled("a { font-size: 1rem }", 1.5), "a { font-size: 18.00pt }");
        assert_eq!(scaled(":root{--fs-body: 10pt;}", 1.0), ":root{--fs-body: 10.80pt;}");
        // hairlines, colours, percentages, names and comments stay as they are
        let same = "/* 12px */ .a2px { border: 1px solid #1c1c1c; margin: 0 -1.5px; width: 50%; color: var(--ink-2); opacity: .5; }";
        assert_eq!(scaled(same, 2.0), same);
        assert_eq!(scaled("a { margin: 0 -14px; }", 1.0), "a { margin: 0 -15.12px; }");
        assert_eq!(scaled("a { width: calc(100% - 10px) }", 1.0), "a { width: calc(100% - 10.80px) }");
    }

    #[test]
    fn a_window_has_its_scale_and_its_arrangement() {
        assert_eq!(scale_for(1440, 900), 1.0);
        assert_eq!(scale_for(860, 600), 0.86);
        assert_eq!(scale_for(9000, 9000), 2.0);
        let of = |w, h| Width::of(w, scale_for(w, h));
        assert_eq!([of(860, 600), of(1300, 800), of(1440, 900), of(2560, 1440), of(3440, 1440)], [Width::Small, Width::Normal, Width::Normal, Width::Wide, Width::Widest]);
    }
}
