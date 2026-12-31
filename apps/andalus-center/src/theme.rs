//! The courtyard's colours, by day, by night, by the light of embers and by that of a green stone ([`Look`]), and the one scale everything follows: letters,
//! rooms and gaps grow with the window ([`scale_for`]), so a page is the same page in a small window
//! and on a 4K screen. The stylesheets are written once, in rem, pt and px; [`sheet`] loads them
//! with their lengths multiplied by the scale. Colours only from the tokens here.
use gtk::{gdk, prelude::*};
use std::cell::{Cell, RefCell};

/// How the house is lit: by day, by night, by embers alone (black, and red for what is active), or by a
/// peridot (black, and its green).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Look {
    #[default]
    Day,
    Night,
    Ember,
    Peridot,
}

impl Look {
    pub const ALL: [Look; 4] = [Look::Day, Look::Night, Look::Ember, Look::Peridot];

    pub fn dark(self) -> bool {
        self != Look::Day
    }

    /// Black, with one colour that glows.
    pub fn black(self) -> bool {
        matches!(self, Look::Ember | Look::Peridot)
    }

    /// One of four, in their order.
    pub fn of<T: Copy>(self, l: [T; 4]) -> T {
        l[self as usize]
    }

    /// How round corners are, against the measures in the stylesheets.
    pub fn corner(self) -> f64 {
        self.of([1.0, 1.0, 0.45, 0.45])
    }
}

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
    pub ledge_ink: &'static str,
    pub ledge_ink2: &'static str,
    /// what is active, inlaid in a ledge
    pub ledge_act: &'static str,
    /// the stone of a slider or a switch
    pub knob0: &'static str,
    pub knob1: &'static str,
    /// its edge and what is inlaid in it, and that when it is off
    pub knob_ink: &'static str,
    pub knob_ink2: &'static str,
    /// water: everything that is measured
    pub water0: &'static str,
    pub water1: &'static str,
    pub water2: &'static str,
    pub line: &'static str,
    pub line2: &'static str,
    pub on_water: &'static str,
    /// what is active: as a line or a word, and as a field with letters (`act_ink`) on it
    pub act: &'static str,
    pub act_fill: &'static str,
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
    // (the ledges are light by night too)
    ledge_ink: "#2b1d12",
    ledge_ink2: "#4a3428",
    ledge_act: "#125763",
    knob0: "#fffaf0",
    knob1: "#f4e5cf",
    knob_ink: "#2b1d12",
    knob_ink2: "#4a3428",
    water0: "#21737d",
    water1: "#0f4e5a",
    water2: "#0a3943",
    line: "#f4fffe",
    line2: "#d8fbf7",
    on_water: "#f2fbfa",
    act: "#125763",
    act_fill: "#125763",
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
    // (the ledges are light by night too)
    ledge_ink: "#2b1d12",
    ledge_ink2: "#4a3428",
    ledge_act: "#125763",
    knob0: "#f3d9ae",
    knob1: "#dfb983",
    knob_ink: "#2b1d12",
    knob_ink2: "#4a3428",
    water0: "#1d6673",
    water1: "#0c3441",
    water2: "#08232e",
    line: "#c9f6f6",
    line2: "#c4f1ef",
    on_water: "#eefafa",
    act: "#a5e1e2",
    act_fill: "#a5e1e2",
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

