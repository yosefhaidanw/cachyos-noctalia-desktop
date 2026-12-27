//! What the Look page shows, read off the UI thread (docs/14 §5): the look data, the live value of
//! every choice group, which fonts, icon and cursor themes this PC has, colour-scheme palettes,
//! cursor images, and which earlier run of a group can be undone on its own.
use andalus_core::apply::{self, Entry};
use andalus_core::look::{self, Current, Look};
use andalus_core::system::{output, System};
use andalus_core::tweaks::{Action, Tweak};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

/// One cursor image (premultiplied BGRA, the Xcursor layout).
#[derive(Debug, Clone)]
pub struct CursorImg {
    pub size: u32,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The cursor roles a preview shows, with the Xcursor file names to try.
pub const CURSOR_ROLES: &[&[&str]] = &[&["default", "left_ptr", "arrow"], &["pointer", "hand2", "pointing_hand"], &["text", "xterm", "ibeam"], &["wait", "watch", "progress"]];

/// A run that set a group, for its Undo button.
#[derive(Debug, Clone)]
pub struct GroupRun {
    pub run: String,
    /// the run changed nothing but this group (else Undo would take back more: History instead)
    pub alone: bool,
}

/// The option that copies the user's look to the login screen: applying it again updates it.
pub const LOGIN_MATCH: &str = "look-login-match";

pub struct LookCtx {
    pub look: Arc<Look>,
    /// a Plasma 6 session (KDE-only groups are shown)
    pub plasma: bool,
    pub currents: BTreeMap<String, Current>,
    /// font families installed (lowercase)
    pub fonts: BTreeSet<String>,
    /// icon themes installed (directory names)
    pub icon_themes: BTreeSet<String>,
    /// cursor theme -> images per role (CURSOR_ROLES order), every size of its first frame
    pub cursors: BTreeMap<String, Vec<Vec<CursorImg>>>,
    /// colour scheme -> (window, view, button, selection, text) from its .colors file
    pub palettes: BTreeMap<String, Vec<(u8, u8, u8)>>,
    /// group -> the newest run that changed it and is still in effect
    pub runs: BTreeMap<String, GroupRun>,
    /// the cursor theme in use
    pub current_cursor: Option<String>,
    /// pre-rendered previews of what is not installed, by path under appearance/previews
    pub assets: BTreeMap<String, Asset>,
    /// render every preview live (the preview renderer, where everything is installed)
    pub force_live: bool,
    /// the login screen copies the desktop look (look-login-match) but no longer matches it:
    /// "Apply again" is offered
    pub login_outdated: bool,
    /// what of the look set last is not in effect now, and why
    pub unmet: Vec<look::Unmet>,
}

/// A decoded preview image (RGBA or RGB, straight alpha).
pub struct Asset {
    pub width: u32,
    pub height: u32,
    pub alpha: bool,
    pub pixels: Vec<u8>,
}

pub fn decode_webp(bytes: &[u8]) -> Option<Asset> {
    let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let (width, height) = d.dimensions();
    if width > 4096 || height > 4096 {
        return None;
    }
    let alpha = d.has_alpha();
    let mut pixels = vec![0u8; d.output_buffer_size()?];
    d.read_image(&mut pixels).ok()?;
    Some(Asset { width, height, alpha, pixels })
}

/// Why a part of the look is not in effect, in words for everyone; the exact setting is in `why`.
pub fn plain_reason(u: &look::Unmet) -> String {
    if u.technical { crate::i18n::tr("look.not_taken").into() } else { u.why.render(crate::i18n::lang()) }
}

impl LookCtx {
    pub fn has_font(&self, family: &str) -> bool {
        self.fonts.contains(&family.to_lowercase())
    }

    pub fn has_icons(&self, theme: &str) -> bool {
        self.icon_themes.contains(theme)
    }

    /// The groups of a section shown on this desktop, in order; in Arabic the Arabic font first
    /// (docs/14 §8).
    pub fn groups(&self, section: &str, arabic: bool) -> Vec<&look::Choice> {
        let mut v: Vec<&look::Choice> = self.look.choices_in(section).into_iter().filter(|c| look::shown(&c.desktops, self.plasma)).collect();
        if arabic {
            if let Some(i) = v.iter().position(|c| c.id == "arabic-font") {
                let c = v.remove(i);
                v.insert(0, c);
            }
        }
        v
    }

