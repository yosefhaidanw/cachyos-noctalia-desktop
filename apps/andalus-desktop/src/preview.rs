//! Layout cards that show the layout over the *current* wallpaper: the layout's transparent widget
//! layer (overlays/<id>.png, made by scripts/capture-layout-previews.py) is composited over the
//! wallpaper's 960x540 thumbnail. Results are cached per (wallpaper, overlay) pair; a card costs
//! ~10 ms to build and ~60 KB on disk, and old cards are removed when the wallpaper changes.
use crate::library::{fnv1a, Wallpaper, THUMB_H, THUMB_W};
use crate::screens::What;
use crate::{layouts, paths};
use image::{imageops::FilterType, RgbaImage};
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};

fn mtime(p: &Path) -> u64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 960x540 cover-crop of an image, as RGBA.
fn cover(path: &Path) -> Option<RgbaImage> {
    let img = crate::library::open_image(path)?;
    Some(img.resize_to_fill(THUMB_W, THUMB_H, FilterType::Triangle).to_rgba8())
}

/// Source of the card background (library thumbnail when indexed, else the file) and its cache key.
fn wallpaper_source(wall: &Path, walls: &[Wallpaper]) -> (String, PathBuf) {
    match walls.iter().find(|w| w.path == wall && w.thumb.exists()) {
        Some(w) => (w.thumb.to_string_lossy().to_string(), w.thumb.clone()),
        None => (format!("{}:{}", wall.display(), mtime(wall)), wall.to_path_buf()),
    }
}

fn blend(base: &mut RgbaImage, over: &RgbaImage) {
    for (b, o) in base.pixels_mut().zip(over.pixels()) {
        let a = o[3] as u32;
        if a == 0 {
            continue;
        }
        for c in 0..3 {
            b[c] = ((o[c] as u32 * a + b[c] as u32 * (255 - a) + 127) / 255) as u8;
        }
    }
}

/// Build the layout cards for a new wallpaper in the background (call from a worker thread), so
/// the first Layouts open after a change does not composite eight cards on the UI thread.
pub fn warm(wall: &Path) {
    let Ok(doc) = crate::layouts::load() else { return };
    let ids: Vec<String> = doc.layouts.iter().map(|l| l.id.clone()).collect();
    let (walls, _) = crate::library::load();
    let _ = cards(&ids, Some(wall), &walls);
    let bars: Vec<String> = crate::bars::PRESETS.iter().map(|p| p.id.to_string()).collect();
    let _ = bar_cards(&bars, Some(wall), &walls);
}

/// The cards that are already made, without making any (for the GTK thread: composing takes ~10 ms
/// each); `true` when none is missing.
pub fn ready(what: What, ids: &[String], wall: Option<&Path>, walls: &[Wallpaper]) -> (Vec<Option<PathBuf>>, bool) {
    let steps = match what {
        What::Bar => {
            let plain = wall.map(|w| wallpaper_source(w, walls).1);
            let t = crate::settings::load().taskbar;
            let names: Vec<String> = ids.iter().map(|id| bar_overlay_name(id, &t)).collect();
            plan(&names, wall, walls, &paths::bar_overlays_dirs(), &paths::bar_cards_dir(), &|_: &str| plain.clone())
        }
        _ => plan(ids, wall, walls, &paths::overlays_dirs(), &paths::composed_dir(), &layouts::preview),
    };
    let all = steps.iter().all(|s| s.is_ok());
    (steps.into_iter().map(|s| s.unwrap_or(None)).collect(), all)
}

/// One card per layout id: composited when an overlay exists, else the static preview (or none).
pub fn cards(ids: &[String], wall: Option<&Path>, walls: &[Wallpaper]) -> Vec<Option<PathBuf>> {
    compose(ids, wall, walls, &paths::overlays_dirs(), &paths::composed_dir(), layouts::preview)
}

/// One card per taskbar preset: its bar layer over the current wallpaper (or the bare wallpaper),
/// the whole screen: the Taskbars tab shows upright 16:9 cards (carousel straight mode).
pub fn bar_cards(ids: &[String], wall: Option<&Path>, walls: &[Wallpaper]) -> Vec<Option<PathBuf>> {
    let plain = wall.map(|w| wallpaper_source(w, walls).1);
    let t = crate::settings::load().taskbar;
    let names: Vec<String> = ids.iter().map(|id| bar_overlay_name(id, &t)).collect();
    compose(&names, wall, walls, &paths::bar_overlays_dirs(), &paths::bar_cards_dir(), |_| plain.clone())
}

/// The overlay that shows a taskbar style as the settings place it: the Side Rail on the right
/// edge has its own (`side-rail-right.png`).
pub fn bar_overlay_name(id: &str, t: &crate::settings::Taskbar) -> String {
    let right = t.position == "right" || (t.position.is_empty() && t.rail_side == "right");
    if id == "side-rail" && right {
        "side-rail-right".into()
    } else {
        id.to_string()
    }
}

/// Cards are also made by themselves, when the wallpaper changes in the middle of a game: never on
/// every core at once.
const CARD_THREADS: usize = 3;

/// Ok = the card (or the fallback); Err = (overlay, card file, id) still to compose.
type Step = Result<Option<PathBuf>, (PathBuf, PathBuf, String)>;

