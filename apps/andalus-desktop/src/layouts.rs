//! Desktop layouts: ~/.config/desktop-layouts/layouts.toml -> the [desktop_widgets] block of
//! Noctalia's settings.toml (validated with `noctalia config validate`, then atomically renamed).
//! A layout's `plugins = [...]` run only while that layout is shown.
use crate::{noctalia, paths};
use std::collections::BTreeSet;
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
    pub output: String,
    pub width: f64,
    pub height: f64,
    pub layouts: Vec<Layout>,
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

pub fn load() -> Result<Doc, String> {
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
    // `output = "auto"` (or missing) and `width`/`height` = 0 (or missing): the first monitor
    let output = root.get("output").and_then(|v| v.as_str()).unwrap_or("auto").to_string();
    let width = root.get("width").map(|v| num(Some(v))).filter(|w| *w > 0.0);
    let height = root.get("height").map(|v| num(Some(v))).filter(|h| *h > 0.0);
    let auto = (output == "auto" || width.is_none() || height.is_none()).then(primary_output).flatten();
    if output == "auto" && auto.is_none() {
        return Err("output = \"auto\": no monitor found (set the connector in layouts.toml)".into());
    }
    Ok(Doc {
        output: if output == "auto" { auto.as_ref().map_or(output.clone(), |a| a.0.clone()) } else { output },
        width: width.or(auto.as_ref().map(|a| a.1)).unwrap_or(DESIGN_W),
        height: height.or(auto.as_ref().map(|a| a.2)).unwrap_or(DESIGN_H),
        layouts,
    })
}

static DETECTED: std::sync::Mutex<Option<(String, f64, f64)>> = std::sync::Mutex::new(None);

/// Connector and logical size of the first monitor (GDK lists the compositor's outputs in order).
/// GDK may only be asked on the GTK thread: workers (layout switches run on one) get the answer
/// remembered from there; `remember_output` fills it at startup.
fn primary_output() -> Option<(String, f64, f64)> {
    if gtk::is_initialized() && !gtk::is_initialized_main_thread() {
        return DETECTED.lock().ok()?.clone();
    }
    if !gtk::is_initialized() {
        gtk::init().ok()?; // the command line: this is the main thread
    }
    remember_output()
}

static OTHERS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Connectors of the screens after the first (for "taskbar on the main screen only").
pub fn other_outputs() -> Vec<String> {
    if !gtk::is_initialized() && gtk::init().is_ok() {
        remember_output(); // the command line: this is the main thread
    }
    OTHERS.lock().map(|o| o.clone()).unwrap_or_default()
}

/// The connectors of all screens as last seen on the GTK thread (first = primary); None before
/// `remember_output` ran (the command line).
pub fn remembered_screens() -> Option<Vec<String>> {
    let first = DETECTED.lock().ok()?.as_ref()?.0.clone();
    let mut v = vec![first];
    v.extend(OTHERS.lock().map(|o| o.clone()).unwrap_or_default());
    Some(v)
}

/// Ask GDK now (GTK thread only) and remember the answer for worker threads.
pub fn remember_output() -> Option<(String, f64, f64)> {
    use gtk::prelude::*;
    let mons = gtk::gdk::Display::default()?.monitors();
    let others: Vec<String> = (1..mons.n_items())
        .filter_map(|i| mons.item(i)?.downcast::<gtk::gdk::Monitor>().ok()?.connector().map(|c| c.to_string()))
        .collect();
    if let Ok(mut o) = OTHERS.lock() {
        *o = others;
    }
    let m = mons.item(0)?.downcast::<gtk::gdk::Monitor>().ok()?;
    let g = m.geometry();
    let v = (m.connector()?.to_string(), g.width() as f64, g.height() as f64);
    if let Ok(mut d) = DETECTED.lock() {
        *d = Some(v.clone());
    }
    Some(v)
}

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