/// A night without a moon: black, graphite rooms, dark steel for what can be pressed. Red says one thing
/// only: active (chosen, on, under way, measured). What is wrong is pale, what needs a look is amber.
const EMBER: Colors = Colors {
    floor: "#0a0a0c",
    floor2: "#050506",
    sun: "#1d090b",
    wall: "#070708",
    rail: "#070708",
    room0: "#131316",
    room1: "#18181b",
    dim: "rgba(0, 0, 0, 0.55)",
    dim2: "rgba(255, 255, 255, 0.11)",
    rim: "rgba(255, 255, 255, 0.05)",
    ink: "#f4f2f1",
    ink2: "#c2bebe",
    ink3: "#a5a1a2",
    ledge0: "#2c2c31",
    ledge1: "#222226",
    ledge_sh: "rgba(0, 0, 0, 0.6)",
    // (one step from `ink`: `relight` knows a colour by its value)
    ledge_ink: "#f5f3f2",
    ledge_ink2: "#c3bfbf",
    ledge_act: "#d8222a",
    knob0: "#f6f4f3",
    knob1: "#cbc7c7",
    knob_ink: "#0a0a0c",
    knob_ink2: "#4e4c51",
    water0: "#7a1a1f",
    water1: "#3d0f12",
    water2: "#1c0709",
    line: "#ff5a52",
    line2: "#ffeae6",
    on_water: "#fff3f0",
    act: "#ff5a52",
    act_fill: "#d8222a",
    act_ink: "#ffffff",
    need: "#ffac26",
    need_soft: "#33230a",
    need_ink: "#1d1200",
    error: "#ffc9bf",
    ok: "#5fb894",
    hot: "#ffab25",
    warm: "#ff8a5c",
    card: "#1b1b1e",
    pop: "#1d1d21",
    well: "#060607",
    heat: ["#4a2426", "#b8342e", "#ffb3a0"],
    family: ["#e5343a", "#f7c9bd", "#8b888c", "#5a1a1f", "#ff8a5c", "#4e4c51"],
};

/// The same black house by the light of a peridot. Green says active, and also that all is well; what is
/// wrong can be a red again (a pale one), what needs a look is a light amber: under the green for every
/// kind of eye. Letters on the green are black.
const PERIDOT: Colors = Colors {
    floor: "#090a09",
    floor2: "#050505",
    sun: "#121d06",
    wall: "#060706",
    rail: "#060706",
    room0: "#121411",
    room1: "#171916",
    dim: "rgba(0, 0, 0, 0.55)",
    dim2: "rgba(255, 255, 255, 0.11)",
    rim: "rgba(255, 255, 255, 0.05)",
    ink: "#f2f4ef",
    ink2: "#bfc4ba",
    ink3: "#a2a89c",
    ledge0: "#2a2d28",
    ledge1: "#20231f",
    ledge_sh: "rgba(0, 0, 0, 0.6)",
    ledge_ink: "#f3f5f0",
    ledge_ink2: "#c0c5bb",
    ledge_act: "#76b900",
    knob0: "#f3f5f0",
    knob1: "#c7ccc2",
    knob_ink: "#090a09",
    knob_ink2: "#4b5047",
    water0: "#3a5a0c",
    water1: "#1f3207",
    water2: "#101b04",
    line: "#a5e02e",
    line2: "#f0fbdd",
    on_water: "#f5fbea",
    act: "#76b900",
    act_fill: "#76b900",
    act_ink: "#0b0f04",
    need: "#ffce5c",
    need_soft: "#33240a",
    need_ink: "#1d1200",
    error: "#ff9d94",
    ok: "#77ba01",
    hot: "#ff9a5e",
    warm: "#ffcf5d",
    card: "#1a1c19",
    pop: "#1d201c",
    well: "#040504",
    heat: ["#4b3a1c", "#c0761f", "#ffd596"],
    family: ["#76b900", "#e1f9ce", "#898a85", "#243406", "#ffc878", "#525350"],
};

/// What only the black looks have: the edge of what can be pressed (3:1 and more on every ground), and
/// the field of what is active: lit from above, below, and under the pointer.
struct Black {
    edge: &'static str,
    face: &'static str,
    foot: &'static str,
    rise: &'static str,
}

const BY_EMBER: Black = Black { edge: "#77757b", face: "#d8222a", foot: "#b8151d", rise: "#e02a30" };
const BY_PERIDOT: Black = Black { edge: "#74796f", face: "#76b900", foot: "#67a300", rise: "#86cc10" };

