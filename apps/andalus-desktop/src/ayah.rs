//! "Verse of the Quran", drawn here: the same as Noctalia's plugin of that name shows (a verse, a meaning
//! under it, five buttons), with every choice of look the other widgets have.
//!
//! The text is that of api.alquran.cloud, the service the plugin asks too: the Uthmani script of
//! tanzil.net and the chosen book's words, shown as they came, never shortened. It is asked for one verse
//! at a time, only by the desktop itself (never by a picture of the widget), and only while the widget is
//! on it; what came last is kept (`verses.json`), so that a computer without a network has a verse too.
//! Nothing but the verse's number goes out.
use crate::card::Painter;
use crate::card::Theme;
use crate::paths;
use crate::widgets::{self, rgba, Act, Frame, Hit, Item, Lit};
use gtk::{gdk, gio, glib, gsk, pango, prelude::*};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

const ALL: i32 = 6236;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Verse {
    /// of all verses, from 1
    pub number: i32,
    pub sura: i32,
    pub ayah: i32,
    pub text: String,
    pub name: String,
    pub english: String,
    /// the words under it, and the book they are from ("" = none)
    pub under: String,
    pub book: String,
    /// when it came (seconds since 1970)
    pub at: i64,
}

/// What is shown until the first one came.
fn first() -> Verse {
    Verse { number: 6096, sura: 94, ayah: 6, text: "إِنَّ مَعَ الْعُسْرِ يُسْرًا".into(), name: "سورة الشرح".into(), english: "Ash-Sharh".into(), ..Verse::default() }
}

#[derive(Default)]
struct State {
    kept: Option<BTreeMap<String, Verse>>,
    /// asked for and not here yet
    busy: Vec<String>,
    /// not before then again (µs), after it failed
    wait: HashMap<String, i64>,
    /// a button was pressed and nothing came: said until then (µs)
    said: HashMap<String, i64>,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

fn file() -> PathBuf {
    paths::cache_dir().join("verses.json")
}

/// (kept in the cache folder: it can be deleted at any time)
fn kept(key: &str) -> Option<Verse> {
    STATE.with(|s| s.borrow_mut().kept.get_or_insert_with(|| std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()).get(key).cloned())
}

fn keep(key: &str, v: Verse) {
    let all = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let k = s.kept.get_or_insert_with(BTreeMap::new);
        k.insert(key.into(), v);
        // (those of widgets long gone)
        while k.len() > 20 {
            let Some(old) = k.iter().min_by_key(|(_, v)| v.at).map(|(k, _)| k.clone()) else { break };
            k.remove(&old);
        }
        k.clone()
    });
    std::thread::spawn(move || {
        let (to, tmp) = (file(), file().with_extension("json.tmp"));
        let _ = to.parent().map(std::fs::create_dir_all);
        if serde_json::to_string(&all).is_ok_and(|t| std::fs::write(&tmp, t).is_ok()) {
            let _ = std::fs::rename(tmp, to);
        }
    });
}

/// The answer of the service as a verse; None: it is not what was asked for.
fn read(json: &str, number: i32, book: &str) -> Option<Verse> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let data = v.get("data")?.as_array()?;
    let of = |edition: &str| data.iter().find(|d| d["edition"]["identifier"].as_str() == Some(edition));
    let text = |d: &serde_json::Value| d["text"].as_str().map(|t| t.trim_matches(['\u{feff}', ' ', '\n']).to_string()).filter(|t| !t.is_empty());
    let q = of("quran-uthmani")?;
    let num = |v: &serde_json::Value| v.as_i64().and_then(|n| i32::try_from(n).ok());
    let under = if book.is_empty() { String::new() } else { text(of(book)?)? };
    (num(&q["number"])? == number).then_some(())?;
    Some(Verse {
        number,
        sura: num(&q["surah"]["number"]).filter(|n| (1..=114).contains(n))?,
        ayah: num(&q["numberInSurah"]).filter(|n| (1..=286).contains(n))?,
        text: text(q)?,
        name: q["surah"]["name"].as_str()?.into(),
        english: q["surah"]["englishName"].as_str().unwrap_or("").into(),
        under,
        book: book.into(),
        at: 0,
    })
}

fn fetch(number: i32, book: &str) -> Result<Verse, String> {
    let more = if book.is_empty() { String::new() } else { format!(",{book}") };
    let url = format!("https://api.alquran.cloud/v1/ayah/{number}/editions/quran-uthmani{more}");
    let o = std::process::Command::new("curl")
        .args(["-q", "-sSf", "--proto", "=https", "--connect-timeout", "8", "--max-time", "20", "--max-filesize", "400000", &url])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !o.status.success() {
        return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
    }
    read(&String::from_utf8_lossy(&o.stdout), number, book).ok_or("an answer that is no verse".into())
}

