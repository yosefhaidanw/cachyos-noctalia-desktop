//! How a widget looks, whatever it shows: its background, the colours on it, its letters. Made once for
//! all of them: `of()` turns a widget's settings into what is drawn with, and `opts()` are the choices
//! the arranging screen offers for it (arrange/options.rs).
//!
//! - **Background** (`card`): none, faint, glass, light, white, dark, black, or a colour of one's own
//!   ("#RRGGBB"); `strength` (percent: see-through … solid), `corner` (design units), `edge`.
//! - **Colours**: `ink` the words, `color` what stands out (bars, hands, the chosen day). Where
//!   the words are all there is (a clock, a date, a note), `color` is theirs, as it always was.
//! - **Letters**: `font`, `weight`, `size`, `shade` (the shadow behind them).
//!
//! What nobody chose follows its background: on a light one the words turn dark and the theme's colour is
//! darkened until it can be read. Glass, dark and none are looks from before: they stay as they were,
//! to the pixel, but for what could not be read at all.
use crate::card::Theme;
use crate::widgets::{Input, Item, Opt};
use gtk::{gdk, graphene, gsk, prelude::*};

type Pick = &'static [(&'static str, &'static str, &'static str)];

const fn pick(key: &'static str, en: &'static str, ar: &'static str, of: Pick) -> Opt {
    Opt { key, en, ar, input: Input::Pick(of) }
}

const CARD_EN: &str = "Background";
const CARD_AR: &str = "الخلفية";
pub const GLASS: Opt = Opt { key: "card", en: CARD_EN, ar: CARD_AR, input: Input::Card("glass") };
pub const BARE: Opt = Opt { key: "card", en: CARD_EN, ar: CARD_AR, input: Input::Card("none") };
/// (value, English, Arabic), in the order they are offered
pub const CARDS: Pick = &[
    ("none", "None", "بلا"), ("faint", "Faint", "خفيفة"), ("glass", "Glass", "زجاج"), ("light", "Light", "فاتحة"),
    ("white", "White", "بيضاء"), ("dark", "Dark", "داكنة"), ("black", "Black", "سوداء"),
];
pub const STRENGTH: Opt = Opt { key: "strength", en: "How solid", ar: "درجة الظهور", input: Input::Scale(0, 100, 5) };
pub const CORNER: Opt = Opt { key: "corner", en: "Corners", ar: "الزوايا", input: Input::Scale(0, 60, 2) };
pub const EDGE: Opt = pick("edge", "Edge", "الحافة", &[("", "Soft", "ناعمة"), ("line", "Line", "خط"), ("deep", "Deep shadow", "ظل عميق"), ("no", "None", "بلا")]);

pub const FONT: Opt = Opt { key: "font", en: "Font", ar: "الخط", input: Input::Font(false) };
/// (the four looks of "style" are the first in its list)
pub const FONTS: Opt = Opt { key: "font", en: "Font", ar: "الخط", input: Input::Font(true) };
pub const WEIGHT: Opt = pick("weight", "Thickness", "السماكة", &[("", "As it is", "كما هو"), ("light", "Thin", "رفيع"), ("normal", "Normal", "عادي"), ("medium", "Medium", "متوسط"), ("bold", "Bold", "عريض"), ("black", "Heavy", "ثقيل")]);
pub const SIZE: Opt = pick("size", "Text size", "حجم النص", &[("m", "Normal", "عادي"), ("s", "Small", "صغير"), ("l", "Large", "كبير")]);
pub const SIZES: Opt = pick("size", "Text size", "حجم النص", &[("m", "Normal", "عادي"), ("s", "Small", "صغير"), ("l", "Large", "كبير"), ("xl", "Very large", "كبير جدًا")]);
/// (a line that is as large as its box allows)
pub const FILL: Opt = pick("size", "Text size", "حجم النص", &[("m", "Fills its box", "يملأ الإطار"), ("s", "Smaller", "أصغر"), ("xs", "Small", "صغير")]);
pub const SIDE: Opt = pick("align", "Position", "الموضع", &[("center", "Middle", "الوسط"), ("left", "Left", "اليسار"), ("right", "Right", "اليمين")]);
pub const SHADE: Opt = pick("shade", "Shadow behind the text", "ظل خلف النص", &[("", "As it is", "كما هو"), ("no", "None", "بلا"), ("soft", "Soft", "ناعم"), ("strong", "Strong", "قوي")]);
pub const LANG: Opt = pick("lang", "Language", "اللغة", &[("", "As the Studio", "كالاستوديو"), ("en", "English", "الإنجليزية"), ("ar", "Arabic", "العربية")]);
/// (those that were always English)
pub const LANG_EN: Opt = pick("lang", "Language", "اللغة", &[("en", "English", "الإنجليزية"), ("ar", "Arabic", "العربية")]);
pub const DIGITS: Opt = pick("digits", "Digits", "الأرقام", &[("", "123", "123"), ("east", "١٢٣", "١٢٣")]);

