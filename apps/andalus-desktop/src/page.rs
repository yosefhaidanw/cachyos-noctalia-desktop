//! "My page": the layout that belongs to the person. It is the first card of the Layouts tab,
//! starts empty and holds what is put on it in the arranging screen (arrange.rs); the presets
//! of layouts.toml are never written to.
//!
//! One arrangement serves every screen, and a screen can have one of its own. The file is
//! `~/.config/andalus-desktop/page.toml`, in the words of layouts.toml (`[[widget]]` with id, type,
//! cx, cy, w, h, settings). It is replaced as a whole, the one before is kept as `page.toml.bak`,
//! and a file that cannot be read is put aside, never overwritten.
use crate::layouts::Layout;
use crate::screens::{self, Screen};
use crate::widgets::Item;
use crate::{i18n, paths};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use toml::{Table, Value};

/// The layout's id.
pub const ID: &str = "mine";
const SCHEMA: i64 = 1;
/// More than anyone can place; a broken or hostile file does not fill the memory.
const MAX: usize = 200;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// on every screen …
    pub all: Vec<Item>,
    /// … but these, by the screen's id (screens.rs)
    pub own: BTreeMap<String, Vec<Item>>,
}

pub fn file() -> PathBuf {
    paths::settings_file().with_file_name("page.toml")
}

fn number(v: Option<&Value>) -> Option<f64> {
    v.and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64))).filter(|v| v.is_finite())
}

/// The widgets of a `[[widget]]` list; one that makes no sense is left out.
pub fn items(v: Option<&Value>) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    for t in v.and_then(|v| v.as_array()).into_iter().flatten().filter_map(|w| w.as_table()).take(MAX) {
        let text = |k: &str| t.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from);
        let (Some(kind), Some(cx), Some(cy), Some(w), Some(h)) = (text("type"), number(t.get("cx")), number(t.get("cy")), number(t.get("w")), number(t.get("h"))) else { continue };
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        let id = text("id").filter(|i| !out.iter().any(|o| o.id == *i)).unwrap_or_else(|| new_id(&out, &kind));
        out.push(Item { id, kind, cx, cy, w: w.min(20_000.0), h: h.min(20_000.0), settings: t.get("settings").and_then(|s| s.as_table()).cloned().unwrap_or_default() });
    }
    out
}

/// "clock", "clock-2", … : one that is not on the page yet.
pub fn new_id(there: &[Item], kind: &str) -> String {
    let base: String = kind.rsplit([':', '/']).next().unwrap_or(kind).chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    let base = if base.is_empty() { "widget".to_string() } else { base };
    (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|i| !there.iter().any(|o| o.id == *i)).unwrap()
}

pub fn list(items: &[Item]) -> Value {
    let r = |v: f64| Value::Float((v * 100.0).round() / 100.0);
    Value::Array(
        items
            .iter()
            .map(|i| {
                let mut t = Table::new();
                t.insert("id".into(), i.id.clone().into());
                t.insert("type".into(), i.kind.clone().into());
                for (k, v) in [("cx", i.cx), ("cy", i.cy), ("w", i.w), ("h", i.h)] {
                    t.insert(k.into(), r(v));
                }
                if !i.settings.is_empty() {
                    t.insert("settings".into(), Value::Table(i.settings.clone()));
                }
                Value::Table(t)
            })
            .collect(),
    )
}

impl Page {
    pub fn parse(text: &str) -> Result<Page, String> {
        let t: Table = text.parse().map_err(|e: toml::de::Error| e.message().to_string())?;
        match t.get("schema").and_then(|s| s.as_integer()) {
            Some(SCHEMA) => {}
            Some(n) => return Err(format!("made by another version (schema {n})")),
            None => return Err("no schema".into()),
        }
        let own = t.get("screen").and_then(|s| s.as_table()).into_iter().flatten().map(|(k, v)| (k.clone(), items(v.get("widget")))).collect();
        Ok(Page { all: items(t.get("widget")), own })
    }