/// The book of an item's option ("" = none).
fn book(i: &Item) -> String {
    match i.get("under") {
        "none" => String::new(),
        b => b.into(),
    }
}

fn redraw(w: &glib::WeakRef<gtk::Widget>) {
    if let Some(w) = w.upgrade() {
        w.queue_draw();
    }
}

fn ask(key: &str, number: i32, book: String, pressed: bool, w: &gtk::Widget) {
    let free = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let free = !s.busy.iter().any(|b| b == key);
        if free {
            s.busy.push(key.into());
            s.said.remove(key);
        }
        free
    });
    if !free {
        return;
    }
    let (key, w) = (key.to_string(), w.downgrade());
    glib::spawn_future_local(async move {
        let got = gio::spawn_blocking(move || fetch(number, &book)).await.unwrap_or(Err("stopped".into()));
        let now = glib::monotonic_time();
        STATE.with(|s| s.borrow_mut().busy.retain(|b| *b != key));
        match got {
            Ok(v) => {
                STATE.with(|s| s.borrow_mut().wait.remove(&key));
                keep(&key, Verse { at: glib::real_time() / 1_000_000, ..v });
            }
            Err(e) => {
                eprintln!("andalus-desktop: the verse: {e}");
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.wait.insert(key.clone(), now + 10 * 60 * 1_000_000);
                    if pressed {
                        s.said.insert(key.clone(), now + 8_000_000);
                    }
                });
                if pressed {
                    let w = w.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_secs(8), move || redraw(&w));
                }
            }
        }
        redraw(&w);
    });
}

fn any() -> i32 {
    glib::random_int_range(1, ALL + 1)
}

/// Is it time for another one? `at`: when this one came.
fn is_due(every: &str, at: i64, now: &glib::DateTime) -> bool {
    match every.parse::<i64>().unwrap_or(30) {
        0 => false,
        1440 => glib::DateTime::from_unix_local(at).is_ok_and(|d| (d.year(), d.day_of_year()) != (now.year(), now.day_of_year())),
        m => now.to_unix() - at >= m * 60,
    }
}

fn key(page: &str, i: &Item) -> String {
    format!("{page}/{}", i.id)
}

/// A button was pressed.
pub fn press(what: &str, page: &str, i: &Item, w: &gtk::Widget) {
    let k = key(page, i);
    let v = kept(&k).unwrap_or_else(first);
    let to = match what {
        "prev" => (v.number + ALL - 2) % ALL + 1,
        "next" => v.number % ALL + 1,
        "other" => any(),
        "open" | "tafsir" => {
            let uri = format!("https://quran.com/{}/{}{}", v.sura, v.ayah, if what == "tafsir" { "/tafsirs" } else { "" });
            gtk::UriLauncher::new(&uri).launch(None::<&gtk::Window>, None::<&gio::Cancellable>, move |r| {
                if let Err(e) = r {
                    eprintln!("andalus-desktop: {uri}: {e}");
                }
            });
            return;
        }
        _ => return,
    };
    ask(&k, to, book(i), true, w);
}

const NASKH: &str = "Kitab, Noto Naskh Arabic, Amiri";
const WORDS: &str = "Inter Display, Noto Naskh Arabic";

fn paragraph(p: &Painter, t: &str, font: &str, px: f64, w: f64) -> pango::Layout {
    let l = p.w.create_pango_layout(Some(t));
    let mut fd = p.own.over(font);
    fd.set_absolute_size(px.max(6.0) * pango::SCALE as f64);
    l.set_font_description(Some(&fd));
    l.set_width((w.max(1.0) as i32) * pango::SCALE);
    l.set_wrap(pango::WrapMode::WordChar);
    l.set_alignment(pango::Alignment::Center);
    l.set_auto_dir(true);
    // (Kitab keeps the signs of a pause close to the words; other fonts, Amiri for one, set them so high
    // that they would lie in the line above)
    if font == NASKH && !p.own.family.is_empty() {
        l.set_line_spacing(1.5);
    }
    l
}

/// As large as `px`, or as much smaller as it takes to be there whole, but not under `least`.
fn whole(p: &Painter, t: &str, font: &str, mut px: f64, least: f64, w: f64, h: f64) -> pango::Layout {
    loop {
        let l = paragraph(p, t, font, px, w);
        if l.pixel_extents().1.height() as f64 <= h || px <= least {
            return l;
        }
        px = (px * 0.94).max(least);
    }
}

fn put(p: &Painter, l: &pango::Layout, x: f64, y: f64, c: [f64; 3], shadow: bool) {
    let at = |dy: f64, c: &gdk::RGBA| {
        p.snap.save();
        p.snap.translate(&widgets::point(x, y + dy));
        p.snap.append_layout(l, c);
        p.snap.restore();
    };
    if shadow {
        p.snap.push_blur(5.0 * p.s);
        at(1.5 * p.s, &rgba(crate::card::halo(rgba(c, 1.0)), 0.55));
        p.snap.pop();
    }
    at(0.0, &rgba(c, 0.98));
}