    /// Groups that exist but are hidden here (KDE only, outside Plasma 6).
    pub fn hidden_groups(&self) -> usize {
        self.look.choices.iter().filter(|c| !look::shown(&c.desktops, self.plasma)).count()
    }
}

pub fn load(look: Arc<Look>, tweaks: Arc<Vec<Tweak>>, sys: Arc<System>) -> Result<LookCtx, String> {
    let plasma = andalus_core::tweaks::plasma6();
    // every group reads its setting live (kreadconfig6, gsettings, files): side by side
    let currents: BTreeMap<String, Current> = std::thread::scope(|s| {
        let hs: Vec<_> = look.choices.iter().filter(|c| look::shown(&c.desktops, plasma)).map(|c| s.spawn(|| (c.id.clone(), look.current(&c.id, &tweaks, &sys)))).collect();
        hs.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    let fonts = font_families();
    let icon_themes = icon_themes();
    let preview = |kind: &str, key: &str| -> BTreeSet<String> {
        tweaks.iter().filter_map(|t| t.preview.as_ref()).filter(|p| p.kind == kind).filter_map(|p| p.values.get(key).cloned()).collect()
    };
    let mut cursor_names = preview("cursor", "theme");
    // the cursor-size previews show the pointer in use
    let current_cursor = current_cursor_theme();
    if let Some(c) = &current_cursor {
        cursor_names.insert(c.clone());
    }
    let cursors: BTreeMap<String, Vec<Vec<CursorImg>>> = cursor_names.into_iter().filter_map(|n| cursor_images(&n).map(|i| (n, i))).collect();
    // (what is made from the wallpaper is a scheme with a name of its own)
    let palettes = preview("colors", "scheme").into_iter().filter_map(|n| palette(match n.as_str() { "wallpaper" => "MaterialYouDark", "wallpaper-light" => "MaterialYouLight", n => n }).map(|p| (n, p))).collect();
    let runs = group_runs(&look, &tweaks, &currents);
    // images of what this PC cannot show live
    let mut wanted: Vec<String> = vec![];
    wanted.extend(preview("font", "family").into_iter().filter(|f| !fonts.contains(&f.to_lowercase())).map(|f| crate::preview::asset_path("fonts", &f)));
    wanted.extend(preview("icons", "theme").into_iter().filter(|t| !icon_themes.contains(t)).map(|t| crate::preview::asset_path("icons", &t)));
    wanted.extend(preview("cursor", "theme").into_iter().filter(|t| !cursors.contains_key(t)).map(|t| crate::preview::asset_path("cursors", &t)));
    wanted.extend(crate::preview::PHOTOS.map(String::from));
    let dir = andalus_core::data::dir().join("appearance/previews");
    let assets = wanted.into_iter().filter_map(|rel| std::fs::read(dir.join(&rel)).ok().and_then(|b| decode_webp(&b)).map(|a| (rel, a))).collect();
    let force_live = std::env::var_os("ANDALUS_CENTER_LIVE_PREVIEWS").is_some();
    let login_outdated = currents.values().any(|c| c.option.as_deref() == Some(LOGIN_MATCH))
        && tweaks.iter().find(|t| t.id == LOGIN_MATCH).is_some_and(|t| t.state(&sys) != andalus_core::tweaks::TweakState::Applied);
    let unmet = look.unmet(&look::last_set(), &tweaks, &sys);
    Ok(LookCtx { look, plasma, currents, fonts, icon_themes, cursors, palettes, runs, current_cursor, assets, force_live, login_outdated, unmet })
}

fn font_families() -> BTreeSet<String> {
    output("fc-list", &[":", "family"], 10)
        .unwrap_or_default()
        .lines()
        .flat_map(|l| l.split(',').map(|f| f.trim().to_lowercase()).collect::<Vec<_>>())
        .filter(|f| !f.is_empty())
        .collect()
}

/// Where icon and cursor themes live, most specific first.
pub fn icon_dirs() -> Vec<PathBuf> {
    let home = andalus_core::data::home();
    let mut v = vec![home.join(".local/share/icons"), home.join(".icons")];
    let data = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    v.extend(data.split(':').filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("icons")));
    v.push("/usr/share/pixmaps".into());
    v
}

/// Klassy's own icon themes, as its package brings them, are Breeze; the Andalus icons are made from
/// them (data/tasks/klassy-icons.sh). Until that has run the picture of the finished ones is shown.
fn look_right(theme: &str, index: &str) -> bool {
    !matches!(theme, "klassy" | "klassy-dark") || index.lines().any(|l| l.starts_with("Inherits=") && l.contains("Win11"))
}

fn icon_themes() -> BTreeSet<String> {
    let (mut s, mut seen) = (BTreeSet::new(), BTreeSet::new());
    for d in icon_dirs() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(index) = std::fs::read_to_string(e.path().join("index.theme")) else { continue };
            let name = e.file_name().to_string_lossy().to_string();
            if seen.insert(name.clone()) && look_right(&name, &index) {
                s.insert(name);
            }
        }
    }
    s
}

