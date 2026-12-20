//! Wallpaper library: scan ~/Pictures/Wallpapers/<Category>/*, make 960x540 thumbnails and a
//! dominant-colour tag per image, cached in ~/.cache/andalus-desktop (index.json + thumbs/).
use crate::paths;
use image::imageops::FilterType;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::UNIX_EPOCH;

pub const THUMB_W: u32 = 960;
pub const THUMB_H: u32 = 540;
const EXTS: &[&str] = &["jpg", "jpeg", "png", "webp"];

/// Colour buckets used by the filter row (same hue ranges as ilyamiro's picker).
pub const COLORS: &[(&str, &str)] = &[
    ("red", "#FF4500"),
    ("orange", "#FFA500"),
    ("yellow", "#FFD700"),
    ("green", "#32CD32"),
    ("blue", "#1E90FF"),
    ("purple", "#8A2BE2"),
    ("pink", "#FF69B4"),
    ("mono", "#A9A9A9"),
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wallpaper {
    pub path: PathBuf,
    pub name: String,
    pub category: String,
    pub thumb: PathBuf,
    /// primary colour bucket, and a secondary one when it covers a large share
    pub colors: Vec<String>,
    pub mtime: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    items: HashMap<String, Wallpaper>,
}
const INDEX_VERSION: u32 = 4;

pub fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn mtime(p: &Path) -> u64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_image(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// (path, category) for every image: files in root are category "", one level of folders.
pub fn scan() -> Vec<(PathBuf, String)> {
    let root = paths::wallpapers_root();
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(&root) else { return out };
    let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            let cat = p.file_name().unwrap().to_string_lossy().to_string();
            if cat.starts_with('.') {
                continue;
            }
            let mut files: Vec<_> = fs::read_dir(&p)
                .map(|r| r.flatten().map(|e| e.path()).filter(|f| f.is_file() && is_image(f)).collect())
                .unwrap_or_default();
            files.sort();
            out.extend(files.into_iter().map(|f| (f, cat.clone())));
        } else if is_image(&p) {
            out.push((p, String::new()));
        }
    }
    out
}

fn load_index() -> Index {
    fs::read(paths::index_file())
        .ok()
        .and_then(|b| serde_json::from_slice::<Index>(&b).ok())
        .filter(|i| i.version == INDEX_VERSION)
        .unwrap_or_default()
}

