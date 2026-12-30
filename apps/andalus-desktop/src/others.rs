//! Widgets that others draw, on the person's page and in the gallery: some of Noctalia's (its
//! weather, and the plugins our presets use), and how a preset becomes a copy to start from.
//!
//! On the arranging screen they show as a picture made here: only Noctalia can draw the real one.
use crate::layouts::Layout;
use crate::look;
use crate::widgets::{self, pick, Def, Group, Input, Item, Opt, PREFIX};
use crate::{i18n::t, page, visual};
use toml::{Table, Value};

struct Other {
    kind: &'static str,
    en: &'static str,
    ar: &'static str,
    group: Group,
    size: (f64, f64),
}

/// In the gallery. A plugin is taken from the preset that has it, with its settings (page.rs).
const OTHERS: &[Other] = &[
    Other { kind: "styrish/modernclock:clock", en: "Spaced weekday", ar: "يوم متباعد الحروف", group: Group::Time, size: (1100.0, 300.0) },
    Other { kind: "nirusaki/clearclock:desktop", en: "Large clear clock", ar: "ساعة كبيرة واضحة", group: Group::Time, size: (1200.0, 460.0) },
    Other { kind: "weather", en: "Weather", ar: "الطقس", group: Group::Personal, size: (320.0, 140.0) },
    Other { kind: "mezoahmedii/quranwidget:quranwidget", en: "Verse of the Quran", ar: "آية من القرآن", group: Group::Personal, size: (1100.0, 500.0) },
];

pub fn name(kind: &str) -> &'static str {
    match OTHERS.iter().find(|o| o.kind == kind) {
        Some(o) => t(o.en, o.ar),
        None => match kind {
            "label" => t("Label", "نص"),
            "sticker" => t("Picture", "صورة"),
            "media_player" => t("Player", "مشغّل"),
            "volume" => t("Volume", "مستوى الصوت"),
            _ => t("Noctalia widget", "ودجت من Noctalia"),
        },
    }
}

const HOURS: Opt = pick("hours", "Hours", "الساعات", &[("24", "24 hours", "24 ساعة"), ("12", "12 hours", "12 ساعة")]);

const COLOURS: Input = Input::Color(look::COLORS_WHITE);

/// What can be chosen for a plugin's widget: in our words on the page (`native` puts them into the
/// plugin's own). Only what the plugin itself offers.
pub static PLUGINS: &[Def] = &[
    Def {
        id: "styrish/modernclock:clock", en: "Spaced weekday", ar: "يوم متباعد الحروف", group: Group::Time, size: (1100.0, 300.0), min: (80.0, 40.0), needs: &[],
        opts: &[
            Opt { key: "font", en: "The day's font", ar: "خط اليوم", input: Input::Font(false) },
            Opt { key: "color", en: "The day's colour", ar: "لون اليوم", input: COLOURS },
            Opt { key: "small_color", en: "Colour of the date and time", ar: "لون التاريخ والوقت", input: COLOURS },
            HOURS,
        ],
        look: &[],
    },
    Def {
        id: "nirusaki/clearclock:desktop", en: "Large clear clock", ar: "ساعة كبيرة واضحة", group: Group::Time, size: (1200.0, 460.0), min: (80.0, 40.0), needs: &[],
        opts: &[
            Opt { key: "font", en: "The clock's font", ar: "خط الساعة", input: Input::Font(false) },
            Opt { key: "color", en: "The clock's colour", ar: "لون الساعة", input: COLOURS },
            Opt { key: "date_font", en: "The date's font", ar: "خط التاريخ", input: Input::Font(false) },
            Opt { key: "small_color", en: "The date's colour", ar: "لون التاريخ", input: COLOURS },
            HOURS,
        ],
        look: &[],
    },
    Def {
        id: "mezoahmedii/quranwidget:quranwidget", en: "Verse of the Quran", ar: "آية من القرآن", group: Group::Personal, size: (1100.0, 500.0), min: (80.0, 40.0), needs: &[],
        opts: &[pick("under", "Under the verse", "تحت الآية", &[("ar.muyassar", "At-Tafsir Al-Muyassar", "التفسير الميسر"), ("ar.jalalayn", "Tafsir al-Jalalayn", "تفسير الجلالين"), ("en.sahih", "In English", "بالإنجليزية"), ("none", "Nothing", "لا شيء")])],
        look: &[],
    },
    // Noctalia's own: these are its settings for every widget, in our words
    Def {
        id: "weather", en: "Weather", ar: "الطقس", group: Group::Personal, size: (320.0, 140.0), min: (80.0, 40.0), needs: &[],
        opts: &[],
        look: &[&[look::FONT, look::TEXT_COLOR, look::GLASS, look::STRENGTH, look::CORNER]],
    },
];

