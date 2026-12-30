//! A page as one file, to give to someone or to keep (`….andalus.toml`): making it, and reading
//! one that came from somewhere.
//!
//! A file from somewhere is a stranger's data. Of it is taken only what this program knows itself:
//! our widgets with the choices of widgets.rs, and the kinds of Noctalia's widgets in our gallery,
//! with *our* settings for them. There is no word for a command, a path or an address; what is
//! unknown is left out and counted, numbers are held within the page, texts are cut and cleaned,
//! pictures are decoded within limits and made anew. It always becomes a page of its own.
//!
//! A file we make has no path, no screen's name and no plugin's settings. What the person wrote
//! goes along only if they leave it ticked, pictures only if they ask for it.
use crate::layouts::Layout;
use crate::page::{self, Page, Shelf};
use crate::widgets::{self, Input, Item, PREFIX};
use crate::{i18n::t, others};
use gtk::glib;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use toml::{Table, Value};

const FORMAT: &str = "andalus-page";
const VERSION: i64 = 1;
/// The largest file that is read (bytes), the most widgets and pictures.
const LARGEST: u64 = 12 << 20;
const WIDGETS: usize = 60;
const PICTURES: usize = 12;
/// A picture's long side, as it is packed; none larger than `OPENED` is opened.
const SIDE: u32 = 1600;
const OPENED: u32 = 4096;
/// Letters of a text of several lines, and of one line.
const LONG: usize = 4000;
const SHORT: usize = 80;
/// What stands for a packed picture where a path would be.
const PACKED: &str = "picture:";

/// What of the person's own is on a page: to be said before it is given away.
#[derive(Debug, Default, PartialEq)]
pub struct Inside {
    /// what they wrote, and the days they chose
    pub texts: Vec<String>,
    pub pictures: usize,
    /// widgets a file cannot hold
    pub left_out: usize,
}

fn can_travel(i: &Item) -> bool {
    widgets::def(&i.kind).is_some() || others::is_known(&i.kind)
}

pub fn inside(items: &[Item]) -> Inside {
    let mut out = Inside::default();
    for i in items {
        out.left_out += usize::from(!can_travel(i));
        for o in widgets::opts_of(&i.kind).into_iter().flat_map(|d| d.all()) {
            let Some(v) = i.settings.get(o.key).and_then(|v| v.as_str()).filter(|v| !v.trim().is_empty()) else { continue };
            match o.input {
                Input::Text(..) | Input::Date => out.texts.push(v.into()),
                Input::Picture => out.pictures += 1,
                // (a folder and the apps are this computer's: they stay here)
                Input::Pick(_) | Input::City(..) | Input::Font(_) | Input::Color(_) | Input::Card(_) | Input::Scale(..) | Input::Folder | Input::Apps => {}
            }
        }
    }
    out
}

/// The file's text.
pub fn pack(name: &str, items: &[Item], texts: bool, pictures: bool) -> Result<String, String> {
    let (mut all, mut packed) = (vec![], Table::new());
    for i in items.iter().filter(|i| can_travel(i)).take(WIDGETS) {
        let mut w = Table::new();
        w.insert("type".into(), i.kind.clone().into());
        for (k, v) in [("cx", i.cx), ("cy", i.cy), ("w", i.w), ("h", i.h)] {
            w.insert(k.into(), ((v * 10.0).round() / 10.0).into());
        }
        let mut s = Table::new();
        for o in widgets::opts_of(&i.kind).into_iter().flat_map(|d| d.all()) {
            let Some(v) = i.settings.get(o.key).and_then(|v| v.as_str()) else { continue };
            match o.input {
                Input::Text(..) | Input::Date if !texts => {}
                Input::Folder | Input::Apps => {}
                Input::Picture => {
                    if pictures && !v.is_empty() && packed.len() < PICTURES {
                        let made = open(&fs::read(v).map_err(|e| format!("{v}: {e}"))?, 20_000).map_err(|e| format!("{v}: {e}"))?;
                        let n = (packed.len() + 1).to_string();
                        packed.insert(n.clone(), glib::base64_encode(&made.0).to_string().into());
                        s.insert(o.key.into(), format!("{PACKED}{n}").into());
                    }
                }
                _ => {
                    s.insert(o.key.into(), v.into());
                }
            }
        }
        if !s.is_empty() {
            w.insert("settings".into(), s.into());
        }
        all.push(Value::Table(w));
    }
    let mut t = Table::from_iter([("format".to_string(), Value::from(FORMAT)), ("version".into(), VERSION.into()), ("name".into(), page::clean_name(name).into()), ("widget".into(), all.into())]);
    if !packed.is_empty() {
        t.insert("picture".into(), packed.into());
    }
    let out = format!("# A page of widgets for Andalus Studio: Widgets > Your pages > Open a file.\n{}", toml::to_string(&t).map_err(|e| e.to_string())?);
    if out.len() as u64 > LARGEST { Err(t_large().into()) } else { Ok(out) }
}

