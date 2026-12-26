//! Taskbar presets for Noctalia (data/bars/*.toml, validated with `noctalia config validate`).
//!
//! Applying a preset rewrites only the bar part of ~/.config/noctalia/config.toml: every `[bar…]`
//! table, the namespaced `[widget.<preset>-…]` tables the presets define, and `[dock]` for the
//! preset that has a dock (the others switch the dock off). The preset goes at the end of the file
//! between two marker comments, so the next switch can find and replace it; the rest of the file
//! (theme, widgets, comments) is kept as it is. The result is validated before it replaces the
//! config, and the config from before the first switch is kept in
//! ~/.local/state/andalus-desktop/noctalia-config.before-bars.toml.
//!
//! With several screens the taskbar is on all of them, on the main one only, or each screen has a
//! style of its own (or none): Noctalia shows every bar on every screen, so the styles in use are
//! written together and `[bar.<name>.monitor."<connector>"] enabled` says where each one shows.
use crate::screens::{self, Scope, Screen, Store};
use crate::{noctalia, paths};
use std::fs;
use std::path::Path;

pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    /// one line under the card (≤ 60 characters), English and Arabic
    pub blurb: &'static str,
    pub blurb_ar: &'static str,
    /// bar name(s) in `[bar] order` (detects the preset in a config without our markers)
    pub bar: &'static str,
    pub toml: &'static str,
}

/// A style without the first line, `schema = 1`: that is about our data, not for Noctalia's config.
const fn body(file: &'static str) -> &'static str {
    let line = b"schema = 1\n";
    let mut i = 0;
    while i < line.len() {
        assert!(file.as_bytes()[i] == line[i], "a style starts with schema = 1");
        i += 1;
    }
    file.split_at(i).1
}

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "glass-pill",
        name: "Glass Pill",
        blurb: "A floating glass pill at the bottom that hides until needed",
        blurb_ar: "كبسولة زجاجية عائمة في الأسفل تختفي حتى تحتاجها",
        bar: "main",
        toml: body(include_str!("../../../data/bars/01-glass-pill.toml")),
    },
    Preset {
        id: "islands",
        name: "Islands",
        blurb: "Glass islands along the bottom: tools, apps and status",
        blurb_ar: "جزر زجاجية في الأسفل: الأدوات والتطبيقات والحالة",
        bar: "islands",
        toml: body(include_str!("../../../data/bars/02-islands.toml")),
    },
    Preset {
        id: "centered",
        name: "Centered",
        blurb: "A full-width bottom bar with start and apps in the middle",
        blurb_ar: "شريط بعرض الشاشة في الأسفل، البدء والتطبيقات في الوسط",
        bar: "centered",
        toml: body(include_str!("../../../data/bars/03-centered.toml")),
    },
    Preset {
        id: "cupertino",
        name: "Cupertino",
        blurb: "A slim menu bar on top and a magnifying dock below",
        blurb_ar: "شريط قوائم رفيع في الأعلى ورصيف مُكبِّر في الأسفل",
        bar: "menubar",
        toml: body(include_str!("../../../data/bars/04-cupertino.toml")),
    },
    Preset {
        id: "minimal",
        name: "Minimal",
        blurb: "A thin strip on top: workspaces, time and status icons",
        blurb_ar: "شريط رفيع في الأعلى: مساحات العمل والوقت والحالة",
        bar: "minimal",
        toml: body(include_str!("../../../data/bars/05-minimal.toml")),
    },
    Preset {
        id: "side-rail",
        name: "Side Rail",
        blurb: "A floating glass rail on a side edge; hides until needed",
        blurb_ar: "شريط زجاجي عمودي عائم على أحد الجانبين، يختفي حتى تحتاجه",
        bar: "rail",
        toml: body(include_str!("../../../data/bars/06-side-rail.toml")),
    },
];

const BEGIN: &str = "# >>> andalus-desktop taskbar:";
const END: &str = "# <<< andalus-desktop taskbar";

/// No bar at all: offered for a single screen of several (and the reference shot of
/// scripts/capture-layout-previews.py --bars).
pub const NONE: Preset = Preset {
    id: "none",
    name: "No taskbar",
    blurb: "This screen stays free of a taskbar",
    blurb_ar: "تبقى هذه الشاشة بلا شريط مهام",
    bar: "",
    toml: "[bar]\norder = []\n",
};

pub fn find(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id).or((id == NONE.id).then_some(&NONE))
}

fn config_file() -> std::path::PathBuf {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(v) if !v.is_empty() => std::path::PathBuf::from(v),
        _ => paths::expand_home("~/.config"),
    };
    base.join("noctalia/config.toml")
}

/// Table name of a header line (`[a.b]` / `[[a.b]]`), else None.
fn header(line: &str) -> Option<String> {
    let t = line.trim_start();
    if !t.starts_with('[') {
        return None;
    }
    let inner = t.trim_start_matches('[');
    let end = inner.find(']')?;
    Some(inner[..end].trim().trim_matches('"').to_string())
}

/// Widget tables any preset defines (`widget.win-clock`, …): owned by the presets.
fn preset_widgets() -> Vec<String> {
    let mut v: Vec<String> = PRESETS
        .iter()
        .flat_map(|p| p.toml.lines().filter_map(header))
        .filter(|h| h.starts_with("widget."))
        .map(|h| h.split('.').take(2).collect::<Vec<_>>().join("."))
        .collect();
    v.sort();
    v.dedup();
    v
}

fn owned(name: &str, widgets: &[String], with_dock: bool) -> bool {
    let first2 = name.split('.').take(2).collect::<Vec<_>>().join(".");
    name == "bar"
        || name.starts_with("bar.")
        || widgets.contains(&first2)
        || (with_dock && (name == "dock" || name.starts_with("dock.")))
}

fn has_dock(toml: &str) -> bool {
    toml.lines().filter_map(header).any(|h| h == "dock")
}

/// Set `key = value` in the table `[name]` of a TOML text (line based: the presets are plain).
/// The key's line is replaced, else added right after the header. No-op without the table.
fn set_key(text: &str, name: &str, key: &str, value: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let Some(h) = lines.iter().position(|l| header(l).as_deref() == Some(name) && !l.trim_start().starts_with("[[")) else {
        return text.to_string();
    };
    let end = lines[h + 1..].iter().position(|l| header(l).is_some()).map_or(lines.len(), |e| h + 1 + e);
    let is_key = |l: &str| {
        let t = l.trim_start();
        t.strip_prefix(key).is_some_and(|r| r.trim_start().starts_with('='))
    };
    let line = format!("{key} = {value}");
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match (h + 1..end).find(|i| is_key(lines[*i])) {
        Some(i) => out[i] = line,
        None => out.insert(h + 1, line),
    }
    out.join("\n")
}

