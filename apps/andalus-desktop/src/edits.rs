//! What the person changed on a ready-made layout: a font, a colour, a place, a widget taken off or
//! put on. The layout itself (layouts.toml) is never written to: only the changes are kept, one file
//! for each layout, `~/.config/andalus-desktop/layouts/<id>.toml`. So one widget, or the whole
//! layout, can always go back to how it was made, and what was not touched follows the updates.
//!
//! - A widget that was not touched stays what it is in layouts.toml, also when Noctalia or a plugin
//!   draws it. One that was changed is drawn by us (others.rs `parts` says as what), but a plugin's.
//! - `items()` is the layout as the arranging screen has it, `of()` the changes back from there,
//!   `apply()` the layout as it is shown.
use crate::layouts::Layout;
use crate::others::{self, Part};
use crate::page::{self, Page};
use crate::paths;
use crate::widgets::Item;
use std::fs;
use std::path::{Path, PathBuf};
use toml::{Table, Value};

const SCHEMA: i64 = 1;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edits {
    /// the changed ones (by the id they have in the layout), and the new ones
    pub items: Vec<Item>,
    /// the ids of the new ones
    pub added: Vec<String>,
    /// the ids of those taken off
    pub removed: Vec<String>,
    /// all ids from the back to the front, when that is not as it was
    pub order: Vec<String>,
}

/// Can this layout be changed? (Canvas is the wallpaper alone: that is what it is for.)
pub fn can(id: &str) -> bool {
    !page::is_own(id) && id != "clean" && !id.is_empty()
}

pub fn file(id: &str) -> PathBuf {
    // (an id of a layouts.toml made by hand may be anything)
    let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    paths::config_dir().join("layouts").join(format!("{safe}.toml"))
}

impl Edits {
    pub fn is_empty(&self) -> bool {
        *self == Edits::default()
    }

    pub fn parse(text: &str) -> Result<Edits, String> {
        let t: Table = text.parse().map_err(|e: toml::de::Error| e.message().to_string())?;
        if t.get("schema").and_then(|s| s.as_integer()) != Some(SCHEMA) {
            return Err("made by another version".into());
        }
        let ids = |k: &str| t.get(k).and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
        Ok(Edits { items: page::items(t.get("widget")), added: ids("added"), removed: ids("removed"), order: ids("order") })
    }

    fn text(&self) -> String {
        let mut t = Table::new();
        t.insert("schema".into(), SCHEMA.into());
        for (k, v) in [("added", &self.added), ("removed", &self.removed), ("order", &self.order)] {
            if !v.is_empty() {
                t.insert(k.into(), v.clone().into());
            }
        }
        if !self.items.is_empty() {
            t.insert("widget".into(), page::list(&self.items));
        }
        format!("# Changes on a ready-made layout, made by Andalus Studio. Without this file it is as it was made.\n{}", toml::to_string(&t).unwrap_or_default())
    }
}

/// The changes on a layout: none without a file; Err when it cannot be read.
pub fn load(id: &str) -> Result<Edits, String> {
    load_from(&file(id))
}