fn widgets_block(doc: &Doc, l: &Layout) -> String {
    let (sx, sy) = (doc.width / DESIGN_W, doc.height / DESIGN_H);
    let out = &doc.output;
    let ws = l.raw.get("widget").and_then(|w| w.as_array()).cloned().unwrap_or_default();
    let mut lines = vec!["[desktop_widgets]".to_string(), "schema_version = 2".into(), "widget_order = [".into()];
    lines.push(ws.iter().map(|w| format!("    \"{}@{out}\"", s(w, "id"))).collect::<Vec<_>>().join(",\n"));
    lines.extend(
        ["]", "", "    [desktop_widgets.grid]", "    cell_size = 16", "    major_interval = 4", "    visible = true", ""]
            .map(String::from),
    );
    for w in &ws {
        let key = format!("desktop_widgets.widget.\"{}@{out}\"", s(w, "id"));
        lines.push(format!("    [{key}]"));
        lines.push(format!("    box_height = {}", fl(num(w.get("h")) * sy)));
        lines.push(format!("    box_width = {}", fl(num(w.get("w")) * sx)));
        lines.push(format!("    cx = {}", fl(num(w.get("cx")) * sx)));
        lines.push(format!("    cy = {}", fl(num(w.get("cy")) * sy)));
        lines.push(format!("    output = \"{out}\""));
        lines.push(format!("    placement_height = {}", fl(doc.height)));
        lines.push(format!("    placement_width = {}", fl(doc.width)));
        lines.push(format!("    rotation = {}", fl(num(w.get("rotation")))));
        lines.push(format!("    type = \"{}\"", s(w, "type")));
        lines.push(String::new());
        if let Some(st) = w.get("settings").and_then(|x| x.as_table()) {
            if !st.is_empty() {
                lines.push(format!("        [{key}.settings]"));
                let mut keys: Vec<_> = st.keys().collect();
                keys.sort();
                for k in keys {
                    lines.push(format!("        {k} = {}", tval(k, &st[k])));
                }
                lines.push(String::new());
            }
        }
    }
    lines.join("\n") + "\n"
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

fn write_settings(doc: &Doc, l: &Layout) -> Result<(), String> {
    let path = paths::noctalia_settings();
    let mut text = fs::read_to_string(&path).unwrap_or_default();
    let block = widgets_block(doc, l);
    match find_header(&text, "[desktop_widgets]") {
        Some(st) => {
            let end = table_end(&text, st, "[desktop_widgets");
            let sep = if end < text.len() { "\n" } else { "" };
            text = format!("{}{}{}{}", &text[..st], block, sep, &text[end..]);
        }
        None => text = format!("{}\n\n{}", text.trim_end(), block),
    }
    if let Some(ps) = l.raw.get("plugin_settings").and_then(|p| p.as_table()) {
        for (pid, tbl) in ps {
            let hdr = format!("[plugin_settings.\"{pid}\"]");
            let mut body = format!("{hdr}\n");
            if let Some(t) = tbl.as_table() {
                for (k, v) in t {
                    body.push_str(&format!("{k} = {}\n", tval(k, v)));
                }
            }
            match find_header(&text, &hdr) {
                Some(st) => {
                    let end = table_end(&text, st, &hdr);
                    let sep = if end < text.len() { "\n" } else { "" };
                    text = format!("{}{}{}{}", &text[..st], body, sep, &text[end..]);
                }
                None => text = format!("{}\n\n{}", text.trim_end(), body),
            }
        }
    }
    let staged = path.with_file_name(format!(".settings.toml.andalus-desktop.{}", std::process::id()));
    fs::write(&staged, &text).map_err(|e| e.to_string())?;
    if !noctalia::validate(&staged) {
        let _ = fs::remove_file(&staged);
        return Err("noctalia config validate rejected the new settings; nothing changed".into());
    }
    fs::rename(&staged, &path).map_err(|e| e.to_string())?;
    let _ = fs::create_dir_all(paths::layout_state().parent().unwrap());
    fs::write(paths::layout_state(), format!("{}\n", l.id)).map_err(|e| e.to_string())
}

/// Apply a layout, starting its on-demand plugins first and stopping the others afterwards.
/// One apply at a time, also across processes (the CLI): a lock file is held until the end.
pub fn apply(doc: &Doc, l: &Layout) -> Result<(), String> {
    let lock_path = paths::layout_state().with_file_name(".apply.lock");
    let _ = fs::create_dir_all(lock_path.parent().unwrap());
    let lock = fs::OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    let on_demand: BTreeSet<String> = doc.layouts.iter().flat_map(|x| x.plugins.clone()).collect();
    let want: BTreeSet<String> = l.plugins.iter().cloned().collect();
    let have = if on_demand.is_empty() { BTreeSet::new() } else { noctalia::enabled_plugins() };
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
    write_settings(doc, l)?;
    let stop: Vec<_> = on_demand.difference(&want).filter(|p| have.contains(*p)).cloned().collect();
    if !stop.is_empty() {
        sleep(Duration::from_millis(1000));
        for p in stop {
            noctalia::plugin("disable", &p);
        }
    }
    Ok(())
}

static QUEUED: Mutex<Option<String>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

/// Apply a layout by id on a background worker. Requests made while one is being applied are
/// merged: only the newest runs next.
pub fn apply_async(id: String) {
    *QUEUED.lock().unwrap_or_else(|e| e.into_inner()) = Some(id);
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| loop {
        let next = QUEUED.lock().unwrap_or_else(|e| e.into_inner()).take();
        let Some(id) = next else {
            BUSY.store(false, Ordering::SeqCst);
            // a request may have arrived between take() and store(false)
            if QUEUED.lock().unwrap_or_else(|e| e.into_inner()).is_some() && !BUSY.swap(true, Ordering::SeqCst) {
                continue;
            }
            return;
        };
        let res = load().and_then(|doc| {
            let l = doc.layouts.iter().find(|l| l.id == id).ok_or(format!("unknown layout {id}"))?;
            apply(&doc, l)
        });
        if let Err(e) = res {
            noctalia::notify("dialog-error", crate::i18n::t("Layout failed", "تعذّر تطبيق التخطيط"), &e);
        }
    });
}

/// CLI: next | prev | set <id> | list | current
pub fn cli(args: &[String]) -> Result<(), String> {
    let doc = load()?;
    let ids: Vec<&str> = doc.layouts.iter().map(|l| l.id.as_str()).collect();
    let cur = current();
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
        "next" => i.map(|i| (i + 1) % n).unwrap_or(0),
        "prev" => i.map(|i| (i + n - 1) % n).unwrap_or(n - 1),
        "set" => {
            let want = args.get(1).ok_or("usage: layout set <id>")?;
            ids.iter().position(|x| x == want).ok_or(format!("unknown layout {want}"))?
        }
        other => return Err(format!("unknown layout command {other}")),
    };
    let l = &doc.layouts[target];
    apply(&doc, l)?;
    noctalia::notify(&l.icon, &format!("{}  ({}/{})", l.name, target + 1, n), &l.description);
    Ok(())
}
