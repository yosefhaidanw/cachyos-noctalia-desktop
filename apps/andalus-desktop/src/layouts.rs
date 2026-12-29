//! Desktop layouts: ~/.config/desktop-layouts/layouts.toml -> the [desktop_widgets] block of
//! Noctalia's settings.toml (validated with `noctalia config validate`, then atomically renamed).
//! A layout's `plugins = [...]` run only while that layout is shown.
//!
//! With several screens each has its widgets, fitted to its own size: the same layout on all, or
//! one of its own (screens.rs keeps the choices). When screens come, go or change, `sync` puts
//! only what is missing or misfit right; widgets the user moved (Win+Alt+E) stay as they are.
use crate::screens::{self, Placed, Scope, Screen, Store};
use crate::{edits, noctalia, others, page, paths, widgets};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::Duration;
use toml::Value;

const DESIGN_W: f64 = 2560.0;
const DESIGN_H: f64 = 1440.0;
const INT_AS_FLOAT: &[&str] = &["background_radius", "background_padding"];

#[derive(Clone, Debug)]
pub struct Layout {
    pub id: String,
    pub name: String,
    pub description: String,
    /// the description in Arabic (`description_ar`; empty in an older copy of layouts.toml)
    pub description_ar: String,
    pub icon: String,
    pub plugins: Vec<String>,
    pub raw: Value,
}

pub struct Doc {
    /// `output`, `width` and `height` of layouts.toml: set by hand they name the one screen (and
    /// the size) the layouts are for; "auto" / 0 = every screen, each at its own size
    pub output: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub layouts: Vec<Layout>,
}

/// Where a layout goes: a connector and its logical size.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub output: String,
    pub w: f64,
    pub h: f64,
}

/// How the 2560×1440 design lands on a screen: scale of both axes and where it starts. A screen
/// turned upright shows it whole, across its width in the middle (stretched to the full height,
/// boxes and texts would not fit their places).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub sx: f64,
    pub sy: f64,
    pub oy: f64,
}

pub fn fit(w: f64, h: f64) -> Fit {
    let band = if w < h { w * DESIGN_H / DESIGN_W } else { h };
    Fit { sx: w / DESIGN_W, sy: band / DESIGN_H, oy: (h - band) / 2.0 }
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn num(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Integer(i)) => *i as f64,
        Some(Value::Float(f)) => *f,
        _ => 0.0,
    }
}

/// The ready-made layouts as they were made, without the person's changes.
pub fn presets() -> Vec<Layout> {
    read().map(|r| r.1).unwrap_or_default()
}

pub fn preset(id: &str) -> Option<Layout> {
    presets().into_iter().find(|l| l.id == id)
}