fn t_large() -> &'static str {
    t("The file would be too large: leave the pictures out", "سيكون الملف كبيرًا جدًا: اتركه بلا صور")
}

/// Into a file of the person's choosing, whole or not at all.
pub fn write(to: &Path, text: &str) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{}: {e}", to.display());
    let name = to.file_name().ok_or("no file name")?.to_string_lossy();
    let tmp = to.with_file_name(format!(".{name}.{}.part", std::process::id()));
    let done = fs::File::create(&tmp).and_then(|mut f| f.write_all(text.as_bytes()).and_then(|_| f.sync_all())).and_then(|_| fs::rename(&tmp, to));
    done.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        err(e)
    })
}

/// A file's name for a page: its own, without what file systems and shells trip over.
pub fn file_name(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { ' ' }).collect();
    let n = n.split_whitespace().collect::<Vec<_>>().join("-");
    format!("{}.andalus.toml", if n.is_empty() { "page" } else { &n })
}

/// A picture made anew, at most `SIDE` long: (its bytes, "jpg" or "png"). What was hidden in the
/// file (place, camera) is gone.
fn open(bytes: &[u8], longest: u32) -> Result<(Vec<u8>, &'static str), String> {
    use image::{codecs::jpeg::JpegEncoder, ImageFormat, ImageReader, Limits};
    let mut r = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    if !matches!(r.format(), Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)) {
        return Err("not a picture".into());
    }
    let mut l = Limits::default();
    (l.max_image_width, l.max_image_height, l.max_alloc) = (Some(longest), Some(longest), Some(512 << 20));
    r.limits(l);
    let i = r.decode().map_err(|e| e.to_string())?;
    let i = if i.width().max(i.height()) > SIDE { i.thumbnail(SIDE, SIDE) } else { i };
    let mut out = vec![];
    if i.color().has_alpha() {
        i.to_rgba8().write_to(&mut Cursor::new(&mut out), ImageFormat::Png).map_err(|e| e.to_string())?;
        return Ok((out, "png"));
    }
    JpegEncoder::new_with_quality(&mut out, 88).encode_image(&i.to_rgb8()).map_err(|e| e.to_string())?;
    Ok((out, "jpg"))
}