/// A number of `[name]`'s `key` in a TOML text.
fn get_num(text: &str, name: &str, key: &str) -> Option<f64> {
    let t: toml::Table = text.parse().ok()?;
    let mut v = toml::Value::Table(t);
    for part in name.split('.') {
        v = v.get(part)?.clone();
    }
    match v.get(key)? {
        toml::Value::Float(f) => Some(*f),
        toml::Value::Integer(i) => Some(*i as f64),
        _ => None,
    }
}

/// The preset's TOML with the taskbar settings (settings.rs `Taskbar`) applied to its bar (and
/// its dock): the same behaviour whichever style is chosen. `others`: connectors of the screens
/// other than the first (for "primary screen only").
pub fn tune(body: &str, p: &Preset, t: &crate::settings::Taskbar, others: &[String]) -> String {
    let mut s = body.to_string();
    if p.bar.is_empty() {
        return s;
    }
    let bar = format!("bar.{}", p.bar);
    let dock = has_dock(body).then_some("dock");
    let tables: Vec<&str> = std::iter::once(bar.as_str()).chain(dock).collect();
    let fl = |x: f64| format!("{:.2}", x);
    for name in &tables {
        let hides = match t.visibility.as_str() {
            "always" => {
                s = set_key(&s, name, "auto_hide", "false");
                s = set_key(&s, name, "smart_auto_hide", "false");
                if *name == bar {
                    s = set_key(&s, name, "reserve_space", if t.space == "overlap" { "false" } else { "true" });
                }
                false
            }
            v @ ("smart" | "auto") => {
                s = set_key(&s, name, "auto_hide", if v == "auto" { "true" } else { "false" });
                s = set_key(&s, name, "smart_auto_hide", if v == "smart" { "true" } else { "false" });
                s = set_key(&s, name, "reserve_space", "false");
                if *name == bar {
                    s = set_key(&s, name, "auto_hide_reserve_space", if t.reserve_while_shown { "true" } else { "false" });
                }
                true
            }
            _ => {
                if t.space == "overlap" || t.space == "reserve" {
                    let auto = body.lines().any(|l| l.trim_start().starts_with("auto_hide = true"));
                    if !auto && *name == bar {
                        s = set_key(&s, name, "reserve_space", if t.space == "overlap" { "false" } else { "true" });
                    }
                }
                true
            }
        };
        if hides {
            // (the dock has no hide delay, only a reveal delay: left as the style has it)
            if let (Some(ms), true) = (t.delay_ms, *name == bar) {
                s = set_key(&s, name, "auto_hide_delay_ms", &ms.min(600_000).to_string());
            }
            if *name == bar && !t.show_on_workspace_switch {
                s = set_key(&s, name, "show_on_workspace_switch", "false");
            }
        }
        if t.above_fullscreen {
            s = set_key(&s, name, "layer", "\"overlay\"");
        }
    }
    if matches!(t.position.as_str(), "top" | "bottom" | "left" | "right") {
        s = set_key(&s, &bar, "position", &format!("\"{}\"", t.position));
    } else if p.id == "side-rail" && t.rail_side == "right" {
        s = set_key(&s, &bar, "position", "\"right\"");
    }
    let scale = get_num(body, &bar, "scale").unwrap_or(1.0);
    match t.size.as_str() {
        "compact" => s = set_key(&s, &bar, "scale", &fl((scale * 0.88).clamp(0.5, 4.0))),
        "large" => s = set_key(&s, &bar, "scale", &fl((scale * 1.15).clamp(0.5, 4.0))),
        _ => {}
    }
    match t.shape.as_str() {
        "floating" => {
            let m = get_num(body, &bar, "margin_edge").unwrap_or(0.0).max(10.0);
            let r = get_num(body, &bar, "radius").unwrap_or(0.0).max(16.0);
            s = set_key(&s, &bar, "margin_edge", &(m as i64).to_string());
            s = set_key(&s, &bar, "radius", &(r as i64).to_string());
            if get_num(body, &bar, "margin_ends").unwrap_or(0.0) == 0.0 {
                s = set_key(&s, &bar, "margin_ends", "1");
            }
        }
        "attached" => {
            s = set_key(&s, &bar, "margin_edge", "0");
            s = set_key(&s, &bar, "margin_ends", "0");
            s = set_key(&s, &bar, "radius", "0");
        }
        _ => {}
    }
    // a style with an invisible bar (Islands: only its capsules show) keeps it invisible
    if let Some(o) = t.opacity {
        if get_num(body, &bar, "background_opacity").unwrap_or(1.0) > 0.0 {
            s = set_key(&s, &bar, "background_opacity", &fl(o.clamp(0.0, 1.0) as f64));
        }
    }
    if t.screens == "primary" {
        for c in others {
            for name in &tables {
                s.push_str(&format!("\n\n[{name}.monitor.\"{c}\"]\nenabled = false"));
            }
        }
    }
    s
}

