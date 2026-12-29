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
/// 6: colour tags by perceived area (`analyze`); older indexes are rebuilt (their thumbnails are
/// kept, only the colours are recomputed).
const INDEX_VERSION: u32 = 6;

pub fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Decode a picture by its content, not its name: a PNG saved as .jpg (common with downloaded
/// wallpapers) used to fail, was never indexed and was tried again at every open of the picker.
pub fn open_image(path: &Path) -> Option<image::DynamicImage> {
    image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()
}

/// Written in one piece: the encoder hands over a byte at a time, and straight into a file each of
/// them is a question to the kernel (a card took 300 ms instead of 13).
pub fn save_jpeg(to: &Path, img: &image::RgbImage, quality: u8) -> Option<()> {
    let mut b = Vec::with_capacity(256 << 10);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, quality).encode_image(img).ok()?;
    fs::write(to, b).ok()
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
// "The colour of a wallpaper" as a person would name it, computed in OKLab/OKLCh (perceptual: equal
// steps look equal, hue does not drift with lightness) on a 96x54 copy of the thumbnail:
// - every pixel weighs by the AREA it covers, not by how vivid it is: a small saturated sun, logo or
//   anime accent must not outvote a large sky (chroma only softens the weight a little);
// - a pixel counts as coloured in proportion to its chroma above grey (0.03 → 0.08); near-black and
//   near-white pixels never do (their hue is noise);
// - hue sectors follow how colours are named, not plain hue angles: dark wine/rose is red but light
//   rose is pink, muted red-browns (terracotta, rust) and beige/sand are orange, dark yellow is olive
//   (green) or brown (orange), magenta is pink;
// - the largest coloured area is the colour; a second one when it is nearly as large (and at least
//   8% of the picture); mostly coloured-but-muted pictures also get "mono";
// - pictures with little coloured area are "mono", plus an accent covering at least 6% of the
//   picture, or plus the colour of a coherent tint (a foggy green forest, brown rocks in shade);
//   a strong, coherent warm/green tint makes the tint the colour. Cool tints (blue-violet) never
//   count as a tint: dark theme backgrounds (Nord, Catppuccin, Tokyo Night) and cool photo shadows
//   stay grey.
// Tuned by eye on a 639-image collection against hand labels, with per-colour contact sheets.

/// Start of each bucket's hue range in OKLCh degrees, in `COLORS` order; pink wraps past 360 to
/// red's start. Reference hues: wine/rose 7, crimson 20, red 29, coral 40, brown 55, orange 70,
/// gold 95, yellow 110, green 142, teal/cyan 195, blue 264, violet 301, magenta 328, hot pink 352.
const HUE_EDGES: [f32; 7] = [15.0, 38.0, 90.0, 118.0, 190.0, 285.0, 318.0];
const RED: usize = 0;
const ORANGE: usize = 1;
const YELLOW: usize = 2;
const GREEN: usize = 3;
const PINK: usize = 6;
/// Share of coloured area under which a picture is "mono", and under which it is also "mono".
const MONO_FRAC: f32 = 0.18;
const MUTED_FRAC: f32 = 0.35;
/// Accent on a mono picture, and second colour: minimum share of the picture.
const ACCENT_FRAC: f32 = 0.06;
const SECOND_FRAC: f32 = 0.08;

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

/// Colour bucket (index into `COLORS`, never mono) of a colour with lightness `l`, chroma `c`
/// and hue `h` (degrees).
fn bucket(h: f32, l: f32, c: f32) -> usize {
    let mut i = (0..7).rev().find(|i| h >= HUE_EDGES[*i]).unwrap_or(PINK);
    if (h < HUE_EDGES[0] || h >= 345.0) && l < 0.6 {
        i = RED; // wine, dark rose
    }
    if i == RED && h >= 28.0 && c < 0.10 {
        i = ORANGE; // terracotta, rust, sand in shade
    }
    if i == YELLOW && l < 0.45 {
        i = if h >= 100.0 { GREEN } else { ORANGE }; // olive, brown
    }
    if i == YELLOW && c < 0.06 && h < 100.0 {
        i = ORANGE; // beige, sand, cream
    }
    if i == RED && h < 30.0 && l > 0.72 && c < 0.10 {
        i = PINK; // blush, light salmon
    }
    i
}

/// Weight of a pixel by its lightness: 0 for near-black (< 0.06) and near-white (> 0.985).
fn light_gate(l: f32) -> f32 {
    ((l - 0.06) / 0.10).clamp(0.0, 1.0) * ((0.985 - l) / 0.055).clamp(0.0, 1.0)
}

/// Colour tags (primary first) and the share of the picture per bucket (`COLORS` order; mono =
/// the uncoloured rest).
fn analyze(img: &image::RgbImage) -> (Vec<String>, [f32; 8]) {
    let small = image::imageops::resize(img, 96, 54, FilterType::Triangle);
    let n = (small.width() * small.height()).max(1) as f32;
    // per bucket: perceptual weight (area, softened by chroma) and plain coloured area
    let (mut weight, mut area) = ([0f32; 7], [0f32; 7]);
    // gated mean (a, b) and mean chroma, for the tint of muted pictures
    let (mut ma, mut mb, mut mc) = (0f32, 0f32, 0f32);
    let mut ls = Vec::with_capacity(n as usize);
    for p in small.pixels() {
        let [l, a, b] = oklab(&p.0);
        ls.push(l);
        let gate = light_gate(l);
        if gate <= 0.0 {
            continue;
        }
        let c = a.hypot(b);
        ma += gate * a;
        mb += gate * b;
        mc += gate * c;
        let w = gate * ((c - 0.03) / 0.05).clamp(0.0, 1.0);
        if w <= 0.0 {
            continue;
        }
        let i = bucket(b.atan2(a).to_degrees().rem_euclid(360.0), l, c);
        weight[i] += w * (c / 0.12).min(1.0).sqrt();
        area[i] += w;
    }
    area.iter_mut().for_each(|v| *v /= n);
    let coloured: f32 = area.iter().sum();
    let mut shares = [0f32; 8];
    shares[..7].copy_from_slice(&area);
    shares[7] = (1.0 - coloured).max(0.0);

    let name = |i: usize| COLORS[i].0.to_string();
    let mut order: Vec<usize> = (0..7).collect();
    order.sort_by(|a, b| weight[*b].total_cmp(&weight[*a]));
    let (i, j) = (order[0], order[1]);
    if coloured >= MONO_FRAC {
        let mut out = vec![name(i)];
        if weight[j] >= 0.45 * weight[i] && area[j] >= SECOND_FRAC {
            out.push(name(j));
        }
        if coloured < MUTED_FRAC {
            out.push("mono".into()); // muted pictures also belong to the grey filter
        }
        return (out, shares);
    }
    // little coloured area: look at the overall tint
    let (ma, mb, mc) = (ma / n, mb / n, mc / n);
    let tint = ma.hypot(mb);
    let hue = mb.atan2(ma).to_degrees().rem_euclid(360.0);
    let mid = ls.len() / 2;
    let median_l = *ls.select_nth_unstable_by(mid, f32::total_cmp).1;
    let cool = (220.0..315.0).contains(&hue);
    let strong = 0.02 + if median_l > 0.8 { 0.012 } else { 0.0 }; // cream and paper need more
    if tint >= strong && tint >= 0.7 * mc && !cool {
        return (vec![name(bucket(hue, median_l, tint)), "mono".into()], shares);
    }
    let mut out = vec!["mono".to_string()];
    if area[i] >= ACCENT_FRAC {
        out.push(name(i));
    } else if tint >= 0.011 && tint >= 0.5 * mc && (20.0..200.0).contains(&hue) {
        out.push(name(bucket(hue, median_l, tint)));
    }
    (out, shares)
}

fn classify(img: &image::RgbImage) -> Vec<String> {
    analyze(img).0
}

fn process(path: &Path, category: &str, mt: u64, old: Option<&Wallpaper>) -> Option<Wallpaper> {
    let key = path.to_string_lossy().to_string();
    let thumb = paths::thumbs_dir().join(format!("{:016x}.jpg", fnv1a(&format!("{key}:{mt}"))));
    // the thumbnail is named after the file and its mtime: when it is already there (an index of
    // an older version), only the colours are recomputed, from it (no decode of the original)
    let (rgb, width, height) = match old.filter(|_| thumb.exists()).and_then(|o| Some((image::open(&thumb).ok()?, o))) {
        Some((t, o)) => (t.to_rgb8(), o.width, o.height),
        None => {
            let img = open_image(path)?;
            let (width, height) = (img.width(), img.height());
            let rgb = img.resize_to_fill(THUMB_W, THUMB_H, FilterType::Triangle).to_rgb8();
            let _ = fs::create_dir_all(paths::thumbs_dir());
            save_jpeg(&thumb, &rgb, 86)?;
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
    crate::settings::kept(&paths::favorites_file())
}

pub fn set_favorites(f: &[String]) {
    let b = serde_json::to_vec_pretty(f).map_err(|e| e.to_string());
    crate::settings::say_not_saved(b.and_then(|b| andalus_core::keep::write(&paths::favorites_file(), &b)));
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
        assert_eq!(flat([240, 210, 0]), ["yellow"]);
        assert_eq!(flat([40, 160, 60]), ["green"]);
        assert_eq!(flat([30, 100, 230]), ["blue"]);
        assert_eq!(flat([138, 43, 226]), ["purple"]);
        assert_eq!(flat([255, 105, 180]), ["pink"]);
        assert_eq!(flat([128, 128, 128]), ["mono"]);
        // dark theme backgrounds (Catppuccin, Nord, Tokyo Night) are grey, not blue or purple
        assert_eq!(flat([0x1e, 0x1e, 0x2e]), ["mono"]);
        assert_eq!(flat([0x2e, 0x34, 0x40]), ["mono"]);
        assert_eq!(flat([0x1a, 0x1b, 0x26]), ["mono"]);
        // how colours are named: brown and terracotta are orange, light rose is pink, dark wine is
        // red, dark olive is green, magenta is pink
        assert_eq!(flat([140, 80, 30]), ["orange"]);
        assert_eq!(flat([190, 100, 70]), ["orange"]);
        assert_eq!(flat([245, 180, 200]), ["pink"]);
        assert_eq!(flat([110, 20, 50]), ["red"]);
        assert_eq!(flat([85, 90, 20]), ["green"]);
        assert_eq!(flat([230, 90, 230]), ["pink"]);
        // teal water is blue, turquoise-green is green
        assert_eq!(flat([0, 110, 140]), ["blue"]);
        assert_eq!(flat([40, 170, 120]), ["green"]);
    }

    fn disc(r: i32, fg: [u8; 3], bg: [u8; 3]) -> image::RgbImage {
        img(|x, y| if (x as i32 - 96).pow(2) + (y as i32 - 54).pow(2) < r * r { fg } else { bg })
    }

    #[test]
    fn area_beats_vividness() {
        // a large dark-blue sky with a small, vivid orange sun is blue
        assert_eq!(classify(&disc(14, [255, 140, 0], [20, 45, 110])), ["blue"]);
        // a tiny accent on a grey picture does not colour it…
        assert_eq!(classify(&disc(12, [210, 30, 30], [0x1e, 0x1e, 0x2e])), ["mono"]);
        // …a clear one is added to it
        assert_eq!(classify(&disc(26, [210, 30, 30], [0x1e, 0x1e, 0x2e])), ["mono", "red"]);
        // a mostly black picture with a few small neon bits stays mono
        let bits = img(|x, y| if x % 48 < 4 && y % 27 < 4 { [255, 0, 200] } else { [8, 8, 10] });
        assert_eq!(classify(&bits), ["mono"]);
    }

    #[test]
    fn muted_and_tinted() {
        // a foggy green forest: low chroma everywhere, but clearly green
        let fog = img(|x, y| {
            let v = 70 + ((x * 7 + y * 13) % 60) as u8;
            [v - 8, v + 4, v - 6]
        });
        let tags = classify(&fog);
        assert!(tags.contains(&"green".to_string()) && tags.contains(&"mono".to_string()), "{tags:?}");
        // brown rocks in shade: orange (and mono); faintly brown ones: mono + orange
        let rocks = |t: u8| {
            img(move |x, y| {
                let v = 90 + ((x * 5 + y * 11) % 50) as u8;
                [v + t, v, v - t]
            })
        };
        assert_eq!(classify(&rocks(16)), ["orange", "mono"]);
        assert_eq!(classify(&rocks(10)), ["mono", "orange"]);
        // a cool grey photo (slightly blue shadows) stays grey
        let grey = img(|x, y| {
            let v = 60 + ((x * 3 + y * 7) % 120) as u8;
            [v, v + 2, v + 6]
        });
        assert_eq!(classify(&grey), ["mono"]);
        // white paper with a faint cream tone is grey, not yellow
        assert_eq!(classify(&img(|_, _| [246, 244, 236])), ["mono"]);
    }

    #[test]
    fn two_colours() {
        let split = img(|x, _| if x < 96 { [220, 30, 40] } else { [30, 100, 230] });
        let mut tags = classify(&split);
        tags.sort();
        assert_eq!(tags, ["blue", "red"]);
        // a small second colour is not a tag
        let mostly = img(|x, _| if x < 12 { [220, 30, 40] } else { [30, 100, 230] });
        assert_eq!(classify(&mostly), ["blue"]);
    }
}

/// Colour-classifier harness (not a regular test): classifies every image under
/// `ANDALUS_HARNESS_DIR` (read-only), caching 960x540 thumbnails in `ANDALUS_HARNESS_THUMBS`, and
/// writes `path \t thumb \t tags \t top shares` lines to `ANDALUS_HARNESS_OUT`.
/// `cargo test -p andalus-desktop --release harness -- --ignored --nocapture`
#[cfg(test)]
mod harness {
    use super::*;

    #[test]
    #[ignore]
    fn harness() {
        let (Ok(dir), Ok(thumbs), Ok(out)) =
            (std::env::var("ANDALUS_HARNESS_DIR"), std::env::var("ANDALUS_HARNESS_THUMBS"), std::env::var("ANDALUS_HARNESS_OUT"))
        else {
            return;
        };
        let mut files = Vec::new();
        for e in walk(Path::new(&dir)) {
            if is_image(&e) {
                files.push(e);
            }
        }
        files.sort();
        let t0 = std::time::Instant::now();
        let lines: Vec<String> = files
            .par_iter()
            .filter_map(|p| {
                let key = p.to_string_lossy().to_string();
                let th = Path::new(&thumbs).join(format!("{:016x}.jpg", fnv1a(&key)));
                let rgb = match image::open(&th) {
                    Ok(t) => t.to_rgb8(),
                    Err(_) => {
                        let rgb = image::open(p).ok()?.resize_to_fill(THUMB_W, THUMB_H, FilterType::Triangle).to_rgb8();
                        rgb.save(&th).ok()?;
                        rgb
                    }
                };
                let (tags, s) = analyze(&rgb);
                let mut o: Vec<usize> = (0..8).collect();
                o.sort_by(|a, b| s[*b].total_cmp(&s[*a]));
                let top: Vec<String> = o[..3].iter().map(|i| format!("{} {:.0}%", COLORS[*i].0, s[*i] * 100.0)).collect();
                Some(format!("{key}\t{}\t{}\t{}", th.display(), tags.join("+"), top.join(", ")))
            })
            .collect();
        eprintln!("classified {} images in {:?}", lines.len(), t0.elapsed());
        fs::write(out, lines.join("\n") + "\n").unwrap();
    }

    fn walk(d: &Path) -> Vec<PathBuf> {
        let mut v = Vec::new();
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                v.extend(walk(&p));
            } else {
                v.push(p);
            }
        }
        v
    }
}
