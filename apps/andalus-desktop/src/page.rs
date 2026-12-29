//! "My page": the layouts that belong to the person. The first is empty at first and holds what is
//! put on it in the arranging screen (arrange.rs); more can be made, each with a name. The presets
//! of layouts.toml are never written to (what is changed on them: edits.rs).
//!
//! In a page one arrangement serves every screen, and a screen can have one of its own.
//!
//! - **Files:** the first page is `~/.config/andalus-desktop/page.toml` as it has been since 0.12 (an
//!   older version still reads it); the others are `pages/mine-2.toml`, `pages/mine-3.toml`… The
//!   file's name is the layout's id and never changes, whatever the page is called, so a choice
//!   for a screen (screens.json) and the layout in use stay right. A number is not used twice.
//! - **Words:** those of layouts.toml (`[[widget]]` with id, type, cx, cy, w, h, settings).
//! - **Nothing is lost:** a file is replaced as a whole and the one before is kept (`….toml.bak`); one
//!   that cannot be read is put aside, never overwritten; a removed page is moved to
//!   `pages/removed/` and can be brought back.
use crate::layouts::Layout;
use crate::screens::{self, Screen};
use crate::widgets::Item;
use crate::{i18n, paths};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use toml::{Table, Value};

/// The first page's layout id; the others are "mine-2", "mine-3", …
pub const ID: &str = "mine";
/// So many pages can there be.
pub const PAGES: usize = 24;
/// A page's name has at most so many letters.
pub const NAME: usize = 40;
const SCHEMA: i64 = 1;
/// More than anyone can place; a broken or hostile file does not fill the memory.
const MAX: usize = 200;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// what the person calls it ("" = the first page's own name)
    pub name: String,
    /// on every screen …
    pub all: Vec<Item>,
    /// … but these, by the screen's id (screens.rs)
    pub own: BTreeMap<String, Vec<Item>>,
}

/// Is this layout one of the person's own?
pub fn is_own(id: &str) -> bool {
    id == ID || number_of(id).is_some()
}

/// "mine-3" → 3; the first page is 1 ("mine-1" and "mine-03" are nobody's).
fn number_of(id: &str) -> Option<u32> {
    if id == ID {
        return Some(1);
    }
    let n = id.strip_prefix("mine-")?;
    n.parse().ok().filter(|v: &u32| *v > 1 && v.to_string() == n)
}

fn id_of(n: u32) -> String {
    if n == 1 { ID.into() } else { format!("{ID}-{n}") }
}

/// A name as it can be shown on one line: no control characters, none that turn the direction of
/// what follows, no spaces around, not too long.
pub fn clean_name(s: &str) -> String {
    let one: String = s.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !c.is_control() && !turns(*c)).collect();
    one.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").chars().take(NAME).collect::<String>().trim().to_string()
}

