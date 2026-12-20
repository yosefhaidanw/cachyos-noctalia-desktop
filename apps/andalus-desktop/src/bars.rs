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
    pub blurb: &'static str,
    /// bar name(s) in `[bar] order` (detects the preset in a config without our markers)
    pub bar: &'static str,
    pub toml: &'static str,
}

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "glass-pill",
        name: "Glass Pill",
        blurb: "A floating glass pill at the bottom; capsules grouped by role; hides until you need it",
        bar: "main",
        toml: include_str!("../../../data/bars/01-glass-pill.toml"),
    },
    Preset {
        id: "islands",
        name: "Islands",
        blurb: "Glass islands on top: tools and performance · your apps · status, with the clock as an accent pill",
        bar: "islands",
        toml: include_str!("../../../data/bars/02-islands.toml"),
    },
    Preset {
        id: "centered",
        name: "Centered",
        blurb: "A full-width bar at the bottom with start and apps in the middle, the Windows 11 way",
        bar: "centered",
        toml: include_str!("../../../data/bars/03-centered.toml"),
    },
    Preset {
        id: "cupertino",
        name: "Cupertino",
        blurb: "A slim menu bar on top and a magnifying dock at the bottom, the macOS way",
        bar: "menubar",
        toml: include_str!("../../../data/bars/04-cupertino.toml"),
    },
    Preset {
        id: "minimal",
        name: "Minimal",
        blurb: "A thin solid strip on top: workspaces, the time and a few status icons",
        bar: "minimal",
        toml: include_str!("../../../data/bars/05-minimal.toml"),
    },
    Preset {
        id: "side-rail",
        name: "Side Rail",
        blurb: "A floating vertical glass rail on the left edge; hides until you need it",
        bar: "rail",
        toml: include_str!("../../../data/bars/06-side-rail.toml"),
    },
];

const BEGIN: &str = "# >>> andalus-desktop taskbar:";
const END: &str = "# <<< andalus-desktop taskbar";

/// Not listed: no bar at all (the reference shot of scripts/capture-layout-previews.py --bars).
const NONE: Preset = Preset { id: "none", name: "No taskbar", blurb: "", bar: "", toml: "[bar]\norder = []\n" };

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

/// The config text with `preset` in place of the current bar setup.
pub fn render(config: &str, p: &Preset, pinned: bool) -> String {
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
    s.push_str(&format!("\n\n{BEGIN} {} (managed by Andalus Desktop; Win+Alt+B to change)\n", p.id));
    s.push_str(&body);
    if !with_dock && !dock_seen {
        s.push_str("\n\n[dock]\nenabled = false");
    }
    s.push_str(&format!("\n{END}\n"));
    s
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
    let p = find(id).ok_or_else(|| format!("unknown taskbar '{id}' (see: andalus-desktop bar list)"))?;
    let file = config_file();
    let old = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let new = render(&old, p, pinned);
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

/// Apply on a worker thread (validation + reload take ~0.5 s); errors become a notification.
pub fn apply_async(id: String) {
    std::thread::spawn(move || {
        if let Err(e) = apply(&id, false) {
            eprintln!("andalus-desktop: taskbar: {e}");
            noctalia::notify("dialog-error", "Taskbar not changed", &e);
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
                print!("{}", render(&old, p, pinned));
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
        assert!(!a.contains("position = \"bottom\""));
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
    fn every_preset_is_toml() {
        for p in PRESETS {
            let t = render(BASE, p, false);
            assert!(t.parse::<toml::Table>().is_ok(), "{}", p.id);
        }
    }
}
