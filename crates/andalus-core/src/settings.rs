//! Helpers behind the desktop-look actions of [`crate::tweaks::Action`] (docs/14 §6.2): GSettings
//! keys, `key = value` lines in user files, files rendered from templates, KDE font strings,
//! Plasma themes applied through `plasma-apply-*`, and the session notifications that make a
//! change visible without logging out.
//!
//! Everything here runs as the user and only touches the user's own files and settings. Reads
//! (`*_get`, `live_*`) never change anything; the writers are called by [`crate::apply`] after it
//! has journalled the value they replace.
use crate::system::output;
use crate::{data, Result};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};

// --- gsettings -----------------------------------------------------------------------------------

/// A GSettings value as `gsettings get` prints it, made comparable: whitespace runs collapsed
/// (kde-gtk-config writes `'Inter  10'`), outer whitespace trimmed.
pub fn gvariant_norm(v: &str) -> String {
    v.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Does this GSettings key exist here (`gsettings writable` answers for installed schemas only)?
pub fn gsettings_has(schema: &str, key: &str) -> bool {
    output("gsettings", &["writable", schema, key], 5).is_some()
}

/// `gsettings get` (None: gsettings missing, or no such schema / key).
pub fn gsettings_get(schema: &str, key: &str) -> Option<String> {
    output("gsettings", &["get", schema, key], 5).map(|v| v.trim().to_string())
}

pub fn gsettings_set(schema: &str, key: &str, value: &str) -> Result<()> {
    run("gsettings", &["set", schema, key, value])
}

// --- keyfile lines -------------------------------------------------------------------------------

/// The section header line of `section` (`Settings` → `[Settings]`; "" = the top of the file,
/// before any header).
fn header(section: &str) -> String {
    format!("[{section}]")
}

fn line_key(l: &str) -> Option<&str> {
    let t = l.trim_start();
    if t.starts_with('#') || t.starts_with(';') || t.starts_with('[') {
        return None;
    }
    t.split_once('=').map(|(k, _)| k.trim())
}

/// Line indices `[start, end)` of a section's body (None: the section is not there).
fn section_span(lines: &[&str], section: &str) -> Option<(usize, usize)> {
    let is_header = |l: &str| l.trim_start().starts_with('[');
    let start = if section.is_empty() {
        0
    } else {
        lines.iter().position(|l| l.trim() == header(section))? + 1
    };
    let end = lines[start..].iter().position(|l| is_header(l)).map_or(lines.len(), |i| start + i);
    Some((start, end))
}

/// The value of the first `key = value` line of `section` ("" = before any `[header]`), trimmed.
/// Whether Konsole's `DefaultProfile` names a profile that only stands for the built-in one. KDE
/// Material You Colors, when no default profile is set, writes `DefaultProfile=Profile 1.profile`
/// and creates that profile with nothing but a name, `Parent=FALLBACK/` and its own colour scheme
/// (konsole_utils.py `create_profile`); a missing file makes Konsole use the built-in profile.
pub fn konsole_profile_is_stock(name: &str) -> bool {
    if name.is_empty() || name.contains('/') || !name.ends_with(".profile") {
        return false;
    }
    let path = crate::data::home().join(".local/share/konsole").join(name);
    match std::fs::read_to_string(&path) {
        Ok(text) => konsole_profile_text_is_stock(&text),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

fn konsole_profile_text_is_stock(text: &str) -> bool {
    let mut section = String::new();
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if l.starts_with('[') {
            section = l.to_string();
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { return false };
        let ok = match (section.as_str(), k.trim()) {
            ("[General]", "Name") => true,
            ("[General]", "Parent") => v.trim() == "FALLBACK/",
            ("[Appearance]", "ColorScheme") => matches!(v.trim(), "MaterialYou" | "MaterialYouAlt"),
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

pub fn keyfile_get(text: &str, section: &str, key: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let (s, e) = section_span(&lines, section)?;
    lines[s..e].iter().find(|l| line_key(l) == Some(key)).and_then(|l| l.split_once('=')).map(|(_, v)| v.trim().to_string())
}

/// `text` with the first `key` line of `section` set to `value` (its own spacing around `=`
/// kept), or added at the end of the section with `sep` (the section is added when missing);
/// `None` removes the line. Everything else stays byte for byte.
pub fn keyfile_set(text: &str, section: &str, key: &str, value: Option<&str>, sep: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let view: Vec<&str> = lines.iter().map(String::as_str).collect();
    let span = section_span(&view, section);
    let found = span.and_then(|(s, e)| (s..e).find(|&i| line_key(&lines[i]) == Some(key)));
    match (found, value) {
        (Some(i), Some(v)) => {
            let (k, _) = lines[i].split_once('=').unwrap_or((key, ""));
            // "key = old" keeps " = ", "key=old" keeps "="
            let after = lines[i].split_once('=').map(|(_, r)| r.len() - r.trim_start().len()).unwrap_or(0);
            let pad = " ".repeat(after);
            lines[i] = format!("{k}={pad}{v}");
        }
        (Some(i), None) => {
            lines.remove(i);
        }
        (None, Some(v)) => {
            let new = format!("{key}{sep}{v}");
            match span {
                Some((s, e)) => {
                    // after the section's last non-empty line
                    let mut at = e;
                    while at > s && lines[at - 1].trim().is_empty() {
                        at -= 1;
                    }
                    lines.insert(at, new);
                }
                None => {
                    if !lines.is_empty() && !lines.last().is_some_and(|l| l.trim().is_empty()) && !section.is_empty() {
                        lines.push(String::new());
                    }
                    if !section.is_empty() {
                        lines.push(header(section));
                    }
                    lines.push(new);
                }
            }
        }
        (None, None) => {}
    }
    let mut out = lines.join("\n");
    if text.ends_with('\n') || text.is_empty() {
        out.push('\n');
    }
    out
}

/// Keyfile paths: `~/…` only (the helper never writes them; they are the user's files).
pub fn user_path(p: &str) -> Option<PathBuf> {
    p.starts_with("~/").then(|| data::expand(p)).filter(|x| !x.starts_with("/nonexistent"))
}

// --- templates -----------------------------------------------------------------------------------

/// A template under `data/appearance/templates/` (plain file name, no path).
pub fn template_path(source: &str) -> Option<PathBuf> {
    let ok = !source.is_empty() && !source.starts_with('.') && source.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    ok.then(|| data::dir().join("appearance/templates").join(source))
}

/// Values must not be able to change the file's structure (XML, CSS, INI).
pub fn valid_var(v: &str) -> bool {
    v.len() <= 200 && !v.chars().any(|c| c.is_control() || "<>&\"'{}\\;".contains(c))
}

/// `{{name}}` → value. Errors: an unknown placeholder left over, or an unsafe value.
pub fn render(template: &str, vars: &BTreeMap<String, String>) -> Result<String> {
    let mut out = template.to_string();
    for (k, v) in vars {
        if !valid_var(v) {
            return Err(format!("template value for {k} is not allowed: {v:?}"));
        }
        out = out.replace(&format!("{{{{{k}}}}}"), v);
    }
    if let Some(i) = out.find("{{") {
        let name: String = out[i + 2..].chars().take_while(|c| *c != '}').collect();
        return Err(format!("template placeholder {{{{{name}}}}} has no value"));
    }
    Ok(out)
}

pub fn render_source(source: &str, vars: &BTreeMap<String, String>) -> Result<String> {
    let p = template_path(source).ok_or_else(|| format!("invalid template name {source:?}"))?;
    render(&data::read(&p)?, vars)
}

// --- fonts ---------------------------------------------------------------------------------------

/// One KDE font key a font role writes: (group, key, size offset, weight).
pub struct KdeFontKey {
    pub group: &'static str,
    pub key: &'static str,
    /// added to the role's size (the smallest readable font is 2 pt smaller)
    pub offset: i32,
    pub weight: u32,
}

/// The keys of a font role: `ui` = the interface (general, menus, toolbars, the smallest readable
/// size, window titles in semi-bold, GTK's interface font), `mono` = fixed width.
pub fn font_role(role: &str) -> Option<(&'static [KdeFontKey], &'static str, &'static str, u32)> {
    const UI: &[KdeFontKey] = &[
        KdeFontKey { group: "General", key: "font", offset: 0, weight: 400 },
        KdeFontKey { group: "General", key: "menuFont", offset: 0, weight: 400 },
        KdeFontKey { group: "General", key: "toolBarFont", offset: 0, weight: 400 },
        KdeFontKey { group: "General", key: "smallestReadableFont", offset: -2, weight: 400 },
        KdeFontKey { group: "WM", key: "activeFont", offset: 0, weight: 600 },
    ];
    const MONO: &[KdeFontKey] = &[KdeFontKey { group: "General", key: "fixed", offset: 0, weight: 400 }];
    // (KDE keys, GSettings key, Plasma's default family, default size)
    match role {
        "ui" => Some((UI, "font-name", "Noto Sans", 10)),
        "mono" => Some((MONO, "monospace-font-name", "Hack", 10)),
        _ => None,
    }
}

/// (family, size) of a Qt font string `Inter,10,-1,5,400,…` (Qt 5 strings too).
pub fn qt_font(v: &str) -> Option<(String, f32)> {
    let mut it = v.split(',');
    let fam = it.next()?.trim().to_string();
    let size: f32 = it.next()?.trim().parse().ok()?;
    (!fam.is_empty()).then_some((fam, size))
}

/// The Qt 6 font string KDE writes for a family, size and weight.
pub fn qt_font_string(family: &str, size: u32, weight: u32) -> String {
    format!("{family},{size},-1,5,{weight},0,0,0,0,0,0,0,0,0,0,1")
}

/// (family, size) of a GSettings font value `'Inter 10'` / `'Inter  10'`.
pub fn gtk_font(v: &str) -> Option<(String, f32)> {
    let s = gvariant_norm(v.trim().trim_matches('\''));
    let (fam, size) = s.rsplit_once(' ')?;
    Some((fam.to_string(), size.parse().ok()?))
}

pub fn gtk_font_string(family: &str, size: u32) -> String {
    format!("'{family} {size}'")
}

/// Font families and sizes allowed in data (they go into config strings).
pub fn valid_family(f: &str) -> bool {
    !f.is_empty() && f.len() <= 64 && f.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
}

/// The wanted value of one font key, given what is there now: the family and/or size the action
/// sets, the rest kept from `now` (else Plasma's defaults).
pub fn font_target(now: Option<(String, f32)>, family: &str, size: u32, def_family: &str, def_size: u32, offset: i32) -> (String, u32) {
    let fam = if !family.is_empty() { family.to_string() } else { now.as_ref().map(|n| n.0.clone()).unwrap_or_else(|| def_family.to_string()) };
    let sz = if size > 0 {
        (size as i32 + offset).max(6) as u32
    } else {
        now.map(|n| n.1.round() as u32).unwrap_or((def_size as i32 + offset).max(6) as u32)
    };
    (fam, sz)
}

/// Does a font key's current value already have what the action wants?
pub fn font_ok(now: Option<(String, f32)>, family: &str, size: u32, offset: i32) -> bool {
    match now {
        None => false,
        Some((f, s)) => (family.is_empty() || f == family) && (size == 0 || (s.round() as i32) == (size as i32 + offset).max(6)),
    }
}

// --- Plasma themes -------------------------------------------------------------------------------

/// What a `theme` action of `kind` controls: (file, group, key, the tool that applies it live).
pub fn theme_kind(kind: &str) -> Option<(&'static str, &'static str, &'static str, &'static str)> {
    match kind {
        "colors" => Some(("kdeglobals", "General", "ColorScheme", "plasma-apply-colorscheme")),
        "cursor" => Some(("kcminputrc", "Mouse", "cursorTheme", "plasma-apply-cursortheme")),
        "icons" => Some(("kdeglobals", "Icons", "Theme", "plasma-changeicons")),
        "plasma" => Some(("plasmarc", "Theme", "name", "plasma-apply-desktoptheme")),
        _ => None,
    }
}

pub const THEME_KINDS: &[&str] = &["colors", "cursor", "icons", "plasma"];

/// Theme and icon names allowed in data (they become command arguments).
pub fn valid_theme_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && !n.starts_with('-') && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.+".contains(&b))
}

/// `plasma-changeicons` is not on PATH (libexec).
fn tool_path(tool: &str) -> Option<String> {
    if tool == "plasma-changeicons" {
        return ["/usr/lib/plasma-changeicons", "/usr/libexec/plasma-changeicons", "/usr/lib/libexec/plasma-changeicons"].iter().find(|p| std::path::Path::new(p).exists()).map(|p| p.to_string());
    }
    crate::system::have(tool).then(|| tool.to_string())
}

/// kreadconfig6 of one key ("" for an unset key; None: kreadconfig6 missing).
pub fn kread(file: &str, group: &str, key: &str, default: Option<&str>) -> Option<String> {
    let mut a = vec!["--file", file, "--group", group, "--key", key];
    if let Some(d) = default {
        a.extend(["--default", d]);
    }
    crate::kconfig::kreadconfig6(&a).map(|v| {
        let v = v.trim_end_matches('\n');
        (if key == "ColorScheme" { scheme_name(v) } else { v }).to_string()
    })
}

/// KDE Material You Colors makes KDE read its scheme again by going over a copy of it
/// ("MaterialYouDark2"): for a moment the copy is set, and it means the same scheme.
fn scheme_name(v: &str) -> &str {
    v.strip_suffix('2').filter(|v| ["MaterialYouDark", "MaterialYouLight"].contains(v)).unwrap_or(v)
}

/// kreadconfig6 with a sentinel default: None = unset (or no kreadconfig6).
pub fn kread_opt(file: &str, group: &str, key: &str) -> Option<String> {
    kread(file, group, key, Some("\u{1}unset")).filter(|v| v != "\u{1}unset")
}

/// A colour of a KDE colour scheme ("35,38,41", "#232629") that is dark.
fn dark_colour(v: &str) -> Option<bool> {
    let c: Vec<f32> = match v.trim().strip_prefix('#') {
        Some(h) if h.len() == 6 && h.is_ascii() => (0..3).filter_map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).ok()).map(f32::from).collect(),
        Some(_) => return None,
        None => v.split(',').take(3).filter_map(|x| x.trim().parse().ok()).collect(),
    };
    (c.len() == 3).then(|| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] < 128.0)
}

/// KDE's colours in effect are dark (without KDE, or without a scheme: light, its default).
pub fn dark_colours() -> bool {
    kread_opt("kdeglobals", "Colors:Window", "BackgroundNormal").and_then(|v| dark_colour(&v)).unwrap_or_else(|| kread_opt("kdeglobals", "General", "ColorScheme").is_some_and(|n| n.contains("Dark")))
}

/// The colour scheme of this name is dark: by its file, else (it is made during the run) by its name.
pub fn dark_scheme(name: &str) -> bool {
    let data = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let dirs = std::iter::once(crate::data::home().join(".local/share")).chain(data.split(':').map(std::path::PathBuf::from));
    let text = dirs.map(|d| d.join("color-schemes").join(format!("{name}.colors"))).find_map(|p| std::fs::read_to_string(p).ok());
    text.and_then(|t| keyfile_get(&t, "Colors:Window", "BackgroundNormal")).and_then(|v| dark_colour(&v)).unwrap_or_else(|| name.contains("Dark"))
}

/// KDE's keyboard layouts: (list, variants, whether KDE's own list is in use). Without one, the
/// system's layout (localectl) is what the person types on.
pub fn keyboard_now() -> (String, String, bool) {
    let get = |k: &str| kread_opt("kxkbrc", "Layout", k).unwrap_or_default();
    let list = get("LayoutList");
    if !list.trim_matches(',').is_empty() {
        return (list, get("VariantList"), get("Use") == "true");
    }
    let x11 = std::fs::read_to_string("/etc/X11/xorg.conf.d/00-keyboard.conf").unwrap_or_default();
    let (l, v) = x11_layout(&x11);
    (if l.is_empty() { "us".into() } else { l }, v, false)
}

/// XkbLayout and XkbVariant of localectl's file.
fn x11_layout(text: &str) -> (String, String) {
    let get = |k: &str| text.lines().filter(|l| !l.trim_start().starts_with('#')).find_map(|l| l.split_once(&format!("\"{k}\"")).and_then(|(_, v)| v.split('"').nth(1))).unwrap_or("").to_string();
    (get("XkbLayout"), get("XkbVariant"))
}

/// The list and variants with `add` at the end; None: it is there already, or the list is full
/// (XKB knows four at a time).
pub fn layouts_with(list: &str, variants: &str, add: &str) -> Option<(String, String)> {
    let l: Vec<&str> = list.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
    if l.contains(&add) || l.len() >= 4 {
        return None;
    }
    let mut v: Vec<&str> = variants.split(',').map(str::trim).collect();
    // one variant per layout, in the same order
    v.resize(l.len(), "");
    let any = v.iter().any(|x| !x.is_empty());
    let mut l = l;
    l.push(add);
    v.push("");
    Some((l.join(","), if any { v.join(",") } else { String::new() }))
}

/// The same for a key in nested groups.
pub fn kread_groups(file: &str, groups: &[String], key: &str) -> Option<String> {
    let mut a = vec!["--file", file];
    for g in groups {
        a.extend(["--group", g]);
    }
    a.extend(["--key", key, "--default", "\u{1}unset"]);
    crate::kconfig::kreadconfig6(&a).map(|v| v.trim_end_matches('\n').to_string()).filter(|v| v != "\u{1}unset")
}

/// The key is not in the person's own file of `~/.config`: what counts comes from the system's
/// (`/etc/xdg`, the global theme's `~/.config/kdedefaults`).
pub fn kinherited(file: &str, groups: &[String], key: &str) -> bool {
    kown(file).is_some_and(|own| kread_groups(&own, groups, key).is_none())
}

fn kown(file: &str) -> Option<String> {
    let dir = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| crate::data::home().join(".config"));
    (!file.starts_with('/')).then(|| dir.join(file).to_str().map(str::to_string)).flatten()
}

/// Take a key out of the person's own file, so that the system's value counts again.
/// (`kwriteconfig6 --delete` would leave `key[$d]` there, which hides the system's value too.)
pub fn kforget(file: &str, groups: &[String], key: &str) -> Result<()> {
    let Some(own) = kown(file).map(std::path::PathBuf::from) else { return Err(format!("refusing path {file}")) };
    let text = match std::fs::read_to_string(&own) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {e}", own.display())),
    };
    let new = without_key(&text, groups, key);
    match () {
        _ if new == text => Ok(()),
        // nothing else was ever in it
        _ if new.trim().is_empty() && !own.is_symlink() => std::fs::remove_file(&own).map_err(|e| format!("{}: {e}", own.display())),
        _ => crate::apply::write_atomic(&own, new.as_bytes()),
    }
}