pub fn colors(look: Look) -> &'static Colors {
    look.of([&DAY, &NIGHT, &EMBER, &PERIDOT])
}

/// The colours the window has now.
pub fn now() -> &'static Colors {
    colors(look())
}

/// Every colour of one look with the same one of another; true: that of letters and signs (some have
/// the same value as a surface by day, and another one by night).
pub fn pairs(from: Look, to: Look) -> Vec<(bool, gdk::RGBA, gdk::RGBA)> {
    let surfaces = |k: &Colors| {
        [k.floor, k.floor2, k.wall, k.rail, k.room0, k.room1, k.dim, k.dim2, k.rim, k.ledge0, k.ledge1, k.ledge_sh, k.water0, k.water1, k.water2, k.act_fill, k.need, k.need_soft, k.error, k.ok, k.hot, k.warm, k.card, k.pop, k.well, k.knob0, k.knob1]
    };
    // (a ledge's first: where two have one value, the room's counts)
    let letters = |k: &Colors| [k.ledge_ink, k.ledge_ink2, k.ink, k.ink2, k.ink3, k.line, k.line2, k.on_water, k.act, k.act_ink, k.need, k.need_ink, k.error, k.ok, k.hot, k.warm];
    let one = |ink: bool| move |(d, n): (&'static str, &'static str)| (ink, rgba(d), rgba(n));
    let (a, b) = (colors(from), colors(to));
    let rooms = in_room(from).into_iter().zip(in_room(to));
    let measures = |k: &Colors| k.heat.into_iter().chain(k.family);
    surfaces(a).into_iter().chain(measures(a)).zip(surfaces(b).into_iter().chain(measures(b))).map(one(false)).chain(letters(a).into_iter().zip(letters(b)).chain(rooms).map(one(true))).collect()
}

pub fn rgba(c: &str) -> gdk::RGBA {
    gdk::RGBA::parse(c).unwrap_or(gdk::RGBA::BLACK)
}

/// The window's tokens.
const IN_ROOM: [&str; 4] = ["act-room", "need-room", "error-room", "ok-room"];

/// `act`, `need`, `error` and `ok` for words in a room.
fn in_room(look: Look) -> [&'static str; 4] {
    let k = colors(look);
    if look.dark() { [k.act, k.need, k.error, k.ok] } else { ["#0b3c46", "#64200d", "#6f150d", "#0e3d1e"] }
}