/// Our own widget in the place of a plugin's, with what was chosen for that: it has all the choices the
/// others have. A plugin's widget becomes one with the first change; until then the plugin draws it.
pub fn twin(i: &Item) -> Option<Item> {
    let id = match i.kind.as_str() {
        "styrish/modernclock:clock" => "spaced",
        "nirusaki/clearclock:desktop" => "clear",
        "mezoahmedii/quranwidget:quranwidget" => "verse",
        _ => return None,
    };
    let text = |k: &str| i.settings.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let mut n = Item { id: i.id.clone(), kind: format!("{PREFIX}{id}"), settings: Table::new(), ..i.clone() };
    let mut put = |k: &str, v: &str| {
        if !v.is_empty() && !n.settings.contains_key(k) {
            n.settings.insert(k.into(), v.into());
        }
    };
    for (k, v) in [("font", text("font")), ("date_font", text("date_font")), ("color", text("color")), ("ink", text("small_color")), ("hours", text("hours")), ("under", text("under"))] {
        put(k, v);
    }
    // … and what the layout itself had said to the plugin
    let colour = |k: &str| Some(text(k)).filter(|v| look::is_hex(v)).unwrap_or("");
    let font = |k: &str| Some(text(k)).filter(|v| crate::fonts::is_name(v)).unwrap_or("");
    let off = |k: &str| i.settings.get(k).and_then(|v| v.as_bool()) == Some(false);
    match id {
        "clear" => {
            put("font", font("clockFontFamily"));
            put("date_font", font("dateFontFamily"));
            put("color", colour("clockFontColor"));
            put("ink", colour("dateFontColor"));
            put("hours", if off("clockUse24hFormat") { "12" } else { "" });
        }
        "verse" => {
            put("under", if off("show_translation") { "none" } else { Some(text("translation_edition")).filter(|b| ["ar.jalalayn", "en.sahih"].contains(b)).unwrap_or("") });
        }
        _ => {}
    }
    Some(n)
}

/// The choices for a widget that a plugin draws.
pub fn def(kind: &str) -> Option<&'static Def> {
    PLUGINS.iter().find(|d| d.id == kind)
}

/// A colour's name in our lists as a plugin wants it.
fn hex(name: &str) -> String {
    match name {
        "accent" => {
            let c = crate::app::accent_from_theme();
            let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            format!("#{:02X}{:02X}{:02X}", b(c.red()), b(c.green()), b(c.blue()))
        }
        "white" | "" => "#FFFFFF".into(),
        h => h.into(),
    }
}