macro_rules! colors {
    ($name:ident: $($first:expr),+) => {
        pub const $name: Pick = &[
            $($first,)+
            ("#F6EFE4", "Cream", "كريمي"),
            ("#F2C46D", "Sand", "رملي"),
            ("#F08F7A", "Coral", "مرجاني"),
            ("#8FD3A8", "Green", "أخضر"),
            ("#7FD0E0", "Turquoise", "فيروزي"),
            ("#9DB8FF", "Blue", "أزرق"),
            ("#D5A6F2", "Violet", "بنفسجي"),
            ("#15171B", "Black", "أسود"),
        ];
    };
}
// (the first is what a widget has by itself; "white" is white until it lies on something light)
colors!(COLORS_WHITE: ("white", "By itself: light or dark", "تلقائي: فاتح أو داكن"), ("#F7F7FA", "White", "أبيض"), ("accent", "Theme's", "لون السمة"));
colors!(COLORS_ACCENT: ("accent", "Theme's", "لون السمة"), ("white", "White", "أبيض"));
colors!(COLORS_INK: ("", "By itself: light or dark", "تلقائي: فاتح أو داكن"), ("#F7F7FA", "White", "أبيض"), ("accent", "Theme's", "لون السمة"));
pub const PAPER: Opt = Opt { key: "paper", en: "The paper's colour", ar: "لون الورق", input: Input::Color(&[("", "White paper", "ورق أبيض"), ("#F3E6CC", "Old paper", "ورق قديم"), ("#1E2026", "Black", "أسود"), ("#D9C7B0", "Sand", "رملي"), ("#B9C9BE", "Sage", "أخضر هادئ"), ("#C3CDE0", "Pale blue", "أزرق فاتح")]) };
colors!(COLORS_SONG: ("", "The song's", "لون الأغنية"), ("accent", "Theme's", "لون السمة"), ("white", "White", "أبيض"));
pub const TEXT_COLOR: Opt = Opt { key: "color", en: "Text colour", ar: "لون النص", input: Input::Color(COLORS_WHITE) };
/// (a text that has the theme's colour by itself)
pub const TEXT_ACCENT: Opt = Opt { key: "color", en: "Text colour", ar: "لون النص", input: Input::Color(COLORS_ACCENT) };
pub const ACCENT: Opt = Opt { key: "color", en: "Accent colour", ar: "اللون المميز", input: Input::Color(COLORS_ACCENT) };
pub const SONG: Opt = Opt { key: "color", en: "Colour", ar: "اللون", input: Input::Color(COLORS_SONG) };
pub const INK: Opt = Opt { key: "ink", en: "Text colour", ar: "لون النص", input: Input::Color(COLORS_INK) };
pub const SMALL_INK: Opt = Opt { key: "ink", en: "Colour of the small text", ar: "لون النص الصغير", input: Input::Color(COLORS_INK) };

/// The parts of the options panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Content,
    Text,
    Colours,
    Background,
}

impl Part {
    pub const ALL: [Part; 4] = [Part::Content, Part::Text, Part::Colours, Part::Background];