/// What a file brings. Nothing is changed until `add`.
#[derive(Debug, Default)]
pub struct Arrived {
    pub name: String,
    pub items: Vec<Item>,
    /// packed pictures by their number in the file, made anew
    pictures: BTreeMap<String, (Vec<u8>, &'static str)>,
    /// widgets this version does not know (or that were too many)
    pub unknown: usize,
    /// picture widgets without their picture
    pub blank: usize,
}

/// Read a file from anywhere. (Pictures are decoded: not on the UI thread.)
pub fn read(p: &Path, presets: &[Layout]) -> Result<Arrived, String> {
    let err = |e: std::io::Error| format!("{}: {e}", p.display());
    if !fs::metadata(p).map_err(err)?.is_file() {
        return Err(t("This is not a file", "هذا ليس ملفًا").into());
    }
    let mut b = vec![];
    fs::File::open(p).map_err(err)?.take(LARGEST + 1).read_to_end(&mut b).map_err(err)?;
    if b.len() as u64 > LARGEST {
        return Err(t("This file is too large to be a page", "هذا الملف أكبر من أن يكون صفحة").into());
    }
    unpack(&String::from_utf8(b).map_err(|_| not_ours())?, presets)
}

fn not_ours() -> String {
    t("This is not a page of Andalus Studio", "هذا ليس ملف صفحة من استوديو الأندلس").into()
}

/// A text without control characters and those that turn the direction, cut to `most` letters.
fn clean_text(s: &str, lines: bool, most: usize) -> String {
    s.chars().filter(|c| (lines && *c == '\n') || !(c.is_control() || page::turns(*c))).take(most).collect()
}

fn unpack(text: &str, presets: &[Layout]) -> Result<Arrived, String> {
    let f: Table = toml::from_str(text).map_err(|_| not_ours())?;
    let word = |t: &Table, k: &str| t.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    if word(&f, "format") != FORMAT {
        return Err(not_ours());
    }
    match f.get("version").and_then(|v| v.as_integer()) {
        Some(VERSION) => {}
        Some(v) if v > VERSION => return Err(t("This page was made by a newer version of Andalus Studio", "أُنشئت هذه الصفحة بإصدار أحدث من استوديو الأندلس").into()),
        _ => return Err(not_ours()),
    }
    let mut out = Arrived { name: page::clean_name(&word(&f, "name")), ..Default::default() };
    let packed = f.get("picture").and_then(|p| p.as_table());
    for w in f.get("widget").and_then(|w| w.as_array()).into_iter().flatten() {
        let (Some(w), true) = (w.as_table(), out.items.len() < WIDGETS) else {
            out.unknown += 1;
            continue;
        };
        let kind = word(w, "type");
        let known = widgets::def(&kind);
        let Some(mut i) = known.map(|d| d.item(String::new(), 0.0, 0.0)).or_else(|| others::fresh(&kind, presets)) else {
            out.unknown += 1;
            continue;
        };
        let free = known.is_none_or(|d| d.free());
        for o in widgets::opts_of(&kind).into_iter().flat_map(|d| d.all()) {
            let Some(v) = w.get("settings").and_then(|s| s.get(o.key)).and_then(|v| v.as_str()) else { continue };
            let v = match o.input {
                Input::Pick(of) => of.iter().find(|x| x.0 == v).map(|x| x.0.to_string()),
                Input::Color(of) => crate::look::is_hex(v).then(|| v.to_string()).or_else(|| of.iter().find(|x| x.0 == v).map(|x| x.0.to_string())),
                Input::Card(_) => crate::look::is_card(v).then(|| v.to_string()),
                Input::Scale(from, to, _) => v.parse::<i32>().ok().filter(|n| (from..=to).contains(n)).map(|n| n.to_string()),
                Input::Folder | Input::Apps => None,
                Input::Font(_) => crate::fonts::is_name(v).then(|| v.to_string()),
                Input::Text(_, _, lines) => Some(clean_text(v, lines, if lines { LONG } else { SHORT })),
                Input::City(_, none) => (none && v.is_empty()).then(String::new).or_else(|| crate::cities::find(v).map(|c| c.0.into())),
                Input::Date => widgets::parse_day(v).map(|_| v.trim().chars().take(10).collect()),
                Input::Picture => {
                    // (only what the file itself has: never a path)
                    let n = v.strip_prefix(PACKED).unwrap_or("").to_string();
                    let made = packed.and_then(|p| p.get(&n)).and_then(|b| b.as_str()).filter(|_| out.pictures.len() < PICTURES || out.pictures.contains_key(&n));
                    made.and_then(|b| {
                        if !out.pictures.contains_key(&n) {
                            out.pictures.insert(n.clone(), open(&decode(b)?, OPENED).ok()?);
                        }
                        Some(format!("{PACKED}{n}"))
                    })
                }
            };
            if let Some(v) = v {
                i.settings.insert(o.key.into(), v.into());
            }
        }
        // (a page has one of those that move with the sound)
        if i.live() && out.items.iter().any(|o| o.kind == i.kind) {
            out.unknown += 1;
            continue;
        }
        let number = |k: &str, usual: f64, from: f64, to: f64| w.get(k).and_then(|v| v.as_float().or(v.as_integer().map(|n| n as f64))).filter(|v| v.is_finite()).unwrap_or(usual).clamp(from, to);
        let min = i.min();
        let (dw, dh) = i.shape().unwrap_or((i.w, i.h));
        (i.w, i.h) = (number("w", dw, min.0, 2560.0), number("h", dh, min.1, 1440.0));
        if !free {
            // its shape is its own: the largest of that shape in the box it was given
            let k = (i.w / dw).min(i.h / dh).max((min.0 / dw).max(min.1 / dh));
            (i.w, i.h) = (dw * k, dh * k);
        }
        (i.cx, i.cy) = (number("cx", 1280.0, 0.0, 2560.0), number("cy", 720.0, 0.0, 1440.0));
        i.id = page::new_id(&out.items, &i.kind);
        out.blank += usize::from(i.kind == format!("{PREFIX}picture") && !i.settings.contains_key("file"));
        out.items.push(i);
    }
    Ok(out)
}

/// base64, checked: `glib::base64_decode` passes over what does not belong.
fn decode(s: &str) -> Option<Vec<u8>> {
    s.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)).then(|| glib::base64_decode(s))
}