fn current_cursor_theme() -> Option<String> {
    andalus_core::settings::kread_opt("kcminputrc", "Mouse", "cursorTheme")
        .filter(|v| !v.is_empty())
        .or_else(|| andalus_core::settings::gsettings_get("org.gnome.desktop.interface", "cursor-theme").map(|v| v.trim_matches('\'').to_string()))
        .filter(|v| !v.is_empty())
}

/// The images of a cursor theme's preview roles, None when the theme is not installed.
fn cursor_images(theme: &str) -> Option<Vec<Vec<CursorImg>>> {
    if theme.contains('/') || theme.starts_with('.') {
        return None;
    }
    let dir = icon_dirs().into_iter().map(|d| d.join(theme).join("cursors")).find(|p| p.is_dir())?;
    let roles: Vec<Vec<CursorImg>> = CURSOR_ROLES.iter().map(|names| names.iter().find_map(|n| std::fs::read(dir.join(n)).ok().and_then(|b| parse_xcursor(&b))).unwrap_or_default()).collect();
    (!roles[0].is_empty()).then_some(roles)
}

/// An Xcursor file: the first frame of every nominal size (smallest first).
pub fn parse_xcursor(b: &[u8]) -> Option<Vec<CursorImg>> {
    let u32_at = |o: usize| -> Option<u32> { b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) };
    if b.get(0..4)? != b"Xcur" {
        return None;
    }
    let ntoc = u32_at(12)? as usize;
    let mut out: Vec<CursorImg> = vec![];
    for i in 0..ntoc.min(512) {
        let e = 16 + i * 12;
        let (typ, size, pos) = (u32_at(e)?, u32_at(e + 4)?, u32_at(e + 8)? as usize);
        if typ != 0xfffd_0002 || out.iter().any(|c| c.size == size) {
            continue;
        }
        let (w, h) = (u32_at(pos + 16)?, u32_at(pos + 20)?);
        if w == 0 || h == 0 || w > 512 || h > 512 {
            continue;
        }
        let start = pos + 36;
        let len = (w * h * 4) as usize;
        let px = b.get(start..start + len)?.to_vec();
        out.push(CursorImg { size, width: w, height: h, pixels: px });
    }
    out.sort_by_key(|c| c.size);
    (!out.is_empty()).then_some(out)
}

/// A colour scheme's main colours: window, view, button and selection backgrounds, window text.
fn palette(scheme: &str) -> Option<Vec<(u8, u8, u8)>> {
    if scheme.contains('/') || scheme.starts_with('.') {
        return None;
    }
    let home = andalus_core::data::home();
    let mut dirs = vec![home.join(".local/share/color-schemes")];
    let data = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(data.split(':').filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("color-schemes")));
    let text = dirs.iter().find_map(|d| std::fs::read_to_string(d.join(format!("{scheme}.colors"))).ok())?;
    let get = |sec: &str, key: &str| -> Option<(u8, u8, u8)> {
        let v = andalus_core::settings::keyfile_get(&text, sec, key)?;
        let p: Vec<u8> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        (p.len() >= 3).then(|| (p[0], p[1], p[2]))
    };
    let v: Vec<(u8, u8, u8)> = [
        ("Colors:Window", "BackgroundNormal"),
        ("Colors:View", "BackgroundNormal"),
        ("Colors:Button", "BackgroundNormal"),
        ("Colors:Selection", "BackgroundNormal"),
        ("Colors:Window", "ForegroundNormal"),
    ]
    .iter()
    .filter_map(|(s, k)| get(s, k))
    .collect();
    (v.len() == 5).then_some(v)
}

