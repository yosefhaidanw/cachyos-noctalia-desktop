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

/// Colour buckets used by the filter row (hue ranges: `HUE_EDGES`).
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
/// 5: colour tags computed in OKLCh (`classify`); older indexes are rebuilt.
const INDEX_VERSION: u32 = 5;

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

fn read_index() -> Option<Index> {
    fs::read(paths::index_file()).ok().and_then(|b| serde_json::from_slice::<Index>(&b).ok())
}

fn load_index() -> Index {
    read_index().filter(|i| i.version == INDEX_VERSION).unwrap_or_default()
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

// ───────────────────────────── colour tags
//
// Computed in OKLab/OKLCh (perceptual: equal steps look equal, hue does not drift with lightness),
// on a 96x54 copy of the thumbnail:
// - a pixel "has a colour" when its chroma is clearly above grey (`chroma_floor`); near-black and
//   near-white pixels never do (their hue is noise: cool shadows used to make most photos "blue");
// - each coloured pixel votes for its hue bucket with weight (excess chroma)^1.7, so vivid areas
//   count more than large, barely tinted ones;
// - the strongest bucket is the colour; a second one only when it is at least half as strong and a
//   quarter of all colour; pictures that are mostly grey are "mono" (plus "mono" for muted ones);
// - a neutral picture with a small, vivid accent (a red sun, a neon logo) is "mono" + that accent.
// Checked by eye on a 640-image collection with per-colour contact sheets.

/// Start of each bucket's hue range in OKLCh degrees, in `COLORS` order; pink wraps past 360 to
/// red's start. Reference hues: red 29, orange 71, gold 95, yellow 110, lime 142, cyan 195,
/// blue 264, blue-violet 301, magenta 328, hot pink 352.
const HUE_EDGES: [f32; 7] = [12.0, 45.0, 85.0, 118.0, 185.0, 285.0, 338.0];
/// Share of coloured pixels under which a picture is "mono", and under which it is also "mono".
const MONO_FRAC: f32 = 0.10;
const MUTED_FRAC: f32 = 0.25;
/// Accents on a neutral picture: minimum chroma and area.
const ACCENT_C: f32 = 0.075;
const ACCENT_FRAC: f32 = 0.01;

fn hue_bucket(h: f32) -> usize {
    (0..7).rev().find(|i| h >= HUE_EDGES[*i]).unwrap_or(6)
}

/// sRGB (0..255) → OKLab (L 0..1, a, b).
fn oklab(p: &[u8]) -> [f32; 3] {
    let lin = |v: u8| {
        let c = v as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (lin(p[0]), lin(p[1]), lin(p[2]));
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_99 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// Chroma a pixel of lightness `l` needs to count as coloured (dark navy/purple-grey theme
/// backgrounds such as Nord, Catppuccin or Tokyo Night stay grey).
fn chroma_floor(l: f32) -> f32 {
    0.034 + 0.012 * l
}

/// Weight of a pixel by its lightness: 0 for near-black (< 0.10) and near-white (> 0.96).
fn light_gate(l: f32) -> f32 {
    ((l - 0.10) / 0.06).clamp(0.0, 1.0) * ((0.96 - l) / 0.03).clamp(0.0, 1.0)
}

fn top2(h: &[f32; 7]) -> (usize, usize) {
    let mut o: Vec<usize> = (0..7).collect();
    o.sort_by(|a, b| h[*b].total_cmp(&h[*a]));
    (o[0], o[1])
}

fn classify(img: &image::RgbImage) -> Vec<String> {
    let small = image::imageops::resize(img, 96, 54, FilterType::Triangle);
    let name = |i: usize| COLORS[i].0.to_string();
    let n = (small.width() * small.height()).max(1) as f32;
    let (mut hist, mut acc) = ([0f32; 7], [0f32; 7]);
    let (mut vivid, mut acc_n) = (0f32, 0f32);
    for p in small.pixels() {
        let [l, a, b] = oklab(&p.0);
        let gate = light_gate(l);
        if gate <= 0.0 {
            continue;
        }
        let c = a.hypot(b);
        let bucket = hue_bucket(b.atan2(a).to_degrees().rem_euclid(360.0));
        let floor = chroma_floor(l);
        if c >= floor {
            vivid += gate;
            hist[bucket] += gate * (c - floor * 0.5).powf(1.7);
        }
        if c >= ACCENT_C {
            acc_n += gate;
            acc[bucket] += gate * c;
        }
    }
    let total: f32 = hist.iter().sum();
    if vivid / n < MONO_FRAC || total <= 1e-6 {
        let mut out = vec!["mono".to_string()];
        let t: f32 = acc.iter().sum();
        if acc_n / n >= ACCENT_FRAC && t > 0.0 {
            let (i, j) = top2(&acc);
            if acc[i] >= 0.55 * t {
                out.push(name(i));
            } else if acc[j] >= 0.28 * t && acc[i] + acc[j] >= 0.65 * t {
                out.extend([name(i), name(j)]);
            }
        }
        return out;
    }
    let (i, j) = top2(&hist);
    let mut out = vec![name(i)];
    if hist[j] >= 0.5 * hist[i] && hist[j] >= 0.25 * total {
        out.push(name(j));
    }
    if vivid / n < MUTED_FRAC {
        out.push("mono".into()); // muted pictures also belong to the grey filter
    }
    out
}

fn process(path: &Path, category: &str, mt: u64, old: Option<&Wallpaper>) -> Option<Wallpaper> {
    let key = path.to_string_lossy().to_string();
    let thumb = paths::thumbs_dir().join(format!("{:016x}.jpg", fnv1a(&format!("{key}:{mt}"))));
    // the thumbnail is named after the file and its mtime: when it is already there (an index of
    // an older version), only the colours are recomputed, from it (no decode of the original)
    let (rgb, width, height) = match old.filter(|_| thumb.exists()).and_then(|o| Some((image::open(&thumb).ok()?, o))) {
        Some((t, o)) => (t.to_rgb8(), o.width, o.height),
        None => {
            let img = image::open(path).ok()?;
            let (width, height) = (img.width(), img.height());
            let rgb = img.resize_to_fill(THUMB_W, THUMB_H, FilterType::Triangle).to_rgb8();
            let _ = fs::create_dir_all(paths::thumbs_dir());
            let mut f = fs::File::create(&thumb).ok()?;
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 86).encode_image(&rgb).ok()?;
            (rgb, width, height)
        }
    };
    let colors = classify(&rgb);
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
    // entries of an older index version keep their thumbnails (see `process`)
    let stale = read_index().filter(|i| i.version != INDEX_VERSION).map(|i| i.items).unwrap_or_default();
    let work = || -> Vec<Wallpaper> {
        todo.par_iter()
            .filter_map(|(p, cat, mt)| {
                let old = stale.get(&*p.to_string_lossy()).filter(|w| w.mtime == *mt);
                let w = process(p, cat, *mt, old)?;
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

#[cfg(test)]
mod tests {
    use super::classify;

    fn img(f: impl Fn(u32, u32) -> [u8; 3]) -> image::RgbImage {
        image::RgbImage::from_fn(192, 108, |x, y| image::Rgb(f(x, y)))
    }

    #[test]
    fn colour_tags() {
        let flat = |c: [u8; 3]| classify(&img(|_, _| c));
        assert_eq!(flat([220, 30, 40]), ["red"]);
        assert_eq!(flat([255, 150, 0]), ["orange"]);
        assert_eq!(flat([40, 160, 60]), ["green"]);
        assert_eq!(flat([30, 100, 230]), ["blue"]);
        assert_eq!(flat([138, 43, 226]), ["purple"]);
        assert_eq!(flat([255, 105, 180]), ["pink"]);
        assert_eq!(flat([128, 128, 128]), ["mono"]);
        // dark theme backgrounds (Catppuccin, Nord) are grey, not blue or purple
        assert_eq!(flat([0x1e, 0x1e, 0x2e]), ["mono"]);
        assert_eq!(flat([0x2e, 0x34, 0x40]), ["mono"]);
        // a red sun on a dark background: grey + the accent
        let sun = img(|x, y| if (x as i32 - 96).pow(2) + (y as i32 - 54).pow(2) < 15 * 15 { [210, 30, 30] } else { [0x1e, 0x1e, 0x2e] });
        assert_eq!(classify(&sun), ["mono", "red"]);
        // half red, half blue: both
        let split = img(|x, _| if x < 96 { [220, 30, 40] } else { [30, 100, 230] });
        let mut tags = classify(&split);
        tags.sort();
        assert_eq!(tags, ["blue", "red"]);
    }
}