    pub fn name(self) -> &'static str {
        match self {
            Part::Content => crate::i18n::t("Content", "المحتوى"),
            Part::Text => crate::i18n::t("Text", "النص"),
            Part::Colours => crate::i18n::t("Colours", "الألوان"),
            Part::Background => crate::i18n::t("Background", "الخلفية"),
        }
    }

    pub fn of(o: &Opt) -> Part {
        match (o.key, &o.input) {
            ("card" | "strength" | "corner" | "edge", _) => Part::Background,
            (_, Input::Color(_)) => Part::Colours,
            ("weight" | "size" | "align" | "shade" | "digits" | "lang", _) | (_, Input::Font(_)) => Part::Text,
            _ => Part::Content,
        }
    }
}

/// Is this a colour of one's own? ("#RRGGBB"; it may come in a file from somebody else)
pub fn is_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn is_card(s: &str) -> bool {
    is_hex(s) || CARDS.iter().any(|c| c.0 == s)
}

// ───────────────────────────── colours that can be read

fn lum(c: [f64; 3]) -> f64 {
    let l = |v: f64| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])
}

/// 1 … 21, as WCAG counts it (4.5 is enough for a text, 3 for a large one or a mark).
pub fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (a, b) = (lum(a), lum(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

/// Hue (0..360), saturation, lightness.
pub fn hsl([r, g, b]: [f64; 3]) -> (f64, f64, f64) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((max + min) / 2.0, max - min);
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let h = if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h * 60.0, d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6), l)
}

pub fn hex(c: [f64; 3]) -> String {
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}

const LIGHT: [f64; 3] = [0.965, 0.945, 0.92];
const DARK: [f64; 3] = [0.085, 0.09, 0.11];

/// What the words lie on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub c: [f64; 3],
    /// a look of this version: all on it is made to be read. One from before is only helped where it
    /// could not be read at all
    pub new: bool,
    /// the wallpaper itself
    pub bare: bool,
    /// … which is known, also under a background
    pub under: Option<[f64; 3]>,
}

/// A box made smaller on all sides.
pub fn inset([x, y, w, h]: [f64; 4], m: f64) -> [f64; 4] {
    [x + m, y + m, (w - 2.0 * m).max(1.0), (h - 2.0 * m).max(1.0)]
}

/// Dark or light, for all that is written on this.
fn ink_on(g: [f64; 3]) -> [f64; 3] {
    let best = |of: [[f64; 3]; 2]| if contrast(of[0], g) > contrast(of[1], g) { of[0] } else { of[1] };
    let soft = best([DARK, LIGHT]);
    // (on a middling colour only black or white itself is enough)
    if contrast(soft, g) >= 4.5 { soft } else { best([[0.0; 3], [1.0; 3]]) }
}

impl Theme {
    /// A colour nobody chose, on this widget's ground: itself, or as much darker or lighter as it takes.
    pub fn fit(&self, c: [f64; 3]) -> [f64; 3] {
        self.fit_from(c, 1.5)
    }

    /// `bare`: how clear it is on the wallpaper itself when it is left as it is.
    fn fit_from(&self, c: [f64; 3], bare: f64) -> [f64; 3] {
        let Some(g) = self.ground else { return c };
        if contrast(c, g.c) >= if g.new { 4.5 } else if g.bare { bare } else { 2.0 } {
            return c;
        }
        let (h, s, l) = hsl(c);
        let to = if lum(ink_on(g.c)) < 0.2 { 0.0 } else { 1.0 };
        (1..=20).map(|k| crate::visual::hsl_to_rgb(h, s, l + (to - l) * k as f64 / 20.0)).find(|c| contrast(*c, g.c) >= if g.new { 4.5 } else { 3.0 }).unwrap_or([to; 3])
    }

    /// The same for a line of a chart or a large number, one of several told apart by their colours: it stays
    /// a colour, also where only black or white would be as clear as small words have to be.
    pub fn tone(&self, c: [f64; 3]) -> [f64; 3] {
        let f = self.fit_from(c, 2.0);
        let ((h, s, _), l) = (hsl(c), hsl(f).2);
        if self.ground.is_some() && !(0.16..=0.86).contains(&l) { crate::visual::hsl_to_rgb(h, s, l.clamp(0.16, 0.86)) } else { f }
    }