/// Invisible characters that change the direction of the text after them.
pub fn turns(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// The name shown for a page.
pub fn title(id: &str, page: &Page) -> String {
    match (page.name.as_str(), number_of(id)) {
        ("", None | Some(1)) => i18n::t("My page", "صفحتي").into(),
        ("", Some(n)) => i18n::t("Page {}", "الصفحة {}").replace("{}", &n.to_string()),
        (n, _) => n.into(),
    }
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
        Ok(Page { name: clean_name(t.get("name").and_then(|n| n.as_str()).unwrap_or("")), all: items(t.get("widget")), own })
    }

    pub fn text(&self) -> String {
        let mut t = Table::new();
        t.insert("schema".into(), SCHEMA.into());
        if !self.name.is_empty() {
            t.insert("name".into(), self.name.clone().into());
        }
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

/// A removed page that can be brought back.
#[derive(Clone, Debug, PartialEq)]
pub struct Removed {
    file: PathBuf,
    id: String,
    pub name: String,
    /// when (seconds since 1970)
    pub at: u64,
}

/// The folder the pages are in.
pub struct Shelf(pub PathBuf);

/// The person's.
pub fn shelf() -> Shelf {
    Shelf(paths::config_dir())
}

/// The saved page: an empty one when there is none; Err when it cannot be read.
pub fn load(id: &str) -> Result<Page, String> {
    shelf().load(id)
}

impl Shelf {
    fn folder(&self) -> PathBuf {
        self.0.join("pages")
    }

    fn removed_folder(&self) -> PathBuf {
        self.folder().join("removed")
    }

    pub fn file(&self, id: &str) -> PathBuf {
        if id == ID { self.0.join("page.toml") } else { self.folder().join(format!("{id}.toml")) }
    }

    /// The pages there are, in the order they were made; never none: without a file, the first
    /// page, empty.
    pub fn ids(&self) -> Vec<String> {
        let mut n: Vec<u32> = names_in(&self.folder()).filter_map(|f| number_of(f.strip_suffix(".toml")?)).filter(|n| *n > 1).collect();
        if n.is_empty() || self.file(ID).exists() {
            n.push(1);
        }
        n.sort();
        n.into_iter().take(PAGES).map(id_of).collect()
    }

    pub fn load(&self, id: &str) -> Result<Page, String> {
        load_from(&self.file(id))
    }

    pub fn save(&self, id: &str, page: &Page) -> Result<(), String> {
        save_to(&self.file(id), page)
    }

    /// The page worked on last.
    pub fn latest(&self) -> String {
        let when = |id: &String| fs::metadata(self.file(id)).and_then(|m| m.modified()).ok();
        // (the first one when nothing tells them apart)
        self.ids().into_iter().rev().max_by_key(when).unwrap_or_else(|| ID.into())
    }

    /// `want`, or `want 2`, … : one that no other page has.
    pub fn free_name(&self, want: &str, but: Option<&str>) -> String {
        let taken: Vec<String> = self.ids().into_iter().filter(|i| Some(i.as_str()) != but).map(|i| title(&i, &self.load(&i).unwrap_or_default())).collect();
        let want = clean_name(want);
        if !taken.contains(&want) {
            return want;
        }
        // (room for the number: a long name is cut, not the number)
        let short: String = want.chars().take(NAME - 4).collect();
        (2..).map(|n| format!("{} {n}", short.trim_end())).find(|n| !taken.contains(n)).unwrap()
    }

    /// A new page; its id. Never in the place of another one.
    pub fn create(&self, page: &Page) -> Result<String, String> {
        if self.ids().len() >= PAGES {
            return Err(i18n::t("There are 24 pages: remove one first", "لديك 24 صفحة: أزل واحدة أولًا").into());
        }
        // the first page exists only in thought until something is kept: it stays the first
        if !self.file(ID).exists() && self.ids() == [ID] {
            self.save(ID, &Page::default())?;
        }
        // (a removed page's number stays its own, also when only its copy is left)
        let used = names_in(&self.folder()).chain(names_in(&self.removed_folder())).filter_map(|f| number_of(f.split('.').next()?)).max();
        let id = id_of(used.unwrap_or(1).max(1) + 1);
        self.save(&id, page)?;
        Ok(id)
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<(), String> {
        let mut p = self.load(id)?;
        p.name = clean_name(name);
        self.save(id, &p)
    }

    /// Off the shelf, whole, into `pages/removed/`. The last page stays.
    pub fn remove(&self, id: &str) -> Result<(), String> {
        let ids = self.ids();
        if ids.len() < 2 || !ids.iter().any(|i| i == id) {
            return Err(i18n::t("The last page stays: it can be emptied instead", "الصفحة الأخيرة تبقى: يمكنك إفراغها بدلًا من ذلك").into());
        }
        let d = self.removed_folder();
        fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        let now = crate::settings::now();
        let to = (0..).map(|k| d.join(format!("{id}.{}.toml", now + k))).find(|p| !p.exists()).unwrap();
        fs::rename(self.file(id), &to).map_err(|e| format!("{}: {e}", to.display()))
    }

    /// The removed pages, the newest first.
    pub fn removed(&self) -> Vec<Removed> {
        let d = self.removed_folder();
        let mut out: Vec<Removed> = names_in(&d)
            .filter_map(|f| {
                let (id, at) = f.strip_suffix(".toml")?.split_once('.')?;
                let (at, file) = (at.parse().ok()?, d.join(&f));
                number_of(id)?;
                Some(Removed { name: title(id, &load_from(&file).unwrap_or_default()), id: id.into(), file, at })
            })
            .collect();
        out.sort_by(|a, b| (b.at, &b.id).cmp(&(a.at, &a.id)));
        out
    }

    /// Back in its place, under its own id (or a new one, should that be taken).
    pub fn bring_back(&self, r: &Removed) -> Result<String, String> {
        if self.ids().len() >= PAGES {
            return Err(i18n::t("There are 24 pages: remove one first", "لديك 24 صفحة: أزل واحدة أولًا").into());
        }
        let err = |e: std::io::Error| format!("{}: {e}", r.file.display());
        let to = self.file(&r.id);
        if to.exists() {
            let id = self.create(&load_from(&r.file)?)?;
            fs::rename(&r.file, r.file.with_extension("toml.back")).map_err(err)?;
            return Ok(id);
        }
        fs::rename(&r.file, to).map_err(err)?;
        Ok(r.id.clone())
    }
}

fn names_in(d: &Path) -> impl Iterator<Item = String> {
    fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok())
}

fn load_from(p: &Path) -> Result<Page, String> {
    match fs::read_to_string(p) {
        Ok(t) => Page::parse(&t).map_err(|e| format!("{}: {e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Page::default()),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

fn save_to(p: &Path, page: &Page) -> Result<(), String> {
    let old = load_from(p);
    if p.exists() && old.as_ref() == Ok(page) {
        return Ok(());
    }
    replace_file(p, Some(page.text()), old.is_ok())
}

/// `text` (None: nothing) in the place of a file; the one before is kept beside it.
pub fn replace_file(p: &Path, text: Option<String>, readable: bool) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{}: {e}", p.display());
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(err)?;
    }
    if !readable {
        // not ours to lose: put aside under a name of its own
        let aside = (1..).map(|n| p.with_extension(format!("broken-{n}.toml"))).find(|a| !a.exists()).unwrap();
        fs::rename(p, aside).map_err(err)?;
    } else if p.exists() {
        fs::copy(p, p.with_extension("toml.bak")).map_err(err)?;
    }
    let Some(text) = text else {
        return if p.exists() { fs::remove_file(p).map_err(err) } else { Ok(()) };
    };
    let tmp = p.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&tmp, text).map_err(err)?;
    fs::File::open(&tmp).and_then(|f| f.sync_all()).map_err(err)?;
    fs::rename(&tmp, p).map_err(err)
}

/// The plugin a widget of Noctalia's comes from ("author/plugin:entry").
fn plugin(kind: &str) -> Option<&str> {
    kind.split_once(':').map(|x| x.0).filter(|p| p.contains('/'))
}

/// The plugins that draw widgets of these kinds, and their own settings as a preset has them.
pub fn plugins_of<'a>(kinds: impl Iterator<Item = &'a str>, presets: &[Layout]) -> (Vec<String>, Table) {
    let mut plugins: Vec<String> = kinds.filter_map(plugin).map(String::from).collect();
    plugins.sort();
    plugins.dedup();
    let known = |p: &String| presets.iter().find_map(|l| l.raw.get("plugin_settings")?.get(p)).cloned();
    let settings = plugins.iter().filter_map(|p| Some((p.clone(), known(p)?))).collect();
    (plugins, settings)
}

/// A page as a layout like the presets, so that it is applied, shown and kept on several
/// screens the same way. A plugin's own settings are those of the preset it is known from.
pub fn layout(id: &str, page: &Page, presets: &[Layout], scr: &[Screen]) -> Layout {
    let mut raw = Table::new();
    raw.insert("id".into(), id.into());
    raw.insert("widget".into(), list(&page.all));
    let own: Table = scr.iter().filter_map(|s| Some((s.connector.clone(), list(page.own.get(&s.id)?)))).collect();
    let shown = page.all.iter().chain(page.own.values().flatten());
    let (plugins, settings) = plugins_of(shown.map(|i| i.kind.as_str()), presets);
    if !settings.is_empty() {
        raw.insert("plugin_settings".into(), Value::Table(settings));
    }
    if !own.is_empty() {
        raw.insert("screen".into(), Value::Table(own));
    }
    Layout {
        id: id.into(),
        name: title(id, page),
        description: if page.is_empty() { "Empty: put the widgets you like on it" } else { "Yours: the widgets you chose, where you put them" }.into(),
        description_ar: if page.is_empty() { "فارغة: ضع عليها الودجتس التي تحبها" } else { "لك وحدك: ودجتاتك حيث وضعتها" }.into(),
        icon: "preferences-desktop-plasma".into(),
        plugins,
        raw: Value::Table(raw),
    }
}

/// The saved pages as layouts; one that cannot be read shows as empty, says so, and is kept.
pub fn as_layouts(presets: &[Layout]) -> Vec<Layout> {
    let (shelf, scr) = (shelf(), screens::list());
    let of = |id: &String| match shelf.load(id) {
        Ok(p) => layout(id, &p, presets, &scr),
        Err(e) => {
            eprintln!("andalus-desktop: my page: {e}");
            let mut l = layout(id, &Page::default(), presets, &scr);
            l.description = "Its file could not be read; it is kept as it is".into();
            l.description_ar = "تعذرت قراءة ملفها، وهو محفوظ كما هو".into();
            l
        }
    };
    shelf.ids().iter().map(of).collect()
}

/// One of the person's own with nothing on it: next, previous and the automatic changes pass it by.
pub fn is_bare(l: &Layout) -> bool {
    let none = |w: Option<&Value>| w.and_then(|w| w.as_array()).is_none_or(|w| w.is_empty());
    is_own(&l.id) && none(l.raw.get("widget")) && l.raw.get("screen").and_then(|s| s.as_table()).is_none_or(|s| s.values().all(|v| none(Some(v))))
}

/// The widgets of a layout on the screen `connector`.
pub fn on_screen(l: &Layout, connector: &str) -> Vec<Value> {
    let own = l.raw.get("screen").and_then(|s| s.get(connector));
    own.or(l.raw.get("widget")).and_then(|w| w.as_array()).cloned().unwrap_or_default()
}

/// What moves with the sound on the screen `connector`: a preset's `visual`, or the page's own
/// live widgets.
pub fn visual(l: &Layout, connector: &str) -> Option<Value> {
    if !is_own(&l.id) {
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
        Page { name: "العمل".into(), all: vec![a.clone(), b], own: BTreeMap::from([("ACME | X 1".to_string(), vec![a])]) }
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

    #[test]
    fn a_page_of_0_12_goes_on_as_it_is() {
        let d = dir("old");
        let s = Shelf(d.clone());
        let old = "# My page: made by Andalus Studio (Widgets). It is written anew each time.\nschema = 1\n\n[[widget]]\nid = \"top\"\ntype = \"andalus:top\"\ncx = 2130\ncy = 520.5\nw = 700.0\nh = 720.0\n\n[screen.\"ACME | X 1\"]\nwidget = []\n";
        fs::write(s.file(ID), old).unwrap();
        assert_eq!(s.ids(), [ID]);
        let p = s.load(ID).unwrap();
        assert_eq!((p.all.len(), p.own.len(), title(ID, &p).is_empty()), (1, 1, false));
        // reading, and making others beside it, does not touch it
        let two = s.create(&Page { name: "Two".into(), ..some() }).unwrap();
        assert_eq!((two.as_str(), s.ids().len()), ("mine-2", 2));
        assert_eq!(fs::read_to_string(s.file(ID)).unwrap(), old);
        // a new name keeps the rest, and the old file as a copy
        s.rename(ID, "  Work\n\u{202e}desk ").unwrap();
        assert_eq!(s.load(ID).unwrap(), Page { name: "Work desk".into(), ..p });
        assert_eq!(fs::read_to_string(d.join("page.toml.bak")).unwrap(), old);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn pages_come_go_and_come_back() {
        let d = dir("shelf");
        let s = Shelf(d.clone());
        assert_eq!(s.ids(), [ID]);
        assert!(s.remove(ID).is_err(), "the last one stays");
        let a = s.create(&some()).unwrap();
        // the empty first page is there for good now
        assert_eq!(s.ids(), [ID, "mine-2"]);
        s.remove(&a).unwrap();
        assert_eq!(s.ids(), [ID]);
        // its number is not given to another page
        let b = s.create(&Page { name: "b".into(), ..Default::default() }).unwrap();
        assert_eq!(b, "mine-3");
        let r = s.removed();
        assert_eq!((r.len(), r[0].name.as_str()), (1, "العمل"));
        assert_eq!(s.bring_back(&r[0]).unwrap(), a);
        assert_eq!(s.load(&a).unwrap(), some());
        assert!(s.removed().is_empty());
        // the first can go too, while there is another, and comes back as the first
        s.save(ID, &some()).unwrap();
        s.remove(ID).unwrap();
        assert_eq!(s.ids(), ["mine-2", "mine-3"]);
        // something else has its place by now: it gets another, nothing is replaced
        fs::write(s.file(ID), "broken [").unwrap();
        assert_eq!(s.bring_back(&s.removed()[0]).unwrap(), "mine-4");
        assert_eq!(fs::read_to_string(s.file(ID)).unwrap(), "broken [");
        assert!(s.rename(ID, "x").is_err());
        assert_eq!(fs::read_to_string(s.file(ID)).unwrap(), "broken [");
        // one that cannot be read can be removed, and is kept as it is
        s.remove(ID).unwrap();
        assert_eq!(fs::read_to_string(&s.removed()[0].file).unwrap(), "broken [");
        while s.ids().len() < PAGES {
            s.create(&some()).unwrap();
        }
        assert!(s.create(&some()).is_err());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn ids_and_names() {
        assert!(is_own("mine") && is_own("mine-2") && is_own("mine-17"));
        for no in ["mine-1", "mine-02", "mine-", "mine-x", "mine-2.broken-1", "min", "music", "mine-+3", ""] {
            assert!(!is_own(no), "{no}");
        }
        let d = dir("names");
        let s = Shelf(d.clone());
        s.create(&Page { name: "Work".into(), ..Default::default() }).unwrap();
        assert_eq!((s.free_name("Work", None).as_str(), s.free_name("Work", Some("mine-2")).as_str(), s.free_name("Home", None).as_str()), ("Work 2", "Work", "Home"));
        let long = "x".repeat(90);
        assert_eq!(clean_name(&long).len(), NAME);
        assert_eq!(clean_name(" \t\u{2066} "), "");
        fs::remove_dir_all(d).unwrap();
    }
}