/// A group's name as KConfig writes it (KConfigIniBackend::stringToPrintable, GroupString).
fn group_printed(g: &str) -> String {
    let mut s = String::new();
    for c in g.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\t' => s.push_str("\\t"),
            '\r' => s.push_str("\\r"),
            c if c == '[' || c == ']' || (c as u32) < 32 => s.push_str(&format!("\\x{:02x}", c as u32)),
            c => s.push(c),
        }
    }
    s
}

/// A value for the end of kwriteconfig6's line: one that begins with `-` ("-0.4") is no option.
pub(crate) fn kvalue(v: &str) -> Vec<String> {
    if v.starts_with('-') { vec!["--".into(), v.into()] } else { vec![v.into()] }
}

/// `text` without the lines of this key (`key=`, `key[$e]=`, `key[$d]`), and without its group when
/// nothing else was in it.
fn without_key(text: &str, groups: &[String], key: &str) -> String {
    let head: String = groups.iter().map(|g| format!("[{}]", group_printed(g))).collect();
    let is_key = |l: &str| l.trim().strip_prefix(key).is_some_and(|r| r.trim_start().starts_with('=') || r.starts_with("[$"));
    // the file in blocks, each from its header on
    let mut blocks: Vec<Vec<&str>> = vec![vec![]];
    for l in text.split_inclusive('\n') {
        if l.trim_start().starts_with('[') {
            blocks.push(vec![]);
        }
        if let Some(b) = blocks.last_mut() {
            b.push(l);
        }
    }
    let mut out = String::new();
    for b in blocks {
        if b.first().is_some_and(|h| h.trim() == head) && b.iter().skip(1).any(|l| is_key(l)) {
            let rest: Vec<&str> = b.iter().skip(1).copied().filter(|l| !is_key(l)).collect();
            if rest.iter().any(|l| !l.trim().is_empty()) {
                out.push_str(b[0]);
                out.push_str(&rest.concat());
            }
        } else {
            out.push_str(&b.concat());
        }
    }
    // (the blank line before a last group that went)
    if !text.ends_with("\n\n") {
        while out.ends_with("\n\n") {
            out.pop();
        }
    }
    out
}

