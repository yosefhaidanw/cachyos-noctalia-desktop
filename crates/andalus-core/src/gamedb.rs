//! Any game of Steam by its name, what ProtonDB's players say of it, and its small picture.
//!
//! Nothing here runs by itself: a name goes to Steam's store when the person searches there, and a
//! game's number goes to ProtonDB (and to Steam's picture server) for the games on the screen, after
//! the person asked for that. No account, no key, no word about the PC. Neither address is a promised
//! interface: when one changes, the answer is [`Fail::Strange`] and everything else works on.
//!
//! What came is kept in `~/.cache/andalus-center/games`: ratings for a week, pictures up to
//! [`ROOM`], the ones not looked at for longest go first.
use crate::anticheat::Fail;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// So many games come at once.
pub const PAGE: usize = 50;
/// The most the pictures take on the disk.
pub const ROOM: u64 = 30 << 20;
/// A rating is asked for again after so many days.
const FRESH: i64 = 7;
/// Ratings that are kept.
const KEPT: usize = 3000;
/// Larger answers are something else.
const LARGEST: &str = "2000000";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hit {
    pub id: u32,
    pub name: String,
    /// the address of its picture
    pub pic: String,
    /// it has a version for Linux
    pub linux: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub games: Vec<Hit>,
    /// all there are by that name, in Steam's count
    pub total: usize,
}

/// ProtonDB's medal: how well a game runs through Proton, in the words of those who tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Platinum,
    Gold,
    Silver,
    Bronze,
    Borked,
    /// too few reports for a medal
    Pending,
}