#[allow(clippy::too_many_arguments)]
pub fn draw(p: &mut Painter, page: &str, i: &Item, th: &Theme, c: [f64; 3], f: &Frame, lit: &Lit, [x, y, w, h]: [f64; 4]) -> Vec<Hit> {
    let k = key(page, i);
    let (have, book) = (kept(&k), book(i));
    if f.real && std::env::var_os("ANDALUS_VISUAL_DEMO").is_none() {
        let waits = STATE.with(|s| s.borrow().wait.get(&k).is_some_and(|t| glib::monotonic_time() < *t));
        match &have {
            _ if waits => {}
            None => ask(&k, any(), book.clone(), false, p.w),
            Some(v) if is_due(i.get("every"), v.at, f.now) => ask(&k, any(), book.clone(), false, p.w),
            // (another book was chosen: the same verse with its words)
            Some(v) if v.book != book && !book.is_empty() => ask(&k, v.number, book.clone(), false, p.w),
            _ => {}
        }
    }
    let v = have.unwrap_or_else(first);
    let fg = widgets::light_if_bare(i, th);
    let shadow = i.get("card") == "none" && p.shade == crate::look::Shade::Usual;
    let u = p.s;
    let size: f64 = match i.get("size") {
        "s" => 0.74,
        "l" => 1.3,
        "xl" => 1.7,
        _ => 1.0,
    };
    let buttons = i.get("buttons") != "no";
    let foot = if buttons { 50.0 * u } else { 0.0 };
    let room = h - foot;
    // the verse has the room it needs before the words under it, and those before nothing
    let name = format!("{}، الآية {}", v.name, v.ayah);
    let nl = whole(p, &name, NASKH, 23.0 * u * size.min(1.2), 6.0, w, room * 0.14);
    let nh = nl.pixel_extents().1.height() as f64;
    let gap = 12.0 * u;
    let under = if book.is_empty() {
        String::new()
    } else if v.book == book {
        v.under.clone()
    } else {
        // (a picture of the widget, or the words are on their way)
        match (book.as_str(), crate::i18n::is_arabic()) {
            ("en.sahih", false) => "Its meaning in English is shown here",
            ("en.sahih", true) => "يظهر هنا معناها بالإنجليزية",
            ("ar.jalalayn", false) => "Tafsir al-Jalalayn is shown here",
            ("ar.jalalayn", true) => "يظهر هنا تفسير الجلالين",
            (_, false) => "At-Tafsir Al-Muyassar is shown here",
            (_, true) => "يظهر هنا التفسير الميسر",
        }
        .into()
    };
    let most = (room - nh - gap) * if under.is_empty() { 1.0 } else { 0.66 };
    let vl = whole(p, &format!("﴿{}﴾", v.text), NASKH, 46.0 * u * size, 6.0, w, most);
    let vh = vl.pixel_extents().1.height() as f64;
    let rest = room - nh - vh - 2.0 * gap;
    let ul = (!under.is_empty() && rest > 14.0 * u).then(|| {
        let l = whole(p, &under, WORDS, 20.0 * u * size, 16.0 * u, w, rest);
        // (a long meaning in a small box: its beginning; the whole of it is behind "Meanings")
        l.set_height(rest as i32 * pango::SCALE);
        l.set_ellipsize(pango::EllipsizeMode::End);
        l
    });
    let uh = ul.as_ref().map_or(0.0, |l| l.pixel_extents().1.height() as f64 + gap);
    let mut cy = y + ((room - nh - gap - vh - uh) / 2.0).max(0.0);
    put(p, &vl, x, cy, fg, shadow);
    cy += vh + gap * 0.6;
    put(p, &nl, x, cy, c, shadow);
    cy += nh + gap;
    if let Some(l) = &ul {
        put(p, l, x, cy, fg, shadow);
    }
    if !buttons {
        return vec![];
    }
    let said = STATE.with(|s| s.borrow().said.get(&k).is_some_and(|t| glib::monotonic_time() < *t));
    if said {
        p.text(p.tr("No answer: is there a network?", "لا جواب: هل أنت متصل بالشبكة؟"), WORDS, 16.0, 0.0, x, y + h - 34.0 * u, w / u, 1, rgba(fg, 0.9), false);
        return vec![];
    }
    let busy = STATE.with(|s| s.borrow().busy.contains(&k));
    bar(p, i, fg, busy, lit, [x, y + h - 38.0 * u, w, 38.0 * u])
}