/// Our words in a plugin's widget become the plugin's own. Returns what it keeps for all of its
/// widgets together.
pub fn native(w: &mut Value) -> Table {
    let mut all = Table::new();
    let kind = w.get("type").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let (Some(d), Some(st)) = (def(&kind), w.get_mut("settings").and_then(|s| s.as_table_mut())) else { return all };
    let mut got: Vec<(&str, String)> = vec![];
    for o in d.all() {
        if let Some(Value::String(v)) = st.remove(o.key) {
            let good = match &o.input {
                Input::Color(of) => look::is_hex(&v) || of.iter().any(|x| x.0 == v),
                Input::Card(_) => look::is_card(&v),
                Input::Scale(from, to, _) => v.parse::<i32>().is_ok_and(|n| (*from..=*to).contains(&n)),
                Input::Font(_) => crate::fonts::is_name(&v),
                Input::Pick(of) => of.iter().any(|x| x.0 == v),
                _ => false,
            };
            if good {
                got.push((o.key, v));
            }
        }
    }
    if kind == "weather" {
        weather(st, &got);
        return all;
    }
    let twelve = |v: &str| Value::Boolean(v != "12");
    for (k, v) in got {
        match (d.id.split('/').next(), k) {
            (Some("styrish"), "font") => {
                if let Some(f) = font_file(&v) {
                    all.insert("day_font_path".into(), f.into());
                }
            }
            (Some("styrish"), "color") => {
                all.insert("day_font_color".into(), hex(&v).into());
            }
            (Some("styrish"), "small_color") => {
                all.insert("date_font_color".into(), hex(&v).into());
                all.insert("time_font_color".into(), hex(&v).into());
            }
            (Some("styrish"), _) => {
                all.insert("use_24_hour_format".into(), twelve(&v));
            }
            (Some("nirusaki"), "font") => {
                st.insert("clockFontFamily".into(), v.into());
            }
            (Some("nirusaki"), "date_font") => {
                st.insert("dateFontFamily".into(), v.into());
            }
            (Some("nirusaki"), "color") => {
                st.insert("clockFontColor".into(), hex(&v).into());
            }
            (Some("nirusaki"), "small_color") => {
                st.insert("dateFontColor".into(), hex(&v).into());
            }
            (Some("nirusaki"), _) => {
                st.insert("clockUse24hFormat".into(), twelve(&v));
            }
            _ => {
                st.insert("show_translation".into(), Value::Boolean(v != "none"));
                if v != "none" {
                    st.insert("translation_edition".into(), v.into());
                }
            }
        }
    }
    all
}

/// Our words for the weather as Noctalia's settings (its colours: "primary", or "#RRGGBB").
fn weather(st: &mut Table, got: &[(&str, String)]) {
    let get = |k: &str| got.iter().find(|g| g.0 == k).map(|g| g.1.as_str());
    let tint = match get("card") {
        Some("none") => {
            st.insert("background".into(), Value::Boolean(false));
            None
        }
        Some("faint") => Some(("", 0.28)),
        Some("light") => Some(("#EDEEF2", 0.74)),
        Some("white") => Some(("#FFFFFF", 0.97)),
        Some("dark") => Some(("#08080A", 0.66)),
        Some("black") => Some(("#000000", 0.94)),
        Some(c) if look::is_hex(c) => Some((c, 0.92)),
        _ => None,
    };
    if let Some((c, a)) = tint {
        st.insert("background".into(), Value::Boolean(true));
        st.insert("background_opacity".into(), Value::Float(a));
        if !c.is_empty() {
            st.insert("background_color".into(), c.into());
        }
    }
    if let Some(v) = get("strength").and_then(|v| v.parse::<f64>().ok()) {
        st.insert("background_opacity".into(), Value::Float(v / 100.0));
    }
    if let Some(v) = get("corner").and_then(|v| v.parse::<f64>().ok()) {
        st.insert("background_radius".into(), Value::Float(v));
    }
    if let Some(v) = get("font") {
        st.insert("font_family".into(), v.into());
    }
    // (dark words on a light card, unless a colour was chosen)
    let light = tint.and_then(|t| visual::hex_rgb(t.0)).is_some_and(|c| look::contrast([1.0; 3], c) < look::contrast([0.08; 3], c));
    match get("color") {
        Some("accent") => {
            st.insert("color".into(), "primary".into());
        }
        Some(c) if look::is_hex(c) => {
            st.insert("color".into(), c.into());
        }
        _ if light => {
            st.insert("color".into(), "#15171B".into());
        }
        _ => {}
    }
}