pub fn kwrite(file: &str, group: &str, key: &str, value: Option<&str>) -> Result<()> {
    let mut a = vec!["--file", file, "--group", group, "--key", key];
    match value {
        Some(v) => a.push(v),
        None => a.push("--delete"),
    }
    run("kwriteconfig6", &a)
}

/// The current cursor size ("" = unset = Plasma's 24).
pub fn cursor_size_now() -> Option<u32> {
    let v = kread("kcminputrc", "Mouse", "cursorSize", Some("24"))?;
    Some(v.trim().parse().unwrap_or(24))
}

/// Apply a theme now: the Plasma tool (it writes the key and tells the running session), else the
/// key alone (no Plasma session: it is used from the next login). `name` None = unset the key.
pub fn apply_theme(kind: &str, name: Option<&str>, size: Option<u32>) -> Result<()> {
    let (file, group, key, tool) = theme_kind(kind).ok_or_else(|| format!("unknown theme kind {kind:?}"))?;
    let Some(name) = name else {
        kwrite(file, group, key, None)?;
        if kind == "cursor" {
            kwrite(file, group, "cursorSize", None)?;
        }
        return Ok(());
    };
    if !valid_theme_name(name) {
        return Err(format!("refusing theme name {name:?}"));
    }
    let in_session = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() && (std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some());
    if let (Some(t), true) = (tool_path(tool), in_session) {
        let mut args = vec![name.to_string()];
        if let (Some(s), "cursor") = (size, kind) {
            args.extend(["--size".to_string(), s.to_string()]);
        }
        let ok = Command::new(&t).args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        // the tools refuse a theme that "is already set" (the key says so) and fail without a
        // running Plasma: the key is then written directly, so the result is the same
        if ok && kread(file, group, key, None).is_some_and(|v| v == name) {
            if let (Some(s), "cursor") = (size, kind) {
                if cursor_size_now() != Some(s) {
                    kwrite(file, group, "cursorSize", Some(&s.to_string()))?;
                }
            }
            return Ok(());
        }
    }
    kwrite(file, group, key, Some(name))?;
    if let (Some(s), "cursor") = (size, kind) {
        kwrite(file, group, "cursorSize", Some(&s.to_string()))?;
    }
    Ok(())
}