    /// The words' colour: the one that was chosen, or `usual` if it can be read here.
    pub fn words(&self, usual: [f64; 3]) -> [f64; 3] {
        if let Some(i) = self.ink {
            return i;
        }
        let Some(g) = self.ground else { return usual };
        let is = contrast(usual, g.c);
        if is >= if g.new { 7.0 } else if g.bare { 1.7 } else { 3.0 } {
            return usual;
        }
        let c = ink_on(g.c);
        if contrast(c, g.c) > is { c } else { usual }
    }

    /// The words that lie beside the background, on the wallpaper.
    pub fn words_below(&self) -> [f64; 3] {
        let bare = |c| Ground { c, new: false, bare: true, under: None };
        self.ink.unwrap_or_else(|| Theme { ground: self.ground.and_then(|g| g.under).map(bare), ..self.clone() }.words(LIGHT))
    }

    /// How much the fainter words are helped: on a ground of a middling colour even the full ink is near.
    pub fn lift(&self) -> f64 {
        self.ground.filter(|g| g.new).map_or(0.0, |g| ((11.0 - contrast(self.fg, g.c)) / 6.0).clamp(0.0, 0.85))
    }

    /// Black or white, for a sign on a patch of this colour.
    pub fn on(c: [f64; 3]) -> [f64; 3] {
        if c.iter().sum::<f64>() > 1.5 { [0.07; 3] } else { [1.0; 3] }
    }
}

/// The shadow behind words.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Shade {
    /// where a widget has one by itself
    #[default]
    Usual,
    No,
    Soft,
    Strong,
}

// ───────────────────────────── the background