/// The style on each screen: (connector, style or none).
type Shown = Vec<(String, Option<&'static Preset>)>;

/// The TOML of several styles together, each on its screens. `base`: the style a screen nobody
/// has chosen for shows (one that is plugged in while Andalus Studio is not running).
fn mixed(t: &crate::settings::Taskbar, base: &'static Preset, shown: &Shown) -> String {
    let mut used: Vec<&'static Preset> = vec![base];
    for p in shown.iter().filter_map(|(_, p)| *p) {
        if !used.iter().any(|u| u.id == p.id) {
            used.push(p);
        }
    }
    // the first entry that matches wins, and a name also matches as part of a description: "DP-11"
    // has to come before "DP-1"
    let mut screens: Vec<&(String, Option<&'static Preset>)> = shown.iter().collect();
    screens.sort_by(|a, b| (b.0.len(), &a.0).cmp(&(a.0.len(), &b.0)));
    let own = crate::settings::Taskbar { screens: "all".into(), ..t.clone() };
    let mut order = vec![];
    let mut out = String::new();
    for p in &used {
        order.push(format!("\"{}\"", p.bar));
        let mut body = tune(p.toml.trim_end(), p, &own, &[]);
        let bar = format!("bar.{}", p.bar);
        let tables: Vec<&str> = std::iter::once(bar.as_str()).chain(has_dock(p.toml).then_some("dock")).collect();
        for name in tables {
            if p.id != base.id {
                body = set_key(&body, name, "enabled", "false");
            }
            for (c, q) in &screens {
                let on = q.is_some_and(|q| q.id == p.id);
                body.push_str(&format!("\n\n[{name}.monitor.\"{c}\"]\nenabled = {on}"));
            }
        }
        // the shared [bar] table is written once, above
        let mut skip = false;
        for l in body.lines() {
            if let Some(h) = header(l) {
                skip = h == "bar";
            }
            if !skip {
                out.push_str(l);
                out.push('\n');
            }
        }
        out.push('\n');
    }
    format!("[bar]\norder = [{}]\n\n{}", order.join(", "), out.trim())
}

/// What Noctalia does where a table does not say (for a screen whose own settings leave out a key
/// the shared ones set).
const UNSAID: &[(&str, &str)] = &[
    ("auto_hide", "false"),
    ("smart_auto_hide", "false"),
    ("auto_hide_reserve_space", "false"),
    ("auto_hide_delay_ms", "350"),
    ("show_on_workspace_switch", "true"),
    ("reserve_space", "true"),
    ("layer", "\"top\""),
    ("scale", "1.0"),
    ("radius", "0"),
    ("margin_edge", "0"),
    ("margin_ends", "0"),
];

/// Screens with taskbar settings of their own: in the entry of the screen, what differs from the
/// bar's (and the dock's) own table. `mine`: connector, the style shown there, its settings.
fn own_settings(body: &str, all: &crate::settings::Taskbar, mine: &[(String, &'static Preset, crate::settings::Taskbar)]) -> String {
    let mut out = body.to_string();
    let shared = crate::settings::Taskbar { screens: "all".into(), ..all.clone() };
    let table = |text: &str, name: &str| -> toml::Table {
        let mut v = toml::Value::Table(text.parse().unwrap_or_default());
        for part in name.split('.') {
            v = v.get(part).cloned().unwrap_or(toml::Value::Table(Default::default()));
        }
        v.as_table().cloned().unwrap_or_default()
    };
    // ("DP-11" before "DP-1", as in `mixed`)
    let mut mine: Vec<_> = mine.iter().collect();
    mine.sort_by(|a, b| (b.0.len(), &a.0).cmp(&(a.0.len(), &b.0)));
    for (c, p, t) in mine {
        let (a, b) = (tune(p.toml.trim_end(), p, &shared, &[]), tune(p.toml.trim_end(), p, &crate::settings::Taskbar { screens: "all".into(), ..t.clone() }, &[]));
        let bar = format!("bar.{}", p.bar);
        for name in std::iter::once(bar.as_str()).chain(has_dock(p.toml).then_some("dock")) {
            let (a, b) = (table(&a, name), table(&b, name));
            let entry = format!("{name}.monitor.\"{c}\"");
            for (k, v) in &b {
                if !v.is_table() && a.get(k) != Some(v) {
                    out = set_entry(&out, &entry, k, &v.to_string());
                }
            }
            for k in a.keys().filter(|k| !b.contains_key(*k)) {
                if let Some((_, v)) = UNSAID.iter().find(|u| u.0 == k) {
                    out = set_entry(&out, &entry, k, v);
                }
            }
        }
    }
    out
}

/// `set_key` in a screen's entry, which is added when it is not there.
fn set_entry(text: &str, entry: &str, key: &str, value: &str) -> String {
    let hdr = format!("[{entry}]");
    let name = header(&hdr).unwrap_or_default();
    let text = if text.lines().any(|l| l.trim() == hdr) { text.to_string() } else { format!("{text}\n\n{hdr}") };
    set_key(&text, &name, key, value)
}

/// The config text with `preset` in place of the current bar setup.
pub fn render(config: &str, p: &Preset, pinned: bool) -> String {
    render_tuned(config, p, pinned, None)
}

/// [`render`], with the taskbar settings applied to the preset (not for preview captures).
pub fn render_tuned(config: &str, p: &Preset, pinned: bool, tuning: Option<(&crate::settings::Taskbar, &[String])>) -> String {
    let mut body = p.toml.trim_end().to_string();
    if let Some((t, others)) = tuning {
        body = tune(&body, p, t, others);
    }
    render_body(config, p.id, body, pinned)
}

/// The config text with `body` as the bar setup, marked as `id`.
fn render_body(config: &str, id: &str, mut body: String, pinned: bool) -> String {
    let widgets = preset_widgets();
    let with_dock = has_dock(&body);
    // 1. drop our previous block
    let mut lines: Vec<&str> = vec![];
    let mut in_block = false;
    for l in config.lines() {
        if l.starts_with(BEGIN) {
            in_block = true;
            continue;
        }
        if in_block {
            if l.starts_with(END) {
                in_block = false;
            }
            continue;
        }
        lines.push(l);
    }
    // 2. drop bar tables (and the dock when this preset brings its own) left outside it
    let mut out: Vec<String> = vec![];
    let mut skip = false;
    let mut in_dock = false;
    let mut dock_seen = false;
    for l in lines {
        if let Some(h) = header(l) {
            skip = owned(&h, &widgets, with_dock);
            in_dock = h == "dock";
            dock_seen |= in_dock;
        }
        if skip {
            continue;
        }
        // 3. presets without a dock switch an existing one off
        if in_dock && !with_dock && l.trim_start().starts_with("enabled") && l.contains('=') {
            out.push("enabled = false".into());
            continue;
        }
        out.push(l.to_string());
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    if pinned {
        // preview captures: keep auto-hiding bars on screen...
        body = body
            .lines()
            .map(|l| {
                let k = l.trim_start();
                if k.starts_with("auto_hide ") || k.starts_with("auto_hide=") {
                    "auto_hide = false".to_string()
                } else if k.contains('[') && k.contains('=') {
                    // ...and the ones that show personal things: what plays, the focused window's title
                    let mut s = l.to_string();
                    for w in ["media", "mac-app"] {
                        let q = format!("\"{w}\"");
                        s = s.replace(&format!("{q}, "), "").replace(&format!(", {q}"), "").replace(&q, "");
                    }
                    s
                } else {
                    l.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    let mut s = out.join("\n");
    s.push_str(&format!("\n\n{BEGIN} {id} (managed by Andalus Studio; Win+Alt+B to change)\n"));
    s.push_str(&body);
    if !with_dock && !dock_seen {
        s.push_str("\n\n[dock]\nenabled = false");
    }
    s.push_str(&format!("\n{END}\n"));
    s
}

/// Noctalia's state file (what its settings window and right-click menus change).
fn state_file() -> std::path::PathBuf {
    let base = match std::env::var_os("XDG_STATE_HOME") {
        Some(v) if !v.is_empty() => std::path::PathBuf::from(v),
        _ => paths::expand_home("~/.local/state"),
    };
    base.join("noctalia/settings.toml")
}

/// The apps pinned to the taskbar (`[widget.taskbar] pinned`: the state file wins over the
/// config, as in Noctalia).
pub fn taskbar_pins(config: &str, state: &str) -> Vec<String> {
    let pins = |text: &str| -> Option<Vec<String>> {
        let t: toml::Table = text.parse().ok()?;
        let a = t.get("widget")?.get("taskbar")?.get("pinned")?.as_array()?;
        Some(a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
    };
    pins(state).or_else(|| pins(config)).unwrap_or_default()
}

/// A preset with a dock (Cupertino) shows the taskbar's pinned apps in it: Noctalia keeps the
/// dock's own list (`[dock] pinned`) apart, and it starts empty. Pins made on the dock itself
/// (Noctalia saves those in its state file, which wins) stay as they are.
pub fn with_dock_pins(text: &str, p: &Preset, pins: &[String]) -> String {
    if !has_dock(p.toml) || pins.is_empty() {
        return text.to_string();
    }
    let list = pins.iter().map(|s| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))).collect::<Vec<_>>().join(", ");
    set_key(text, "dock", "pinned", &format!("[{list}]"))
}

/// The apps pinned to the tray (`[widget.tray] pinned`: the state file wins over the config).
pub fn tray_pins(config: &str, state: &str) -> Option<Vec<String>> {
    let pins = |text: &str| -> Option<Vec<String>> {
        let t: toml::Table = text.parse().ok()?;
        let a = t.get("widget")?.get("tray")?.get("pinned")?.as_array()?;
        Some(a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
    };
    pins(state).or_else(|| pins(config))
}

/// A preset with its own tray (Islands: `[widget.isl-tray]`, for its detached drawer) keeps the
/// apps pinned on the shared tray: Noctalia keeps pins per tray widget. Pins made on the preset's
/// own tray are saved by Noctalia in its state file, which wins.
pub fn with_tray_pins(text: &str, p: &Preset, pins: Option<&[String]>) -> String {
    let Some(pins) = pins else { return text.to_string() };
    let mut out = text.to_string();
    for h in p.toml.lines().filter_map(header).filter(|h| h.starts_with("widget.") && h != "widget.tray") {
        let typ = p.toml.parse::<toml::Table>().ok().and_then(|t| {
            let mut v = toml::Value::Table(t);
            for part in h.split('.') {
                v = v.get(part)?.clone();
            }
            v.get("type").and_then(|x| x.as_str()).map(String::from)
        });
        if typ.as_deref() == Some("tray") {
            let list = pins.iter().map(|s| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))).collect::<Vec<_>>().join(", ");
            out = set_key(&out, &h, "pinned", &format!("[{list}]"));
        }
    }
    out
}

/// The style id screen `s` shows; None: nothing chosen, it is the config's own (`current`).
pub fn shown_on(st: &Store, s: &Screen, l: &[Screen]) -> Option<String> {
    shown_with(st, s, l, &crate::settings::load().taskbar)
}

fn shown_with(st: &Store, s: &Screen, l: &[Screen], t: &crate::settings::Taskbar) -> Option<String> {
    if let Some(own) = st.bar.own(s) {
        return Some(own.clone());
    }
    let main = screens::main_of(l).is_some_and(|m| m.id == s.id);
    if t.screens == "primary" && !main && l.len() > 1 {
        return Some(NONE.id.into());
    }
    st.bar.all.clone()
}

/// The config `apply` writes: the style in use, tuned, with the dock's pinned apps; with choices
/// for single screens, each of them on its own.
fn build(old: &str, p: &'static Preset, pinned: bool, st: &Store, l: &[Screen], t: &crate::settings::Taskbar) -> String {
    let state = fs::read_to_string(state_file()).unwrap_or_default();
    build_with(old, &state, p, pinned, st, l, t)
}

fn build_with(old: &str, state: &str, p: &'static Preset, pinned: bool, st: &Store, l: &[Screen], t: &crate::settings::Taskbar) -> String {
    let mut used = vec![p];
    let main = screens::main_of(l).map(|m| m.connector.clone()).unwrap_or_default();
    let others: Vec<String> = l.iter().map(|s| s.connector.clone()).filter(|c| *c != main).collect();
    // ("only on the main screen", DP-11, would also be switched off by the entry of DP-1)
    let clash = t.screens == "primary" && others.iter().any(|c| main.contains(c.as_str()));
    let shows = |s: &Screen| find(&shown_with(st, s, l, t).unwrap_or_else(|| p.id.into())).filter(|q| !q.bar.is_empty());
    let mine: Vec<_> = l.iter().filter_map(|s| Some((s.connector.clone(), shows(s)?, st.taskbar(s, t)?))).collect();
    let mut new = if pinned {
        render(old, p, true)
    } else if !clash && (st.bar == Default::default() || (l.len() < 2 && st.bar.by.is_empty())) {
        render_body(old, p.id, own_settings(&tune(p.toml.trim_end(), p, t, &others), t, &mine), false)
    } else {
        let shown: Shown = l.iter().map(|s| (s.connector.clone(), shows(s))).collect();
        let base = st.bar.all.as_deref().and_then(find).filter(|q| !q.bar.is_empty()).unwrap_or(if p.bar.is_empty() { &PRESETS[0] } else { p });
        used = PRESETS.iter().filter(|q| q.id == base.id || shown.iter().any(|(_, s)| s.is_some_and(|s| s.id == q.id))).collect();
        render_body(old, p.id, own_settings(&mixed(t, base, &shown), t, &mine), false)
    };
    for q in used {
        new = with_tray_pins(&new, q, tray_pins(old, state).as_deref());
        new = with_dock_pins(&new, q, &taskbar_pins(old, state));
    }
    new
}

/// The preset on screen: our marker, else recognised by the bar names in `[bar] order`.
pub fn current() -> String {
    let Ok(t) = fs::read_to_string(config_file()) else { return String::new() };
    if let Some(l) = t.lines().find(|l| l.starts_with(BEGIN)) {
        return l[BEGIN.len()..].split_whitespace().next().unwrap_or("").to_string();
    }
    let mut in_bar = false;
    for l in t.lines() {
        if let Some(h) = header(l) {
            in_bar = h == "bar";
            continue;
        }
        let l = l.trim();
        if in_bar && l.starts_with("order") {
            if let Some(p) = PRESETS.iter().find(|p| l.contains(&format!("\"{}\"", p.bar))) {
                return p.id.to_string();
            }
        }
    }
    String::new()
}

/// `noctalia config validate`: an error, or a warning about the bar/dock part, rejects the file.
fn validate(path: &Path) -> Result<(), String> {
    let mut c = std::process::Command::new("noctalia");
    c.args(["config", "validate"]).arg(path);
    let widgets = preset_widgets();
    match noctalia::run_cmd(&mut c, 10) {
        Some((true, out)) => {
            let bad: Vec<&str> = out
                .lines()
                .filter(|l| l.contains("WARN") || l.contains("ERROR"))
                .filter(|l| {
                    let key = l.split(": ").nth(1).unwrap_or("");
                    key.starts_with("bar") || key.starts_with("dock") || widgets.iter().any(|w| key.starts_with(w.as_str()))
                })
                .collect();
            if bad.is_empty() { Ok(()) } else { Err(format!("Noctalia warns about the result: {}", bad.join("; "))) }
        }
        Some((false, out)) => Err(format!("Noctalia rejected the result: {}", out.trim())),
        None => Err("noctalia config validate did not answer".into()),
    }
}

/// Apply a style to every screen, or to one of several.
pub fn apply(id: &str, pinned: bool, scope: &Scope) -> Result<(), String> {
    let _held = crate::settings::hold().ok();
    let p = find(id).ok_or_else(|| format!("unknown taskbar '{id}' (see: andalus-desktop bar list)"))?;
    let l = screens::list();
    let cur = current();
    if *scope != Scope::All && find(&cur).is_none() {
        return Err(crate::i18n::t("Choose a taskbar for all screens first", "اختر أولًا شريط مهام لكل الشاشات").into());
    }
    let mut st = screens::load();
    let main_before = screens::main_of(&l).and_then(|m| shown_on(&st, m, &l)).unwrap_or_else(|| cur.clone());
    st.bar.choose(scope, id, &main_before, &l);
    write(&st, &l, if *scope == Scope::All { p } else { main_preset(&st, &l, &cur) }, pinned, &crate::settings::load().taskbar)?;
    if !pinned {
        screens::update(|s| s.bar.choose(scope, id, &main_before, &l));
    }
    Ok(())
}

/// The style of the main screen: the one the config is marked with.
fn main_preset(st: &Store, l: &[Screen], cur: &str) -> &'static Preset {
    screens::main_of(l).and_then(|m| shown_on(st, m, l)).as_deref().and_then(find).or_else(|| find(cur)).unwrap_or(&PRESETS[0])
}

fn write(st: &Store, l: &[Screen], p: &'static Preset, pinned: bool, t: &crate::settings::Taskbar) -> Result<(), String> {
    // one at a time (settings changes re-apply from worker threads)
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let file = config_file();
    let old = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    if build(&old, p, pinned, st, l, t) == old {
        return Ok(());
    }
    let _ = fs::create_dir_all(paths::state_dir());
    let first = paths::state_dir().join("noctalia-config.before-bars.toml");
    if !first.exists() {
        fs::write(&first, &old).map_err(|e| format!("backup: {e}"))?;
    }
    let _ = fs::write(paths::state_dir().join("noctalia-config.prev.toml"), &old);
    if noctalia::rewrite(&file, |text| Ok(Some(build(text, p, pinned, st, l, t))), validate)? {
        // Noctalia watches the file; ask explicitly too (harmless when it already reloaded)
        let mut c = std::process::Command::new("noctalia");
        c.args(["msg", "config-reload"]);
        let _ = noctalia::run_cmd(&mut c, 5);
    }
    Ok(())
}

/// Does `name` (a bar, or the dock) show on connector `c`? As Noctalia reads it: the screen's
/// entry, else the table's own `enabled` (true when not said).
fn on(doc: &toml::Table, name: &str, c: &str) -> bool {
    let mut v = toml::Value::Table(doc.clone());
    for part in name.split('.') {
        match v.get(part) {
            Some(x) => v = x.clone(),
            None => return false,
        }
    }
    let flag = |v: Option<&toml::Value>| v.and_then(|e| e.get("enabled")).and_then(|e| e.as_bool());
    flag(v.get("monitor").and_then(|m| m.get(c))).or(flag(Some(&v))).unwrap_or(true)
}

/// The bars (and the dock) that show on connector `c`.
fn bars_on(doc: &toml::Table, c: &str) -> Vec<String> {
    let order: Vec<&str> = doc.get("bar").and_then(|b| b.get("order")).and_then(|o| o.as_array()).into_iter().flatten().filter_map(|v| v.as_str()).collect();
    let mut v: Vec<String> = order.into_iter().filter(|b| on(doc, &format!("bar.{b}"), c)).map(String::from).collect();
    if on(doc, "dock", c) {
        v.push("dock".into());
    }
    v
}

/// The settings the bars on connector `c` have of its own there.
fn own_keys(doc: &toml::Table, c: &str) -> Vec<(String, toml::Table)> {
    bars_on(doc, c)
        .into_iter()
        .filter_map(|n| {
            let t = if n == "dock" { doc.get("dock") } else { doc.get("bar")?.get(&n) };
            let mut e = t?.get("monitor")?.get(c)?.as_table()?.clone();
            e.remove("enabled");
            (!e.is_empty()).then_some((n, e))
        })
        .collect()
}

/// The screens changed: the taskbars where they belong. Only for a setup of ours that names
/// screens at all; nothing is written when nothing changed.
pub fn sync() -> Result<(), String> {
    let _held = crate::settings::hold().ok();
    let (st, l) = (screens::load(), screens::list());
    let t = crate::settings::load().taskbar;
    let text = fs::read_to_string(config_file()).unwrap_or_default();
    let ours = text.lines().any(|l| l.starts_with(BEGIN));
    if !ours || l.is_empty() || (st.bar == Default::default() && st.tune.is_empty() && t.screens != "primary") {
        return Ok(());
    }
    let cur = current();
    if cur == NONE.id && st.bar == Default::default() {
        return Ok(());
    }
    let p = main_preset(&st, &l, &cur);
    // a screen that only went leaves its entries behind: no need to load the taskbars again
    if let (Ok(old), Ok(new)) = (text.parse::<toml::Table>(), build(&text, p, false, &st, &l, &t).parse::<toml::Table>()) {
        if l.iter().all(|s| bars_on(&old, &s.connector) == bars_on(&new, &s.connector) && own_keys(&old, &s.connector) == own_keys(&new, &s.connector)) {
            return Ok(());
        }
    }
    write(&st, &l, p, false, &t)
}

/// The taskbar settings changed: apply them to the taskbar in use (a no-op without one of ours).
pub fn reapply_async() {
    run_async(|| {
        let _held = crate::settings::hold().ok();
        let (st, cur) = (screens::load(), current());
        if !find(&cur).is_some_and(|p| p.id != NONE.id || st.bar != Default::default()) {
            return Ok(());
        }
        let l = screens::list();
        write(&st, &l, main_preset(&st, &l, &cur), false, &crate::settings::load().taskbar)
    });
}

/// Apply on a worker thread (validation + reload take ~0.5 s); errors become a notification.
pub fn apply_async(id: String, scope: Scope) {
    run_async(move || apply(&id, false, &scope));
}

fn run_async(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = f() {
            eprintln!("andalus-desktop: taskbar: {e}");
            noctalia::notify("dialog-error", crate::i18n::t("Taskbar not changed", "لم يتغيّر شريط المهام"), &e);
        }
    });
}

/// `bar tune key=value …`: the taskbar settings, checked, applied and kept, as the settings panel
/// does it. Everything is checked first and the config is written before the settings are, so an
/// error leaves both as they were. The resident instance follows settings.json (panels.rs).
fn tune_cli(args: &[String], scope: &Scope) -> Result<(), String> {
    let dry = args.iter().any(|a| a == "--dry-run");
    let mut pairs = vec![];
    for a in args.iter().filter(|a| *a != "--dry-run") {
        pairs.push(a.split_once('=').ok_or_else(|| format!("'{a}' is not key=value"))?);
    }
    if pairs.is_empty() {
        return Err(format!("usage: bar tune key=value … [--screen <name|all>] [--dry-run]\n{}", crate::settings::Taskbar::keys()));
    }
    let l = screens::list();
    let set = |t: &mut crate::settings::Taskbar| pairs.iter().try_for_each(|(k, v)| t.set(k, v));
    // held until the end: two commands at once would each write a taskbar without the other's
    let _held = crate::settings::hold().map_err(|e| format!("settings.json: {e}"))?;
    let mut all = crate::settings::load();
    let before = all.clone();
    let mut t = all.taskbar.clone();
    if *scope == Scope::All {
        set(&mut t)?;
    } else {
        set(&mut t.clone())?;
        if pairs.iter().any(|(k, _)| *k == "screens") {
            return Err("screens=… is about all screens: leave out --screen (for no taskbar on one screen: bar set none --screen <name>)".into());
        }
    }
    let note = |st: &mut Store| pairs.iter().for_each(|(k, v)| st.tuned(scope, k, v, &l));
    let mut st = screens::load();
    note(&mut st);
    let cur = current();
    let ours = find(&cur).is_some_and(|p| p.id != NONE.id || st.bar != Default::default());
    if ours {
        let p = main_preset(&st, &l, &cur);
        if dry {
            let old = fs::read_to_string(config_file()).map_err(|e| e.to_string())?;
            print!("{}", build(&old, p, false, &st, &l, &t));
            return Ok(());
        }
        write(&st, &l, p, false, &t)?;
    } else {
        eprintln!("no Andalus taskbar is in use: {} with the next one (bar set <id>)", if dry { "this would apply" } else { "kept, it applies" });
    }
    if dry {
        return Ok(());
    }
    if *scope == Scope::All {
        all.taskbar = t;
        if all != before {
            crate::settings::save(&all).map_err(|e| format!("settings.json: {e}"))?;
        }
    }
    screens::update(note);
    Ok(())
}

pub fn cli(args: &[String]) -> Result<(), String> {
    let mut args = args.to_vec();
    let scope = screens::take_scope(&mut args)?;
    let l = screens::list();
    let on = |st: &Store| screens::of_scope(&scope, &l).first().filter(|_| scope != Scope::All).and_then(|s| shown_on(st, s, &l));
    let cur = on(&screens::load()).unwrap_or_else(current);
    match args.first().map(String::as_str) {
        Some("list") | None => {
            for p in PRESETS {
                let mark = if p.id == cur { "*" } else { " " };
                println!("{mark}{:12} {:11} {}", p.id, p.name, p.blurb);
            }
            Ok(())
        }
        Some("current") => {
            println!("{cur}");
            Ok(())
        }
        Some("set") => {
            let id = args.get(1).ok_or("usage: bar set <id> [--pinned] [--dry-run]")?;
            let pinned = args.iter().any(|a| a == "--pinned");
            if args.iter().any(|a| a == "--dry-run") {
                // print the config it would write, change nothing
                let p = find(id).ok_or("unknown taskbar")?;
                let old = fs::read_to_string(config_file()).map_err(|e| e.to_string())?;
                let mut st = screens::load();
                let main = screens::main_of(&l).and_then(|m| shown_on(&st, m, &l)).unwrap_or_else(current);
                st.bar.choose(&scope, id, &main, &l);
                let p = if scope == Scope::All { p } else { main_preset(&st, &l, &current()) };
                print!("{}", build(&old, p, pinned, &st, &l, &crate::settings::load().taskbar));
                return Ok(());
            }
            apply(id, pinned, &scope)
        }
        Some("tune") => tune_cli(&args[1..], &scope),
        Some(d @ ("next" | "prev")) => {
            let i = PRESETS.iter().position(|p| p.id == cur).unwrap_or(0);
            let n = PRESETS.len();
            let j = if d == "next" { (i + 1) % n } else { (i + n - 1) % n };
            println!("{}", PRESETS[j].id);
            apply(PRESETS[j].id, false, &scope)
        }
        Some("show") => {
            let p = find(args.get(1).map(String::as_str).unwrap_or(&cur)).ok_or("unknown taskbar")?;
            print!("{}", p.toml);
            Ok(())
        }
        _ => Err("usage: bar list | current | set <id> [--pinned] [--dry-run] | tune key=value … [--dry-run] | next | prev | show [id]   (--screen <name|all>)".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "# top\n[theme]\nmode = \"dark\"\n\n# Bar\n[bar]\norder = [\"main\"]\n\n[bar.main]\nposition = \"bottom\"\n\n[[bar.main.capsule_group]]\nid = \"apps\"\n\n[widget.clock]\nformat = \"x\"\n\n[dock]\nenabled = true\nicon_size = 40\n\n[plugins]\na = 1\n";

    fn count(s: &str, name: &str) -> usize {
        s.lines().filter(|l| header(l).as_deref() == Some(name)).count()
    }

    #[test]
    fn switch_keeps_the_rest_and_is_stable() {
        let isl = find("islands").unwrap();
        let a = render(BASE, isl, false);
        assert!(a.contains("[theme]") && a.contains("[widget.clock]") && a.contains("[plugins]"));
        assert_eq!(count(&a, "bar.main"), 0, "the old bar is gone");
        assert_eq!(count(&a, "bar"), 1);
        assert!(a.contains("[dock]\nenabled = false\nicon_size = 40"));
        // switching again replaces the block instead of adding one
        let b = render(&a, isl, false);
        assert_eq!(a, b);
        let cup = render(&a, find("cupertino").unwrap(), false);
        assert_eq!(count(&cup, "dock"), 1, "{cup}");
        assert!(cup.contains("magnification"));
        let back = render(&cup, find("centered").unwrap(), false);
        assert_eq!(count(&back, "dock"), 1, "{back}");
        assert_eq!(back.matches(BEGIN).count(), 1);
        assert!(!back.contains("[widget.mac-clock]"));
    }

    #[test]
    fn pinned_turns_auto_hide_off() {
        for p in PRESETS {
            let s = render(BASE, p, true);
            assert!(!s.lines().any(|l| l.starts_with("auto_hide = true")), "{}", p.id);
            assert!(!s.contains("\"media\""), "{}", p.id);
            assert!(s.parse::<toml::Table>().is_ok(), "{}", p.id);
        }
    }

    #[test]
    fn taskbar_settings_apply_to_every_style() {
        use crate::settings::Taskbar;
        let t = Taskbar { visibility: "smart".into(), delay_ms: Some(800), position: "top".into(), size: "large".into(), shape: "attached".into(), opacity: Some(0.5), screens: "primary".into(), ..Taskbar::default() };
        for p in PRESETS {
            let out = render_tuned(BASE, p, false, Some((&t, &["HDMI-A-1".to_string()])));
            let doc: toml::Table = out.parse().unwrap_or_else(|e| panic!("{}: {e}\n{out}", p.id));
            let b = &doc["bar"][p.bar];
            assert_eq!(b["smart_auto_hide"].as_bool(), Some(true), "{}", p.id);
            assert_eq!(b["auto_hide"].as_bool(), Some(false), "{}", p.id);
            assert_eq!(b["reserve_space"].as_bool(), Some(false), "{}", p.id);
            assert_eq!(b["auto_hide_delay_ms"].as_integer(), Some(800), "{}", p.id);
            assert_eq!(b["position"].as_str(), Some("top"), "{}", p.id);
            assert_eq!(b["margin_edge"].as_integer(), Some(0), "{}", p.id);
            assert_eq!(b["monitor"]["HDMI-A-1"]["enabled"].as_bool(), Some(false), "{}", p.id);
            let scale = get_num(p.toml, &format!("bar.{}", p.bar), "scale").unwrap_or(1.0);
            assert!((b["scale"].as_float().unwrap() - scale * 1.15).abs() < 0.01, "{}", p.id);
            if p.id == "islands" {
                assert_eq!(b["background_opacity"].as_float(), Some(0.0), "islands keeps its invisible bar");
            } else {
                assert_eq!(b["background_opacity"].as_float(), Some(0.5), "{}", p.id);
            }
            if p.id == "cupertino" {
                assert_eq!(doc["dock"]["smart_auto_hide"].as_bool(), Some(true));
            }
        }
        // always shown: no hiding anywhere, windows stop at the bar
        let t = Taskbar { visibility: "always".into(), ..Taskbar::default() };
        for p in PRESETS {
            let doc: toml::Table = render_tuned(BASE, p, false, Some((&t, &[]))).parse().unwrap();
            let b = &doc["bar"][p.bar];
            assert_eq!(b["auto_hide"].as_bool(), Some(false), "{}", p.id);
            assert_eq!(b["reserve_space"].as_bool(), Some(true), "{}", p.id);
        }
        // the defaults change nothing
        for p in PRESETS {
            assert_eq!(render_tuned(BASE, p, false, Some((&Taskbar::default(), &[]))), render(BASE, p, false), "{}", p.id);
        }
    }

    #[test]
    fn side_rail_goes_right_when_asked() {
        use crate::settings::Taskbar;
        let rail = find("side-rail").unwrap();
        let pos = |t: &Taskbar| -> String {
            let doc: toml::Table = render_tuned(BASE, rail, false, Some((t, &[]))).parse().unwrap();
            doc["bar"]["rail"]["position"].as_str().unwrap().to_string()
        };
        assert_eq!(pos(&Taskbar::default()), "left");
        assert_eq!(pos(&Taskbar { rail_side: "right".into(), ..Taskbar::default() }), "right");
        // the general Position choice wins
        assert_eq!(pos(&Taskbar { rail_side: "right".into(), position: "top".into(), ..Taskbar::default() }), "top");
        // other styles ignore it
        let doc: toml::Table = render_tuned(BASE, find("glass-pill").unwrap(), false, Some((&Taskbar { rail_side: "right".into(), ..Taskbar::default() }, &[]))).parse().unwrap();
        assert_eq!(doc["bar"]["main"]["position"].as_str(), Some("bottom"));
    }

    #[test]
    fn islands_sit_at_the_bottom() {
        let doc: toml::Table = render(BASE, find("islands").unwrap(), false).parse().unwrap();
        assert_eq!(doc["bar"]["islands"]["position"].as_str(), Some("bottom"));
    }

    #[test]
    fn cupertino_dock_shows_and_has_the_taskbar_pins() {
        let state = "[widget.taskbar]\npinned = [ \"thunar\", \"brave-browser\" ]\n";
        let config = "[widget.taskbar]\npinned = [\"old\"]\n";
        let pins = taskbar_pins(config, state);
        assert_eq!(pins, vec!["thunar", "brave-browser"]);
        assert_eq!(taskbar_pins(config, ""), vec!["old"]);
        let cup = find("cupertino").unwrap();
        let out = with_dock_pins(&render(BASE, cup, false), cup, &pins);
        let doc: toml::Table = out.parse().unwrap();
        let dock = &doc["dock"];
        assert_eq!(dock["enabled"].as_bool(), Some(true));
        assert_eq!(dock["auto_hide"].as_bool(), Some(false), "the dock stays on screen");
        assert_eq!(dock["show_running"].as_bool(), Some(true));
        let got: Vec<&str> = dock["pinned"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
        assert_eq!(got, vec!["thunar", "brave-browser"]);
        // no dock in other styles: nothing added
        let pill = find("glass-pill").unwrap();
        let p = render(BASE, pill, false);
        assert_eq!(with_dock_pins(&p, pill, &pins), p);
    }

    #[test]
    fn islands_tray_drawer_is_detached_and_keeps_the_pins() {
        let p = find("islands").unwrap();
        let config = "[widget.tray]\ntype = \"tray\"\npinned = [\"discord\", \"steam\"]\n";
        let state = "";
        let out = render(config, p, false);
        let out = with_tray_pins(&out, p, tray_pins(config, state).as_deref());
        let t: toml::Table = out.parse().unwrap();
        let tray = &t["widget"]["isl-tray"];
        assert_eq!(tray["detached_panel"].as_bool(), Some(true));
        let got: Vec<&str> = tray["pinned"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
        assert_eq!(got, ["discord", "steam"]);
        // the shared tray is left alone, and the island uses its own
        assert!(t["widget"]["tray"].get("detached_panel").is_none());
        assert!(out.contains("\"isl-tray\""));
        // pins changed in Noctalia's state file win
        let state = "[widget.tray]\npinned = [\"steam\"]\n";
        let out2 = with_tray_pins(&render(config, p, false), p, tray_pins(config, state).as_deref());
        assert!(out2.contains("pinned = [\"steam\"]"));
        // another preset (no tray of its own) is unchanged
        let g = find("glass-pill").unwrap();
        let r = render(config, g, false);
        assert_eq!(with_tray_pins(&r, g, Some(&["x".to_string()])), r);
    }

    #[test]
    fn each_screen_its_own_taskbar() {
        use crate::settings::Taskbar;
        let l = screens::tests::screens(4);
        let one = |i: usize| Scope::One(l[i].id.clone());
        for main in PRESETS {
            for other in PRESETS {
                let mut st = Store::default();
                st.bar.choose(&one(1), other.id, main.id, &l);
                st.bar.choose(&one(2), "none", main.id, &l);
                let out = build_with(BASE, "", main, false, &st, &l, &Taskbar::default());
                let doc: toml::Table = out.parse().unwrap_or_else(|e| panic!("{} + {}: {e}\n{out}", main.id, other.id));
                let want = |p: &Preset| {
                    let mut v = vec![p.bar.to_string()];
                    if has_dock(p.toml) {
                        v.push("dock".into());
                    }
                    v
                };
                assert_eq!(bars_on(&doc, "DP-1"), want(main), "{} + {}", main.id, other.id);
                assert_eq!(bars_on(&doc, "DP-2"), want(other), "{} + {}", main.id, other.id);
                assert_eq!(bars_on(&doc, "DP-3"), Vec::<String>::new());
                assert_eq!(bars_on(&doc, "DP-4"), want(main));
                assert_eq!(bars_on(&doc, "HDMI-A-9"), want(main), "a screen nobody chose for");
                assert_eq!(count(&out, "bar"), 1);
                assert_eq!(build_with(&out, "", main, false, &st, &l, &Taskbar::default()), out, "stable");
                // and back to one style: exactly what it was without screens
                let back = build_with(&out, "", main, false, &Store::default(), &l, &Taskbar::default());
                let was = if has_dock(other.toml) { render(BASE, other, false) } else { BASE.into() };
                assert_eq!(back, render(&was, main, false));
            }
        }
    }

    #[test]
    fn taskbar_settings_of_one_screen() {
        use crate::settings::Taskbar;
        let l = screens::tests::screens(3);
        let one = |i: usize| Scope::One(l[i].id.clone());
        let all = Taskbar { above_fullscreen: true, position: "top".into(), ..Taskbar::default() };
        let entry = |out: &str, bar: &str, c: &str| -> toml::Table {
            let d: toml::Table = out.parse().unwrap_or_else(|e| panic!("{e}\n{out}"));
            let t = if bar == "dock" { &d["dock"] } else { &d["bar"][bar] };
            t.get("monitor").and_then(|m| m.get(c)).and_then(|e| e.as_table()).cloned().unwrap_or_default()
        };
        for p in PRESETS {
            let mut st = Store::default();
            st.tuned(&one(1), "position", "left", &l);
            st.tuned(&one(1), "above_fullscreen", "false", &l);
            st.tuned(&one(1), "size", "large", &l);
            let out = build_with(BASE, "", p, false, &st, &l, &all);
            let e = entry(&out, p.bar, "DP-2");
            assert_eq!((e["position"].as_str(), e["layer"].as_str()), (Some("left"), Some("top")), "{out}");
            assert!(e.contains_key("scale") && e.len() == 3, "only what differs: {e:?}");
            assert!(entry(&out, p.bar, "DP-1").is_empty() && entry(&out, p.bar, "DP-3").is_empty());
            for s in &l {
                assert_eq!(bars_on(&out.parse().unwrap(), &s.connector).len(), 1 + has_dock(p.toml) as usize);
            }
            assert_eq!(build_with(&out, "", p, false, &st, &l, &all), out, "stable");
            // with another style on that screen, its settings go to that style's entry
            for q in PRESETS.iter().filter(|q| q.id != p.id) {
                let mut st = st.clone();
                st.bar.choose(&one(1), q.id, p.id, &l);
                let out = build_with(BASE, "", p, false, &st, &l, &all);
                assert_eq!(entry(&out, q.bar, "DP-2")["position"].as_str(), Some("left"));
                assert_eq!(entry(&out, p.bar, "DP-2").len(), 1, "switched off there, no more");
            }
        }
        // the entry of DP-11 is not taken for DP-1's
        let mut l = l;
        l[1].connector = "DP-11".into();
        let main_only = Taskbar { screens: "primary".into(), ..Taskbar::default() };
        l[0].main = false;
        l[1].main = true;
        let out = build_with(BASE, "", &PRESETS[0], false, &Store::default(), &l, &main_only);
        assert!(out.find("monitor.\"DP-11\"").unwrap() < out.find("monitor.\"DP-1\"").unwrap(), "{out}");
    }

    #[test]
    fn main_screen_only_and_one_exception() {
        use crate::settings::Taskbar;
        let l = screens::tests::screens(3);
        let t = Taskbar { screens: "primary".into(), ..Taskbar::default() };
        let p = find("islands").unwrap();
        let doc: toml::Table = build_with(BASE, "", p, false, &Store::default(), &l, &t).parse().unwrap();
        assert_eq!((bars_on(&doc, "DP-1").len(), bars_on(&doc, "DP-2").len(), bars_on(&doc, "DP-3").len()), (1, 0, 0));
        let mut st = Store::default();
        st.bar.choose(&Scope::One(l[2].id.clone()), "minimal", "islands", &l);
        let doc: toml::Table = build_with(BASE, "", p, false, &st, &l, &t).parse().unwrap();
        assert_eq!((bars_on(&doc, "DP-1"), bars_on(&doc, "DP-2"), bars_on(&doc, "DP-3")), (vec!["islands".to_string()], vec![], vec!["minimal".to_string()]));
    }

    #[test]
    fn one_screen_is_as_before_whatever_is_kept_for_others() {
        let l = screens::tests::screens(1);
        for p in PRESETS {
            let t = crate::settings::Taskbar::default();
            assert_eq!(build_with(BASE, "", p, false, &Store::default(), &l, &t), with_dock_pins(&render(BASE, p, false), p, &[]));
        }
    }

    #[test]
    fn longer_connectors_come_first() {
        let shown: Shown = vec![("DP-1".into(), find("minimal")), ("DP-11".into(), None)];
        let s = mixed(&crate::settings::Taskbar::default(), &PRESETS[0], &shown);
        assert!(s.find("\"DP-11\"").unwrap() < s.find("\"DP-1\"").unwrap());
    }

    #[test]
    fn every_preset_is_toml() {
        for p in PRESETS {
            let t = render(BASE, p, false);
            assert!(t.parse::<toml::Table>().is_ok(), "{}", p.id);
        }
    }
}