/// The journal keys a group's options write ((kind, key); keys with `~/` match by their end).
pub fn group_keys(look: &Look, choice: &str, tweaks: &[Tweak]) -> BTreeSet<(String, String)> {
    let mut s = BTreeSet::new();
    for o in look.options(choice, tweaks) {
        for a in &o.actions {
            match a {
                Action::Kconfig { file, group, key, .. } | Action::KconfigUnset { file, group, key } => {
                    s.insert(("kconfig".into(), format!("{file}|{}|{key}", group.list().join("/"))));
                }
                Action::Gsettings { schema, key, .. } => {
                    s.insert(("gsettings".into(), format!("{schema}|{key}")));
                }
                Action::Keyfile { path, section, key, .. } => {
                    s.insert(("keyfile".into(), format!("{path}|{section}|{key}")));
                    s.insert(("user_file".into(), path.clone()));
                }
                Action::Template { path, .. } => {
                    s.insert(("user_file".into(), path.clone()));
                }
                Action::File { path, .. } => {
                    s.insert(("user_file".into(), path.clone()));
                    s.insert(("file".into(), path.clone()));
                }
                Action::Theme { kind, .. } => {
                    s.insert(("theme".into(), kind.clone()));
                }
                Action::Font { role, .. } => {
                    if let Some((keys, gkey, _, _)) = andalus_core::settings::font_role(role) {
                        for k in keys {
                            s.insert(("kconfig".into(), format!("kdeglobals|{}|{}", k.group, k.key)));
                        }
                        s.insert(("gsettings".into(), format!("org.gnome.desktop.interface|{gkey}")));
                    }
                }
                Action::Task { script } => {
                    s.insert(("task".into(), script.clone()));
                }
                Action::Shell { set, .. } => {
                    s.insert(("shell".into(), set.clone()));
                    if set != "mode" {
                        s.insert(("user_file".into(), andalus_core::shell::CONFIG.into()));
                        s.insert(("user_file".into(), andalus_core::shell::SETTINGS.into()));
                    }
                }
                Action::DefaultApp { mime, .. } => {
                    s.insert(("default_app".into(), mime.clone()));
                }
                Action::RemoveFile { path } => {
                    s.insert(("user_file".into(), path.clone()));
                }
                // the helper journals the greeter's files and the SDDM config as root files
                Action::LoginScreen { .. } => {
                    for p in andalus_core::login::managed_paths() {
                        s.insert(("file".into(), p));
                    }
                }
                Action::Plymouth { .. } => {
                    s.insert(("plymouth".into(), "theme".into()));
                }
                _ => {}
            }
        }
    }
    s
}

fn key_matches(keys: &BTreeSet<(String, String)>, e: &Entry) -> bool {
    keys.iter().any(|(k, key)| {
        *k == e.kind && (key == &e.key || key.strip_prefix('~').is_some_and(|rest| e.key.ends_with(rest)) || e.key.strip_prefix('~').is_some_and(|rest| key.ends_with(rest)))
    })
}

/// Is what this entry changed still there (the live value differs from the one before)?
/// Unreadable kinds count as still in effect.
fn changed_now(e: &Entry) -> bool {
    andalus_core::journal::standing(e, &Default::default()) != andalus_core::journal::Standing::Back
}

/// The newest run that turned tweak `id` on and was not undone, for the switch that turns it off
/// again (none: it was like this before Andalus, or the record is gone).
pub fn tweak_run(id: &str) -> Option<GroupRun> {
    let (undos, undone) = apply::undo_records();
    let journal = apply::read_journal();
    let gone = andalus_core::part::undone();
    newest_run(id, &run_tweaks(), |r| !gone.contains(&(r.to_string(), id.to_string())) && !undos.contains(r) && !undone.contains(r) && journal.iter().any(|e| e.run == r))
}

/// `alone`: the run did nothing for another tweak and nothing to the apps.
fn newest_run(id: &str, planned: &BTreeMap<String, Planned>, stands: impl Fn(&str) -> bool) -> Option<GroupRun> {
    let (run, p) = planned.iter().rev().find(|(r, p)| p.tweaks.iter().any(|i| i == id) && stands(r))?;
    Some(GroupRun { run: run.clone(), alone: p.tweaks.len() == 1 && !p.apps })
}

/// What an applied run planned.
struct Planned {
    tweaks: Vec<String>,
    /// apps were installed, removed or made the default, too
    apps: bool,
}

/// What each applied run planned (`runs/*-apply.json`: `run`, `plan`).
fn run_tweaks() -> BTreeMap<String, Planned> {
    let mut out = BTreeMap::new();
    let Ok(rd) = std::fs::read_dir(andalus_core::state::dir().join("runs")) else { return out };
    for e in rd.flatten() {
        if !e.file_name().to_string_lossy().ends_with("-apply.json") {
            continue;
        }
        let Ok(v) = std::fs::read(e.path()).map_err(|_| ()).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).map_err(|_| ())) else { continue };
        let Some(run) = v.get("run").and_then(|r| r.as_str()) else { continue };
        let ids = v.pointer("/plan/tweaks").and_then(|t| t.as_array()).map(|a| a.iter().filter_map(|t| t.get("id").and_then(|i| i.as_str()).map(String::from)).collect()).unwrap_or_default();
        let some = |k: &str| v.pointer(&format!("/plan/{k}")).and_then(|x| x.as_array()).is_some_and(|x| !x.is_empty());
        out.insert(run.to_string(), Planned { tweaks: ids, apps: ["apps", "remove", "defaults"].iter().any(|k| some(k)) });
    }
    out
}