#[derive(Clone, Copy, Debug, PartialEq)]
enum Edge {
    Soft,
    Line([f64; 3]),
    Deep,
    No,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Back {
    tint: [f64; 3],
    pub alpha: f64,
    /// design units; None: as the widget has it
    pub corner: Option<f64>,
    edge: Edge,
}

/// A widget's settings as they are drawn.
#[derive(Clone, Debug)]
pub struct Look {
    /// the theme with this widget's colours in it
    pub th: Theme,
    pub back: Option<Back>,
    pub shade: Shade,
    /// what the main colour comes to
    pub color: [f64; 3],
}

/// The tint of a background and how solid it is by itself.
fn kind(card: &str, th: &Theme) -> Option<([f64; 3], f64)> {
    Some(match card {
        "faint" => (th.surface, 0.28),
        "glass" => (th.surface, 0.60),
        "light" => ([0.93, 0.935, 0.95], 0.74),
        "white" => ([1.0; 3], 0.97),
        "dark" => ([0.03, 0.03, 0.04], 0.66),
        "black" => ([0.0; 3], 0.94),
        c => (crate::visual::hex_rgb(c).filter(|_| is_hex(c))?, 0.92),
    })
}

/// How solid the background is by itself (percent), and how round (design units): what the sliders stand at
/// when nothing was chosen.
pub fn usual(i: &Item, key: &str) -> i32 {
    match key {
        "strength" => {
            let th = Theme { surface: [0.0; 3], fg: [1.0; 3], accent: [1.0; 3], ink: None, ground: None };
            kind(i.get("card"), &th).map_or(0, |k| (k.1 * 100.0).round() as i32)
        }
        "corner" if i.kind == "andalus:gauge" && i.get("style") == "pill" => 32,
        "corner" if i.kind == "andalus:analog" => 60,
        "corner" => 24,
        _ => 0,
    }
}

pub fn number(i: &Item, key: &str) -> Option<f64> {
    i.settings.get(key)?.as_str()?.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Does this choice do anything as the widget is now? (one that does not is there, but cannot be used)
pub fn counts(i: &Item, key: &str) -> bool {
    match key {
        // (a picture without a background has them itself)
        "edge" | "corner" if ["andalus:picture", "andalus:slides"].contains(&i.kind.as_str()) && i.get("card") == "none" => key == "edge" || i.get("shape").is_empty(),
        "strength" | "edge" => i.get("card") != "none",
        "corner" => i.get("card") != "none" && i.get("shape") != "circle",
        "paper" => i.get("shape") == "paper",
        "moon" => i.kind == "andalus:hijri" || !i.get("era").is_empty(),
        "first" => i.kind != "andalus:progress" || ["all", "week"].contains(&i.get("what")),
        // (a dial with lines has none)
        "digits" => i.kind != "andalus:analog" || i.get("style") == "numbers",
        "font" | "weight" | "size" => i.kind != "andalus:analog" || i.get("style") == "numbers",
        "hours" => !(i.kind == "andalus:world" && i.get("style") == "hands"),
        _ => true,
    }
}

/// Are the words all there is, so that "color" is theirs?
pub fn is_words(i: &Item) -> bool {
    crate::widgets::opts_of(&i.kind).is_some_and(|d| d.all().any(|o| o.key == "color" && [TEXT_COLOR.en, TEXT_ACCENT.en].contains(&o.en)))
}

fn named(v: &str, th: &Theme) -> Option<[f64; 3]> {
    match v {
        "" => None,
        "accent" => Some(th.accent),
        "white" => Some([0.97, 0.97, 0.98]),
        h => crate::visual::hex_rgb(h),
    }
}

/// `under`: the wallpaper's colour where the widget lies, when it is known.
pub fn of(i: &Item, th: &Theme, under: Option<[f64; 3]>) -> Look {
    let card = i.get("card");
    let words = is_words(i);
    let strength = number(i, "strength").map(|v| (v / 100.0).clamp(0.0, 1.0));
    let back = kind(card, th).map(|(tint, usual)| Back {
        tint,
        alpha: strength.unwrap_or(usual),
        corner: number(i, "corner").map(|v| v.clamp(0.0, 200.0)),
        edge: match i.get("edge") {
            "line" => Edge::Line(named(i.get("color"), th).unwrap_or(th.accent)),
            "deep" => Edge::Deep,
            "no" => Edge::No,
            _ => Edge::Soft,
        },
    });
    // (those that had no glass before have no look to keep)
    let had = ["day", "wave", "glass", "picture", "leaf", "hijri", "prayer", "progress", "words", "launch", "slides", "verse", "spaced", "clear"].iter().all(|k| i.kind.strip_prefix(crate::widgets::PREFIX) != Some(k));
    let new = back.is_some() && (strength.is_some() || !had || !["glass", "dark"].contains(&card));
    let ground = match &back {
        Some(b) => Some(mix(under.unwrap_or([0.16; 3]), b.tint, b.alpha)),
        None => under,
    };
    let mut t = Theme { ink: named(i.get("ink"), th), ground: ground.map(|c| Ground { c, new, bare: back.is_none(), under }), ..th.clone() };
    let color = match i.get("color") {
        // (a bare one has its shadow: only on what is nearly white it cannot be seen)
        "white" if words && back.is_none() => match ground {
            Some(g) if contrast([0.97, 0.97, 0.98], g) < 1.3 => DARK,
            _ => [0.97, 0.97, 0.98],
        },
        "white" if words => Theme { ink: None, ..t.clone() }.words([0.97, 0.97, 0.98]),
        "accent" | "" => t.fit(th.accent),
        h => named(h, th).unwrap_or(th.accent),
    };
    let usual = if card == "black" || card == "dark" && new { LIGHT } else { th.fg };
    t.fg = if back.is_none() && ground.is_none() { t.ink.unwrap_or(th.fg) } else { t.words(usual) };
    if !words {
        t.accent = color;
    }
    let shade = match i.get("shade") {
        "no" => Shade::No,
        "soft" => Shade::Soft,
        "strong" => Shade::Strong,
        // the wallpaper shows through, or the words lie on it alone and had to change
        _ if back.as_ref().is_some_and(|b| new && b.alpha < 0.45) => Shade::Soft,
        // (on a light background a dark one only makes the words muddy)
        _ if new && ground.is_some_and(|g| contrast(DARK, g) > contrast(LIGHT, g)) => Shade::No,
        _ if back.is_none() && !words && t.ink.is_none() && ground.is_some_and(|g| contrast(LIGHT, g) < 1.7) => Shade::Soft,
        _ => Shade::Usual,
    };
    Look { th: t, back, shade, color }
}

impl Back {
    /// Draw it. `radius`: the widget's own corners; `s`: pixels for a design unit in it.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, snap: &gtk::Snapshot, wall: Option<&gdk::Texture>, screen: [f64; 4], [x, y, w, h]: [f64; 4], radius: f64, s: f64) {
        let own = self.corner.map_or(radius, |c| c * s);
        let rr = |dy: f64| gsk::RoundedRect::from_rect(graphene::Rect::new(x as f32, (y + dy) as f32, w as f32, h as f32), own.min(w / 2.0).min(h / 2.0) as f32);
        let fill = |r: &gsk::RoundedRect, c: gdk::RGBA| {
            snap.push_rounded_clip(r);
            snap.append_color(&c, r.bounds());
            snap.pop();
        };
        // (what is hardly there has hardly a shadow, and nothing is blurred behind it)
        let there = (self.alpha / 0.2).min(1.0);
        if there < 1.0 {
            snap.push_opacity(there);
        }
        let shadow = match self.edge {
            Edge::Soft | Edge::Line(_) => Some((0.75, 0.25, 0.22)),
            Edge::Deep => Some((1.35, 0.55, 0.55)),
            Edge::No => None,
        };
        if let Some((blur, down, dark)) = shadow {
            // (it does not go when the corners do)
            snap.push_blur(radius * blur);
            fill(&rr(radius * down), crate::card::rgba([0.0; 3], dark));
            snap.pop();
        }
        let r = rr(0.0);
        if let Some(t) = wall.filter(|_| self.alpha < 0.995) {
            snap.push_rounded_clip(&r);
            crate::widgets::cover(snap, t.upcast_ref(), screen);
            snap.pop();
        }
        fill(&r, crate::card::rgba(self.tint, self.alpha / there.max(0.01)));
        match self.edge {
            Edge::Line(c) => snap.append_border(&r, &[(2.0 * s).max(1.0) as f32; 4], &[crate::card::rgba(c, 0.9); 4]),
            Edge::No => {}
            _ => snap.append_border(&r, &[1.0; 4], &[crate::card::rgba([1.0; 3], 0.08); 4]),
        }
        if there < 1.0 {
            snap.pop();
        }
    }
}

// ───────────────────────────── the wallpaper under it

/// The wallpaper, blurred: what is seen through the glass, and how light it is where.
#[derive(Clone)]
pub struct Wall {
    pub tex: gdk::Texture,
    grid: Grid,
}

const GRID: (usize, usize) = (32, 18);

#[derive(Clone, Default)]
pub struct Grid(Vec<[f32; 3]>);

impl Grid {
    /// From RGB bytes.
    pub fn of(px: &[u8], w: usize, h: usize) -> Grid {
        if w < GRID.0 || h < GRID.1 || px.len() < w * h * 3 {
            return Grid::default();
        }
        let at = |c: usize, r: usize| {
            // (it is blurred: the middle of each field speaks for it)
            let k = ((r * 2 + 1) * h / (GRID.1 * 2) * w + (c * 2 + 1) * w / (GRID.0 * 2)) * 3;
            [px[k], px[k + 1], px[k + 2]].map(|v| v as f32 / 255.0)
        };
        Grid((0..GRID.1).flat_map(|r| (0..GRID.0).map(move |c| (c, r))).map(|(c, r)| at(c, r)).collect())
    }