// --- session notifications -----------------------------------------------------------------------

/// Notifications a change can ask for, run once each after all the user steps of a run (and of
/// an undo), in this order.
pub const NOTIFY: &[&str] = &["fonts", "klassy", "klassy-colors", "font-changed", "kwin", "menus", "material-you-stop", "material-you-start", "keyboard", "keylight", "sticky-keys", "motion", "double-click", "pointer", "night-times", "night-light", "power", "power-mode-mains", "power-mode-battery"];

/// The notifications a KDE key implies: KWin reloads for kwinrc and Klassy, Klassy regenerates its
/// icon themes for [SystemIconGeneration]. None for the widget style: KDE's "style changed" signal
/// makes open apps swap it at once, and that crashes some (Dolphin, every time from Darkly to
/// Breeze: QApplication::setStyle in the VM, Qt 6 / Plasma 6.8). An app takes it when it is opened
/// again, and the Done page says so ([`crate::tweaks::Tweak::takes_effect`]).
pub fn notify_for_kconfig(file: &str, group: &str, key: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    let mut push = |k: &str| v.push(k.to_string());
    match file {
        // (KWin's night light watches the file itself; "reconfigure" does not reach it)
        "kwinrc" if group == crate::nightlight::GROUP => push("night-light"),
        "kwinrc" => {
            push("kwin");
            if let Some(e) = effect_of(group, key) {
                push(&format!("{EFFECT}{e}"));
            }
        }
        "klassy/klassyrc" => {
            if group == "SystemIconGeneration" {
                push("klassy");
            }
            // Klassy keeps its button colours in a cache that a KWin reconfigure alone does not
            // renew (seen in the VM: the macOS circles stayed plain glyphs until this signal)
            push("klassy-colors");
            push("kwin");
        }
        "kxkbrc" if group == "Layout" => push("keyboard"),
        "kcminputrc" if group == "Keyboard" => push("keyboard"),
        crate::pointer::FILE if group.starts_with("Libinput/") => push("pointer"),
        crate::nightlight::TIMES => push("night-times"),
        crate::idle::FILE if key == crate::powermode::KEY && group.starts_with("AC/") => push("power-mode-mains"),
        crate::idle::FILE if key == crate::powermode::KEY && group.starts_with("Battery/") => push("power-mode-battery"),
        crate::idle::FILE => push("power"),
        "kaccessrc" if group == "Keyboard" => push("sticky-keys"),
        "kdeglobals" if group == "KDE" && key == "AnimationDurationFactor" => push("motion"),
        "kdeglobals" if group == "KDE" && key == "DoubleClickInterval" => push("double-click"),
        crate::keylight::FILE => push("keylight"),
        "kdeglobals" if key == crate::keylight::ACCENT => push("keylight"),
        _ => {}
    }
    v
}