fn load_from(p: &Path) -> Result<Edits, String> {
    match fs::read_to_string(p) {
        Ok(t) => Edits::parse(&t).map_err(|e| format!("{}: {e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Edits::default()),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

fn save_to(p: &Path, e: &Edits) -> Result<(), String> {
    let old = load_from(p);
    if p.exists() && old.as_ref() == Ok(e) || !p.exists() && e.is_empty() {
        return Ok(());
    }
    // (no changes: the file goes, the one before is kept as ever)
    page::replace_file(p, (!e.is_empty()).then(|| e.text()), old.is_ok())
}

/// The layout with its changes, as the arranging screen has it.
pub fn items(parts: &[Part], e: &Edits) -> Vec<Item> {
    let mut out: Vec<Item> = parts
        .iter()
        .filter(|p| !e.removed.contains(&p.item.id))
        .map(|p| e.items.iter().find(|i| i.id == p.item.id).unwrap_or(&p.item).clone())
        .collect();
    let known = |id: &String| parts.iter().any(|p| p.item.id == *id);
    // (a changed one that the layout no longer has is not put on it again)
    out.extend(e.items.iter().filter(|i| e.added.contains(&i.id) && !known(&i.id)).cloned());
    if !e.order.is_empty() {
        out.sort_by_key(|i| e.order.iter().position(|o| *o == i.id).unwrap_or(usize::MAX));
    }
    out
}

/// What of `now` is not as the layout was made.
pub fn of(parts: &[Part], now: &[Item]) -> Edits {
    let made = |id: &str| parts.iter().map(|p| &p.item).find(|i| i.id == id);
    let mut e = Edits {
        items: now.iter().filter(|i| made(&i.id) != Some(i)).cloned().collect(),
        added: now.iter().filter(|i| made(&i.id).is_none()).map(|i| i.id.clone()).collect(),
        removed: parts.iter().map(|p| &p.item.id).filter(|id| !now.iter().any(|i| i.id == **id)).cloned().collect(),
        order: vec![],
    };
    if items(parts, &e).iter().map(|i| &i.id).ne(now.iter().map(|i| &i.id)) {
        e.order = now.iter().map(|i| i.id.clone()).collect();
    }
    e
}

/// The layout as it is shown. `presets`: where a plugin's own settings are known from.
pub fn apply(l: &Layout, e: &Edits, presets: &[Layout]) -> Layout {
    if e.is_empty() {
        return l.clone();
    }
    let parts = others::parts(l);
    let now = items(&parts, e);
    let raws = l.raw.get("widget").and_then(|w| w.as_array()).cloned().unwrap_or_default();
    let raw_id = |w: &Value| w.get("id").and_then(|i| i.as_str()).unwrap_or("").to_string();
    let as_made = |p: &Part| now.contains(&p.item);
    // what belongs to no part stays
    let mut widgets: Vec<Value> = raws.iter().filter(|w| !parts.iter().any(|p| p.of.contains(&raw_id(w)))).cloned().collect();
    let mut live = vec![];
    for i in &now {
        match parts.iter().find(|p| p.item == *i) {
            Some(p) => widgets.extend(raws.iter().filter(|w| p.of.contains(&raw_id(w))).cloned()),
            None if i.live() => live.push(i.clone()),
            None => widgets.extend(page::list(std::slice::from_ref(i)).as_array().cloned().unwrap_or_default()),
        }
    }
    let mut out = l.clone();
    let mut raw = l.raw.as_table().cloned().unwrap_or_default();
    let mut visual = match raw.get("visual") {
        Some(Value::String(s)) => Table::from_iter([("style".to_string(), Value::from(s.clone()))]),
        Some(Value::Table(t)) => t.clone(),
        _ => Table::new(),
    };
    for p in parts.iter().filter(|p| !p.visual.is_empty() && !as_made(p)) {
        let off: &[(&str, Value)] = &match p.visual {
            "clock" => vec![("clock", Value::Boolean(false))],
            "wave" => vec![("bars", Value::Boolean(false)), ("aura", Value::Boolean(false)), ("title", Value::Boolean(false)), ("lines", Value::Integer(0))],
            card => vec![(card, Value::from(""))],
        };
        visual.extend(off.iter().map(|(k, v)| (k.to_string(), v.clone())));
    }
    if let Some(Value::Table(t)) = others::visual_of(&live) {
        if visual.is_empty() {
            visual.insert("style".into(), "plain".into());
        }
        // (what is not there says nothing about what is)
        let glass = live.iter().any(|i| i.kind.ends_with(":glass"));
        visual.extend(t.into_iter().filter(|(k, _)| k != "style" && (glass || k != "clock")));
    }
    if !visual.is_empty() {
        raw.insert("visual".into(), Value::Table(visual));
    }
    let kinds: Vec<String> = widgets.iter().filter_map(|w| Some(w.get("type")?.as_str()?.to_string())).collect();
    let (plugins, more) = page::plugins_of(kinds.iter().map(String::as_str), presets);
    let mut settings = raw.get("plugin_settings").and_then(|p| p.as_table()).cloned().unwrap_or_default();
    settings.retain(|k, _| plugins.iter().any(|p| p == k));
    for (k, v) in more {
        settings.entry(k).or_insert(v);
    }
    if settings.is_empty() {
        raw.remove("plugin_settings");
    } else {
        raw.insert("plugin_settings".into(), Value::Table(settings));
    }
    raw.insert("widget".into(), Value::Array(widgets));
    out.plugins = plugins;
    out.raw = Value::Table(raw);
    out
}

/// The layout as the arranging screen wants it: a page.
pub fn page_of(l: &Layout) -> Result<Page, String> {
    Ok(Page { all: items(&others::parts(l), &load(&l.id)?), ..Page::default() })
}

pub fn save(l: &Layout, p: &Page) -> Result<Edits, String> {
    let e = of(&others::parts(l), &p.all);
    save_to(&file(&l.id), &e)?;
    Ok(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::others::tests::presets;
    use crate::visual;

    fn get(id: &str) -> (Layout, Vec<Part>) {
        let l = presets().into_iter().find(|l| l.id == id).unwrap();
        let p = others::parts(&l);
        (l, p)
    }

    fn widget<'a>(l: &'a Layout, id: &str) -> Option<&'a Value> {
        l.raw["widget"].as_array().unwrap().iter().find(|w| w["id"].as_str() == Some(id))
    }

    #[test]
    fn untouched_is_as_it_was_made() {
        for l in presets() {
            let parts = others::parts(&l);
            let now = items(&parts, &Edits::default());
            let e = of(&parts, &now);
            assert!(e.is_empty(), "{}: {e:?}", l.id);
            assert_eq!(apply(&l, &e, &presets()).raw, l.raw);
            // each widget of the layout belongs to exactly one part
            for w in l.raw.get("widget").and_then(|w| w.as_array()).into_iter().flatten() {
                let id = w["id"].as_str().unwrap().to_string();
                assert_eq!(parts.iter().filter(|p| p.of.contains(&id)).count(), 1, "{} {id}", l.id);
            }
        }
    }

    #[test]
    fn one_font_changes_one_widget() {
        for (id, which) in [("dashboard", "date"), ("lockscreen", "time"), ("quran", "date")] {
            let (l, parts) = get(id);
            let mut now = items(&parts, &Edits::default());
            now.iter_mut().find(|i| i.id == which).unwrap().settings.insert("font".into(), "Amiri".into());
            let e = of(&parts, &now);
            assert_eq!((e.items.len(), e.added.len(), e.removed.len(), e.order.len()), (1, 0, 0, 0), "{id}: {e:?}");
            // through its file
            let e = Edits::parse(&e.text()).unwrap();
            let n = apply(&l, &e, &presets());
            assert_eq!(widget(&n, which).unwrap()["settings"]["font"].as_str(), Some("Amiri"));
            assert!(widget(&n, which).unwrap()["type"].as_str().unwrap().starts_with("andalus:"));
            for w in l.raw["widget"].as_array().unwrap().iter().filter(|w| w["id"].as_str() != Some(which)) {
                assert_eq!(widget(&n, w["id"].as_str().unwrap()), Some(w), "{id}");
            }
            assert_eq!((n.raw.get("visual"), &n.plugins.len()), (l.raw.get("visual"), &usize::from(id == "quran")));
            // and back
            let i = now.iter_mut().find(|i| i.id == which).unwrap();
            *i = parts.iter().find(|p| p.item.id == which).unwrap().item.clone();
            assert!(of(&parts, &now).is_empty());
        }
    }

    #[test]
    fn what_hangs_on_a_widget_goes_with_it() {
        // Signature's clock has a dark copy under it for depth
        let (l, parts) = get("stretched");
        let mut now = items(&parts, &Edits::default());
        now.iter_mut().find(|i| i.id == "time").unwrap().settings.insert("color".into(), "accent".into());
        let n = apply(&l, &of(&parts, &now), &presets());
        assert!(widget(&n, "time-depth").is_none() && widget(&n, "time").is_some() && widget(&n, "date").is_some());
        // Vantage's gauges have their names as labels
        let (l, parts) = get("lockscreen");
        let mut now = items(&parts, &Edits::default());
        now.retain(|i| i.id != "pill-gpu");
        let e = of(&parts, &now);
        assert_eq!(e.removed, ["pill-gpu"]);
        let n = apply(&l, &e, &presets());
        assert!(widget(&n, "pill-gpu").is_none() && widget(&n, "lbl-gpu").is_none() && widget(&n, "lbl-cpu").is_some());
    }

    #[test]
    fn what_we_draw_ourselves_changes_too() {
        let cfg = |l: &Layout| visual::Cfg::from_toml(&l.raw["visual"]).unwrap();
        let (l, parts) = get("music");
        let was = cfg(&l);
        // the glass clock's font; the lines and the cards stay
        let mut now = items(&parts, &Edits::default());
        now.iter_mut().find(|i| i.kind == "andalus:glass").unwrap().settings.insert("font".into(), "Rubik".into());
        let n = cfg(&apply(&l, &of(&parts, &now), &presets()));
        assert_eq!((n.clock, n.clock_font.as_str(), n.clock_y, n.lines, n.aura, n.y, n.card.clone(), n.card2.clone()), (true, "Rubik", was.clock_y, was.lines, was.aura, was.y, was.card.clone(), was.card2.clone()));
        // no lines
        let now: Vec<Item> = items(&parts, &Edits::default()).into_iter().filter(|i| i.kind != "andalus:wave").collect();
        let n = cfg(&apply(&l, &of(&parts, &now), &presets()));
        assert_eq!((n.clock, n.clock_y, n.lines, n.aura, n.bars), (true, was.clock_y, 0, false, false));
        // a card moved is a widget of ours, and not there twice
        let mut now = items(&parts, &Edits::default());
        now.iter_mut().find(|i| i.id == "visual-card2").unwrap().cx -= 100.0;
        let a = apply(&l, &of(&parts, &now), &presets());
        assert_eq!((cfg(&a).card2.as_str(), cfg(&a).card.clone(), widget(&a, "visual-card2").is_some()), ("", was.card, true));
        // a wave where there was none
        let (l, parts) = get("dashboard");
        let mut now = items(&parts, &Edits::default());
        now.push(crate::widgets::def("andalus:wave").unwrap().item("wave".into(), 1280.0, 1250.0));
        let a = apply(&l, &of(&parts, &now), &presets());
        assert!(cfg(&a).bars && !cfg(&a).clock && widget(&a, "wave").is_none());
    }

    #[test]
    fn new_ones_order_and_what_the_layout_lost() {
        let (l, parts) = get("dashboard");
        let mut now = items(&parts, &Edits::default());
        let mut n = crate::widgets::def("andalus:note").unwrap().item("note".into(), 300.0, 200.0);
        n.settings.insert("text".into(), "x".into());
        now.insert(0, n);
        let e = of(&parts, &now);
        assert_eq!((e.added.as_slice(), e.order.first().map(String::as_str)), (&["note".to_string()][..], Some("note")));
        let e = Edits::parse(&e.text()).unwrap();
        assert_eq!(items(&parts, &e), now);
        assert_eq!(apply(&l, &e, &presets()).raw["widget"][0]["id"].as_str(), Some("note"));
        // a plugin put on it runs, with its settings
        let mut now = items(&parts, &Edits::default());
        let mut w = others::fresh("styrish/modernclock:clock", &presets()).unwrap();
        w.id = "clock".into();
        now.push(w);
        let a = apply(&l, &of(&parts, &now), &presets());
        assert_eq!(a.plugins, ["styrish/modernclock"]);
        assert!(a.raw["plugin_settings"]["styrish/modernclock"].get("day_font_size").is_some());
        // an update took a widget off: its change is not put on again
        let gone = Edits { items: vec![parts[0].item.clone()], ..Edits::default() };
        assert_eq!(items(&parts[1..], &gone).len(), parts.len() - 1);
    }

    #[test]
    fn the_file() {
        let d = std::env::temp_dir().join(format!("andalus-edits-{}", std::process::id()));
        let p = d.join("x.toml");
        let e = Edits { removed: vec!["a".into()], ..Edits::default() };
        save_to(&p, &Edits::default()).unwrap();
        assert!(!p.exists());
        save_to(&p, &e).unwrap();
        assert_eq!(load_from(&p), Ok(e.clone()));
        save_to(&p, &Edits::default()).unwrap();
        assert!(!p.exists() && p.with_extension("toml.bak").exists());
        // one that cannot be read is put aside, not lost
        fs::write(&p, "nonsense = [").unwrap();
        assert!(load_from(&p).is_err());
        save_to(&p, &e).unwrap();
        assert_eq!(load_from(&p), Ok(e));
        assert!(fs::read_dir(&d).unwrap().flatten().any(|f| f.file_name().to_string_lossy().contains("broken")));
        fs::remove_dir_all(d).unwrap();
        assert!(can("dashboard") && !can("clean") && !can("mine") && !can("mine-2"));
    }
}
