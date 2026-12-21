//! Taskbar presets for Noctalia (data/bars/*.toml, validated with `noctalia config validate`).
//!
//! Applying a preset rewrites only the bar part of ~/.config/noctalia/config.toml: every `[bar…]`
//! table, the namespaced `[widget.<preset>-…]` tables the presets define, and `[dock]` for the
//! preset that has a dock (the others switch the dock off). The preset goes at the end of the file
//! between two marker comments, so the next switch can find and replace it; the rest of the file
//! (theme, widgets, comments) is kept as it is. The result is validated before it replaces the
//! config, and the config from before the first switch is kept in
//! ~/.local/state/andalus-desktop/noctalia-config.before-bars.toml.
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

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "glass-pill",
        name: "Glass Pill",
        blurb: "A floating glass pill at the bottom that hides until needed",
        blurb_ar: "كبسولة زجاجية عائمة في الأسفل تختفي حتى تحتاجها",
        bar: "main",
        toml: include_str!("../../../data/bars/01-glass-pill.toml"),
    },
    Preset {
        id: "islands",
        name: "Islands",
        blurb: "Glass islands along the bottom: tools, apps and status",
        blurb_ar: "جزر زجاجية في الأسفل: الأدوات والتطبيقات والحالة",
        bar: "islands",
        toml: include_str!("../../../data/bars/02-islands.toml"),
    },
    Preset {
        id: "centered",
        name: "Centered",
        blurb: "A full-width bottom bar with start and apps in the middle",
        blurb_ar: "شريط بعرض الشاشة في الأسفل، البدء والتطبيقات في الوسط",
        bar: "centered",
        toml: include_str!("../../../data/bars/03-centered.toml"),
    },
    Preset {
        id: "cupertino",
        name: "Cupertino",
        blurb: "A slim menu bar on top and a magnifying dock below",
        blurb_ar: "شريط قوائم رفيع في الأعلى ورصيف مُكبِّر في الأسفل",
        bar: "menubar",
        toml: include_str!("../../../data/bars/04-cupertino.toml"),
    },
    Preset {
        id: "minimal",
        name: "Minimal",
        blurb: "A thin strip on top: workspaces, time and status icons",
        blurb_ar: "شريط رفيع في الأعلى: مساحات العمل والوقت والحالة",
        bar: "minimal",
        toml: include_str!("../../../data/bars/05-minimal.toml"),
    },
    Preset {
        id: "side-rail",
        name: "Side Rail",
        blurb: "A floating glass rail on a side edge; hides until needed",
        blurb_ar: "شريط زجاجي عمودي عائم على أحد الجانبين، يختفي حتى تحتاجه",
        bar: "rail",
        toml: include_str!("../../../data/bars/06-side-rail.toml"),
    },
];

const BEGIN: &str = "# >>> andalus-desktop taskbar:";
const END: &str = "# <<< andalus-desktop taskbar";

/// Not listed: no bar at all (the reference shot of scripts/capture-layout-previews.py --bars).
const NONE: Preset = Preset { id: "none", name: "No taskbar", blurb: "", blurb_ar: "", bar: "", toml: "[bar]\norder = []\n" };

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

/// The config text with `preset` in place of the current bar setup.
pub fn render(config: &str, p: &Preset, pinned: bool) -> String {
    render_tuned(config, p, pinned, None)
}

/// [`render`], with the taskbar settings applied to the preset (not for preview captures).
pub fn render_tuned(config: &str, p: &Preset, pinned: bool, tuning: Option<(&crate::settings::Taskbar, &[String])>) -> String {
    let widgets = preset_widgets();
    let with_dock = has_dock(p.toml);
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
    let mut body = p.toml.trim_end().to_string();
    if let Some((t, others)) = tuning {
        body = tune(&body, p, t, others);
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
    s.push_str(&format!("\n\n{BEGIN} {} (managed by Andalus Studio; Win+Alt+B to change)\n", p.id));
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

/// The config `apply` writes: the preset, tuned, with the dock's pinned apps.
fn build(old: &str, p: &Preset, pinned: bool) -> String {
    let new = if pinned {
        render(old, p, true)
    } else {
        let t = crate::settings::load().taskbar;
        let others = crate::layouts::other_outputs();
        render_tuned(old, p, false, Some((&t, &others)))
    };
    let state = fs::read_to_string(state_file()).unwrap_or_default();
    let new = with_tray_pins(&new, p, tray_pins(old, &state).as_deref());
    with_dock_pins(&new, p, &taskbar_pins(old, &state))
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

pub fn apply(id: &str, pinned: bool) -> Result<(), String> {
    // one at a time (settings changes re-apply from worker threads)
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let p = find(id).ok_or_else(|| format!("unknown taskbar '{id}' (see: andalus-desktop bar list)"))?;
    let file = config_file();
    let old = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let new = build(&old, p, pinned);
    if new == old {
        return Ok(());
    }
    let _ = fs::create_dir_all(paths::state_dir());
    let first = paths::state_dir().join("noctalia-config.before-bars.toml");
    if !first.exists() {
        fs::write(&first, &old).map_err(|e| format!("backup: {e}"))?;
    }
    let _ = fs::write(paths::state_dir().join("noctalia-config.prev.toml"), &old);
    let tmp = file.with_file_name(format!(".config.toml.andalus-desktop.{}", std::process::id()));
    fs::write(&tmp, &new).map_err(|e| format!("{}: {e}", tmp.display()))?;
    if let Err(e) = validate(&tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, &file).map_err(|e| format!("{}: {e}", file.display()))?;
    // Noctalia watches the file; ask explicitly too (harmless when it already reloaded)
    let mut c = std::process::Command::new("noctalia");
    c.args(["msg", "config-reload"]);
    let _ = noctalia::run_cmd(&mut c, 5);
    Ok(())
}

/// The taskbar settings changed: apply them to the taskbar in use (a no-op without one of ours).
pub fn reapply_async() {
    let cur = current();
    if find(&cur).is_some_and(|p| p.id != NONE.id) {
        apply_async(cur);
    }
}

/// Apply on a worker thread (validation + reload take ~0.5 s); errors become a notification.
pub fn apply_async(id: String) {
    std::thread::spawn(move || {
        if let Err(e) = apply(&id, false) {
            eprintln!("andalus-desktop: taskbar: {e}");
            noctalia::notify("dialog-error", crate::i18n::t("Taskbar not changed", "لم يتغيّر شريط المهام"), &e);
        }
    });
}

pub fn cli(args: &[String]) -> Result<(), String> {
    let cur = current();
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
                print!("{}", build(&old, p, pinned));
                return Ok(());
            }
            apply(id, pinned)
        }
        Some(d @ ("next" | "prev")) => {
            let i = PRESETS.iter().position(|p| p.id == cur).unwrap_or(0);
            let n = PRESETS.len();
            let j = if d == "next" { (i + 1) % n } else { (i + n - 1) % n };
            println!("{}", PRESETS[j].id);
            apply(PRESETS[j].id, false)
        }
        Some("show") => {
            let p = find(args.get(1).map(String::as_str).unwrap_or(&cur)).ok_or("unknown taskbar")?;
            print!("{}", p.toml);
            Ok(())
        }
        _ => Err("usage: bar list | current | set <id> [--pinned] [--dry-run] | next | prev | show [id]".into()),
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
    fn every_preset_is_toml() {
        for p in PRESETS {
            let t = render(BASE, p, false);
            assert!(t.parse::<toml::Table>().is_ok(), "{}", p.id);
        }
    }
}