/// A plugin's own settings in a layout, with what was chosen on its widget there.
pub fn plugin_settings(plugin: &str, made: &Value, l: &Layout) -> Value {
    let mut t = made.as_table().cloned().unwrap_or_default();
    let own = l.raw.get("screen").and_then(|s| s.as_table()).into_iter().flat_map(|s| s.values()).filter_map(|v| v.as_array());
    for w in l.raw.get("widget").and_then(|w| w.as_array()).into_iter().chain(own).flatten() {
        if w.get("type").and_then(|t| t.as_str()).is_some_and(|k| k.split_once(':').is_some_and(|k| k.0 == plugin)) {
            t.extend(native(&mut w.clone()));
        }
    }
    Value::Table(t)
}

/// The file of an installed font (this plugin reads files only). Asked once for each.
fn font_file(family: &str) -> Option<String> {
    static KNOWN: std::sync::Mutex<Vec<(String, Option<String>)>> = std::sync::Mutex::new(vec![]);
    let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(x) = k.iter().find(|x| x.0 == family) {
        return x.1.clone();
    }
    let safe: String = family.chars().flat_map(|c| if ['-', ':', ',', '\\'].contains(&c) { vec!['\\', c] } else { vec![c] }).collect();
    let f = andalus_core::system::output("fc-match", &["-f", "%{file}", &safe], 5).map(|f| f.trim().to_string()).filter(|f| f.starts_with('/'));
    k.push((family.into(), f.clone()));
    f
}

/// The preset that has a widget of this kind, and its settings there.
fn from_preset(kind: &str, presets: &[Layout]) -> Option<Table> {
    let w = presets.iter().filter_map(|l| l.raw.get("widget")?.as_array()).flatten().find(|w| w.get("type").and_then(|t| t.as_str()) == Some(kind))?;
    Some(w.get("settings").and_then(|s| s.as_table()).cloned().unwrap_or_default())
}

/// Is it one of the kinds in our gallery?
pub fn is_known(kind: &str) -> bool {
    OTHERS.iter().any(|o| o.kind == kind)
}

/// A new one of a kind in our gallery, as the gallery has it.
pub fn fresh(kind: &str, presets: &[Layout]) -> Option<Item> {
    let o = OTHERS.iter().find(|o| o.kind == kind)?;
    all_of(o.group, presets).into_iter().find(|i| i.kind == kind)
}

/// Those of a group that can be put on a page: what we draw ourselves (`twin`) is among ours.
pub fn gallery(group: Group, presets: &[Layout]) -> Vec<Item> {
    all_of(group, presets).into_iter().filter(|i| twin(i).is_none()).collect()
}

/// Those of a group; a plugin that no preset has (an edited layouts.toml) is left out.
fn all_of(group: Group, presets: &[Layout]) -> Vec<Item> {
    OTHERS
        .iter()
        .filter(|o| o.group == group)
        .filter_map(|o| {
            let settings = match from_preset(o.kind, presets) {
                Some(s) => s,
                None if o.kind.contains('/') => return None,
                None => Table::from_iter([
                    ("background".to_string(), Value::Boolean(true)),
                    ("background_opacity".to_string(), Value::Float(0.45)),
                    ("background_radius".to_string(), Value::Float(24.0)),
                ]),
            };
            Some(Item { id: String::new(), kind: o.kind.into(), cx: 0.0, cy: 0.0, w: o.size.0, h: o.size.1, settings })
        })
        .collect()
}

/// A widget of a preset as it can be changed.
#[derive(Clone, Debug)]
pub struct Part {
    pub item: Item,
    /// the widgets of layouts.toml it stands for: itself, its label, its copy for depth
    pub of: Vec<String>,
    /// or what of the layout's `visual`: "clock", "wave", "card", "card2"
    pub visual: &'static str,
}