/// The verse before and after (as an Arabic page is turned: on to the left), another one, and the two pages.
fn bar(p: &mut Painter, i: &Item, fg: [f64; 3], busy: bool, lit: &Lit, [x, y, w, h]: [f64; 4]) -> Vec<Hit> {
    let u = p.s;
    let words = [("other", p.tr("Another", "آية أخرى")), ("open", "Quran.com"), ("tafsir", p.tr("Meanings", "التفاسير"))];
    let (q, ww, gap) = (h, 104.0 * u, 8.0 * u);
    let all = 2.0 * q + 3.0 * ww + 4.0 * gap;
    let mut bx = x + (w - all) / 2.0;
    let mut hits = vec![];
    let mut place = |p: &mut Painter, what: &'static str, wide: f64| {
        let act = Act::Verse(what);
        let r = [bx, y, wide, h];
        p.fill(&p.rrect(r[0], r[1], r[2], r[3], h / 2.0), rgba(fg, if lit.over == Some(&act) { 0.22 } else { 0.10 }));
        hits.push(Hit { rect: r, item: i.id.clone(), act });
        bx += wide + gap;
        r
    };
    let arrow = |p: &Painter, r: [f64; 4], out: f64| {
        let (mx, my, k) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0, 6.0 * u);
        let b = gsk::PathBuilder::new();
        b.move_to((mx - out * k * 0.5) as f32, (my - k) as f32);
        b.line_to((mx + out * k * 0.5) as f32, my as f32);
        b.line_to((mx - out * k * 0.5) as f32, (my + k) as f32);
        let stroke = gsk::Stroke::new((2.2 * u) as f32);
        stroke.set_line_cap(gsk::LineCap::Round);
        stroke.set_line_join(gsk::LineJoin::Round);
        p.snap.append_stroke(&b.to_path(), &stroke, &rgba(fg, 0.92));
    };
    let r = place(p, "next", q);
    arrow(p, r, -1.0);
    for (what, t) in words {
        let r = place(p, what, ww);
        let own = std::mem::take(&mut p.own);
        p.text(if busy && what == "other" { "…" } else { t }, "Inter Display, Noto Sans Arabic Medium", 14.5, 0.0, r[0] + 6.0 * u, y + h / 2.0 - 10.0 * u, ww / u - 12.0, 1, rgba(fg, 0.92), false);
        p.own = own;
    }
    let r = place(p, "prev", q);
    arrow(p, r, 1.0);
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"code":200,"status":"OK","data":[
        {"number":6096,"text":"\ufeffإِنَّ مَعَ الْعُسْرِ يُسْرًا","edition":{"identifier":"quran-uthmani"},"surah":{"number":94,"name":"سورة الشرح","englishName":"Ash-Sharh"},"numberInSurah":6},
        {"number":6096,"text":"words","edition":{"identifier":"ar.muyassar"},"surah":{"number":94,"name":"سورة الشرح","englishName":"Ash-Sharh"},"numberInSurah":6}]}"#;

    #[test]
    #[ignore = "asks the service"]
    fn the_service_answers_as_it_is_read() {
        for book in ["", "ar.muyassar", "ar.jalalayn", "en.sahih"] {
            let v = fetch(6096, book).unwrap();
            // (it writes as the Uthmani copies do, the verse that is here from the start as books do: the
            // same letters, with other signs)
            let letters = |t: &str| t.replace('ٱ', "ا").chars().filter(|c| ('\u{621}'..='\u{64a}').contains(c)).collect::<String>();
            assert_eq!((v.sura, v.ayah, letters(&v.text), v.under.is_empty()), (94, 6, letters(&first().text), book.is_empty()), "{book}: {v:?}");
        }
    }

    #[test]
    fn an_answer_is_taken_as_it_is_or_not_at_all() {
        let v = read(ANSWER, 6096, "ar.muyassar").unwrap();
        assert_eq!((v.text.as_str(), v.under.as_str(), v.sura, v.ayah), (first().text.as_str(), "words", 94, 6));
        assert_eq!(read(ANSWER, 6096, "").unwrap().under, "");
        // another verse, another book, no verse
        assert!(read(ANSWER, 6095, "").is_none() && read(ANSWER, 6096, "en.sahih").is_none() && read("<html>", 1, "").is_none() && read(r#"{"data":"x"}"#, 1, "").is_none());
    }

    #[test]
    fn when_another_one_is_due() {
        let now = glib::DateTime::from_local(2026, 12, 30, 0, 10, 0.0).unwrap();
        let t = now.to_unix();
        assert!(is_due("30", t - 1800, &now) && !is_due("30", t - 1700, &now) && !is_due("0", 0, &now));
        assert!(is_due("1440", t - 11 * 60, &now) && !is_due("1440", t - 9 * 60, &now));
    }
}