/// A notification for one KWin effect: `effect:<name>`, after the others.
const EFFECT: &str = "effect:";

/// The KWin effect a kwinrc key belongs to: `[Plugins] <name>Enabled` or `[Effect-<name>]`.
fn effect_of<'a>(group: &'a str, key: &'a str) -> Option<&'a str> {
    let name = if group == "Plugins" { key.strip_suffix("Enabled")? } else { group.strip_prefix("Effect-")? };
    (!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')).then_some(name)
}

/// Should the effect run, from its `[Plugins]` value (None = not set: KWin's own default, known for
/// the effects Andalus offers)?
fn effect_wanted(name: &str, value: Option<&str>) -> Option<bool> {
    match value {
        Some(v) => Some(v == "true"),
        None => match name {
            "blur" | "contrast" | "squash" => Some(true),
            "magiclamp" | "trackmouse" | "colorblindnesscorrection" => Some(false),
            _ => None,
        },
    }
}

/// KWin's reconfigure reads kwinrc again but neither starts nor stops effects (blur, the minimise
/// animation): seen in the VM, they only changed at the next login. Ask for each one by name; the
/// ones to stop first, so two minimise animations never run together. An effect this KWin or
/// graphics card does not have just stays off.
fn sync_effects(names: &[&str]) {
    let call = |method: &str, name: &str| {
        let out = crate::system::output("qdbus6", &["org.kde.KWin", "/Effects", &format!("org.kde.kwin.Effects.{method}"), name], 5);
        out.map(|o| o.trim().to_string()).unwrap_or_default()
    };
    let wanted: Vec<(&str, Option<bool>)> = names
        .iter()
        .map(|n| {
            let v = crate::system::output("kreadconfig6", &["--file", "kwinrc", "--group", "Plugins", "--key", &format!("{n}Enabled")], 3);
            (*n, effect_wanted(n, v.as_deref().map(str::trim).filter(|v| !v.is_empty())))
        })
        .collect();
    for (n, _) in wanted.iter().filter(|w| w.1 == Some(false)) {
        call("unloadEffect", n);
    }
    for (n, w) in wanted.iter().filter(|w| w.1 != Some(false)) {
        if call("isEffectLoaded", n) != "true" && *w == Some(true) {
            call("loadEffect", n);
        }
        // (one just started may have read its values before KWin read the file again: "grey only"
        // came as "red is weak", seen in a private KWin)
        call("reconfigureEffect", n);
    }
}

/// The notifications a user file implies (fontconfig rules → the font cache).
pub fn notify_for_path(path: &str) -> Vec<&'static str> {
    if path.starts_with("~/.config/fontconfig/") { vec!["fonts"] } else { vec![] }
}

/// What KConfig's signal says: a group and its changed keys, each as bare bytes. (Written as b'…'
/// GVariant ends each with a zero byte, and a program that compares the key's name does not know it:
/// open KDE apps kept their animation speed.)
fn changed_keys(group: &str, keys: &[&str]) -> String {
    let bytes = |k: &str| k.bytes().map(|b| format!("0x{b:02x}")).collect::<Vec<_>>().join(", ");
    format!("{{'{group}': [{}]}}", keys.iter().map(|k| format!("[byte {}]", bytes(k))).collect::<Vec<_>>().join(", "))
}