fn read() -> Result<(Value, Vec<Layout>), String> {
    let p = paths::layouts_file();
    let text = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let root: Value = text.parse::<toml::Table>().map(Value::Table).map_err(|e| format!("{}: {e}", p.display()))?;
    let layouts = root
        .get("layout")
        .and_then(|l| l.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|l| Layout {
            id: s(&l, "id"),
            name: s(&l, "name"),
            description: s(&l, "description"),
            description_ar: s(&l, "description_ar"),
            icon: s(&l, "icon"),
            plugins: l
                .get("plugins")
                .and_then(|p| p.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default(),
            raw: l,
        })
        .collect::<Vec<_>>();
    if layouts.is_empty() {
        return Err(format!("no [[layout]] in {}", p.display()));
    }
    // the person's own pages come first; a preset cannot take their names
    Ok((root, layouts.into_iter().filter(|l| !page::is_own(&l.id)).collect()))
}

/// All there is to show: one's own pages, and the ready-made ones with what was changed on them.
pub fn load() -> Result<Doc, String> {
    let (root, made) = read()?;
    let presets: Vec<Layout> = made
        .iter()
        .map(|l| match edits::load(&l.id) {
            Ok(e) if edits::can(&l.id) => edits::apply(l, &e, &made),
            Ok(_) => l.clone(),
            Err(e) => {
                eprintln!("andalus-desktop: changes on {}: {e}", l.id);
                l.clone()
            }
        })
        .collect();
    let layouts: Vec<Layout> = page::as_layouts(&presets).into_iter().chain(presets).collect();
    // `output = "auto"` (or missing) and `width`/`height` = 0 (or missing): the screens' own
    let output = root.get("output").and_then(|v| v.as_str()).unwrap_or("auto").to_string();
    let width = root.get("width").map(|v| num(Some(v))).filter(|w| *w > 0.0);
    let height = root.get("height").map(|v| num(Some(v))).filter(|h| *h > 0.0);
    Ok(Doc { output: (output != "auto").then_some(output), width, height, layouts })
}

impl Doc {
    pub fn find(&self, id: &str) -> Option<&Layout> {
        self.layouts.iter().find(|l| l.id == id)
    }

    fn place(&self, s: &Screen) -> Place {
        // (a size set by hand counts for the screen it was set for, or the only one)
        Place { output: s.connector.clone(), w: self.width.unwrap_or(s.w as f64), h: self.height.unwrap_or(s.h as f64) }
    }

    /// The places of `scope` on the screens `l`.
    fn places(&self, scope: &Scope, l: &[Screen]) -> Result<Vec<Place>, String> {
        if let (Some(o), Scope::All) = (&self.output, scope) {
            let s = l.iter().find(|s| s.connector == *o).or_else(|| screens::main_of(l));
            let size = |v: Option<f64>, s: Option<i32>, d: f64| v.or(s.map(|x| x as f64)).unwrap_or(d);
            return Ok(vec![Place { output: o.clone(), w: size(self.width, s.map(|s| s.w), DESIGN_W), h: size(self.height, s.map(|s| s.h), DESIGN_H) }]);
        }
        let v: Vec<Place> = screens::of_scope(scope, l).iter().map(|s| self.place(s)).collect();
        if v.is_empty() {
            return Err("no screen found (or set its connector in layouts.toml: output = \"…\")".into());
        }
        Ok(v)
    }
}

/// The main screen's layout.
pub fn current() -> String {
    fs::read_to_string(paths::layout_state()).map(|s| s.trim().to_string()).unwrap_or_default()
}

pub fn preview(id: &str) -> Option<PathBuf> {
    let p = paths::previews_dir().join(format!("{id}.jpg"));
    p.exists().then_some(p)
}

fn tval(key: &str, v: &Value) -> String {
    match v {
        Value::Boolean(b) => b.to_string(),
        Value::Integer(i) if INT_AS_FLOAT.contains(&key) => format!("{:.1}", *i as f64),
        Value::Integer(i) => i.to_string(),
        Value::Float(f) => {
            let s = f.to_string();
            if s.contains('.') || s.contains('e') { s } else { format!("{s}.0") }
        }
        Value::Array(a) => format!("[ {} ]", a.iter().map(|x| tval(key, x)).collect::<Vec<_>>().join(", ")),
        Value::String(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
        other => other.to_string(),
    }
}

fn fl(x: f64) -> String {
    let s = x.to_string();
    if s.contains('.') { s } else { format!("{s}.0") }
}

/// The [desktop_widgets] block with the layouts at their places, then the widgets in `keep` (id and
/// table, as they are), under `head` (the block's other settings) when there is one.
fn widgets_block(at: &[(Place, &Layout)], keep: &[(String, toml::Table)], head: Option<&toml::Table>) -> String {
    // (the widgets we draw ourselves are not Noctalia's: desk.rs)
    let widgets = |l: &Layout, p: &Place| {
        let mut w = page::on_screen(l, &p.output);
        w.retain(|w| !s(w, "type").starts_with(widgets::PREFIX));
        w.iter_mut().for_each(|w| {
            others::native(w);
        });
        w
    };
    let mut ids: Vec<String> = at.iter().flat_map(|(p, l)| widgets(l, p).into_iter().map(move |w| format!("{}@{}", s(&w, "id"), p.output))).collect();
    ids.extend(keep.iter().map(|k| k.0.clone()));
    let mut lines = vec!["[desktop_widgets]".to_string(), "schema_version = 2".into()];
    for (k, v) in head.into_iter().flatten() {
        if !matches!(k.as_str(), "schema_version" | "widget_order") && !v.is_table() {
            lines.push(format!("{k} = {}", tval(k, v)));
        }
    }
    lines.push("widget_order = [".into());
    lines.push(ids.iter().map(|id| format!("    {}", tval("", &Value::String(id.clone())))).collect::<Vec<_>>().join(",\n"));
    lines.extend(["]", "", "    [desktop_widgets.grid]"].map(String::from));
    match head.and_then(|h| h.get("grid")).and_then(|g| g.as_table()) {
        Some(g) => lines.extend(g.iter().map(|(k, v)| format!("    {k} = {}", tval(k, v)))),
        None => lines.extend(["    cell_size = 16", "    major_interval = 4", "    visible = true"].map(String::from)),
    }
    lines.push(String::new());
    for (p, l) in at {
        let f = fit(p.w, p.h);
        let out = &p.output;
        for w in &widgets(l, p) {
            let key = format!("desktop_widgets.widget.\"{}@{out}\"", s(w, "id"));
            lines.push(format!("    [{key}]"));
            lines.push(format!("    box_height = {}", fl(num(w.get("h")) * f.sy)));
            lines.push(format!("    box_width = {}", fl(num(w.get("w")) * f.sx)));
            lines.push(format!("    cx = {}", fl(num(w.get("cx")) * f.sx)));
            lines.push(format!("    cy = {}", fl(f.oy + num(w.get("cy")) * f.sy)));
            lines.push(format!("    output = \"{out}\""));
            lines.push(format!("    placement_height = {}", fl(p.h)));
            lines.push(format!("    placement_width = {}", fl(p.w)));
            lines.push(format!("    rotation = {}", fl(num(w.get("rotation")))));
            lines.push(format!("    type = \"{}\"", s(w, "type")));
            lines.push(String::new());
            if let Some(st) = w.get("settings").and_then(|x| x.as_table()) {
                push_settings(&mut lines, &key, st);
            }
        }
    }
    for (id, w) in keep {
        let key = format!("desktop_widgets.widget.{}", tval("", &Value::String(id.clone())));
        lines.push(format!("    [{key}]"));
        lines.extend(w.iter().filter(|(_, v)| !v.is_table()).map(|(k, v)| format!("    {} = {}", tkey(k), tval(k, v))));
        lines.push(String::new());
        if let Some(st) = w.get("settings").and_then(|x| x.as_table()) {
            push_settings(&mut lines, &key, st);
        }
    }
    lines.join("\n") + "\n"
}

fn tkey(k: &str) -> String {
    if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') { k.into() } else { tval("", &Value::String(k.into())) }
}

fn push_settings(lines: &mut Vec<String>, key: &str, st: &toml::Table) {
    if st.is_empty() {
        return;
    }
    lines.push(format!("        [{key}.settings]"));
    let mut keys: Vec<_> = st.keys().collect();
    keys.sort();
    for k in keys {
        lines.push(format!("        {} = {}", tkey(k), tval(k, &st[k])));
    }
    lines.push(String::new());
}

/// Start index of the column-0 table header `hdr` (exact line), if present.
fn find_header(text: &str, hdr: &str) -> Option<usize> {
    let mut pos = 0;
    for line in text.split_inclusive('\n') {
        if line.trim_end() == hdr {
            return Some(pos);
        }
        pos += line.len();
    }
    None
}

/// End of the table starting at `start`: the next column-0 line starting with '[' that does not
/// belong to the same table family (`prefix`).
fn table_end(text: &str, start: usize, prefix: &str) -> usize {
    let mut pos = start;
    let mut first = true;
    for line in text[start..].split_inclusive('\n') {
        if !first && line.starts_with('[') && !line.starts_with(prefix) {
            return pos;
        }
        first = false;
        pos += line.len();
    }
    text.len()
}

/// The widgets in Noctalia's settings, in their order, and the block's other settings.
type Widgets = Vec<(String, toml::Table)>;

fn read_widgets(text: &str) -> Option<(Widgets, toml::Table)> {
    let t = text.parse::<toml::Table>().ok()?;
    let head = t.get("desktop_widgets")?.as_table()?.clone();
    let all = head.get("widget").and_then(|w| w.as_table()).cloned().unwrap_or_default();
    let order: Vec<String> =
        head.get("widget_order").and_then(|o| o.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    // (`widget_order` decides what is shown; one that is not in it is kept too, at the end)
    let mut ids: Vec<&String> = order.iter().filter(|id| all.contains_key(*id)).collect();
    ids.extend(all.keys().filter(|k| !order.contains(k)));
    ids.dedup();
    let w = ids.into_iter().filter_map(|id| Some((id.clone(), all[id].as_table()?.clone()))).collect();
    Some((w, head))
}

fn output_of(w: &toml::Table) -> &str {
    w.get("output").and_then(|o| o.as_str()).unwrap_or("")
}

/// `text` with the layouts at their places. `keep`: which of the widgets there stay.
fn place_layouts(text: &str, at: &[(Place, &Layout)], keep: Option<&(Widgets, toml::Table)>) -> String {
    let block = widgets_block(at, keep.map_or(&[], |k| &k.0), keep.map(|k| &k.1));
    let mut text = replace_table(text, "[desktop_widgets]", "[desktop_widgets", &block);
    for (_, l) in at {
        if let Some(ps) = l.raw.get("plugin_settings").and_then(|p| p.as_table()) {
            for (pid, tbl) in ps {
                let tbl = &others::plugin_settings(pid, tbl, l);
                let hdr = format!("[plugin_settings.\"{pid}\"]");
                let mut body = format!("{hdr}\n");
                if let Some(t) = tbl.as_table() {
                    for (k, v) in t {
                        body.push_str(&format!("{k} = {}\n", tval(k, v)));
                    }
                }
                text = replace_table(&text, &hdr, &hdr, &body);
            }
        }
    }
    text
}

fn replace_table(text: &str, hdr: &str, family: &str, body: &str) -> String {
    match find_header(text, hdr) {
        Some(st) => {
            let end = table_end(text, st, family);
            let sep = if end < text.len() { "\n" } else { "" };
            format!("{}{}{}{}", &text[..st], body, sep, &text[end..])
        }
        None => format!("{}\n\n{}", text.trim_end(), body),
    }
}

fn write_settings(make: impl Fn(&str) -> Option<String>) -> Result<bool, String> {
    noctalia::rewrite(
        &paths::noctalia_settings(),
        |t| Ok(make(t)),
        |f| noctalia::validate(f).then_some(()).ok_or("noctalia config validate rejected the new settings; nothing changed".into()),
    )
}

/// The main screen's layout, for everyone who follows it (the visual reads the others' from the
/// store; it looks again whenever this file is written).
fn write_current(id: &str) -> Result<(), String> {
    let _ = fs::create_dir_all(paths::layout_state().parent().unwrap());
    fs::write(paths::layout_state(), format!("{id}\n")).map_err(|e| e.to_string())
}

/// One change of layouts at a time, also across processes (the CLI): a lock file is held.
fn one_at_a_time() -> Result<fs::File, String> {
    let lock_path = paths::layout_state().with_file_name(".apply.lock");
    let _ = fs::create_dir_all(lock_path.parent().unwrap());
    let lock = fs::OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    Ok(lock)
}

/// Plugins that our presets no longer use: what they showed is drawn by us now.
const RETIRED: [&str; 1] = ["yahya637/process-monitor"];

/// Widgets of Noctalia's that a preset had once and that are drawn by us now, or are gone.
const DROPPED: [(&str, &[&str]); 1] = [(
    "dashboard",
    &[
        "time", "date", "calendar", "g-cpu", "gl-cpu", "g-gpu", "gl-gpu", "g-ram", "gl-ram", "g-cputemp", "gl-cputemp", "g-gputemp", "gl-gputemp",
        "g-vram", "gl-vram", "graph-cpugpu", "graph-net",
    ],
)];

/// Is this widget on the desktop one that an update left behind? `shown`: the layout on its screen.
/// One that the person put there with Noctalia's editor has another name, and an edited layouts.toml
/// that still has it keeps it.
fn left_behind(id: &str, w: &toml::Table, shown: Option<&Layout>, still: bool) -> bool {
    let kind = w.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if !still && RETIRED.iter().any(|r| kind.strip_prefix(r).is_some_and(|x| x.starts_with(':'))) {
        return true;
    }
    let (Some(l), id) = (shown, id.split('@').next().unwrap_or(id)) else { return false };
    let has = |x: &Value| s(x, "id") == id && !s(x, "type").starts_with(widgets::PREFIX);
    DROPPED.iter().any(|(of, ids)| *of == l.id && ids.contains(&id)) && !l.raw.get("widget").and_then(|w| w.as_array()).is_some_and(|w| w.iter().any(has))
}

/// After an update: what the new presets no longer have leaves the desktop, and a retired plugin
/// stops, unless a layout still has it (an edited layouts.toml).
pub fn retire() -> Result<(), String> {
    if !noctalia::available() {
        return Ok(());
    }
    let doc = load()?;
    let still = doc.layouts.iter().any(|l| l.plugins.iter().any(|p| RETIRED.contains(&p.as_str())));
    let _lock = one_at_a_time()?;
    let (st, cur, scr) = (screens::load(), current(), screens::list());
    // (a screen that is not there now: nobody knows which layout those are of)
    let on = |out: &str| match scr.iter().find(|s| s.connector == out) {
        Some(s) => doc.find(&shown_on(&st, s, &cur)),
        None => doc.find(&cur).filter(|_| out.is_empty()),
    };
    let old = |w: &(String, toml::Table)| left_behind(&w.0, &w.1, on(output_of(&w.1)), still);
    if !read_widgets(&fs::read_to_string(paths::noctalia_settings()).unwrap_or_default()).is_some_and(|(w, _)| w.iter().any(old)) {
        return Ok(());
    }
    let shown: Vec<&Layout> = scr.iter().filter_map(|s| doc.find(&shown_on(&st, s, &cur))).collect();
    with_plugins(&doc, &shown, || {
        write_settings(|text| {
            let (mut w, head) = read_widgets(text)?;
            w.retain(|w| !old(w));
            Some(place_layouts(text, &[], Some(&(w, head))))
        })
        .map(|_| ())
    })
}

/// Run `write` with the plugins of the layouts `shown` running: theirs are started first, the
/// other on-demand ones stopped afterwards.
fn with_plugins(doc: &Doc, shown: &[&Layout], write: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let on_demand: BTreeSet<String> = doc.layouts.iter().flat_map(|x| x.plugins.clone()).chain(RETIRED.map(String::from)).collect();
    let want: BTreeSet<String> = shown.iter().flat_map(|l| l.plugins.clone()).collect();
    let have = noctalia::enabled_plugins();
    let started: Vec<_> = want.difference(&have).filter(|p| noctalia::plugin("enable", p)).cloned().collect();
    if !started.is_empty() {
        for _ in 0..20 {
            let now = noctalia::enabled_plugins();
            if started.iter().all(|p| now.contains(p)) {
                break;
            }
            sleep(Duration::from_millis(500));
        }
        sleep(Duration::from_millis(1000)); // let Noctalia finish writing its own [plugins] change
    }
    write()?;
    let stop: Vec<_> = on_demand.difference(&want).filter(|p| have.contains(*p)).cloned().collect();
    if !stop.is_empty() {
        sleep(Duration::from_millis(1000));
        for p in stop {
            noctalia::plugin("disable", &p);
        }
    }
    Ok(())
}

/// The layout id screen `s` shows (`current`: the main screen's, `layouts::current()`).
pub fn shown_on(st: &Store, s: &Screen, current: &str) -> String {
    st.layout.wanted(s).cloned().unwrap_or_else(|| current.to_string())
}

/// Apply a layout to every screen, or to one.
pub fn apply(doc: &Doc, l: &Layout, scope: &Scope) -> Result<(), String> {
    let _lock = one_at_a_time()?;
    let scr = screens::list();
    let at: Vec<(Place, &Layout)> = doc.places(scope, &scr)?.into_iter().map(|p| (p, l)).collect();
    let cur = current();
    let mut st = screens::load();
    st.layout.choose(scope, &l.id, &cur, &scr);
    // the other screens' widgets stay when only one is changed, or when a screen that is away has
    // a choice of its own
    let keep_others = st.layout != Default::default() || *scope != Scope::All;
    let shown: Vec<&Layout> = match scr.is_empty() {
        true => vec![l],
        false => scr.iter().filter_map(|s| doc.find(&shown_on(&st, s, if st.layout == Default::default() { &l.id } else { &cur }))).collect(),
    };
    with_plugins(doc, &shown, || {
        write_settings(|text| {
            let kept = read_widgets(text).filter(|_| keep_others).map(|(w, head)| {
                let away = |w: &toml::Table| !at.iter().any(|(p, _)| p.output == output_of(w));
                (w.into_iter().filter(|(_, w)| away(w)).collect(), head)
            });
            Some(place_layouts(text, &at, kept.as_ref()))
        })?;
        screens::update(|s| {
            s.layout.choose(scope, &l.id, &cur, &scr);
            // sizes are remembered only where there is more than one screen to tell apart
            if scr.len() > 1 || !s.placed.is_empty() {
                if !keep_others {
                    s.placed.clear();
                }
                for x in screens::of_scope(scope, &scr) {
                    s.set_placed(&x);
                }
            }
        });
        let main = screens::main_of(&scr).map(|m| shown_on(&screens::load(), m, &l.id));
        write_current(main.as_deref().unwrap_or(&l.id))
    })
}

// ───────────────────────────── screens that come, go and change

/// Move a widget from a screen of size `old` to one of size `new`. Its place is relative to its
/// `placement_*` (Noctalia moves widgets itself when a screen's size changes, but keeps their
/// boxes); the boxes are as fitted to `old`.
fn refit(w: &mut toml::Table, old: (f64, f64), new: (f64, f64)) {
    let get = |w: &toml::Table, k: &str| num(w.get(k));
    let size = |v: f64, d: f64| if v > 0.0 { v } else { d };
    let (pw, ph) = (size(get(w, "placement_width"), old.0), size(get(w, "placement_height"), old.1));
    let (a, b) = (fit(old.0, old.1), fit(new.0, new.1));
    let x = get(w, "cx") / pw * old.0 / a.sx;
    let y = (get(w, "cy") / ph * old.1 - a.oy) / a.sy;
    let r = |v: f64| Value::Float((v * 1000.0).round() / 1000.0);
    let (bw, bh) = (get(w, "box_width") / a.sx * b.sx, get(w, "box_height") / a.sy * b.sy);
    for (k, v) in [("cx", x * b.sx), ("cy", b.oy + y * b.sy), ("box_width", bw), ("box_height", bh), ("placement_width", new.0), ("placement_height", new.1)] {
        w.insert(k.into(), r(v));
    }
}

/// What the widgets need so that every connected screen has its own, or None: they are right.
/// Changes `placed` (what is where) to match. Returns the widgets that stay and the screens that
/// get their layout anew.
fn plan(widgets: &Widgets, placed: &mut BTreeMap<String, Placed>, scr: &[Screen]) -> Option<(Widgets, Vec<Screen>)> {
    let size = |p: &Placed| (p.w as f64, p.h as f64);
    let mut st = Store { placed: std::mem::take(placed), ..Store::default() };
    let at_start = st.placed.clone();
    let mut out: Widgets = vec![];
    // who each connector's widgets belong to
    let mut dropped: BTreeSet<String> = BTreeSet::new();
    let mut moves: BTreeMap<String, Screen> = BTreeMap::new();
    let mine: BTreeMap<String, Option<Placed>> = scr.iter().map(|s| (s.id.clone(), st.placed(s).cloned())).collect();
    for s in scr {
        if let Some(p) = &mine[&s.id] {
            if p.connector != s.connector || size(p) != (s.w as f64, s.h as f64) {
                moves.insert(p.connector.clone(), s.clone());
            }
        }
    }
    // an absent screen's connector is in use by another screen now: its widgets would show there.
    // It gets its layout anew when it is back.
    let connected = |k: &String| scr.iter().any(|s| st.placed(s).is_some() && st.placed.get(k) == st.placed(s));
    let gone: Vec<String> = st.placed.iter().filter(|(k, p)| !connected(k) && scr.iter().any(|s| s.connector == p.connector)).map(|(k, _)| k.clone()).collect();
    for k in gone {
        if let Some(p) = st.placed.remove(&k) {
            dropped.insert(p.connector);
        }
    }
    for (id, w) in widgets {
        let on = output_of(w).to_string();
        let owned = mine.values().flatten().any(|p| p.connector == on);
        if let Some(s) = moves.get(&on) {
            let mut w = w.clone();
            let old = mine[&s.id].as_ref().map(size).unwrap_or((s.w as f64, s.h as f64));
            if old != (s.w as f64, s.h as f64) {
                refit(&mut w, old, (s.w as f64, s.h as f64));
            }
            w.insert("output".into(), Value::String(s.connector.clone()));
            let id = match id.strip_suffix(&format!("@{on}")) {
                Some(b) => format!("{b}@{}", s.connector),
                None => id.clone(),
            };
            out.push((id, w));
        } else if owned || !dropped.contains(&on) {
            out.push((id.clone(), w.clone()));
        }
    }
    let mut fresh = vec![];
    for s in scr {
        let has = out.iter().any(|(_, w)| output_of(w) == s.connector);
        match &mine[&s.id] {
            // widgets were there before we knew this screen: they are its own
            None if has => {}
            None => fresh.push(s.clone()),
            // moved to another port, but its widgets are gone from the file (reset by hand)
            Some(p) if p.connector != s.connector && !has => fresh.push(s.clone()),
            Some(_) => {}
        }
        st.set_placed(s);
    }
    let same = out == *widgets && fresh.is_empty();
    let noted = st.placed != at_start;
    *placed = st.placed;
    if same && !noted {
        return None;
    }
    Some((out, fresh))
}

/// The screens may have changed: see that each has its widgets. Writes nothing when all is well,
/// and never on a system that has only ever had one screen.
pub fn sync() -> Result<(), String> {
    let scr = screens::list();
    let st = screens::load();
    let cur = current();
    if cur.is_empty() || scr.is_empty() || (scr.len() < 2 && st.placed.is_empty()) {
        return Ok(());
    }
    let doc = load()?;
    if doc.output.is_some() || doc.width.is_some() || doc.height.is_some() {
        return Ok(()); // set by hand in layouts.toml
    }
    let _lock = one_at_a_time()?;
    let (st, cur) = (screens::load(), current());
    let text = fs::read_to_string(paths::noctalia_settings()).unwrap_or_default();
    let Some((widgets, _)) = read_widgets(&text) else { return Ok(()) };
    let mut placed = st.placed.clone();
    let main_id = screens::main_of(&scr).map(|m| shown_on(&st, m, &cur)).unwrap_or_default();
    let Some((out, fresh)) = plan(&widgets, &mut placed, &scr) else {
        // (only which screen is the main one may have changed)
        return if main_id != cur { write_current(&main_id) } else { Ok(()) };
    };
    if out != widgets || !fresh.is_empty() {
        let shown: Vec<&Layout> = scr.iter().filter_map(|s| doc.find(&shown_on(&st, s, &cur))).collect();
        eprintln!("andalus-desktop: screens: layout put right ({} new)", fresh.len());
        with_plugins(&doc, &shown, || {
            write_settings(|text| {
                let (w, head) = read_widgets(text)?;
                let (out, fresh) = plan(&w, &mut st.placed.clone(), &scr)?;
                let at: Vec<(Place, &Layout)> = fresh.iter().filter_map(|s| Some((doc.place(s), doc.find(&shown_on(&st, s, &cur))?))).collect();
                Some(place_layouts(text, &at, Some(&(out, head))))
            })
            .map(|_| ())
        })?;
    }
    screens::update(|s| s.placed = placed);
    write_current(&main_id)
}

static QUEUED: Mutex<Vec<(String, Scope)>> = Mutex::new(Vec::new());
static BUSY: AtomicBool = AtomicBool::new(false);

/// Apply a layout by id on a background worker. Requests made while one is being applied are
/// merged: only the newest for each screen runs next.
pub fn apply_async(id: String, scope: Scope) {
    let queue = || QUEUED.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut q = queue();
        if scope == Scope::All {
            q.clear();
        }
        q.retain(|(_, s)| *s != scope);
        q.push((id, scope));
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || loop {
        let next = {
            let mut q = queue();
            (!q.is_empty()).then(|| q.remove(0))
        };
        let Some((id, scope)) = next else {
            BUSY.store(false, Ordering::SeqCst);
            // a request may have arrived between taking the last one and store(false)
            if !queue().is_empty() && !BUSY.swap(true, Ordering::SeqCst) {
                continue;
            }
            return;
        };
        let res = load().and_then(|doc| {
            let l = doc.find(&id).ok_or(format!("unknown layout {id}"))?;
            apply(&doc, l, &scope)
        });
        if let Err(e) = res {
            noctalia::notify("dialog-error", crate::i18n::t("Layout failed", "تعذّر تطبيق التخطيط"), &e);
        }
    });
}

/// Where the own page `id` is on a screen now: put it there again (it was changed), or `new` in its
/// place (it goes). Screens that are away get `new` too when they are back.
pub fn replace_shown(id: &str, new: &str) {
    let (l, st, cur) = (screens::list(), screens::load(), current());
    let there: Vec<&Screen> = l.iter().filter(|s| shown_on(&st, s, &cur) == id).collect();
    if id != new {
        screens::update(|s| s.layout.all.iter_mut().chain(s.layout.by.values_mut()).filter(|v| *v == id).for_each(|v| *v = new.into()));
    }
    if there.is_empty() {
        return;
    }
    if l.len() == 1 || st.layout == Default::default() {
        apply_async(new.into(), Scope::All);
    } else {
        there.into_iter().for_each(|s| apply_async(new.into(), Scope::One(s.id.clone())));
    }
}

/// CLI: next | prev | set <id> | list | current, with --screen <name|all>
pub fn cli(args: &[String]) -> Result<(), String> {
    let mut args = args.to_vec();
    let scope = screens::take_scope(&mut args)?;
    let doc = load()?;
    let ids: Vec<&str> = doc.layouts.iter().map(|l| l.id.as_str()).collect();
    let cur = match &scope {
        Scope::All => current(),
        s => screens::of_scope(s, &screens::list()).first().map(|x| shown_on(&screens::load(), x, &current())).unwrap_or_default(),
    };
    let i = ids.iter().position(|x| *x == cur);
    let n = ids.len();
    let target = match args.first().map(String::as_str).unwrap_or("next") {
        "list" => {
            for l in &doc.layouts {
                println!("{} {:<12} {} — {}", if l.id == cur { "*" } else { " " }, l.id, l.name, l.description);
            }
            return Ok(());
        }
        "current" => {
            println!("{}", if cur.is_empty() { "(none)" } else { &cur });
            return Ok(());
        }
        // (a page of one's own counts once there is something on it)
        "next" | "prev" => {
            let by = if args.first().is_some_and(|a| a == "prev") { n - 1 } else { 1 };
            let start = i.unwrap_or(if by == 1 { n - 1 } else { 0 });
            (1..=n).map(|k| (start + k * by) % n).find(|k| !page::is_bare(&doc.layouts[*k])).unwrap_or(start)
        }
        "set" => {
            let want = args.get(1).ok_or("usage: layout set <id>")?;
            ids.iter().position(|x| x == want).ok_or(format!("unknown layout {want}"))?
        }
        other => return Err(format!("unknown layout command {other}")),
    };
    let l = &doc.layouts[target];
    apply(&doc, l, &scope)?;
    noctalia::notify(&l.icon, &format!("{}  ({}/{})", l.name, target + 1, n), &l.description);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::tests::{facts, screens as some};

    fn doc() -> Doc {
        let root: Value = include_str!("../../../dotfiles/.config/desktop-layouts/layouts.toml").parse::<toml::Table>().map(Value::Table).unwrap();
        let layouts = root["layout"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| Layout { id: s(l, "id"), name: s(l, "name"), description: String::new(), description_ar: String::new(), icon: String::new(), plugins: vec![], raw: l.clone() })
            .collect();
        Doc { output: None, width: None, height: None, layouts }
    }

    const OLD: &str = "config_version = 20\n\n[desktop_widgets]\nschema_version = 2\nwidget_order = []\n\n[wallpaper.last]\npath = \"/a.jpg\"\n";

    fn count(text: &str, out: &str) -> usize {
        read_widgets(text).unwrap().0.iter().filter(|(_, w)| output_of(w) == out).count()
    }

    fn all<'a>(d: &Doc, l: &'a Layout, scr: &[Screen]) -> Vec<(Place, &'a Layout)> {
        d.places(&Scope::All, scr).unwrap().into_iter().map(|p| (p, l)).collect()
    }

    #[test]
    fn one_to_four_screens_each_get_the_layout_at_their_size() {
        let d = doc();
        let l = d.find("mond").unwrap();
        let n1 = l.raw["widget"].as_array().unwrap().len();
        for n in 1..=4 {
            let scr = some(n);
            let t = place_layouts(OLD, &all(&d, l, &scr), None);
            let (w, head) = read_widgets(&t).unwrap();
            assert_eq!(w.len(), n * n1);
            assert_eq!(head["widget_order"].as_array().unwrap().len(), n * n1);
            assert!(t.contains("[wallpaper.last]"), "the rest is kept");
            for (_, w) in &w {
                assert_eq!(num(w.get("placement_width")), 1920.0);
                assert!(num(w.get("cx")) <= 1920.0 && num(w.get("cy")) <= 1080.0);
            }
        }
    }

    #[test]
    fn an_update_takes_its_old_widgets_along() {
        let d = doc();
        let of = |k: &str| toml::Table::from_iter([("type".to_string(), Value::from(k))]);
        let dash = d.find("dashboard");
        for id in ["time@DP-3", "g-cpu", "graph-net@DP-3"] {
            assert!(left_behind(id, &of("sysmon"), dash, false), "{id}");
        }
        // the person's own, another layout, a layouts.toml that still has it
        assert!(!left_behind("widget-3@DP-3", &of("sysmon"), dash, false));
        assert!(!left_behind("time@DP-3", &of("clock"), d.find("quran"), false) && !left_behind("time", &of("clock"), None, false));
        let mut old = dash.unwrap().clone();
        old.raw["widget"][1].as_table_mut().unwrap().insert("type".into(), "clock".into());
        assert!(!left_behind("time@DP-3", &of("clock"), Some(&old), false) && left_behind("date@DP-3", &of("clock"), Some(&old), false));
        let plug = of("yahya637/process-monitor:desktop");
        assert!(left_behind("processes", &plug, None, false) && !left_behind("processes", &plug, None, true));
    }

    #[test]
    fn one_screen_is_written_as_ever() {
        let d = doc();
        for l in &d.layouts {
            let p = Place { output: "DP-3".into(), w: 2560.0, h: 1440.0 };
            let b = widgets_block(&[(p, l)], &[], None);
            assert!(b.starts_with("[desktop_widgets]\nschema_version = 2\nwidget_order = [\n"));
            let w: Vec<Value> = l.raw.get("widget").and_then(Value::as_array).cloned().unwrap_or_default();
            let (got, _) = read_widgets(&b).unwrap();
            for (x, (_, y)) in w.iter().zip(&got) {
                assert_eq!((num(x.get("cx")), num(x.get("cy")), num(x.get("w")), num(x.get("h"))), (num(y.get("cx")), num(y.get("cy")), num(y.get("box_width")), num(y.get("box_height"))));
            }
        }
    }

    #[test]
    fn an_upright_screen_shows_the_whole_layout_unsquashed() {
        let f = fit(1080.0, 1920.0);
        assert!((f.sx - f.sy).abs() < 1e-9 && f.oy > 600.0);
        assert_eq!(fit(1920.0, 1080.0), Fit { sx: 0.75, sy: 0.75, oy: 0.0 });
    }

    fn placed_on(scr: &[Screen]) -> BTreeMap<String, Placed> {
        let mut st = Store::default();
        scr.iter().for_each(|s| st.set_placed(s));
        st.placed
    }

    #[test]
    fn nothing_changes_when_nothing_changed_and_when_a_screen_only_went() {
        let d = doc();
        let scr = some(3);
        let t = place_layouts(OLD, &all(&d, d.find("mond").unwrap(), &scr), None);
        let w = read_widgets(&t).unwrap().0;
        let mut p = placed_on(&scr);
        assert!(plan(&w, &mut p, &scr).is_none());
        assert!(plan(&w, &mut p, &scr[..1]).is_none(), "unplugged: its widgets wait for it");
        assert!(plan(&w, &mut p, &scr).is_none(), "back on its port: all there");
    }

    #[test]
    fn a_new_screen_gets_the_layout_and_the_others_keep_theirs() {
        let d = doc();
        let scr = some(2);
        let t = place_layouts(OLD, &all(&d, d.find("mond").unwrap(), &scr[..1]), None);
        let mut w = read_widgets(&t).unwrap().0;
        w[0].1.insert("cx".into(), Value::Float(123.0)); // moved by hand
        let mut p = BTreeMap::new();
        let (keep, fresh) = plan(&w, &mut p, &scr).unwrap();
        assert_eq!(keep, w);
        assert_eq!(fresh, [scr[1].clone()]);
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn another_port_moves_the_widgets_and_swapped_ports_do_not_mix() {
        let d = doc();
        let scr = some(2);
        let t = place_layouts(OLD, &all(&d, d.find("mond").unwrap(), &scr), None);
        let mut w = read_widgets(&t).unwrap().0;
        for (_, x) in w.iter_mut().filter(|(_, x)| output_of(x) == "DP-1") {
            x.insert("mark".into(), Value::Integer(1));
        }
        let half = w.len() / 2;
        let mut swapped = scr.clone();
        swapped[0].connector = "DP-2".into();
        swapped[1].connector = "DP-1".into();
        let mut p = placed_on(&scr);
        let (keep, fresh) = plan(&w, &mut p, &swapped).unwrap();
        assert!(fresh.is_empty());
        assert_eq!(keep.iter().filter(|(id, x)| output_of(x) == "DP-2" && x.contains_key("mark") && id.ends_with("@DP-2")).count(), half);
        // a third port
        let mut other = scr.clone();
        other[1].connector = "DP-7".into();
        let mut p = placed_on(&scr);
        let (keep, _) = plan(&w, &mut p, &other).unwrap();
        assert_eq!(keep.iter().filter(|(_, x)| output_of(x) == "DP-7").count(), half);
        assert!(plan(&keep, &mut p, &other).is_none(), "settled");
    }

    #[test]
    fn a_strange_screen_on_an_absent_ones_port_gets_its_own() {
        let d = doc();
        let scr = some(2);
        let t = place_layouts(OLD, &all(&d, d.find("mond").unwrap(), &scr), None);
        let w = read_widgets(&t).unwrap().0;
        let mut p = placed_on(&scr);
        // a projector on DP-2 instead of the monitor
        let now = screens::model(&[facts("DP-1", "Dell Inc.", "U0", (0, 0, 1920, 1080)), facts("DP-2", "Epson", "EB", (1920, 0, 1280, 800))], &[]);
        let (keep, fresh) = plan(&w, &mut p, &now).unwrap();
        assert_eq!(fresh.len(), 1);
        assert!(keep.iter().all(|(_, x)| output_of(x) == "DP-1"));
        let t = place_layouts(&t, &[(d.place(&fresh[0]), d.find("mond").unwrap())], Some(&(keep, toml::Table::new())));
        assert_eq!(count(&t, "DP-1"), count(&t, "DP-2"));
        // the monitor is back: anew, at its size
        let w = read_widgets(&t).unwrap().0;
        let (_, fresh) = plan(&w, &mut p, &scr).unwrap();
        assert_eq!(fresh.len(), 1);
        assert_eq!(fresh[0].w, 1920);
    }

    #[test]
    fn a_new_size_or_rotation_refits_and_comes_back_the_same() {
        let d = doc();
        let scr = some(1);
        let l = d.find("mond").unwrap();
        let t = place_layouts(OLD, &all(&d, l, &scr), None);
        let w = read_widgets(&t).unwrap().0;
        let mut p = placed_on(&scr);
        let mut up = scr.clone();
        (up[0].w, up[0].h) = (1080, 1920);
        // as Noctalia leaves them after a rotation: places moved, boxes as they were
        let mut moved = w.clone();
        for (_, x) in moved.iter_mut() {
            let (cx, cy) = (num(x.get("cx")), num(x.get("cy")));
            x.insert("cx".into(), Value::Float(cx / 1920.0 * 1080.0));
            x.insert("cy".into(), Value::Float(cy / 1080.0 * 1920.0));
            x.insert("placement_width".into(), Value::Float(1080.0));
            x.insert("placement_height".into(), Value::Float(1920.0));
        }
        let (now, _) = plan(&moved, &mut p, &up).unwrap();
        let fresh = read_widgets(&place_layouts(OLD, &all(&d, l, &up), None)).unwrap().0;
        for ((_, a), (_, b)) in now.iter().zip(&fresh) {
            for k in ["cx", "cy", "box_width", "box_height"] {
                assert!((num(a.get(k)) - num(b.get(k))).abs() < 0.01, "{k}: {} {}", num(a.get(k)), num(b.get(k)));
            }
        }
        let (back, _) = plan(&now, &mut p, &scr).unwrap();
        for ((_, a), (_, b)) in back.iter().zip(&w) {
            assert!((num(a.get("cx")) - num(b.get("cx"))).abs() < 0.01 && (num(a.get("box_height")) - num(b.get("box_height"))).abs() < 0.01);
        }
    }

    #[test]
    fn one_screen_changed_keeps_the_others_exactly() {
        let d = doc();
        let scr = some(3);
        let t = place_layouts(OLD, &all(&d, d.find("mond").unwrap(), &scr), None);
        let (w, head) = read_widgets(&t).unwrap();
        let keep: Widgets = w.iter().filter(|(_, x)| output_of(x) != "DP-2").cloned().collect();
        let other = d.layouts.iter().find(|l| l.id != "mond" && !l.raw["widget"].as_array().unwrap().is_empty()).unwrap();
        let t2 = place_layouts(&t, &[(d.place(&scr[1]), other)], Some(&(keep.clone(), head)));
        let after = read_widgets(&t2).unwrap().0;
        assert_eq!(after.iter().filter(|(_, x)| output_of(x) != "DP-2").cloned().collect::<Vec<_>>(), keep);
        assert_eq!(count(&t2, "DP-2"), other.raw["widget"].as_array().unwrap().len());
        assert!(t2.contains("[wallpaper.last]"));
    }
}