    /// The mean under a box on a screen.
    pub fn under(&self, [x, y, w, h]: [f64; 4], [sx, sy, sw, sh]: [f64; 4]) -> Option<[f64; 3]> {
        if self.0.is_empty() {
            return None;
        }
        // (as `cover` lays it: 16:9, its middle kept)
        let k = (sw / 16.0).max(sh / 9.0);
        let (dw, dh) = (16.0 * k, 9.0 * k);
        let (ox, oy) = (sx + (sw - dw) / 2.0, sy + (sh - dh) / 2.0);
        let part = |a: f64, o: f64, d: f64, n: usize| (((a - o) / d * n as f64).floor().max(0.0) as usize).min(n - 1);
        let (c0, c1) = (part(x, ox, dw, GRID.0), part(x + w, ox, dw, GRID.0));
        let (r0, r1) = (part(y, oy, dh, GRID.1), part(y + h, oy, dh, GRID.1));
        let (mut sum, mut n) = ([0.0; 3], 0.0);
        for r in r0..=r1 {
            for c in c0..=c1 {
                let v = self.0[r * GRID.0 + c];
                (0..3).for_each(|k| sum[k] += v[k] as f64);
                n += 1.0;
            }
        }
        Some(sum.map(|v| v / n))
    }
}

impl Wall {
    /// Of what `stage::blurred` makes.
    pub fn new((px, w, h): (Vec<u8>, u32, u32)) -> Wall {
        let grid = Grid::of(&px, w as usize, h as usize);
        Wall { tex: crate::desk::texture((px, w, h)), grid }
    }