/// A preset taken apart: those of Noctalia's that we have ourselves become ours, so that they can be
/// changed; the rest stay as they are.
pub fn parts(l: &Layout) -> Vec<Part> {
    let there = page::items(l.raw.get("widget"));
    let mut out: Vec<Part> = vec![];
    let mut loose: Vec<&Item> = vec![];
    for i in &there {
        match converted(i, &there) {
            Some(mut n) => {
                n.id = i.id.clone();
                out.push(Part { item: n, of: vec![i.id.clone()], visual: "" });
            }
            None => loose.push(i),
        }
    }
    // a label or a copy belongs to the nearest one of what it is for
    for i in loose {
        let far = |p: &Part| there.iter().filter(|t| p.of[0] == t.id).map(|t| (t.cx - i.cx).hypot(t.cy - i.cy)).fold(f64::MAX, f64::min);
        let like = |p: &&mut Part| p.item.kind == if i.kind == "label" { "andalus:gauge" } else { "andalus:clock" };
        if let Some(p) = out.iter_mut().filter(like).min_by(|a, b| far(a).total_cmp(&far(b))) {
            p.of.push(i.id.clone());
        }
    }
    for (which, mut item) in visuals(l) {
        item.id = format!("visual-{which}");
        out.push(Part { item, of: vec![], visual: which });
    }
    out
}

/// A preset's widgets for one's own page.
pub fn copy_of(l: &Layout) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    for p in parts(l) {
        let id = page::new_id(&out, &p.item.kind);
        out.push(Item { id, ..p.item });
    }
    out
}

fn ours(id: &str, from: &Item, settings: &[(&str, &str)]) -> Option<Item> {
    let settings = settings.iter().filter(|s| !s.1.is_empty()).map(|(k, v)| (k.to_string(), Value::from(*v))).collect();
    widgets::def(&format!("{PREFIX}{id}"))?;
    Some(Item { id: String::new(), kind: format!("{PREFIX}{id}"), settings, ..from.clone() })
}

fn converted(i: &Item, all: &[Item]) -> Option<Item> {
    let text = |k: &str| i.settings.get(k).and_then(|v| v.as_str()).unwrap_or("");
    match i.kind.as_str() {
        "clock" => {
            let font = text("font_family");
            let style = if font.contains("Smooch") {
                "hand"
            } else if font.contains("Serif") {
                "serif"
            } else if font.contains("Light") {
                "thin"
            } else {
                ""
            };
            let color = match text("color") {
                "primary" => "accent",
                c if c.len() == 7 && visual::hex_rgb(c).is_some() => c,
                "" | "on_surface" => "white",
                // (a see-through copy under another clock, for depth: ours have their shadow)
                _ => return None,
            };
            let f = text("format");
            if f.contains("%H") || f.contains("%I") {
                // (Noctalia leaves more room around the digits)
                let mut n = ours("clock", i, &[("style", style), ("color", color)])?;
                n.h = n.h.min(n.w * 0.42) * 0.74;
                Some(n)
            } else {
                ours("date", i, &[("style", style), ("color", color), ("format", if f.contains("%Y") { "long" } else { "short" })])
            }
        }
        "calendar" => ours("calendar", i, &[]),
        "sysmon" => {
            let stat = match text("stat") {
                "gpu_usage" => "gpu",
                "ram_pct" => "ram",
                "gpu_vram" => "vram",
                "cpu_temp" => "cpu_temp",
                "gpu_temp" => "gpu_temp",
                "net_rx" | "net_tx" => "net",
                _ => "cpu",
            };
            if text("display") == "graph" {
                ours("graph", i, &[("stat", if stat == "cpu" && !text("stat2").is_empty() { "cpu_gpu" } else { stat })])
            } else {
                // its name, a label of its own below, is part of ours
                let mut n = ours("gauge", i, &[("stat", stat)])?;
                if n.w > n.h * 1.5 {
                    n.settings.insert("style".into(), "pill".into());
                    n.cy += (n.w * 0.46 - n.h) / 2.0;
                    n.h = n.w * 0.46;
                }
                Some(n)
            }
        }
        "label" if all.iter().any(|g| g.kind == "sysmon" && (g.cx - i.cx).abs() < 5.0 && (g.cy - i.cy).abs() < 130.0) => None,
        _ => Some(i.clone()),
    }
}