fn plan(ids: &[String], wall: Option<&Path>, walls: &[Wallpaper], overlays: &[PathBuf], dir: &Path, fallback: &dyn Fn(&str) -> Option<PathBuf>) -> Vec<Step> {
    let src = wall.map(|w| wallpaper_source(w, walls));
    ids.iter()
        .map(|id| {
            let Some((key, _)) = src.as_ref() else { return Ok(fallback(id)) };
            // (a page of one's own has no layer while it is empty: like the preset without widgets)
            let layer = |id: &str| overlays.iter().map(|d| d.join(format!("{id}.png"))).find(|p| p.exists());
            let Some(ov) = layer(id).or_else(|| crate::page::is_own(id).then(|| layer("clean")).flatten()) else {
                return Ok(fallback(id));
            };
            let h = fnv1a(&format!("{key}|{}:{}", ov.display(), mtime(&ov)));
            let file = dir.join(format!("{id}-{h:016x}.jpg"));
            if file.exists() {
                return Ok(Some(file));
            }
            Err((ov, file, id.clone()))
        })
        .collect()
}

fn compose(
    ids: &[String],
    wall: Option<&Path>,
    walls: &[Wallpaper],
    overlays: &[PathBuf],
    dir: &Path,
    fallback: impl Fn(&str) -> Option<PathBuf> + Sync,
) -> Vec<Option<PathBuf>> {
    let src = wall.map(|w| wallpaper_source(w, walls));
    // decoded at most once, and only when a card is not cached yet
    let base: std::sync::OnceLock<Option<RgbaImage>> = std::sync::OnceLock::new();
    let _ = fs::create_dir_all(dir);
    // cards already made (and the fallbacks) at once; only the missing ones are composed, in
    // parallel (a few at a time), in threads that end with the call (the global pool kept a thread per
    // CPU alive in the resident instance for good)
    let steps = plan(ids, wall, walls, overlays, dir, &fallback);
    let make = |(ov, file, id): &(PathBuf, PathBuf, String)| -> Option<PathBuf> {
        let (_, src_path) = src.as_ref()?;
        let Some(img) = base.get_or_init(|| cover(src_path)).as_ref() else { return fallback(id) };
        let over = image::open(ov).ok()?.to_rgba8();
        let over = if over.dimensions() == (THUMB_W, THUMB_H) {
            over
        } else {
            image::imageops::resize(&over, THUMB_W, THUMB_H, FilterType::Triangle)
        };
        let mut card = img.clone();
        blend(&mut card, &over);
        let rgb = image::DynamicImage::ImageRgba8(card).to_rgb8();
        let tmp = file.with_extension("tmp");
        crate::library::save_jpeg(&tmp, &rgb, 88)?;
        fs::rename(&tmp, file).ok()?;
        Some(file.clone())
    };
    let todo: Vec<&(PathBuf, PathBuf, String)> = steps.iter().filter_map(|s| s.as_ref().err()).collect();
    let made: Vec<Option<PathBuf>> = match todo.len() {
        0 => Vec::new(),
        1 => vec![make(todo[0])],
        n => match rayon::ThreadPoolBuilder::new().num_threads(n.min(CARD_THREADS)).build() {
            Ok(pool) => pool.install(|| todo.par_iter().map(|t| make(t)).collect()),
            Err(_) => todo.iter().map(|t| make(t)).collect(),
        },
    };
    let mut made = made.into_iter();
    let out: Vec<Option<PathBuf>> = steps.into_iter().map(|s| s.unwrap_or_else(|_| made.next().flatten())).collect();
    // keep the cards just used, and with several screens those of their wallpapers too (the newest)
    let keep: std::collections::HashSet<PathBuf> = out.iter().flatten().cloned().collect();
    let spare = (crate::screens::list().len().clamp(1, 6) - 1) * ids.len();
    if let Ok(rd) = fs::read_dir(dir) {
        let mut old: Vec<(std::time::SystemTime, PathBuf)> = rd
            .flatten()
            .filter(|e| !keep.contains(&e.path()))
            .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), e.path()))
            .collect();
        old.sort();
        old.truncate(old.len().saturating_sub(spare));
        for (_, p) in old {
            let _ = fs::remove_file(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "a measurement"]
    fn weigh() {
        let ms = |w| { let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 }; unsafe { libc::clock_gettime(w, &mut t) }; t.tv_sec as f64 * 1000.0 + t.tv_nsec as f64 / 1e6 };
        let (c, t) = (ms(libc::CLOCK_PROCESS_CPUTIME_ID), ms(libc::CLOCK_MONOTONIC));
        warm(&PathBuf::from(std::env::var("W").unwrap()));
        eprintln!("cards: {:.0} ms of processor time in {:.0} ms", ms(libc::CLOCK_PROCESS_CPUTIME_ID) - c, ms(libc::CLOCK_MONOTONIC) - t);
    }

    #[test]
    fn side_rail_card_follows_the_setting() {
        let mut t = crate::settings::Taskbar::default();
        assert_eq!(bar_overlay_name("side-rail", &t), "side-rail");
        t.rail_side = "right".into();
        assert_eq!(bar_overlay_name("side-rail", &t), "side-rail-right");
        assert_eq!(bar_overlay_name("islands", &t), "islands");
        t.position = "left".into();
        assert_eq!(bar_overlay_name("side-rail", &t), "side-rail");
    }
}