    pub fn text(&self) -> String {
        let mut t = Table::new();
        t.insert("schema".into(), SCHEMA.into());
        t.insert("widget".into(), list(&self.all));
        if !self.own.is_empty() {
            let s = self.own.iter().map(|(k, v)| (k.clone(), Value::Table(Table::from_iter([("widget".to_string(), list(v))])))).collect::<Table>();
            t.insert("screen".into(), Value::Table(s));
        }
        format!("# My page: made by Andalus Studio (Widgets). It is written anew each time.\n{}", toml::to_string(&t).unwrap_or_default())
    }

    /// What screen `s` shows.
    pub fn of(&self, s: &Screen) -> &Vec<Item> {
        self.own.get(&s.id).unwrap_or(&self.all)
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty() && self.own.values().all(|v| v.is_empty())
    }
}

/// The saved page: an empty one when there is none; Err when it cannot be read.
pub fn load() -> Result<Page, String> {
    load_from(&file())
}

fn load_from(p: &Path) -> Result<Page, String> {
    match fs::read_to_string(p) {
        Ok(t) => Page::parse(&t).map_err(|e| format!("{}: {e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Page::default()),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

pub fn save(page: &Page) -> Result<(), String> {
    save_to(&file(), page)
}

fn save_to(p: &Path, page: &Page) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{}: {e}", p.display());
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(err)?;
    }
    match load_from(p) {
        Ok(old) if old == *page && p.exists() => return Ok(()),
        Ok(_) if p.exists() => {
            fs::copy(p, p.with_extension("toml.bak")).map_err(err)?;
        }
        Ok(_) => {}
        // not ours to lose: put aside under a name of its own
        Err(_) => {
            let aside = (1..).map(|n| p.with_extension(format!("broken-{n}.toml"))).find(|a| !a.exists()).unwrap();
            fs::rename(p, aside).map_err(err)?;
        }
    }
    let tmp = p.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&tmp, page.text()).map_err(err)?;
    fs::File::open(&tmp).and_then(|f| f.sync_all()).map_err(err)?;
    fs::rename(&tmp, p).map_err(err)
}

/// The plugin a widget of Noctalia's comes from ("author/plugin:entry").
fn plugin(kind: &str) -> Option<&str> {
    kind.split_once(':').map(|x| x.0).filter(|p| p.contains('/'))
}

/// The page as a layout like the presets, so that it is applied, shown and kept on several
/// screens the same way. A plugin's own settings are those of the preset it is known from.
pub fn layout(page: &Page, presets: &[Layout], scr: &[Screen]) -> Layout {
    let mut raw = Table::new();
    raw.insert("id".into(), ID.into());
    raw.insert("widget".into(), list(&page.all));
    let own: Table = scr.iter().filter_map(|s| Some((s.connector.clone(), list(page.own.get(&s.id)?)))).collect();
    let shown = page.all.iter().chain(page.own.values().flatten());
    let mut plugins: Vec<String> = shown.filter_map(|i| plugin(&i.kind)).map(String::from).collect();
    plugins.sort();
    plugins.dedup();
    let mut settings = Table::new();
    for p in &plugins {
        if let Some(v) = presets.iter().find_map(|l| l.raw.get("plugin_settings")?.get(p)) {
            settings.insert(p.clone(), v.clone());
        }
    }
    if !settings.is_empty() {
        raw.insert("plugin_settings".into(), Value::Table(settings));
    }
    if !own.is_empty() {
        raw.insert("screen".into(), Value::Table(own));
    }
    Layout {
        id: ID.into(),
        name: i18n::t("My page", "صفحتي").into(),
        description: if page.is_empty() { "Empty: put the widgets you like on it" } else { "Yours: the widgets you chose, where you put them" }.into(),
        description_ar: if page.is_empty() { "فارغة: ضع عليها الودجتس التي تحبها" } else { "لك وحدك: ودجتاتك حيث وضعتها" }.into(),
        icon: "preferences-desktop-plasma".into(),
        plugins,
        raw: Value::Table(raw),
    }
}

/// The saved page as a layout; one that cannot be read shows as empty (and is kept).
pub fn as_layout(presets: &[Layout]) -> Layout {
    let page = load().unwrap_or_else(|e| {
        eprintln!("andalus-desktop: my page: {e}");
        Page::default()
    });
    layout(&page, presets, &screens::list())
}

/// The widgets of a layout on the screen `connector`.
pub fn on_screen(l: &Layout, connector: &str) -> Vec<Value> {
    let own = l.raw.get("screen").and_then(|s| s.get(connector));
    own.or(l.raw.get("widget")).and_then(|w| w.as_array()).cloned().unwrap_or_default()
}

/// What moves with the sound on the screen `connector`: a preset's `visual`, or the page's own
/// live widgets.
pub fn visual(l: &Layout, connector: &str) -> Option<Value> {
    if l.id != ID {
        return l.raw.get("visual").cloned();
    }
    crate::others::visual_of(&items(Some(&Value::Array(on_screen(l, connector)))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets;

    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("andalus-page-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn some() -> Page {
        let mut a = widgets::def("andalus:clock").unwrap().item("clock".into(), 1280.0, 300.5);
        a.settings.insert("style".into(), "hand".into());
        a.settings.insert("text".into(), "\"quoted\" \\ سطر\nثانٍ".into());
        let b = Item { id: "calendar".into(), kind: "calendar".into(), cx: 10.0, cy: 20.0, w: 300.0, h: 200.0, settings: Table::from_iter([("background_opacity".to_string(), Value::Float(0.45)), ("show_events".to_string(), Value::Boolean(false))]) };
        Page { all: vec![a.clone(), b], own: BTreeMap::from([("ACME | X 1".to_string(), vec![a])]) }
    }

    #[test]
    fn a_page_is_kept_as_it_is() {
        let p = some();
        assert_eq!(Page::parse(&p.text()).unwrap(), p);
        assert_eq!(Page::parse(&Page::default().text()).unwrap(), Page::default());
        assert!(Page::parse("schema = 2").is_err() && Page::parse("widget = 3").is_err() && Page::parse("[[").is_err());
        // what makes no sense is left out, the same name twice gets another
        let t = "schema = 1\n[[widget]]\ntype=\"clock\"\nid=\"a\"\ncx=1\ncy=1\nw=5\nh=5\n[[widget]]\ntype=\"clock\"\nid=\"a\"\ncx=1\ncy=1\nw=5\nh=5\n[[widget]]\ntype=\"clock\"\ncx=1\ncy=1\nw=0\nh=5\n[[widget]]\ncx=1\n";
        let ids: Vec<String> = Page::parse(t).unwrap().all.into_iter().map(|i| i.id).collect();
        assert_eq!(ids, ["a", "clock"]);
    }

    #[test]
    fn nothing_is_lost_on_the_way() {
        let d = dir("save");
        let f = d.join("page.toml");
        assert_eq!(load_from(&f), Ok(Page::default()));
        save_to(&f, &some()).unwrap();
        assert_eq!(load_from(&f).unwrap(), some());
        save_to(&f, &Page::default()).unwrap();
        assert_eq!(load_from(&f.with_extension("toml.bak")).unwrap(), some());
        // the same again does not push the good copy out
        save_to(&f, &Page::default()).unwrap();
        assert_eq!(load_from(&f.with_extension("toml.bak")).unwrap(), some());
        fs::write(&f, "schema = 9\n# from a newer version").unwrap();
        assert!(load_from(&f).is_err());
        save_to(&f, &some()).unwrap();
        assert!(fs::read_to_string(d.join("page.broken-1.toml")).unwrap().contains("newer version"));
        assert_eq!(load_from(&f).unwrap(), some());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn names_on_the_page() {
        assert_eq!(new_id(&[], "styrish/modernclock:clock"), "clock");
        assert_eq!(new_id(&some().all, "andalus:clock"), "clock-2");
        assert_eq!(new_id(&[], "!!"), "widget");
    }
}