impl Arrived {
    pub fn title(&self) -> String {
        if self.name.is_empty() { t("Page", "صفحة").into() } else { self.name.clone() }
    }

    /// "Clock, 2 × Gauge": what it brings, in the order of the page.
    pub fn list(&self) -> String {
        let mut n: Vec<(&str, usize)> = vec![];
        for i in &self.items {
            let name = widgets::def(&i.kind).map_or_else(|| others::name(&i.kind), |d| d.name());
            match n.iter_mut().find(|x| x.0 == name) {
                Some(x) => x.1 += 1,
                None => n.push((name, 1)),
            }
        }
        n.into_iter().map(|(name, k)| if k == 1 { name.to_string() } else { format!("{k} × {name}") }).collect::<Vec<_>>().join(t(", ", "، "))
    }

    /// What will not be as it was where it came from. `plugins`: those Noctalia has (none: it was
    /// not asked, or does not answer). `battery`: this computer has one.
    pub fn missing(&self, plugins: &[String], battery: bool) -> Vec<String> {
        let mut out = vec![];
        if self.unknown > 0 {
            out.push(t("Widgets left out, as this version does not have them or there were too many: {}", "ودجتس متروكة: {} (غير متوفرة في هذا الإصدار أو زائدة عن الحد)").replace("{}", &self.unknown.to_string()));
        }
        if self.blank > 0 {
            out.push(t("Pictures that did not come with it: {}. You can choose your own", "صور لم تأتِ مع الملف: {}. يمكنك اختيار صورك").replace("{}", &self.blank.to_string()));
        }
        if !battery && self.items.iter().any(|i| i.kind == format!("{PREFIX}battery")) {
            out.push(t("This computer has no battery to show", "لا توجد في هذا الجهاز بطارية تُعرض").into());
        }
        for i in self.items.iter().filter(|i| i.kind.contains('/')) {
            let plugin = i.kind.split(':').next().unwrap_or("");
            if !plugins.is_empty() && !plugins.iter().any(|p| p == plugin) {
                let line = t("“{}” needs a plugin of Noctalia's that is not on this computer: it stays empty", "«{}» يحتاج إلى إضافة لـ Noctalia غير موجودة على هذا الجهاز، وسيبقى فارغًا").replace("{}", others::name(&i.kind));
                if !out.contains(&line) {
                    out.push(line);
                }
            }
        }
        out
    }