/// For every group: the newest run that changed it, while that change is still in effect.
fn group_runs(look: &Look, tweaks: &[Tweak], currents: &BTreeMap<String, Current>) -> BTreeMap<String, GroupRun> {
    let journal = apply::read_journal();
    if journal.is_empty() {
        return BTreeMap::new();
    }
    let mut runs: Vec<String> = journal.iter().map(|e| e.run.clone()).collect();
    runs.sort();
    runs.dedup();
    runs.reverse();
    // neither an undo (its root steps are journalled too) nor a run undone already
    let (undos, undone) = apply::undo_records();
    runs.retain(|r| !undos.contains(r) && !undone.contains(r));
    let planned = run_tweaks();
    let group_of = |id: &str| tweaks.iter().find(|t| t.id == id).and_then(|t| t.choice.clone());
    let mut out = BTreeMap::new();
    for c in look.choices.iter().filter(|c| currents.contains_key(&c.id)) {
        let keys = group_keys(look, &c.id, tweaks);
        // groups can share a key (the interface font and its size are one kdeglobals value): a
        // run whose record names look options, none of this group, belongs to another group
        let mine = |r: &str| match planned.get(r) {
            Some(p) => {
                let groups: Vec<Option<String>> = p.tweaks.iter().map(|i| group_of(i)).collect();
                groups.iter().all(Option::is_none) || groups.iter().any(|g| g.as_deref() == Some(c.id.as_str()))
            }
            None => true,
        };
        let Some(run) = runs.iter().find(|r| journal.iter().any(|e| &e.run == *r && key_matches(&keys, e)) && mine(r)) else { continue };
        let mut once = BTreeSet::new();
        let entries: Vec<&Entry> = journal.iter().filter(|e| &e.run == run && once.insert((e.kind.clone(), e.key.clone()))).collect();
        let mine: Vec<&&Entry> = entries.iter().filter(|e| key_matches(&keys, e)).collect();
        // undone already (or changed back by hand): nothing to undo
        if !mine.iter().any(|e| changed_now(e)) {
            continue;
        }
        let alone = entries.iter().all(|e| key_matches(&keys, e) || e.kind == "packages");
        out.insert(c.id.clone(), GroupRun { run: run.clone(), alone });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xcursor(sizes: &[u32]) -> Vec<u8> {
        let mut b = b"Xcur".to_vec();
        b.extend(16u32.to_le_bytes());
        b.extend(0x1_0000u32.to_le_bytes());
        b.extend((sizes.len() as u32).to_le_bytes());
        let mut pos = 16 + 12 * sizes.len();
        let mut chunks = vec![];
        for s in sizes {
            b.extend(0xfffd_0002u32.to_le_bytes());
            b.extend(s.to_le_bytes());
            b.extend((pos as u32).to_le_bytes());
            let mut c = vec![];
            for v in [36, 0xfffd_0002, *s, 1, *s, *s, 0, 0, 50] {
                c.extend(v.to_le_bytes());
            }
            c.extend(vec![0xffu8; (s * s * 4) as usize]);
            pos += c.len();
            chunks.push(c);
        }
        for c in chunks {
            b.extend(c);
        }
        b
    }

    #[test]
    fn xcursor_files_give_one_image_per_size() {
        let imgs = parse_xcursor(&xcursor(&[32, 24])).expect("parses");
        assert_eq!(imgs.iter().map(|i| i.size).collect::<Vec<_>>(), [24, 32]);
        assert_eq!(imgs[0].pixels.len(), 24 * 24 * 4);
        assert!(parse_xcursor(b"nope").is_none());
        let mut cut = xcursor(&[32]);
        cut.truncate(100);
        assert!(parse_xcursor(&cut).is_none(), "a cut file is no image");
    }

    #[test]
    fn every_group_has_journal_keys() {
        andalus_core::data::force_dir(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data")));
        let look = look::load().unwrap();
        let tw = andalus_core::tweaks::load().unwrap();
        assert!(look.choices.len() >= 15, "the repository's look data");
        for c in &look.choices {
            assert!(!group_keys(&look, &c.id, &tw).is_empty(), "group {} writes nothing the journal knows", c.id);
        }
        let e = Entry { run: "1".into(), time: 0, kind: "user_file".into(), key: "/home/x/.config/gtk-3.0/settings.ini".into(), before: None, active: None };
        let keys: BTreeSet<(String, String)> = [("user_file".to_string(), "~/.config/gtk-3.0/settings.ini".to_string())].into_iter().collect();
        assert!(key_matches(&keys, &e));
    }
}