fn css(look: Look) -> String {
    let (k, black) = (colors(look), look.black());
    let own = if look == Look::Peridot { BY_PERIDOT } else { BY_EMBER };
    let mut s = String::from(":root {\n");
    let mut t = |n: &str, v: &str| s.push_str(&format!("  --{n}: {v};\n"));
    for (n, v) in [("floor", k.floor), ("floor2", k.floor2), ("sun", k.sun), ("wall", k.wall), ("rail", k.rail), ("room0", k.room0), ("room1", k.room1), ("in", k.dim), ("in2", k.dim2), ("rim", k.rim)] {
        t(n, v);
    }
    for (n, v) in [("ledge0", k.ledge0), ("ledge1", k.ledge1), ("ledge-sh", k.ledge_sh), ("ledge-ink", k.ledge_ink), ("ledge-ink2", k.ledge_ink2), ("act", k.act), ("act-ink", k.act_ink), ("on-water", k.on_water), ("water0", k.water0), ("water1", k.water1), ("water2", k.water2), ("line", k.line), ("line2", k.line2)] {
        t(n, v);
    }
    // a room's back wall: by night a lamp stands low in it
    let plain = "linear-gradient(165deg, var(--room0), var(--room1) 78%)";
    t("room", look.of([plain, "radial-gradient(120% 95% at 50% 112%, #694726, transparent 72%), linear-gradient(#22180f, #38271a)", "linear-gradient(var(--room1), var(--room0))", "linear-gradient(var(--room1), var(--room0))"]));
    // (a card is a small room; its picture lies at the top, so the lamp would only blur the words)
    t("tile-bg", look.of([plain, "linear-gradient(#22180f, #46311d)", "linear-gradient(var(--card-bg-color), var(--room1))", "linear-gradient(var(--card-bg-color), var(--room1))"]));
    // a ledge's edge: a lit upper line; in the black looks a thin line all around
    let around = format!("inset 0 0 0 1px {}", own.edge);
    let around_low = format!("inset 0 0 0 1px {}, 0 2px 0 var(--ledge-sh)", own.edge);
    t("edge", own.edge);
    let lit = "inset 0 1px 0 rgba(255,255,255,.22)";
    for (n, d, e) in [("ledge-edge", "inset 0 1px 0 rgba(255,255,255,.35)", around.as_str()), ("ledge-low", "0 2px 0 var(--ledge-sh)", &around_low), ("act-edge", "inset 0 1px 0 rgba(255,255,255,.28)", lit), ("act-edge2", "inset 0 1px 0 rgba(255,255,255,.35)", lit)] {
        t(n, if black { e } else { d });
    }
    // what is active, as a field: lit from above, plain, and under the pointer
    t("act-fill", k.act_fill);
    let (face, rise) = (format!("linear-gradient({}, {})", own.face, own.foot), format!("linear-gradient({}, {})", own.rise, own.foot));
    t("act-face", if black { &face } else { "linear-gradient(color-mix(in srgb, var(--act) 86%, white), var(--act))" });
    t("act-rise", if black { &rise } else { "linear-gradient(color-mix(in srgb, var(--act) 78%, white), var(--act))" });
    t("act-hover", if black { own.rise } else { "color-mix(in srgb, var(--act) 88%, var(--ink))" });
    // on a ledge: a field, its letters, a word and a sign
    for (n, d, e) in [("ledge-act", k.ledge_act, k.ledge_act), ("ledge-act-hover", "#0e4853", own.rise), ("ledge-act-ink", "#fffaf0", k.act_ink), ("ledge-word", k.ledge_act, k.act), ("ledge-sign", k.ledge_act, k.ledge_ink2)] {
        t(n, if black { e } else { d });
    }
    // the stone of a slider and a switch
    for (n, d, e) in [("knob0", k.knob0, k.knob0), ("knob1", k.knob1, k.knob1), ("grip", "rgba(43,29,18,.42)", "rgba(0,0,0,.45)"), ("knob-edge", "rgba(43,29,18,.38)", "rgba(0,0,0,.6)"), ("knob-edge2", "rgba(43,29,18,.45)", "rgba(0,0,0,.6)")] {
        t(n, if black { e } else { d });
    }
    // signs, what leads somewhere, and what is in order: in the black looks not in the colour of what is
    // active, for they are not; and the ring of the keyboard is seen on such a field too
    for (n, d, e) in [("sign", "var(--act)", k.ink2), ("sign-room", "var(--act-room)", k.ink2), ("link", "var(--act)", k.ink), ("link-room", "var(--act-room)", k.ink), ("good", "var(--act)", k.ok), ("good-room", "var(--act-room)", k.ok), ("focus", "var(--acc)", k.ink)] {
        t(n, if black { e } else { d });
    }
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
    for (n, v) in IN_ROOM.iter().zip(in_room(look)) {
        t(n, v);
    }
    for (i, v) in k.family.iter().enumerate() {
        t(&format!("family-{i}"), v);
    }
    // libadwaita's names
    t("accent-color", k.act);
    for n in ["accent-bg-color", "active-toggle-bg-color"] {
        t(n, k.act_fill);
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
    if black {
        // (a field that warns has dark letters: never to be taken for one that is active)
        for (n, v) in [("success", k.ok), ("warning", k.need), ("error", k.error), ("destructive", k.error)] {
            t(&format!("{n}-bg-color"), v);
            t(&format!("{n}-fg-color"), k.floor);
        }
    }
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
            p.load_from_string(&scaled(text, v, look().corner()));
        }
    });
    embers();
    true
}