    /// As a new page; its id. Its pictures go into `pictures`, beside those that are there.
    pub fn add(&self, shelf: &Shelf, pictures: &Path) -> Result<String, String> {
        let mut at: BTreeMap<&str, PathBuf> = BTreeMap::new();
        for (n, (bytes, end)) in &self.pictures {
            let sum = glib::compute_checksum_for_data(glib::ChecksumType::Sha256, bytes).ok_or("sha256")?;
            let p = pictures.join(format!("{}.{end}", &sum[..24]));
            if !p.exists() {
                let err = |e: std::io::Error| format!("{}: {e}", p.display());
                fs::create_dir_all(pictures).map_err(err)?;
                let tmp = p.with_extension("part");
                fs::write(&tmp, bytes).and_then(|_| fs::rename(&tmp, &p)).map_err(err)?;
            }
            at.insert(n, p);
        }
        let mut items = self.items.clone();
        for i in &mut items {
            if let Some(n) = i.settings.get("file").and_then(|v| v.as_str()).and_then(|v| v.strip_prefix(PACKED)).map(String::from) {
                match at.get(n.as_str()) {
                    Some(p) => i.settings.insert("file".into(), p.display().to_string().into()),
                    None => i.settings.remove("file"),
                };
            }
        }
        shelf.create(&Page { name: shelf.free_name(&self.title(), None), all: items, own: BTreeMap::new() })
    }
}

/// `andalus-desktop page list | export <id> <file> [--without-texts] [--with-pictures] |
/// import <file> [--add]`: without --add it only says what the file brings.
pub fn cli(args: &[String]) -> Result<(), String> {
    let shelf = page::shelf();
    let has = |f: &str| args.iter().any(|a| a == f);
    let word: Vec<&str> = args.iter().map(String::as_str).filter(|a| !a.starts_with("--")).collect();
    match word[..] {
        ["list"] | [] => {
            for id in shelf.ids() {
                match shelf.load(&id) {
                    Ok(p) => println!("{id:9}  {} ({})", page::title(&id, &p), p.all.len()),
                    Err(e) => println!("{id:9}  ! {e}"),
                }
            }
            Ok(())
        }
        ["export", id, to] => {
            if !shelf.ids().iter().any(|i| i == id) {
                return Err(format!("there is no page {id} (see: andalus-desktop page list)"));
            }
            if Path::new(to).exists() {
                return Err(format!("{to} exists already"));
            }
            let p = shelf.load(id)?;
            let i = inside(&p.all);
            write(Path::new(to), &pack(&page::title(id, &p), &p.all, !has("--without-texts"), has("--with-pictures"))?)?;
            println!("{to}: {} widgets", p.all.len() - i.left_out);
            if !i.texts.is_empty() && !has("--without-texts") {
                println!("  what you wrote is in it: {} (--without-texts leaves it out)", i.texts.len());
            }
            if i.pictures > 0 {
                println!("  pictures: {} {}", i.pictures, if has("--with-pictures") { "are in it" } else { "are not in it (--with-pictures packs them)" });
            }
            Ok(())
        }
        ["import", from] => {
            let doc = crate::layouts::load()?;
            let a = read(Path::new(from), &doc.layouts)?;
            println!("{}: {}", a.title(), a.list());
            a.missing(&crate::noctalia::plugins(false), crate::battery::present()).iter().for_each(|m| println!("  - {m}"));
            if has("--add") {
                println!("added as {}", a.add(&shelf, &pictures_dir())?);
            } else {
                println!("(nothing was changed; --add makes it a new page)");
            }
            Ok(())
        }
        _ => Err("usage: page list | export <id> <file> [--without-texts] [--with-pictures] | import <file> [--add]".into()),
    }
}