/// What the Studio itself draws on a preset.
fn visuals(l: &Layout) -> Vec<(&'static str, Item)> {
    let Some(c) = l.raw.get("visual").and_then(visual::Cfg::from_toml) else { return vec![] };
    let at = |id: &str, [cx, cy, w, h]: [f64; 4], settings: &[(&str, &str)]| ours(id, &Item { id: String::new(), kind: String::new(), cx, cy, w, h, settings: Table::new() }, settings);
    let mut out = vec![];
    if c.clock {
        out.extend(at("glass", [c.clock_cx, c.clock_y, GLASS.0 * c.clock_size, GLASS.1 * c.clock_size], &[("font", &c.clock_font)]).map(|i| ("clock", i)));
    }
    if c.bars {
        let h = c.amplitude * BARS_ROOM;
        out.extend(at("wave", [c.cx, c.y - c.amplitude - 8.0 + h / 2.0, c.width, h], &[]).map(|i| ("wave", i)));
    } else if c.lines > 0 {
        let h = c.amplitude + SILK_ROOM;
        out.extend(at("wave", [c.cx, c.y + 6.0 - h / 2.0, c.width, h], &[("style", "silk"), ("glow", if c.aura { "yes" } else { "" })]).map(|i| ("wave", i)));
    }
    if !c.card.is_empty() {
        out.extend(at(if c.card_style == "eq" { "music" } else { "system" }, c.card_box, &[]).map(|i| ("card", i)));
    }
    if ["sound", "storage", "day"].contains(&c.card2.as_str()) {
        let color = l.raw.get("visual").and_then(|v| v.get("card2_color")).and_then(|v| v.as_str()).unwrap_or("");
        out.extend(at(&c.card2, c.card2_box, &[("color", if c.card2 == "day" { color } else { "" })]).map(|i| ("card2", i)));
    }
    out
}

/// The glass clock's box at its designed size.
pub const GLASS: (f64, f64) = (1100.0, 440.0);
/// The bars with their reflection, in parts of their height; the silk's further lines.
const BARS_ROOM: f64 = 1.36;
const SILK_ROOM: f64 = 120.0;

