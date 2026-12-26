//! Widgets that others draw, on the person's page and in the gallery: some of Noctalia's (its
//! weather, and the plugins our presets use), and how a preset becomes a copy to start from.
//!
//! On the arranging screen they show as a picture made here: only Noctalia can draw the real one.
use crate::layouts::Layout;
use crate::widgets::{self, Group, Item, PREFIX};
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
    gallery(o.group, presets).into_iter().find(|i| i.kind == kind)
}

/// Those of a group; a plugin that no preset has (an edited layouts.toml) is left out.
pub fn gallery(group: Group, presets: &[Layout]) -> Vec<Item> {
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

/// A preset's widgets for one's own page: those of Noctalia's that we have ourselves become ours,
/// so that they can be changed on the page; the rest stay as they are.
pub fn copy_of(l: &Layout) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    let there = page::items(l.raw.get("widget"));
    for i in &there {
        if let Some(mut n) = converted(i, &there) {
            n.id = page::new_id(&out, &n.kind);
            out.push(n);
        }
    }
    for mut n in visuals(l) {
        n.id = page::new_id(&out, &n.kind);
        out.push(n);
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
                    n.w = 150.0;
                    n.h = 150.0 / 0.9;
                    n.cy += 40.0;
                }
                Some(n)
            }
        }
        "label" if all.iter().any(|g| g.kind == "sysmon" && (g.cx - i.cx).abs() < 5.0 && (g.cy - i.cy).abs() < 130.0) => None,
        _ => Some(i.clone()),
    }
}

/// What the Studio itself draws on a preset.
fn visuals(l: &Layout) -> Vec<Item> {
    let Some(c) = l.raw.get("visual").and_then(visual::Cfg::from_toml) else { return vec![] };
    let at = |id: &str, [cx, cy, w, h]: [f64; 4], settings: &[(&str, &str)]| ours(id, &Item { id: String::new(), kind: String::new(), cx, cy, w, h, settings: Table::new() }, settings);
    let mut out = vec![];
    if c.clock {
        out.extend(at("glass", [c.clock_cx, c.clock_y, GLASS.0 * c.clock_size, GLASS.1 * c.clock_size], &[]));
    }
    if c.bars {
        let h = c.amplitude * BARS_ROOM;
        out.extend(at("wave", [c.cx, c.y - c.amplitude - 8.0 + h / 2.0, c.width, h], &[]));
    } else if c.lines > 0 {
        let h = c.amplitude + SILK_ROOM;
        out.extend(at("wave", [c.cx, c.y + 6.0 - h / 2.0, c.width, h], &[("style", "silk"), ("glow", if c.aura { "yes" } else { "" })]));
    }
    if !c.card.is_empty() {
        out.extend(at(if c.card_style == "eq" { "music" } else { "system" }, c.card_box, &[]));
    }
    if ["sound", "storage", "day"].contains(&c.card2.as_str()) {
        let color = l.raw.get("visual").and_then(|v| v.get("card2_color")).and_then(|v| v.as_str()).unwrap_or("");
        out.extend(at(&c.card2, c.card2_box, &[("color", if c.card2 == "day" { color } else { "" })]));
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
        num("cx", i.cx);
        num("width", i.w);
        if i.get("style") == "silk" {
            num("amplitude", (i.h - SILK_ROOM).max(20.0));
            num("y", i.cy + i.h / 2.0 - 6.0);
        } else {
            let a = i.h / BARS_ROOM;
            num("amplitude", a);
            num("y", i.cy - i.h / 2.0 + a + 8.0);
        }
        let silk = i.get("style") == "silk";
        v.insert("bars".into(), Value::Boolean(!silk));
        v.insert("lines".into(), Value::Integer(if silk { 7 } else { 1 }));
        v.insert("aura".into(), Value::Boolean(i.get("glow") == "yes"));
    }
    v.insert("clock".into(), Value::Boolean(glass.is_some()));
    Some(Value::Table(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn presets() -> Vec<Layout> {
        let t: Table = include_str!("../../../dotfiles/.config/desktop-layouts/layouts.toml").parse().unwrap();
        let s = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        t["layout"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| Layout { id: s(l, "id"), name: s(l, "name"), description: String::new(), description_ar: String::new(), icon: String::new(), plugins: vec![], raw: l.clone() })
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
                        let o = d.opts.iter().find(|o| o.key == k).unwrap_or_else(|| panic!("{} {k}", i.kind));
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
    fn the_gallery_has_only_what_works() {
        let p = presets();
        assert_eq!(Group::ALL.iter().map(|g| gallery(*g, &p).len()).sum::<usize>(), OTHERS.len());
        assert_eq!(Group::ALL.iter().flat_map(|g| gallery(*g, &[])).map(|i| i.kind).collect::<Vec<_>>(), ["weather"]);
    }
}