fn save_index(items: &[Wallpaper]) {
    let idx = Index {
        version: INDEX_VERSION,
        items: items.iter().map(|w| (w.path.to_string_lossy().to_string(), w.clone())).collect(),
    };
    let _ = fs::create_dir_all(paths::cache_dir());
    let tmp = paths::index_file().with_extension("json.tmp");
    if fs::write(&tmp, serde_json::to_vec(&idx).unwrap_or_default()).is_ok() {
        let _ = fs::rename(tmp, paths::index_file());
    }
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

fn bucket(h: f32) -> usize {
    match h {
        h if !(15.0..345.0).contains(&h) => 0, // red
        h if h < 45.0 => 1,                    // orange
        h if h < 75.0 => 2,                    // yellow
        h if h < 185.0 => 3,                   // green (teal included)
        h if h < 260.0 => 4,                   // blue
        h if h < 315.0 => 5,                   // purple
        _ => 6,                                // pink
    }
}

/// Saturation-weighted hue histogram over a 64x36 version of the thumbnail.
fn classify(img: &image::RgbImage) -> Vec<String> {
    let small = image::imageops::resize(img, 64, 36, FilterType::Triangle);
    let mut hist = [0f32; 7];
    let (mut wsum, mut vivid, mut n) = (0f32, 0f32, 0f32);
    for p in small.pixels() {
        let (h, s, v) = rgb_to_hsv(p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        n += 1.0;
        if s < 0.15 || v < 0.10 {
            continue; // greys and near-black pixels say nothing about hue
        }
        vivid += 1.0;
        let w = s * s * v.sqrt(); // saturated pixels dominate, dark ones still count
        hist[bucket(h)] += w;
        wsum += w;
    }
    // grey only when (almost) nothing in the picture carries a colour
    if wsum < 1e-3 || vivid / n < 0.08 {
        return vec!["mono".into()];
    }
    let mut order: Vec<usize> = (0..7).collect();
    order.sort_by(|a, b| hist[*b].partial_cmp(&hist[*a]).unwrap());
    // up to three colours, each at least 30% of the strongest: a pink-and-blue sky is both
    let mut out: Vec<String> = order
        .iter()
        .take(3)
        .filter(|i| hist[**i] >= 0.30 * hist[order[0]])
        .map(|i| COLORS[*i].0.to_string())
        .collect();
    if vivid / n < 0.20 {
        out.push("mono".into()); // muted pictures also belong to the grey filter
    }
    out
}

fn process(path: &Path, category: &str, mt: u64) -> Option<Wallpaper> {
    let key = path.to_string_lossy().to_string();
    let thumb = paths::thumbs_dir().join(format!("{:016x}.jpg", fnv1a(&format!("{key}:{mt}"))));
    let img = image::open(path).ok()?;
    let (width, height) = (img.width(), img.height());
    let rgb = img.resize_to_fill(THUMB_W, THUMB_H, FilterType::Triangle).to_rgb8();
    let colors = classify(&rgb);
    let _ = fs::create_dir_all(paths::thumbs_dir());
    let mut f = fs::File::create(&thumb).ok()?;
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 86).encode_image(&rgb).ok()?;
    Some(Wallpaper {
        name: path.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_default(),
        path: path.to_path_buf(),
        category: category.to_string(),
        thumb,
        colors,
        mtime: mt,
        width,
        height,
    })
}

/// Cached entries that are still valid, plus the list of sources that need processing.
pub fn load() -> (Vec<Wallpaper>, Vec<(PathBuf, String, u64)>) {
    let idx = load_index();
    let mut ready = Vec::new();
    let mut todo = Vec::new();
    for (p, cat) in scan() {
        let mt = mtime(&p);
        match idx.items.get(&*p.to_string_lossy()) {
            Some(w) if w.mtime == mt && w.thumb.exists() => {
                let mut w = w.clone();
                w.category = cat;
                ready.push(w)
            }
            _ => todo.push((p, cat, mt)),
        }
    }
    (ready, todo)
}

/// Process `todo` in parallel; every finished item is sent over `tx`; index saved at the end.
pub fn build(mut all: Vec<Wallpaper>, todo: Vec<(PathBuf, String, u64)>, tx: Option<Sender<Wallpaper>>) -> Vec<Wallpaper> {
    let work = || -> Vec<Wallpaper> {
        todo.par_iter()
            .filter_map(|(p, cat, mt)| {
                let w = process(p, cat, *mt)?;
                if let Some(tx) = &tx {
                    let _ = tx.send(w.clone());
                }
                Some(w)
            })
            .collect()
    };
    // at most 4 decoders at once: a large PNG can need hundreds of MB while decoding
    let done = match rayon::ThreadPoolBuilder::new().num_threads(4).build() {
        Ok(pool) => pool.install(work),
        Err(_) => work(),
    };
    all.extend(done);
    all.sort_by(|a, b| (&a.category, &a.path).cmp(&(&b.category, &b.path)));
    save_index(&all);
    // drop thumbnails that no longer belong to any entry
    if let Ok(rd) = fs::read_dir(paths::thumbs_dir()) {
        let keep: std::collections::HashSet<_> = all.iter().map(|w| w.thumb.clone()).collect();
        for e in rd.flatten() {
            if !keep.contains(&e.path()) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    all
}

/// Blocking full refresh (CLI `index`).
pub fn refresh() -> Vec<Wallpaper> {
    let (ready, todo) = load();
    build(ready, todo, None)
}

pub fn favorites() -> Vec<String> {
    fs::read(paths::favorites_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn set_favorites(f: &[String]) {
    let _ = fs::create_dir_all(paths::state_dir());
    let _ = fs::write(paths::favorites_file(), serde_json::to_vec_pretty(f).unwrap_or_default());
}