/// Run one notification (missing tools and a missing session are fine: the change then shows at
/// the next login).
pub fn notify(kind: &str) -> Result<()> {
    let quiet = |prog: &str, args: &[&str]| -> Result<()> {
        if !crate::system::have(prog) {
            return Ok(());
        }
        let st = Command::new(prog).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| format!("{prog}: {e}"))?;
        if st.success() { Ok(()) } else { Err(format!("{prog} {} failed", args.join(" "))) }
    };
    let signal = |n: &str| -> Result<()> {
        // KGlobalSettings::ChangeType: FontChanged = 1, SettingsChanged = 3 with SETTINGS_MOUSE = 0
        // (StyleChanged = 2 is never sent, see above)
        quiet("dbus-send", &["--session", "--type=signal", "/KGlobalSettings", "org.kde.KGlobalSettings.notifyChange", &format!("int32:{n}"), "int32:0"])
    };
    // what KConfig itself says after a write with "notify": the programs that watch the file read it
    let changed = |path: &str, group: &str, keys: &[&str]| quiet("gdbus", &["emit", "--session", "--object-path", path, "--signal", "org.kde.kconfig.notify.ConfigChanged", &changed_keys(group, keys)]);
    match kind {
        "fonts" => quiet("fc-cache", &["-f"]),
        "klassy" => quiet("klassy-settings", &["-g"]),
        // what Klassy's own settings window sends after a change. Seen in the VM: KWin's reconfigure
        // makes Klassy read its file again, this signal then renews its colour cache from it, and the
        // "kwin" reconfigure that follows (always with it, NOTIFY order) redraws the title bars
        "klassy-colors" => {
            notify("kwin")?;
            quiet("dbus-send", &["--session", "--type=signal", "/KlassyDecoration", "org.kde.Klassy.Style.updateDecorationColorCache"])?;
            std::thread::sleep(std::time::Duration::from_millis(300));
            Ok(())
        }
        "font-changed" => signal("1"),
        "kwin" => {
            if crate::system::have("qdbus6") {
                quiet("qdbus6", &["org.kde.KWin", "/KWin", "reconfigure"])
            } else {
                quiet("dbus-send", &["--session", "--dest=org.kde.KWin", "--type=method_call", "/KWin", "org.kde.KWin.reconfigure"])
            }
        }
        "menus" => quiet("kbuildsycoca6", &[]),
        // colours chosen by hand: the wallpaper-colour daemon would put its own back
        "material-you-stop" => {
            if crate::system::output("pgrep", &["-f", "kde-material-you-colors"], 3).is_some() {
                quiet("kde-material-you-colors", &["--stop"])
            } else {
                Ok(())
            }
        }
        // an undo brought the wallpaper's colours back: the program that makes them runs again (not
        // where its autostart entry says that it should not)
        "material-you-start" => {
            const PROG: &str = "^([^ ]*python[0-9.]* )?[^ ]*/kde-material-you-colors( |$)";
            let wanted = kread_opt("kdeglobals", "General", "ColorScheme").is_some_and(|s| s.starts_with("MaterialYou"));
            let entry = std::fs::read_to_string(crate::data::home().join(".config/autostart/kde-material-you-colors.desktop")).unwrap_or_default();
            let hidden = entry.lines().any(|l| l.split_once('=').is_some_and(|(k, v)| k.trim() == "Hidden" && v.trim() == "true"));
            let me = std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or_default().to_string();
            if !wanted || entry.is_empty() || hidden || !crate::system::have("kde-material-you-colors") || crate::system::output("pgrep", &["-u", &me, "-f", PROG], 3).is_some() {
                return Ok(());
            }
            quiet("setsid", &["-f", "kde-material-you-colors"])
        }
        // KWin watches both files through KConfig's own signal (6.8.4: it takes languages, options and
        // repeat at once); older ones listen to the keyboard page's "read it again"
        "keyboard" => {
            changed("/kxkbrc", "Layout", &["LayoutList", "VariantList", "DisplayNames", "Options", "ResetOldOptions", "SwitchMode", "Use"])?;
            changed("/kcminputrc", "Keyboard", &["KeyRepeat", "RepeatDelay", "RepeatRate", "NumLock"])?;
            quiet("dbus-send", &["--session", "--type=signal", "/Layouts", "org.kde.keyboard.reloadConfig"])
        }
        // KDE first (it paints the keys white when it lets go of them), then the person's colour
        "keylight" => {
            let told = changed("/kdeglobals", "General", &[crate::keylight::ACCENT]);
            told.and(crate::keylight::restore_after_kde())
        }
        // KWin and the desktop portal watch for these (6.8); the double click also has a signal of
        // its own for the apps that are open
        "sticky-keys" => changed("/kaccessrc", "Keyboard", &["StickyKeys", "StickyKeysLatch"]),
        "motion" => changed("/kdeglobals", "KDE", &["AnimationDurationFactor"]),
        "double-click" => {
            changed("/kdeglobals", "KDE", &["DoubleClickInterval"])?;
            signal("3")
        }
        "pointer" => crate::pointer::read_again(|| signal("3")),
        // KWin's night light and the service that knows the times watch their files (KConfigWatcher)
        "night-light" => changed("/kwinrc", crate::nightlight::GROUP, &["Active", "Mode", "DayTemperature", "NightTemperature"]),
        "night-times" => {
            changed("/knighttimerc", "Location", &["Automatic", "Latitude", "Longitude"])?;
            changed("/knighttimerc", "Times", &["SunsetStart", "SunriseStart", "TransitionDuration"])?;
            changed("/knighttimerc", "General", &["Source"])
        }
        "power" | "power-mode-mains" | "power-mode-battery" => {
            use crate::idle::On;
            crate::idle::read_again(match kind {
                "power-mode-mains" => Some(On::Mains),
                "power-mode-battery" => Some(On::Battery),
                _ => None,
            });
            Ok(())
        }
        other => Err(format!("unknown notification {other:?}")),
    }
}

/// `notify` for each kind, in [`NOTIFY`] order, then the KWin effects; the failures.
pub fn notify_all(kinds: &std::collections::BTreeSet<String>) -> Vec<String> {
    let errors = NOTIFY.iter().filter(|k| kinds.contains(**k)).filter_map(|k| notify(k).err()).collect();
    let effects: Vec<&str> = kinds.iter().filter_map(|k| k.strip_prefix(EFFECT)).collect();
    if !effects.is_empty() && crate::system::have("qdbus6") {
        sync_effects(&effects);
    }
    errors
}