/// The live widgets of a page (they move with the sound: visual.rs draws them), as the `visual`
/// of a layout.
pub fn visual_of(items: &[Item]) -> Option<Value> {
    let find = |id: &str| items.iter().find(|i| i.kind.strip_prefix(PREFIX) == Some(id));
    let (glass, wave) = (find("glass"), find("wave"));
    if glass.is_none() && wave.is_none() {
        return None;
    }
    let mut v = Table::from_iter([("style".to_string(), Value::from("plain"))]);
    let mut num = |k: &str, x: f64| {
        v.insert(k.into(), Value::Float(x));
    };
    if let Some(i) = glass {
        num("clock_cx", i.cx);
        num("clock_y", i.cy);
        num("clock_size", i.w / GLASS.0);
    }
    if let Some(i) = wave {
        // (on a background they keep a little from its edges, as in the picture of them: widgets.rs)
        let m = if i.get("card") == "none" { 0.0 } else { (i.h * 0.12).min(26.0) };
        let (w, h) = (i.w - 2.0 * m, i.h - 2.0 * m);
        num("cx", i.cx);
        num("width", w);
        if i.get("style") == "silk" {
            num("amplitude", (h - SILK_ROOM).max(20.0));
            num("y", i.cy + h / 2.0 - 6.0);
        } else {
            let a = h / BARS_ROOM;
            num("amplitude", a);
            // (visual.rs draws those from the middle around half their height over it)
            num("y", if i.get("style") == "middle" { i.cy + a / 2.0 } else { i.cy - h / 2.0 + a + 8.0 });
        }
        let silk = i.get("style") == "silk";
        v.insert("bars".into(), Value::Boolean(!silk));
        v.insert("lines".into(), Value::Integer(if silk { 7 } else { 1 }));
        v.insert("aura".into(), Value::Boolean(i.get("glow") == "yes"));
    }
    if let Some(f) = glass.map(|g| g.get("font")).filter(|f| !f.is_empty()) {
        v.insert("clock_font".into(), f.into());
    }
    if wave.is_some_and(|w| w.get("style") == "middle") {
        v.insert("middle".into(), Value::Boolean(true));
    }
    // (what these words do not say goes as the widget itself)
    for (k, i, known) in [("clock_own", glass, &["font"][..]), ("wave_own", wave, &["style", "glow"])] {
        if let Some(i) = i.filter(|i| i.settings.keys().any(|k| !known.contains(&k.as_str()))) {
            v.extend(page::list(std::slice::from_ref(i)).as_array().and_then(|l| l.first().cloned()).map(|i| (k.to_string(), i)));
        }
    }
    v.insert("clock".into(), Value::Boolean(glass.is_some()));
    Some(Value::Table(v))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn presets() -> Vec<Layout> {
        let t: Table = include_str!("../../../dotfiles/.config/desktop-layouts/layouts.toml").parse().unwrap();
        let s = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        t["layout"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| Layout { id: s(l, "id"), name: s(l, "name"), description: String::new(), description_ar: String::new(), icon: String::new(), plugins: l.get("plugins").and_then(|p| p.as_array()).into_iter().flatten().filter_map(|p| p.as_str().map(String::from)).collect(), raw: l.clone() })
            .collect()
    }

    #[test]
    fn every_preset_can_be_copied() {
        for l in presets() {
            let c = copy_of(&l);
            assert_eq!(c.is_empty(), l.id == "clean", "{}", l.id);
            let mut ids: Vec<&String> = c.iter().map(|i| &i.id).collect();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), c.len(), "{}", l.id);
            for i in &c {
                assert!(i.ours() || OTHERS.iter().any(|o| o.kind == i.kind), "{}: {} cannot be changed on the page", l.id, i.kind);
                assert!(i.cx - i.w / 2.0 > -1.0 && i.cx + i.w / 2.0 < 2561.0 && i.cy - i.h / 2.0 > -1.0 && i.cy + i.h / 2.0 < 1441.0, "{}: {i:?}", l.id);
                // each choice made for it is one its options have
                if let Some(d) = widgets::def(&i.kind) {
                    for (k, v) in &i.settings {
                        let o = d.all().find(|o| o.key == k).unwrap_or_else(|| panic!("{} {k}", i.kind));
                        if let (widgets::Input::Pick(of), false) = (&o.input, k == "color") {
                            assert!(of.iter().any(|x| Some(x.0) == v.as_str()), "{} {k} {v}", i.kind);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_copy_moves_with_the_sound_like_the_preset() {
        for id in ["mond", "music"] {
            let l = presets().into_iter().find(|l| l.id == id).unwrap();
            let was = visual::Cfg::from_toml(&l.raw["visual"]).unwrap();
            let now = visual::Cfg::from_toml(&visual_of(&copy_of(&l)).unwrap()).unwrap();
            assert_eq!((was.bars, was.lines, was.aura, was.clock), (now.bars, now.lines, now.aura, now.clock), "{id}");
            for (a, b) in [(was.cx, now.cx), (was.y, now.y), (was.width, now.width), (was.amplitude, now.amplitude), (was.clock_y, now.clock_y), (was.clock_size, now.clock_size)] {
                assert!((a - b).abs() < 0.01, "{id}: {a} {b}");
            }
        }
        assert!(visual_of(&copy_of(&presets()[2])).is_none());
    }

    #[test]
    fn a_plugin_gets_its_own_words() {
        let l = presets().into_iter().find(|l| l.id == "clearclock").unwrap();
        let mut w = l.raw["widget"][0].clone();
        let as_made = w.clone();
        assert!(native(&mut w).is_empty() && w == as_made);
        let st = w["settings"].as_table_mut().unwrap();
        st.extend([("font", "Rubik"), ("small_color", "#F2C46D"), ("hours", "12"), ("color", "red; rm")].map(|(k, v)| (k.to_string(), Value::from(v))));
        native(&mut w);
        let st = w["settings"].as_table().unwrap();
        assert_eq!((st["clockFontFamily"].as_str(), st["dateFontColor"].as_str(), st["clockUse24hFormat"].as_bool(), st["clockFontColor"].as_str()), (Some("Rubik"), Some("#F2C46D"), Some(false), Some("#F4F6F8")));
        assert!(!st.contains_key("font") && !st.contains_key("hours"));
        // one that keeps its settings for all of its widgets
        let mut l = presets().into_iter().find(|l| l.id == "mond").unwrap();
        let of = |l: &Layout| plugin_settings("styrish/modernclock", &l.raw["plugin_settings"]["styrish/modernclock"].clone(), l);
        assert_eq!(of(&l), l.raw["plugin_settings"]["styrish/modernclock"]);
        l.raw["widget"][0]["settings"].as_table_mut().unwrap().insert("color".into(), "#F2C46D".into());
        assert_eq!((of(&l)["day_font_color"].as_str(), of(&l)["day_font_size"].as_integer()), (Some("#F2C46D"), Some(96)));
        for d in PLUGINS {
            assert!(OTHERS.iter().any(|o| o.kind == d.id && o.size == d.size), "{}", d.id);
        }
    }

    #[test]
    fn a_plugin_has_a_twin_of_ours() {
        let p = presets();
        for kind in OTHERS.iter().map(|o| o.kind).filter(|k| k.contains('/')) {
            let mut i = fresh(kind, &p).unwrap();
            i.id = "x".into();
            i.settings.insert("hours".into(), "12".into());
            let t = twin(&i).unwrap();
            assert_eq!((t.id.as_str(), t.cx, t.w, t.h), ("x", i.cx, i.w, i.h));
            let d = widgets::def(&t.kind).unwrap();
            assert_eq!((d.size, d.en), (widgets::opts_of(kind).unwrap().size, widgets::opts_of(kind).unwrap().en));
            // all that could be chosen for the plugin can be chosen for ours, and it speaks no other words
            for o in widgets::opts_of(kind).unwrap().all() {
                let k = if o.key == "small_color" { "ink" } else { o.key };
                assert!(d.all().any(|x| x.key == k), "{kind} {k}");
            }
            for k in t.settings.keys().filter(|k| *k != "hours") {
                assert!(d.all().any(|x| x.key == k), "{kind} {k}");
            }
        }
        assert!(twin(&fresh("weather", &p).unwrap()).is_none());
    }

    #[test]
    fn the_weather_in_noctalias_words() {
        let of = |set: &[(&str, &str)]| {
            let mut i = fresh("weather", &[]).unwrap();
            i.id = "w".into();
            i.settings.extend(set.iter().map(|(k, v)| (k.to_string(), Value::from(*v))));
            let mut w = page::list(&[i]).as_array().unwrap()[0].clone();
            native(&mut w);
            w["settings"].as_table().unwrap().clone()
        };
        let plain = of(&[]);
        assert_eq!((plain["background_opacity"].as_float(), plain.len()), (Some(0.45), 3));
        let white = of(&[("card", "white"), ("corner", "8"), ("font", "Cairo")]);
        assert_eq!((white["background_color"].as_str(), white["color"].as_str(), white["background_radius"].as_float(), white["font_family"].as_str()), (Some("#FFFFFF"), Some("#15171B"), Some(8.0), Some("Cairo")));
        assert!(!white.contains_key("card") && !white.contains_key("corner"));
        assert_eq!(of(&[("card", "none")])["background"].as_bool(), Some(false));
        assert_eq!(of(&[("card", "dark"), ("color", "accent"), ("strength", "30")])["color"].as_str(), Some("primary"));
        assert!(!of(&[("card", "evil"), ("strength", "900")]).contains_key("background_color"));
    }

    #[test]
    fn the_gallery_has_only_what_works() {
        let p = presets();
        assert_eq!(Group::ALL.iter().map(|g| all_of(*g, &p).len()).sum::<usize>(), OTHERS.len());
        assert_eq!(Group::ALL.iter().flat_map(|g| gallery(*g, &p)).map(|i| i.kind).collect::<Vec<_>>(), ["weather"]);
        assert_eq!(Group::ALL.iter().flat_map(|g| gallery(*g, &[])).map(|i| i.kind).collect::<Vec<_>>(), ["weather"]);
    }
}
