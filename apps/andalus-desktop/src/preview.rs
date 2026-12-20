//! Layout cards that show the layout over the *current* wallpaper: the layout's transparent widget
//! layer (overlays/<id>.png, made by scripts/capture-layout-previews.py) is composited over the
//! wallpaper's 960x540 thumbnail. Results are cached per (wallpaper, overlay) pair; a card costs
//! ~10 ms to build and ~60 KB on disk, and old cards are removed when the wallpaper changes.
use crate::library::{fnv1a, Wallpaper, THUMB_H, THUMB_W};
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
    let img = image::open(path).ok()?;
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

/// One card per layout id: composited when an overlay exists, else the static preview (or none).
pub fn cards(ids: &[String], wall: Option<&Path>, walls: &[Wallpaper]) -> Vec<Option<PathBuf>> {
    compose(ids, wall, walls, &paths::overlays_dirs(), &paths::composed_dir(), false, layouts::preview)
}

/// One card per taskbar preset: its bar layer over the current wallpaper (or the bare wallpaper).
pub fn bar_cards(ids: &[String], wall: Option<&Path>, walls: &[Wallpaper]) -> Vec<Option<PathBuf>> {
    let plain = wall.map(|w| wallpaper_source(w, walls).1);
    compose(ids, wall, walls, &paths::bar_overlays_dirs(), &paths::bar_cards_dir(), true, |_| plain.clone())
}

/// The carousel fills a card's bounding box (focused: 1040x540 for a 960 px slanted card) and its
/// slant cuts two corners, so screen edges get lost. Taskbars live on the edges: show the whole
/// screen as a framed display inside the card, over a dimmed, blurred copy of itself.
fn framed(screen: &RgbaImage) -> RgbaImage {
    const CW: u32 = 1040;
    const CH: u32 = 540;
    const SW: u32 = 864;
    const SH: u32 = 486;
    let mut bg = image::imageops::resize(screen, CW / 4, CH / 4, FilterType::Triangle);
    bg = image::imageops::blur(&bg, 5.0);
    let mut bg = image::imageops::resize(&bg, CW, CH, FilterType::Triangle);
    for p in bg.pixels_mut() {
        for c in 0..3 {
            p[c] = (p[c] as f32 * 0.45) as u8;
        }
    }
    let (x0, y0) = ((CW - SW) / 2, (CH - SH) / 2);
    // hairline frame + the screen
    for y in y0 - 2..y0 + SH + 2 {
        for x in x0 - 2..x0 + SW + 2 {
            let p = bg.get_pixel_mut(x, y);
            for c in 0..3 {
                p[c] = (p[c] as u32 * 6 / 10 + 255 * 4 / 10) as u8;
            }
        }
    }
    let small = image::imageops::resize(screen, SW, SH, FilterType::Lanczos3);
    image::imageops::replace(&mut bg, &small, x0 as i64, y0 as i64);
    bg
}

fn compose(
    ids: &[String],
    wall: Option<&Path>,
    walls: &[Wallpaper],
    overlays: &[PathBuf],
    dir: &Path,
    frame: bool,
    fallback: impl Fn(&str) -> Option<PathBuf> + Sync,
) -> Vec<Option<PathBuf>> {
    let src = wall.map(|w| wallpaper_source(w, walls));
    // decoded at most once, and only when a card is not cached yet
    let base: std::sync::OnceLock<Option<RgbaImage>> = std::sync::OnceLock::new();
    let _ = fs::create_dir_all(dir);
    let out: Vec<Option<PathBuf>> = ids
        .par_iter()
        .map(|id| {
            let Some((key, src_path)) = src.as_ref() else { return fallback(id) };
            let Some(ov) = overlays.iter().map(|d| d.join(format!("{id}.png"))).find(|p| p.exists()) else {
                return fallback(id);
            };
            let h = fnv1a(&format!("{key}|{}:{}{}", ov.display(), mtime(&ov), if frame { "|framed1" } else { "" }));
            let file = dir.join(format!("{id}-{h:016x}.jpg"));
            if file.exists() {
                return Some(file);
            }
            let Some(img) = base.get_or_init(|| cover(src_path)).as_ref() else { return fallback(id) };
            let over = image::open(&ov).ok()?.to_rgba8();
            let over = if over.dimensions() == (THUMB_W, THUMB_H) {
                over
            } else {
                image::imageops::resize(&over, THUMB_W, THUMB_H, FilterType::Triangle)
            };
            let mut card = img.clone();
            blend(&mut card, &over);
            if frame {
                card = framed(&card);
            }
            let rgb = image::DynamicImage::ImageRgba8(card).to_rgb8();
            let tmp = file.with_extension("tmp");
            let mut f = fs::File::create(&tmp).ok()?;
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 88).encode_image(&rgb).ok()?;
            fs::rename(&tmp, &file).ok()?;
            Some(file)
        })
        .collect();
    // keep only the cards just used
    let keep: std::collections::HashSet<PathBuf> = out.iter().flatten().cloned().collect();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if !keep.contains(&e.path()) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    out
}