impl Tier {
    fn of(s: &str) -> Option<Tier> {
        Some(match s {
            "platinum" | "native" => Tier::Platinum,
            "gold" => Tier::Gold,
            "silver" => Tier::Silver,
            "bronze" => Tier::Bronze,
            "borked" => Tier::Borked,
            "pending" => Tier::Pending,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rating {
    /// None: nobody has reported on it
    pub tier: Option<Tier>,
    /// what the newer reports say
    pub newer: Option<Tier>,
    pub reports: u32,
    /// when it was asked (Unix seconds)
    pub at: i64,
}

fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Rating {
    fn parse(bytes: &[u8], at: i64) -> Option<Rating> {
        let v: Value = serde_json::from_slice(bytes).ok()?;
        let tier = |k: &str| v.get(k).and_then(Value::as_str).and_then(Tier::of);
        Some(Rating { tier: Some(tier("tier")?), newer: tier("trendingTier"), reports: v.get("total").and_then(Value::as_u64).unwrap_or(0).min(u32::MAX.into()) as u32, at })
    }

    /// The medal that counts: what the newer reports say, where they say something. An update can
    /// break a game or mend it, and the medal over all the years learns that late.
    pub fn now(&self) -> Option<Tier> {
        self.newer.filter(|t| *t != Tier::Pending).or(self.tier)
    }

    pub fn is_old(&self, now: i64) -> bool {
        !(0..FRESH * 86_400).contains(&(now - self.at))
    }
}

/// `&amp;` and its like as letters.
fn letters(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.char_indices().take(10).find(|(_, c)| *c == ';').map(|(i, _)| i) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            n => n.strip_prefix("#x").and_then(|h| u32::from_str_radix(h, 16).ok()).or_else(|| n.strip_prefix('#')?.parse().ok()).and_then(char::from_u32),
        };
        match c {
            Some(c) => out.push(c),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn clean(name: &str) -> String {
    letters(name).chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect::<String>().trim().to_string()
}

/// Only a picture of Steam's own server, in letters that mean nothing to anybody else.
fn picture(url: &str) -> Option<String> {
    let u = letters(url);
    let host = u.strip_prefix("https://")?.split('/').next()?;
    (host.ends_with(".steamstatic.com") && u.len() < 300 && u.chars().all(|c| c.is_ascii_alphanumeric() || "-._~/:?=&%".contains(c))).then_some(u)
}

/// The store's page of results: rows of a list, each a link with the game's number.
fn rows(bytes: &[u8]) -> Option<Found> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let html = v.get("results_html")?.as_str()?;
    let total = v.get("total_count")?.as_u64()? as usize;
    let between = |s: &str, a: &str, b: &str| s.split_once(a).and_then(|(_, r)| r.split_once(b)).map(|(x, _)| x.to_string());
    let games: Vec<Hit> = html
        .split("data-ds-appid=\"")
        .skip(1)
        .filter_map(|r| {
            // (several numbers: a bundle)
            let id = r.split('"').next()?.parse().ok().filter(|i| *i > 0)?;
            let name = clean(&between(r, "class=\"title\">", "<")?);
            (!name.is_empty()).then(|| Hit { id, name, pic: between(r, "<img src=\"", "\"").and_then(|u| picture(&u)).unwrap_or_default(), linux: r.contains("platform_img linux") })
        })
        .collect();
    // (games by the count and none in the page: it is written in another way now)
    (!games.is_empty() || total == 0).then_some(Found { games, total })
}

/// The store's short answer (ten at most), should the page change.
fn short(bytes: &[u8]) -> Option<Found> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let games: Vec<Hit> = v
        .get("items")?
        .as_array()?
        .iter()
        .filter_map(|g| {
            let id = g.get("id")?.as_u64()?.try_into().ok()?;
            let name = clean(g.get("name")?.as_str()?);
            let linux = g.pointer("/platforms/linux").and_then(Value::as_bool).unwrap_or(false);
            (!name.is_empty()).then(|| Hit { id, name, pic: g.get("tiny_image").and_then(Value::as_str).and_then(picture).unwrap_or_default(), linux })
        })
        .collect();
    Some(Found { total: games.len(), games })
}

/// One address and where its answer goes.
struct Get {
    url: String,
    to: PathBuf,
}

fn encoded(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Fetch them, six at a time over one connection; each answer's code by its address (000: none came).
/// ANDALUS_CENTER_GAMES=<folder> stands in for the internet (tests, pictures): the file with the
/// address's last name in it; `offline` for none.
fn fetch(all: &[Get]) -> Result<HashMap<String, u16>, Fail> {
    if let Ok(dir) = std::env::var("ANDALUS_CENTER_GAMES") {
        std::thread::sleep(Duration::from_millis(300));
        if dir == "offline" {
            return Err(Fail::Offline);
        }
        let one = |g: &Get| {
            let name = g.url.split('?').next().unwrap_or("").trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
            // (every picture has the same name: the game's number is before it)
            let own = Path::new(&dir).join(g.to.file_name().unwrap_or_default());
            let from = if own.exists() { own } else { Path::new(&dir).join(name) };
            (g.url.clone(), if std::fs::copy(from, &g.to).is_ok() { 200 } else { 404 })
        };
        return Ok(all.iter().map(one).collect());
    }
    // (`-q`: no settings file, which could add a name; the addresses are not in the process list)
    let mut c = Command::new("curl")
        .args(["-q", "-sS", "-f", "--proto", "=https", "--parallel", "--parallel-max", "6", "--connect-timeout", "10", "--max-time", "30", "--max-filesize", LARGEST, "--user-agent", "curl", "--write-out", "%{http_code} %{url}\\n", "--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Fail::NoCurl)?;
    let quoted = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let list: String = all.iter().map(|g| format!("url = \"{}\"\noutput = \"{}\"\n", quoted(&g.url), quoted(&g.to.to_string_lossy()))).collect();
    if let Some(mut i) = c.stdin.take() {
        let _ = i.write_all(list.as_bytes());
    }
    let out = c.wait_with_output().map_err(|e| Fail::Server(e.to_string()))?;
    let codes: HashMap<String, u16> = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.split_once(' ')).filter_map(|(c, u)| Some((u.to_string(), c.parse().ok()?))).collect();
    if codes.values().all(|c| *c == 0) {
        return Err(Fail::Offline);
    }
    Ok(codes)
}

/// Our folder in the cache, and a place in it for answers that are not whole yet.
fn dir() -> PathBuf {
    let d = crate::ttest::cache_dir().join("games");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// A folder for one batch of answers; gone when dropped.
struct Batch(PathBuf);

impl Batch {
    fn new(dir: &Path) -> Result<Batch, Fail> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let d = dir.join(format!("new-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&d).map_err(|e| Fail::Disk(e.to_string()))?;
        Ok(Batch(d))
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Games of Steam with this in their name, from the `start`-th on. Only when the person asks.
pub fn search(name: &str, start: usize) -> Result<Found, Fail> {
    let q: String = name.trim().chars().take(100).collect();
    if q.is_empty() {
        return Ok(Found::default());
    }
    let b = Batch::new(&dir())?;
    let ask = |url: String, file: &str| -> Result<Vec<u8>, Fail> {
        let to = b.0.join(file);
        let codes = fetch(&[Get { url: url.clone(), to: to.clone() }])?;
        match codes.get(&url).copied().or_else(|| codes.values().next().copied()) {
            Some(200) => std::fs::read(&to).map_err(|_| Fail::Strange),
            Some(c) => Err(Fail::Server(format!("HTTP {c}"))),
            None => Err(Fail::Offline),
        }
    };
    let q = encoded(&q);
    let page = ask(format!("https://store.steampowered.com/search/results/?term={q}&category1=998&start={start}&count={PAGE}&infinite=1&json=1&l=english&cc=US"), "search.json");
    match page.map(|p| rows(&p)) {
        Ok(Some(f)) => Ok(f),
        Err(Fail::Offline) => Err(Fail::Offline),
        Err(Fail::NoCurl) => Err(Fail::NoCurl),
        // (only its first ones can be had the other way)
        _ if start == 0 => short(&ask(format!("https://store.steampowered.com/api/storesearch/?term={q}&l=english&cc=US"), "short.json")?).ok_or(Fail::Strange),
        Err(e) => Err(e),
        Ok(None) => Err(Fail::Strange),
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Ratings {
    schema: u32,
    source: String,
    games: BTreeMap<u32, Rating>,
}

/// One writer at a time: two batches would each forget what the other brought.
static WRITING: Mutex<()> = Mutex::new(());

fn ratings_file(dir: &Path) -> PathBuf {
    dir.join("ratings.json")
}

fn kept_in(dir: &Path) -> BTreeMap<u32, Rating> {
    let r: Option<Ratings> = std::fs::read(ratings_file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok());
    r.filter(|r| r.schema == 1).map(|r| r.games).unwrap_or_default()
}

/// The ratings on this PC, old ones too.
pub fn kept() -> BTreeMap<u32, Rating> {
    kept_in(&dir())
}

fn keep(dir: &Path, new: &BTreeMap<u32, Rating>) {
    let _one = WRITING.lock();
    let mut all = kept_in(dir);
    all.extend(new.iter().map(|(k, v)| (*k, *v)));
    if all.len() > KEPT {
        let mut age: Vec<(i64, u32)> = all.iter().map(|(k, v)| (v.at, *k)).collect();
        age.sort_unstable();
        for (_, k) in age.iter().take(all.len() - KEPT) {
            all.remove(k);
        }
    }
    let r = Ratings { schema: 1, source: "https://www.protondb.com".into(), games: all };
    if let Ok(b) = serde_json::to_vec(&r) {
        // (a cache: what cannot be kept is asked for again)
        let _ = crate::keep::write(&ratings_file(dir), &b);
    }
}

/// Ask ProtonDB for these games. One it does not know has a rating without a medal; one that got no
/// answer is left out.
pub fn ratings(ids: &[u32]) -> Result<BTreeMap<u32, Rating>, Fail> {
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let d = dir();
    let b = Batch::new(&d)?;
    let url = |id: &u32| format!("https://www.protondb.com/api/v1/reports/summaries/{id}.json");
    let all: Vec<Get> = ids.iter().map(|id| Get { url: url(id), to: b.0.join(format!("{id}.json")) }).collect();
    let codes = fetch(&all)?;
    let at = now();
    let mut out = BTreeMap::new();
    let mut refused = None;
    for (id, g) in ids.iter().zip(&all) {
        match codes.get(&g.url) {
            Some(200) => {
                if let Some(r) = std::fs::read(&g.to).ok().and_then(|b| Rating::parse(&b, at)) {
                    out.insert(*id, r);
                }
            }
            Some(404) => drop(out.insert(*id, Rating { tier: None, newer: None, reports: 0, at })),
            Some(c) => refused = Some(*c),
            None => {}
        }
    }
    if out.is_empty() {
        return Err(refused.map_or(Fail::Strange, |c| Fail::Server(format!("HTTP {c}"))));
    }
    keep(&d, &out);
    Ok(out)
}

fn is_picture(p: &Path) -> bool {
    std::fs::read(p).is_ok_and(|b| b.starts_with(&[0xff, 0xd8, 0xff]) || b.starts_with(b"\x89PNG") || b.starts_with(b"RIFF"))
}

/// A picture in Steam's own store of them, by the first of these names that is there.
fn steam_keeps(home: &Path, id: u32, names: &[&str]) -> Option<PathBuf> {
    [".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam", ".var/app/com.valvesoftware.Steam/data/Steam", "snap/steam/common/.local/share/Steam"].iter().find_map(|root| {
        let d = home.join(root).join("appcache/librarycache");
        let folder = d.join(id.to_string());
        let here = names.iter().map(|n| folder.join(n)).chain(names.iter().map(|n| d.join(format!("{id}_{n}")))).find(|p| p.is_file());
        // (newer ones lie in a folder named by what is in them)
        here.or_else(|| std::fs::read_dir(&folder).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| names.iter().map(|n| e.path().join(n)).find(|p| p.is_file())))
    })
}

/// The wide picture Steam itself keeps of a game in the library.
pub fn steams_own(home: &Path, id: u32) -> Option<PathBuf> {
    steam_keeps(home, id, &["header.jpg", "library_header.jpg"])
}

/// The upright one (two wide, three high), which not every game has.
pub fn steams_upright(home: &Path, id: u32) -> Option<PathBuf> {
    steam_keeps(home, id, &["library_600x900.jpg", "library_capsule.jpg"])
}

fn pics() -> PathBuf {
    let d = dir().join("pictures");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// A picture that is wanted: the game's number, the address the search gave (or ""), and whether the
/// upright one is wanted first.
pub type Wanted = (u32, String, bool);

/// The forms a picture comes in: upright, the store's wide one, and the small one of its search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Upright,
    Wide,
    Small,
}

fn pic_file(d: &Path, id: u32, f: Form) -> PathBuf {
    d.join(match f {
        Form::Upright => format!("{id}-up.jpg"),
        Form::Wide => format!("{id}-wide.jpg"),
        Form::Small => format!("{id}-small.jpg"),
    })
}

/// The picture of a game that is on this PC already, an upright one only when that is wanted; it
/// counts as looked at now.
pub fn picture_here(id: u32, upright: bool) -> Option<PathBuf> {
    [Form::Upright, Form::Wide, Form::Small].into_iter().skip(usize::from(!upright)).map(|f| pic_file(&pics(), id, f)).find(|p| std::fs::File::options().append(true).open(p).and_then(|f| f.set_modified(SystemTime::now())).is_ok())
}

/// Fetch the pictures of these games: the upright one where it is wanted and there is one, else the
/// wide one, else the small one (from the address the search gave, else the usual one).
pub fn pictures(games: &[Wanted]) -> Result<Vec<(u32, PathBuf)>, Fail> {
    if games.is_empty() {
        return Ok(vec![]);
    }
    const STORE: &str = "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps";
    let b = Batch::new(&dir())?;
    let d = pics();
    let mut out: Vec<(u32, PathBuf)> = vec![];
    for form in [Form::Upright, Form::Wide, Form::Small] {
        let left: Vec<&Wanted> = games.iter().filter(|g| (g.2 || form != Form::Upright) && !out.iter().any(|o| o.0 == g.0)).collect();
        if left.is_empty() {
            continue;
        }
        let url = |g: &Wanted| match form {
            Form::Upright => format!("{STORE}/{}/library_600x900.jpg", g.0),
            Form::Wide => format!("{STORE}/{}/header.jpg", g.0),
            Form::Small => picture(&g.1).unwrap_or_else(|| format!("{STORE}/{}/capsule_231x87.jpg", g.0)),
        };
        let all: Vec<Get> = left.iter().map(|g| Get { url: url(g), to: pic_file(&b.0, g.0, form) }).collect();
        fetch(&all)?;
        for (g, got) in left.iter().zip(&all) {
            let to = pic_file(&d, g.0, form);
            if is_picture(&got.to) && std::fs::rename(&got.to, &to).is_ok() {
                out.push((g.0, to));
            }
        }
    }
    sweep(&d, ROOM);
    Ok(out)
}

/// Keep the folder within `room`: what was not looked at for longest goes.
fn sweep(d: &Path, room: u64) {
    let mut all: Vec<(SystemTime, u64, PathBuf)> = std::fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len(), e.path()))).collect();
    let mut sum: u64 = all.iter().map(|x| x.1).sum();
    if sum <= room {
        return;
    }
    all.sort();
    for (_, n, p) in all {
        if sum <= room / 10 * 9 {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            sum -= n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The form of the store's page, shortened by hand.
    fn page() -> Vec<u8> {
        let row = |id: &str, name: &str, img: &str, more: &str| format!("<a href=\"https://store.steampowered.com/app/1/\"\n data-ds-appid=\"{id}\" data-ds-itemkey=\"App\" class=\"search_result_row\">\n<div class=\"search_capsule\"><img src=\"{img}\" ></div><span class=\"title\">{name}</span>{more}</a>");
        let html = [
            row("367520", "Hollow Knight", "https://shared.fastly.steamstatic.com/a/367520/capsule_231x87.jpg?t=1&amp;u=2", "<span class=\"platform_img win\"></span><span class=\"platform_img linux\"></span>"),
            row("12", "Tom &amp; Jerry&#39;s &lt;b&gt; &unknown; &", "https://elsewhere.example/x.jpg", "<span class=\"platform_img win\"></span>"),
            row("12,13", "A bundle", "", ""),
            row("0", "Nothing", "", ""),
            row("14", "", "", ""),
        ]
        .concat();
        serde_json::to_vec(&serde_json::json!({ "success": 1, "results_html": html, "total_count": 118, "start": 0 })).unwrap()
    }

    #[test]
    fn the_stores_page_is_read() {
        let f = rows(&page()).unwrap();
        assert_eq!((f.total, f.games.len()), (118, 2));
        assert_eq!(f.games[0], Hit { id: 367520, name: "Hollow Knight".into(), pic: "https://shared.fastly.steamstatic.com/a/367520/capsule_231x87.jpg?t=1&u=2".into(), linux: true });
        assert_eq!((f.games[1].name.as_str(), f.games[1].pic.as_str(), f.games[1].linux), ("Tom & Jerry's <b> &unknown; &", "", false), "a picture from elsewhere is not fetched");
        assert_eq!(rows(br#"{"results_html":"","total_count":0}"#), Some(Found::default()), "no game by that name");
        for bad in ["", "<html>", "{}", r#"{"results_html":"<div>new</div>","total_count":9}"#] {
            assert!(rows(bad.as_bytes()).is_none(), "{bad}");
        }
        let s = short(br#"{"total":1,"items":[{"type":"app","name":"The Witcher 3","id":292030,"tiny_image":"https://shared.akamai.steamstatic.com/a.jpg","platforms":{"linux":false}},{"name":"x"}]}"#).unwrap();
        assert_eq!((s.games.len(), s.games[0].id, s.games[0].linux), (1, 292030, false));
    }

    #[test]
    fn only_steams_pictures_are_addresses() {
        assert!(picture("https://cdn.cloudflare.steamstatic.com/a_b-c/1.jpg?t=5").is_some());
        for bad in ["http://a.steamstatic.com/x", "https://steamstatic.com.evil.org/x", "https://evil.org/.steamstatic.com", "https://a.steamstatic.com/x\"\noutput = \"/etc", "file:///etc/passwd", "https://u@evil.org\\.steamstatic.com/"] {
            assert!(picture(bad).is_none(), "{bad}");
        }
        assert_eq!(encoded("Tom & Jerry #1 لعبة"), "Tom%20%26%20Jerry%20%231%20%D9%84%D8%B9%D8%A8%D8%A9");
    }

    #[test]
    fn a_rating_says_what_the_reports_say() {
        let r = Rating::parse(br#"{"bestReportedTier":"platinum","confidence":"strong","score":0.77,"tier":"gold","total":2833,"trendingTier":"platinum"}"#, 100).unwrap();
        assert_eq!((r.tier, r.newer, r.reports), (Some(Tier::Gold), Some(Tier::Platinum), 2833));
        assert!(Rating::parse(b"<html>", 0).is_none() && Rating::parse(br#"{"tier":"diamond"}"#, 0).is_none());
        let day = 86_400;
        assert!(!r.is_old(100 + 6 * day) && r.is_old(100 + 7 * day) && r.is_old(0), "a clock that went back asks again");
    }

    #[test]
    fn ratings_are_kept_and_the_oldest_go() {
        let d = crate::scratch::Scratch::new("ratings");
        let r = |at| Rating { tier: Some(Tier::Silver), newer: None, reports: 3, at };
        keep(&d, &(0..KEPT as u32).map(|i| (i, r(i as i64))).collect());
        keep(&d, &[(9_000_000, r(9_000_000))].into());
        let k = kept_in(&d);
        assert_eq!((k.len(), k.contains_key(&0), k.contains_key(&9_000_000)), (KEPT, false, true));
        std::fs::write(ratings_file(&d), b"{\"half").unwrap();
        assert!(kept_in(&d).is_empty());
    }

    #[test]
    fn pictures_never_take_more_than_their_room() {
        let d = crate::scratch::Scratch::new("pictures");
        for i in 0..10u64 {
            let p = d.join(format!("{i}.jpg"));
            std::fs::write(&p, vec![0u8; 1000]).unwrap();
            std::fs::File::options().append(true).open(&p).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(i)).unwrap();
        }
        sweep(&d, 10_000);
        assert_eq!(std::fs::read_dir(&*d).unwrap().count(), 10);
        sweep(&d, 5_000);
        let mut left: Vec<String> = std::fs::read_dir(&*d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
        left.sort();
        assert_eq!(left, ["6.jpg", "7.jpg", "8.jpg", "9.jpg"]);
    }

    #[test]
    fn steams_own_picture_is_found_in_both_forms() {
        let h = crate::scratch::Scratch::new("steam-pics");
        let d = h.join(".local/share/Steam/appcache/librarycache");
        for p in ["620/header.jpg", "730/0a1b/library_header.jpg"] {
            let p = d.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        assert!(steams_own(&h, 620).is_some() && steams_own(&h, 730).is_some() && steams_own(&h, 1).is_none());
    }
}