/// Where the pictures of pages that came as a file are kept.
pub fn pictures_dir() -> PathBuf {
    crate::paths::data_dir().join("pictures")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("andalus-share-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn item(kind: &str, set: &[(&str, &str)]) -> Item {
        let mut i = widgets::def(kind).map(|d| d.item(kind.into(), 900.0, 500.0)).unwrap_or(Item { id: kind.into(), kind: kind.into(), cx: 900.0, cy: 500.0, w: 300.0, h: 200.0, settings: Table::new() });
        i.settings = set.iter().map(|(k, v)| (k.to_string(), Value::from(*v))).collect();
        i
    }

    fn picture(d: &Path) -> String {
        let p = d.join("private name.png");
        image::RgbImage::from_pixel(2000, 1000, image::Rgb([200, 30, 30])).save(&p).unwrap();
        p.display().to_string()
    }

    #[test]
    fn every_widget_comes_through_as_it_was() {
        let mut all: Vec<Item> = widgets::DEFS.iter().map(|d| item(&format!("{PREFIX}{}", d.id), &[])).collect();
        for i in &mut all {
            for o in widgets::def(&i.kind).unwrap().all() {
                let v = match o.input {
                    Input::Pick(of) => of.last().unwrap().0,
                    Input::Font(_) => "Press Start 2P",
                    Input::Color(_) | Input::Card(_) => "#7FD0E0",
                    Input::Scale(..) => "10",
                    _ => continue,
                };
                i.settings.insert(o.key.into(), v.into());
            }
            // (what was chosen can have a shape of its own)
            (i.w, i.h) = i.shape().unwrap_or((i.w, i.h));
        }
        let a = unpack(&pack("My \u{202e}page", &all, true, false).unwrap(), &[]).unwrap();
        assert_eq!((a.name.as_str(), a.unknown, a.items.len()), ("My page", 0, all.len()));
        for (x, y) in all.iter().zip(&a.items) {
            assert_eq!((&x.kind, x.cx, x.cy, &x.settings), (&y.kind, y.cx, y.cy, &y.settings));
            assert!((x.w - y.w).abs() < 0.2 && (x.h - y.h).abs() < 0.2, "{}", x.kind);
        }
    }

    #[test]
    fn what_is_the_persons_is_said_and_can_stay() {
        let d = dir("own");
        let file = picture(&d);
        let all = [
            item("andalus:note", &[("text", "door code 1234")]),
            item("andalus:countdown", &[("text", "wedding"), ("date", "2027-05-01")]),
            item("andalus:picture", &[("file", &file)]),
            item("label", &[("text", "/home/someone")]),
        ];
        assert_eq!(inside(&all), Inside { texts: vec!["door code 1234".into(), "wedding".into(), "2027-05-01".into()], pictures: 1, left_out: 1 });
        let bare = pack("x", &all, false, false).unwrap();
        for private in ["1234", "wedding", "2027", "private name", "home", "picture:"] {
            assert!(!bare.contains(private), "{private}: {bare}");
        }
        let a = unpack(&bare, &[]).unwrap();
        assert_eq!((a.items.len(), a.blank, a.missing(&[], true).len()), (3, 1, 1));
        let full = pack("x", &all, true, true).unwrap();
        assert!(full.contains("door code 1234") && !full.contains("private name") && !full.contains(&d.display().to_string()));
        // the picture comes back smaller, as a file of its own, and only when it is added
        let a = unpack(&full, &[]).unwrap();
        let pics = d.join("pictures");
        assert!(a.blank == 0 && !pics.exists());
        let s = Shelf(d.join("config"));
        let id = a.add(&s, &pics).unwrap();
        let p = s.load(&id).unwrap();
        let f = PathBuf::from(p.all[2].get("file"));
        assert!(f.starts_with(&pics));
        assert_eq!(image::image_dimensions(&f).unwrap(), (1600, 800));
        // again: another page, the first stays
        assert_ne!(a.add(&s, &pics).unwrap(), id);
        assert_eq!((s.load(&id).unwrap(), s.ids().len(), fs::read_dir(&pics).unwrap().count()), (p, 3, 1));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_strangers_file_brings_nothing_but_widgets() {
        let head = "format = \"andalus-page\"\nversion = 1\nname = \"x\"\n";
        for bad in ["", "schema = 1", "format = \"andalus-page\"", "format = \"andalus-page\"\nversion = 0", "format = \"andalus-page\"\nversion = 2", "[[", "\u{0}"] {
            assert!(unpack(bad, &[]).is_err(), "{bad}");
        }
        let a = unpack(
            &format!(
                "{head}exec = \"rm\"\nplugins = [\"evil/plugin\"]\n\
                 [[widget]]\ntype = \"andalus:note\"\ncx = nan\ncy = -9e99\nw = inf\nh = 1e300\n[widget.settings]\ntext = \"a\\u0007\\u202eb\\nc\"\ncard = \"url(http://x)\"\ncommand = \"sh\"\nsize = 7\n\
                 [[widget]]\ntype = \"andalus:picture\"\nsettings = {{ file = \"/etc/passwd\" }}\n\
                 [[widget]]\ntype = \"andalus:picture\"\nsettings = {{ file = \"http://example.org/a.png\" }}\n\
                 [[widget]]\ntype = \"andalus:picture\"\nsettings = {{ file = \"picture:1\" }}\n\
                 [[widget]]\ntype = \"andalus:gauge\"\nw = 2560\nh = 100\nid = \"../../x\"\n\
                 [[widget]]\ntype = \"script\"\nsettings = {{ command = \"sh\" }}\n\
                 [[widget]]\ntype = \"evil/plugin:run\"\n\
                 [[widget]]\ntype = \"weather\"\nsettings = {{ url = \"http://x\", background = \"x\" }}\n\
                 [[widget]]\ntype = \"andalus:wave\"\n[[widget]]\ntype = \"andalus:wave\"\n\
                 [picture]\n1 = \"bm90IGEgcGljdHVyZQ==\"\n"
            ),
            &[],
        )
        .unwrap();
        assert_eq!((a.unknown, a.blank, a.pictures.len()), (3, 3, 0));
        let n = &a.items[0];
        assert_eq!((n.cx, n.cy, n.w, n.h, n.get("text"), n.settings.len()), (1280.0, 0.0, 420.0, 1440.0, "ab\nc", 1));
        let g = a.items.iter().find(|i| i.kind == "andalus:gauge").unwrap();
        assert!((g.w / g.h - 0.9).abs() < 1e-6 && g.h <= 101.0 && !g.id.contains('/'));
        let text = format!("{:?}", a.items);
        for no in ["passwd", "http", "evil", "sh\"", "command"] {
            assert!(!text.contains(no), "{no}: {text}");
        }
        // too many, too long
        let many = format!("{head}{}", "[[widget]]\ntype = \"andalus:date\"\n".repeat(500));
        let a = unpack(&many, &[]).unwrap();
        assert_eq!((a.items.len(), a.unknown), (WIDGETS, 500 - WIDGETS));
        let long = format!("{head}[[widget]]\ntype = \"andalus:note\"\nsettings = {{ text = \"{}\" }}", "ض".repeat(90_000));
        assert_eq!(unpack(&long, &[]).unwrap().items[0].get("text").chars().count(), LONG);
        let deep = format!("{head}x = {}", "[".repeat(100_000));
        assert!(unpack(&deep, &[]).is_err());
    }

    #[test]
    fn large_files_and_pictures_are_not_opened() {
        let d = dir("large");
        let p = d.join("a.andalus.toml");
        fs::File::create(&p).unwrap().set_len(LARGEST + 1).unwrap();
        assert!(read(&p, &[]).is_err() && read(&d, &[]).is_err() && read(Path::new("/dev/zero"), &[]).is_err());
        // a small file that would be a giant picture
        let mut b = vec![];
        image::GrayImage::new(OPENED + 1, 8).write_to(&mut Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
        assert!(open(&b, OPENED).is_err() && open(&b, 20_000).is_ok());
        assert_eq!(file_name("../../العمل & Co."), "العمل-Co.andalus.toml");
        assert_eq!(file_name("///"), "page.andalus.toml");
        fs::remove_dir_all(d).unwrap();
    }
}