fn run(prog: &str, args: &[&str]) -> Result<()> {
    let st = Command::new(prog).args(args).stdin(Stdio::null()).status().map_err(|e| format!("{prog}: {e}"))?;
    if st.success() { Ok(()) } else { Err(format!("{prog} {} failed", args.join(" "))) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_key_is_forgotten_not_marked_as_deleted() {
        let g = |s: &str| vec![s.to_string()];
        let t = "[A]\nx=1\nxy=2\n\n[A][B]\nx=3\n\n[C]\ny=1\n";
        assert_eq!(without_key(t, &g("A"), "x"), "[A]\nxy=2\n\n[A][B]\nx=3\n\n[C]\ny=1\n");
        assert_eq!(without_key(t, &["A".into(), "B".into()], "x"), "[A]\nx=1\nxy=2\n\n[C]\ny=1\n");
        assert_eq!(without_key(t, &g("C"), "y"), "[A]\nx=1\nxy=2\n\n[A][B]\nx=3\n");
        assert_eq!(without_key("[A]\nx[$e]=$HOME\nz[$d]\n", &g("A"), "x"), "[A]\nz[$d]\n");
        assert_eq!(without_key(t, &g("D"), "x"), t);
        assert_eq!(without_key("[L][a\\x5bb\\x5d]\nx=1\ny=2\n", &["L".into(), "a[b]".into()], "x"), "[L][a\\x5bb\\x5d]\ny=2\n");
    }

    #[test]
    fn a_layout_is_added_and_none_is_lost() {
        assert_eq!(layouts_with("de", "", "ara"), Some(("de,ara".into(), String::new())));
        assert_eq!(layouts_with("us,fr", "intl,", "ara"), Some(("us,fr,ara".into(), "intl,,".into())));
        assert_eq!(layouts_with("us,ara", "", "ara"), None);
        assert_eq!(layouts_with("us,de,fr,ru", "", "ara"), None, "full");
        assert_eq!(x11_layout("Section\n  Option \"XkbLayout\" \"de\"\n Option \"XkbVariant\" \"nodeadkeys\"\n"), ("de".into(), "nodeadkeys".into()));
    }

    #[test]
    fn konsole_first_start_profile_is_stock() {
        assert!(super::konsole_profile_text_is_stock("[General]\nName=Profile 1\nParent=FALLBACK/\n"));
        // as KDE Material You Colors writes it
        assert!(super::konsole_profile_text_is_stock("[General]\nName=Profile 1\nParent=FALLBACK/\n\n[Appearance]\nColorScheme=MaterialYou\n\n"));
        assert!(!super::konsole_profile_text_is_stock("[Appearance]\nColorScheme=MaterialYou\nFont=Hack,11\n[General]\nName=Profile 1\nParent=FALLBACK/\n"));
        assert!(super::konsole_profile_text_is_stock(""));
        assert!(!super::konsole_profile_text_is_stock("[General]\nName=Mine\nParent=FALLBACK/\n\n[Appearance]\nColorScheme=Breeze\n"));
        assert!(!super::konsole_profile_text_is_stock("[General]\nName=Mine\nParent=FALLBACK/\nCommand=/bin/zsh\n"));
        assert!(!super::konsole_profile_is_stock("../x.profile"));
    }

    use super::*;

    #[test]
    fn the_copy_of_a_scheme_is_the_scheme() {
        for (v, n) in [("MaterialYouDark2", "MaterialYouDark"), ("MaterialYouLight2", "MaterialYouLight"), ("MaterialYouDark", "MaterialYouDark"), ("Nord2", "Nord2")] {
            assert_eq!(scheme_name(v), n);
        }
    }

    #[test]
    fn dark_and_light_colours() {
        assert_eq!(dark_colour("35,38,41"), Some(true));
        assert_eq!(dark_colour("239,240,241"), Some(false));
        assert_eq!(dark_colour("#202326"), Some(true));
        assert_eq!(dark_colour("#eff0f1"), Some(false));
        assert_eq!((dark_colour(""), dark_colour("#fff"), dark_colour("1,2")), (None, None, None));
        assert!(dark_scheme("MadeInThisRunDark") && !dark_scheme("MadeInThisRunLight"));
    }

    #[test]
    fn keyfile_lines() {
        let ghostty = "# Ghostty\ntheme = noctalia\n\n# --- Font ---\nfont-family = JetBrainsMono Nerd Font\nfont-size = 12\nfont-feature = calt\n";
        assert_eq!(keyfile_get(ghostty, "", "font-family").as_deref(), Some("JetBrainsMono Nerd Font"));
        assert_eq!(keyfile_get(ghostty, "", "missing"), None);
        let t = keyfile_set(ghostty, "", "font-family", Some("Fira Code"), " = ");
        assert_eq!(t, ghostty.replace("JetBrainsMono Nerd Font", "Fira Code"), "only that value changes");
        let t2 = keyfile_set(&t, "", "background-opacity", Some("0.90"), " = ");
        assert!(t2.ends_with("font-feature = calt\nbackground-opacity = 0.90\n"), "{t2}");
        assert_eq!(keyfile_set(&t2, "", "background-opacity", None, " = "), t, "removing it gives the file back");
        // sections (GTK settings.ini, Noctalia's TOML)
        let ini = "[Settings]\ngtk-theme-name=Breeze\ngtk-font-name=Noto Sans,  10\n";
        assert_eq!(keyfile_get(ini, "Settings", "gtk-theme-name").as_deref(), Some("Breeze"));
        assert_eq!(keyfile_get(ini, "", "gtk-theme-name"), None, "not at the top level");
        let s = keyfile_set(ini, "Settings", "gtk-theme-name", Some("adw-gtk3-dark"), "=");
        assert_eq!(s, "[Settings]\ngtk-theme-name=adw-gtk3-dark\ngtk-font-name=Noto Sans,  10\n");
        let toml = "# x\n[shell]\nfont_family = \"Inter\"\ncorner_radius_scale = 1.3\n\n[shell.screen_corners]\nfont_family = \"other\"\n";
        assert_eq!(keyfile_get(toml, "shell", "font_family").as_deref(), Some("\"Inter\""));
        let s = keyfile_set(toml, "shell", "font_family", Some("\"Noto Sans\""), " = ");
        assert!(s.contains("[shell]\nfont_family = \"Noto Sans\"\n") && s.contains("[shell.screen_corners]\nfont_family = \"other\""), "{s}");
        // a new file / a new section
        assert_eq!(keyfile_set("", "Icon Theme", "Inherits", Some("Bibata-Modern-Classic"), "="), "[Icon Theme]\nInherits=Bibata-Modern-Classic\n");
        assert_eq!(keyfile_set("[A]\nx=1\n", "B", "y", Some("2"), "="), "[A]\nx=1\n\n[B]\ny=2\n");
        // the new line goes at the end of its section, before the blank line
        assert_eq!(keyfile_set("[A]\nx=1\n\n[B]\n", "A", "y", Some("2"), "="), "[A]\nx=1\ny=2\n\n[B]\n");
    }

    #[test]
    fn fonts() {
        assert_eq!(qt_font("Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"), Some(("Inter".into(), 10.0)));
        assert_eq!(qt_font("Noto Sans,10,-1,5,50,0,0,0,0,0"), Some(("Noto Sans".into(), 10.0)));
        assert_eq!(qt_font_string("Inter", 10, 600), "Inter,10,-1,5,600,0,0,0,0,0,0,0,0,0,0,1");
        assert_eq!(gtk_font("'Inter  10'"), Some(("Inter".into(), 10.0)));
        assert_eq!(gtk_font("'JetBrainsMono Nerd Font 10'"), Some(("JetBrainsMono Nerd Font".into(), 10.0)));
        // family only: the size stays; size only: the family stays; unset: Plasma's defaults
        assert_eq!(font_target(Some(("Noto Sans".into(), 11.0)), "Inter", 0, "Noto Sans", 10, 0), ("Inter".into(), 11));
        assert_eq!(font_target(Some(("Inter".into(), 10.0)), "", 11, "Noto Sans", 10, -2), ("Inter".into(), 9));
        assert_eq!(font_target(None, "Inter", 0, "Noto Sans", 10, -2), ("Inter".into(), 8));
        assert!(font_ok(Some(("Inter".into(), 8.0)), "Inter", 10, -2));
        assert!(!font_ok(Some(("Inter".into(), 10.0)), "Inter", 10, -2));
        assert!(font_ok(Some(("Inter".into(), 12.0)), "Inter", 0, 0));
        assert!(!font_ok(None, "Inter", 0, 0));
        assert!(valid_family("JetBrainsMono Nerd Font") && !valid_family("x,1") && !valid_family("a'b"));
    }

    #[test]
    fn templates() {
        let mut v = BTreeMap::new();
        v.insert("family".to_string(), "Noto Naskh Arabic".to_string());
        assert_eq!(render("<family>{{family}}</family>", &v).unwrap(), "<family>Noto Naskh Arabic</family>");
        assert!(render("{{other}}", &v).is_err());
        v.insert("family".to_string(), "x</family><dir>/".to_string());
        assert!(render("{{family}}", &v).is_err(), "no markup through a value");
        assert!(template_path("fontconfig-arabic.conf").is_some() && template_path("../x").is_none() && template_path("a/b").is_none());
    }

    #[test]
    fn notifications_by_key() {
        assert_eq!(changed_keys("KDE", &["Ab", "c"]), "{'KDE': [[byte 0x41, 0x62], [byte 0x63]]}");
        assert_eq!(notify_for_kconfig("kwinrc", "Plugins", "blurEnabled"), ["kwin", "effect:blur"]);
        assert_eq!(notify_for_kconfig("kwinrc", "Effect-blur", "BlurStrength"), ["kwin", "effect:blur"]);
        assert_eq!(notify_for_kconfig("kwinrc", "TabBox", "LayoutName"), ["kwin"]);
        assert_eq!(notify_for_kconfig("kwinrc", "Plugins", "x y;Enabled"), ["kwin"]);
        assert!(effect_wanted("magiclamp", None) == Some(false) && effect_wanted("blur", None) == Some(true));
        assert!(effect_wanted("blur", Some("false")) == Some(false) && effect_wanted("minimizeall", None).is_none());
        assert_eq!(notify_for_kconfig("klassy/klassyrc", "SystemIconGeneration", "KlassyDarkIconThemeInherits"), ["klassy", "klassy-colors", "kwin"]);
        assert_eq!(notify_for_kconfig("klassy/klassyrc", "ButtonColors", "ButtonBackgroundColorsActive"), ["klassy-colors", "kwin"]);
        assert_eq!(notify_for_kconfig("kaccessrc", "Keyboard", "StickyKeys"), ["sticky-keys"]);
        assert_eq!(notify_for_kconfig("kwinrc", "NightColor", "Active"), ["night-light"]);
        assert_eq!(notify_for_kconfig("knighttimerc", "Times", "SunsetStart"), ["night-times"]);
        assert_eq!(notify_for_kconfig("kcminputrc", "Libinput/1/2/A", "NaturalScroll"), ["pointer"]);
        assert_eq!(notify_for_kconfig("powerdevilrc", "AC/Display", "DimDisplayWhenIdle"), ["power"]);
        assert_eq!(notify_for_kconfig("powerdevilrc", "Battery/Performance", "PowerProfile"), ["power-mode-battery"]);
        assert_eq!(notify_for_kconfig("kdeglobals", "KDE", "AnimationDurationFactor"), ["motion"]);
        assert_eq!(notify_for_kconfig("kdeglobals", "KDE", "DoubleClickInterval"), ["double-click"]);
        assert_eq!(notify_for_kconfig("kwinrc", "Plugins", "trackmouseEnabled"), ["kwin", "effect:trackmouse"]);
        assert_eq!(effect_wanted("trackmouse", None), Some(false), "Undo stops it");
        // never the style signal: it crashes open apps
        assert!(notify_for_kconfig("kdeglobals", "KDE", "widgetStyle").is_empty() && notify_for_kconfig("darklyrc", "Style", "x").is_empty());
        assert!(notify_for_kconfig("kdeglobals", "General", "TerminalApplication").is_empty());
        assert_eq!(notify_for_path("~/.config/fontconfig/conf.d/55-andalus-arabic.conf"), ["fonts"]);
        assert!(valid_theme_name("Bibata-Modern-Classic") && !valid_theme_name("--help") && !valid_theme_name("a b"));
        assert!(gvariant_norm(" 'Inter  10' ") == "'Inter 10'");
    }
}