    pub fn under(&self, r: [f64; 4], screen: [f64; 4]) -> Option<[f64; 3]> {
        self.grid.under(r, screen)
    }
}

// ───────────────────────────── one look for all

/// What of a widget's look goes to another one with "for all widgets": the settings of a part of the
/// panel, in the other one's words. (None: take the setting away.)
pub fn hand_on(part: Part, from: &Item, to: &Item) -> Vec<(&'static str, Option<String>)> {
    let own = |k: &str| from.settings.get(k).and_then(|v| v.as_str()).map(String::from);
    let mut out: Vec<(&'static str, Option<String>)> = vec![];
    match part {
        Part::Background => {
            out.push(("card", Some(from.get("card").into())));
            out.extend(["strength", "corner", "edge"].map(|k| (k, own(k))));
        }
        Part::Text => {
            out.extend(["font", "weight", "shade"].map(|k| (k, own(k))));
        }
        Part::Colours => match (is_words(from), is_words(to)) {
            (a, b) if a == b => out.extend(["color", "ink"].map(|k| (k, own(k)))),
            // the words' colour goes to the words; what stands out has none to give
            (true, _) => out.push(("ink", Some(from.get("color").to_string()).filter(|c| c != "white"))),
            _ => out.push(("color", own("ink"))),
        },
        Part::Content => {}
    }
    let Some(d) = crate::widgets::opts_of(&to.kind) else { return vec![] };
    out.retain(|(k, _)| d.all().any(|o| o.key == *k));
    // (what it has by itself is not written down)
    for (k, v) in &mut out {
        let first = d.all().find(|o| o.key == *k).map(|o| o.input.first()).unwrap_or("");
        if v.as_deref() == Some(first) {
            *v = None;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::{def, DEFS};

    fn themes() -> [Theme; 2] {
        let t = |surface, fg, accent| Theme { surface, fg, accent, ink: None, ground: None };
        [t([0.11, 0.125, 0.13], [0.95, 0.95, 0.953], [0.65, 0.72, 0.74]), t([0.945, 0.957, 0.961], [0.106, 0.125, 0.133], [0.24, 0.39, 0.44])]
    }

    /// On every background, over a dark and a light wallpaper, in the dark and the light theme.
    #[test]
    fn what_nobody_chose_can_be_read() {
        let own = ["#808080", "#F2C46D", "#1B3A5C", "#C6393F", "#F7F2B2"];
        for d in DEFS.iter().filter(|d| d.all().any(|o| o.key == "card")) {
            for th in themes() {
                for wall in [[0.02; 3], [0.35, 0.4, 0.3], [0.97; 3]] {
                    for card in CARDS.iter().map(|c| c.0).chain(own) {
                        for strength in ["", "0", "35", "100"] {
                            let mut i = d.item("x".into(), 0.0, 0.0);
                            i.settings.insert("card".into(), card.into());
                            if !strength.is_empty() {
                                i.settings.insert("strength".into(), strength.into());
                            }
                            let l = of(&i, &th, Some(wall));
                            let words = if is_words(&i) { l.color } else { l.th.fg };
                            let Some(g) = l.th.ground.filter(|_| l.back.is_some()) else { continue };
                            let at_least = if g.new { 4.4 } else { 2.0 };
                            for (what, c) in [("words", words), ("colour", l.color), ("tone", l.th.tone([0.9, 0.5, 0.7]))] {
                                let at_least = if what == "tone" { f64::min(at_least, 2.9) } else { at_least };
                                assert!(contrast(c, g.c) >= at_least, "{} {card} {strength} on {wall:?}: {what} {:.2}", d.id, contrast(c, g.c));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_chosen_colour_is_that_colour() {
        let [th, _] = themes();
        let mut i = def("andalus:calendar").unwrap().item("x".into(), 0.0, 0.0);
        i.settings.extend([("card", "white"), ("ink", "#F6EFE4"), ("color", "#F2C46D")].map(|(k, v)| (k.to_string(), v.into())));
        let l = of(&i, &th, None);
        assert_eq!((hex(l.th.fg), hex(l.th.accent)), ("#F6EFE4".into(), "#F2C46D".into()));
        // and by itself: dark on white
        i.settings.remove("ink");
        assert!(lum(of(&i, &th, None).th.fg) < 0.05);
        // the looks from before are left alone where they can be read
        for card in ["glass", "dark"] {
            i.settings = [("card".to_string(), card.into())].into_iter().collect();
            let l = of(&i, &th, Some([0.2; 3]));
            assert_eq!((l.th.fg, l.color, l.shade), (th.fg, th.accent, Shade::Usual));
        }
    }

    #[test]
    fn a_look_for_all() {
        let mut a = def("andalus:calendar").unwrap().item("a".into(), 0.0, 0.0);
        a.settings.extend([("card", "white"), ("corner", "8"), ("ink", "#15171B"), ("color", "#F08F7A"), ("font", "Cairo")].map(|(k, v)| (k.to_string(), v.into())));
        let clock = def("andalus:clock").unwrap().item("b".into(), 0.0, 0.0);
        let s = |v: &str| Some(v.to_string());
        assert_eq!(hand_on(Part::Background, &a, &clock), [("card", s("white")), ("strength", None), ("corner", s("8")), ("edge", None)]);
        assert_eq!(hand_on(Part::Colours, &a, &clock), [("color", s("#15171B"))]);
        assert_eq!(hand_on(Part::Text, &a, &clock)[0], ("font", s("Cairo")));
        // back: a clock without a colour of its own gives none; "none" is what a clock has by itself
        assert_eq!(hand_on(Part::Colours, &clock, &a), [("ink", None)]);
        assert_eq!(hand_on(Part::Background, &clock, &clock)[0], ("card", None));
        assert_eq!(hand_on(Part::Background, &clock, &a)[0], ("card", s("none")));
    }

    #[test]
    fn the_wallpaper_under_a_box() {
        // left half black, right half white
        let px: Vec<u8> = (0..180).flat_map(|_| (0..320).flat_map(|x| [if x < 160 { 0u8 } else { 255 }; 3])).collect();
        let g = Grid::of(&px, 320, 180);
        let s = [0.0, 0.0, 2560.0, 1440.0];
        assert_eq!(g.under([100.0, 100.0, 400.0, 300.0], s), Some([0.0; 3]));
        assert_eq!(g.under([2000.0, 100.0, 400.0, 300.0], s), Some([1.0; 3]));
        assert!(g.under([-50.0, -50.0, 9000.0, 9000.0], s).is_some_and(|c| (c[0] - 0.5).abs() < 0.01));
        assert_eq!(Grid::default().under([0.0; 4], s), None);
        for h in ["#8FD3A8", "#15171B", "#C6393F"] {
            let (a, b, c) = hsl(crate::visual::hex_rgb(h).unwrap());
            assert_eq!(hex(crate::visual::hsl_to_rgb(a, b, c)), h);
        }
        assert!(is_hex("#aAbB01") && !is_hex("#fff") && !is_hex("red") && !is_hex("#12345é") && is_card("faint") && !is_card("x"));
    }
}