/// Load a stylesheet whose lengths follow the scale.
pub fn sheet(text: &'static str, priority: u32) {
    let Some(d) = gdk::Display::default() else { return };
    let p = gtk::CssProvider::new();
    p.load_from_string(&scaled(text, u(), look().corner()));
    gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + priority);
    SHEETS.with_borrow_mut(|l| l.push((p, text)));
}

/// The stylesheet with its lengths at scale `u`: rem is the design's measure (letters in points, so
/// that they still follow the desktop's text size), pt and px the old one. Lines up to 2 px stay.
/// `corner`: how round corners are ([`Look::corner`]).
fn scaled(css: &str, u: f64, corner: f64) -> String {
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
                let round = if prop.ends_with("radius") || prop.starts_with("--r-") { corner } else { 1.0 };
                let new = match (&css[end..i], css[start..end].parse::<f64>()) {
                    ("rem", Ok(v)) if letters => Some((v * 12.0 * u, "pt")),
                    ("rem", Ok(v)) => Some((v * 16.0 * u * round, "px")),
                    ("pt", Ok(v)) => Some((v * OLD * u, "pt")),
                    ("px", Ok(v)) if v > 2.0 => Some((v * OLD * u * round, "px")),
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

// -------------------------------------------------------------------------------------- the look

type Turn = std::rc::Rc<dyn Fn(Look)>;

thread_local! {
    static LOOK: Cell<Look> = const { Cell::new(Look::Day) };
    /// a black look was chosen: what is dark is that
    static BLACK: Cell<Option<Look>> = const { Cell::new(None) };
    static BEFORE: RefCell<Option<Turn>> = const { RefCell::new(None) };
    static LOOKS: RefCell<Vec<(u64, Turn)>> = const { RefCell::new(vec![]) };
    static NEXT: Cell<u64> = const { Cell::new(0) };
    /// what only the black looks have (ember.css)
    static OWN: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

/// How the window is lit now.
pub fn look() -> Look {
    LOOK.get()
}

/// One of the looks, or (none) light or dark as the system has it.
pub fn choose(look: Option<Look>) {
    BLACK.set(look.filter(|l| l.black()));
    adw::StyleManager::default().set_color_scheme(match look {
        None => adw::ColorScheme::Default,
        Some(Look::Day) => adw::ColorScheme::ForceLight,
        Some(_) => adw::ColorScheme::ForceDark,
    });
    // (between the dark ones nothing changes for libadwaita)
    settle();
}

fn embers() {
    OWN.with_borrow(|p| {
        if let Some(p) = p {
            let text = if look().black() { scaled(include_str!("ember.css"), u(), look().corner()) } else { String::new() };
            p.load_from_string(&text);
        }
    });
}

/// Take the look that follows from what was chosen and what the system has.
fn settle() {
    let dark = adw::StyleManager::default().is_dark();
    let new = if !dark { Look::Day } else { BLACK.get().unwrap_or(Look::Night) };
    if TOKENS.with_borrow(Option::is_none) {
        LOOK.set(new);
        return;
    }
    if new == look() {
        return;
    }
    // (what the window looks like now is still to be had)
    if let Some(f) = BEFORE.with_borrow(Clone::clone) {
        f(new);
    }
    let round = look().corner() != new.corner();
    LOOK.set(new);
    TOKENS.with_borrow(|p| p.iter().for_each(|p| p.load_from_string(&css(new))));
    if round {
        SHEETS.with_borrow(|l| l.iter().for_each(|(p, text)| p.load_from_string(&scaled(text, u(), new.corner()))));
        embers();
    }
    let l: Vec<Turn> = LOOKS.with_borrow(|l| l.iter().map(|x| x.1.clone()).collect());
    for f in l {
        f(new);
    }
}

/// Put the colours on and follow what was chosen, and the system.
pub fn start() {
    let sm = adw::StyleManager::default();
    settle();
    if let Some(d) = gdk::Display::default() {
        let own = |priority: u32| {
            let p = gtk::CssProvider::new();
            gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + priority);
            p
        };
        // above style.css and style-dark.css
        let p = own(13);
        p.load_from_string(&css(look()));
        TOKENS.set(Some(p));
        // above every page's own
        OWN.set(Some(own(20)));
        embers();
    }
    sm.connect_dark_notify(|_| settle());
}

/// Hear that the look changes before the colours do.
pub fn before_turn(f: impl Fn(Look) + 'static) {
    BEFORE.set(Some(std::rc::Rc::new(f)));
}

/// Heard as long as this is kept.
pub struct Heard(u64);

impl Drop for Heard {
    fn drop(&mut self) {
        let _ = LOOKS.try_with(|l| l.try_borrow_mut().map(|mut l| l.retain(|x| x.0 != self.0)));
    }
}

/// Hear every change of the look, when the colours are there already.
pub fn on_look(f: impl Fn(Look) + 'static) -> Heard {
    let n = NEXT.replace(NEXT.get() + 1);
    LOOKS.with_borrow_mut(|l| l.push((n, std::rc::Rc::new(f))));
    Heard(n)
}

/// A colour of a drawing, as a black look lets it be seen: what is warm (and what is green, by a
/// peridot) goes to its colour, the rest to ash. By day and by night, and where there is no colour in it,
/// it stays.
pub fn seen(c: gdk::RGBA) -> gdk::RGBA {
    if look().black() { by_glow(&c, look()) } else { c }
}

fn by_glow(c: &gdk::RGBA, look: Look) -> gdk::RGBA {
    let [l, a, b] = crate::sunset::lab(c);
    let (much, hue) = (a.hypot(b), b.atan2(a).to_degrees());
    let (mid, wide, to) = if look == Look::Peridot { (90.0, 65.0, 126.0_f64) } else { (50.0, 45.0, 27.0) };
    // 1 for red to yellow (to green), 0 for the others
    let near = 1.0 - ((hue - mid).abs() - wide).clamp(0.0, 25.0) / 25.0;
    // (cream and sand have little colour: they become ash; strong ones become the look's)
    let red = near * crate::sunset::rise(0.05, 0.13, much);
    let m = much * (0.12 + 0.98 * red);
    let to = to.to_radians();
    let [r, g, b] = crate::sunset::rgb([l * (0.90 + 0.04 * red), m * to.cos(), m * to.sin()]).map(|v| v as f32);
    gdk::RGBA::new(r, g, b, c.alpha())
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
    fn every_look_is_readable() {
        for dark in Look::ALL {
            let k = colors(dark);
            for (g, ground) in [("floor", k.floor), ("floor2", k.floor2), ("sun", k.sun), ("rail", k.rail), ("room0", k.room0), ("room1", k.room1), ("card", k.card), ("pop", k.pop), ("well", k.well)] {
                for (n, ink) in [("ink", k.ink), ("ink2", k.ink2), ("ink3", k.ink3)] {
                    let c = contrast(ink, ground);
                    assert!(c >= 4.5, "{dark:?}: {n} {ink} on {g} {ground}: {c:.2}");
                }
            }
            for (g, ground) in [("floor", k.floor), ("sun", k.sun), ("room1", k.room1), ("card", k.card), ("pop", k.pop)] {
                for (n, ink) in [("act", k.act), ("need", k.need), ("error", k.error), ("ok", k.ok)] {
                    let c = contrast(ink, ground);
                    assert!(c >= 4.5, "{dark:?}: {n} {ink} on {g} {ground}: {c:.2}");
                }
            }
            for (n, ink) in IN_ROOM.iter().zip(in_room(dark)) {
                for ground in [k.room0, k.room1, k.well] {
                    let c = contrast(ink, ground);
                    assert!(c >= 4.5, "{dark:?}: {n} {ink} on {ground}: {c:.2}");
                }
            }
            for w in [k.water0, k.water1, k.water2] {
                assert!(contrast(k.line2, w) >= 4.5, "line2 on {w}");
            }
            for l in [k.ledge0, k.ledge1] {
                assert!(contrast(k.ledge_ink2, l) >= 4.5);
            }
            for w in [k.water0, k.water1, k.water2] {
                assert!(contrast(k.on_water, w) >= 4.5, "{w}");
            }
            assert!(contrast(k.act_ink, k.act_fill) >= 4.5 && contrast(k.need_ink, k.need) >= 4.5);
        }
    }

    /// The third look has more to keep than the other two.
    #[test]
    fn embers_are_clear() {
        let k = &EMBER;
        let grounds = [k.floor, k.floor2, k.sun, k.rail, k.room0, k.room1, k.card, k.pop, k.well, k.ledge0, k.ledge1];
        for g in grounds {
            assert!(contrast(k.ink, g) >= 7.0 && contrast(k.ledge_ink, g) >= 7.0, "body text on {g}");
            for c in [k.ink2, k.ink3, k.act, k.need, k.error, k.ok] {
                assert!(contrast(c, g) >= 4.5, "{c} on {g}: {:.2}", contrast(c, g));
            }
            assert!(contrast(BY_EMBER.edge, g) >= 3.0, "the edge on {g}: {:.2}", contrast(BY_EMBER.edge, g));
            // (what is under the pointer gets a lighter ledge: its red field has the light line then)
            assert!(contrast(k.act_fill, g) >= if g == k.ledge0 { 2.7 } else { 3.0 }, "a red field on {g}: {:.2}", contrast(k.act_fill, g));
        }
        for c in ["#d8222a", "#e02a30", "#b8151d"] {
            assert!(contrast(k.act_ink, c) >= 4.5, "white on {c}");
        }
        for c in [k.error, k.need, k.ok] {
            assert!(contrast(k.floor, c) >= 7.0, "dark letters on {c}");
        }
        assert!(contrast(k.need, k.need_soft) >= 4.5);
        // each surface is a step above the one below
        for w in [k.well, k.floor, k.room0, k.room1, k.card, k.ledge1, k.ledge0].windows(2) {
            assert!(lum(w[1]) > lum(w[0]), "{} over {}", w[1], w[0]);
        }
    }

    /// Red is what is active; wrong, heed and good are other colours, for every kind of eye.
    #[test]
    fn by_embers_nothing_wrong_is_red() {
        let k = &EMBER;
        let l = [k.act, k.error, k.need, k.ok, k.ink];
        for (i, a) in l.iter().enumerate() {
            for b in &l[i + 1..] {
                assert!(apart(a, b) >= 8.0, "{a} and {b}: {:.1}", apart(a, b));
            }
        }
        // and a plate that warns is far lighter than one that is active
        for c in [k.error, k.need] {
            assert!(contrast(c, k.act_fill) >= 2.5, "{c}");
        }
    }

    #[test]
    fn the_green_look_is_clear() {
        let k = &PERIDOT;
        for g in [k.floor, k.floor2, k.sun, k.rail, k.room0, k.room1, k.card, k.pop, k.well, k.ledge0, k.ledge1] {
            assert!(contrast(k.ink, g) >= 7.0 && contrast(k.ledge_ink, g) >= 7.0, "body text on {g}");
            for c in [k.ink2, k.ink3, k.ledge_ink2, k.act, k.act_fill, k.need, k.error, k.ok] {
                assert!(contrast(c, g) >= 4.5, "{c} on {g}: {:.2}", contrast(c, g));
            }
            assert!(contrast(BY_PERIDOT.edge, g) >= 3.0, "the edge on {g}: {:.2}", contrast(BY_PERIDOT.edge, g));
        }
        for c in [BY_PERIDOT.face, BY_PERIDOT.foot, BY_PERIDOT.rise] {
            assert!(contrast(k.act_ink, c) >= 4.5, "letters on {c}");
        }
        for c in [k.error, k.need, k.ok] {
            assert!(contrast(k.floor, c) >= 7.0, "dark letters on {c}");
        }
        for w in [k.well, k.floor, k.room0, k.room1, k.card, k.ledge1, k.ledge0].windows(2) {
            assert!(lum(w[1]) > lum(w[0]), "{} over {}", w[1], w[0]);
        }
        // active, wrong and heed are told apart by every kind of eye
        let l = [k.act, k.error, k.need, k.ink];
        for (i, a) in l.iter().enumerate() {
            for b in &l[i + 1..] {
                assert!(apart(a, b) >= 8.0, "{a} and {b}: {:.1}", apart(a, b));
            }
        }
    }

    #[test]
    fn drawings_take_the_green_too() {
        for c in ["#17707c", "#5f8794", "#efe2cf", "#ffffff", "#20242a"] {
            let [_, a, b] = crate::sunset::lab(&by_glow(&rgba(c), Look::Peridot));
            assert!(a.hypot(b) < 0.02, "{c} is ash");
        }
        for c in ["#c4532a", "#e0a23c", "#5a8f2f"] {
            let [_, a, b] = crate::sunset::lab(&by_glow(&rgba(c), Look::Peridot));
            assert!(a < -0.03 && b > 0.04, "{c} is green");
        }
    }

    #[test]
    fn drawings_lose_what_does_not_fit_the_embers() {
        for c in ["#17707c", "#5f8794", "#2f8a55", "#efe2cf", "#ffffff", "#20242a"] {
            let [_, a, b] = crate::sunset::lab(&by_glow(&rgba(c), Look::Ember));
            assert!(a.hypot(b) < 0.02, "{c} is ash");
        }
        for c in ["#c4532a", "#e0a23c"] {
            let [_, a, b] = crate::sunset::lab(&by_glow(&rgba(c), Look::Ember));
            assert!(a > 0.05 && a > b, "{c} is red");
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
        for dark in Look::ALL {
            let k = colors(dark);
            for (i, a) in k.family.iter().enumerate() {
                for (j, b) in k.family.iter().enumerate().skip(i + 1) {
                    let least = if j == i + 1 { 15.0 } else { 9.95 };
                    let d = apart(a, b);
                    assert!(d >= least, "{dark:?}: {a} and {b}: {d:.1}");
                }
            }
            // the fields of a temperature's scale lie beside each other
            for w in k.heat.windows(2) {
                assert!(apart(w[0], w[1]) >= 12.0, "{dark:?}: {} and {}: {:.1}", w[0], w[1], apart(w[0], w[1]));
            }
        }
    }

    #[test]
    fn lengths_follow_the_scale() {
        assert_eq!(scaled("a { padding: 1rem .5rem; }", 2.0, 1.0), "a { padding: 32.00px 16.00px; }");
        assert_eq!(scaled("a { font-size: 1rem }", 1.5, 1.0), "a { font-size: 18.00pt }");
        assert_eq!(scaled(":root{--fs-body: 10pt;}", 1.0, 1.0), ":root{--fs-body: 10.80pt;}");
        // corners can be sharper; a circle stays one
        assert_eq!(scaled("a { border-radius: 1rem; min-width: 1rem } b { border-radius: 50% }", 1.0, 0.5), "a { border-radius: 8.00px; min-width: 16.00px } b { border-radius: 50% }");
        // hairlines, colours, percentages, names and comments stay as they are
        let same = "/* 12px */ .a2px { border: 1px solid #1c1c1c; margin: 0 -1.5px; width: 50%; color: var(--ink-2); opacity: .5; }";
        assert_eq!(scaled(same, 2.0, 1.0), same);
        assert_eq!(scaled("a { margin: 0 -14px; }", 1.0, 1.0), "a { margin: 0 -15.12px; }");
        assert_eq!(scaled("a { width: calc(100% - 10px) }", 1.0, 1.0), "a { width: calc(100% - 10.80px) }");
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
