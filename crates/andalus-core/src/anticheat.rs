//! "Will my game run?": what is known about a game's anti-cheat on Linux.
//!
//! The table is AreWeAntiCheatYet's `games.json` (https://areweanticheatyet.com, MIT licence,
//! © 2021 Starz0r, Curve). It is downloaded whole, and only when the person asks for it; the
//! games are looked up in it here, on the PC. Nothing about them is sent. A smaller copy with its
//! date stays in `~/.cache/andalus-center`.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub const URL: &str = "https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/HEAD/games.json";
/// Shown to the person: where it comes from.
pub const HOST: &str = "raw.githubusercontent.com";
pub const SITE: &str = "https://areweanticheatyet.com/";
/// The table has half a megabyte; what is much larger is something else.
const MOST: u64 = 8 << 20;
/// And more than a thousand games.
const LEAST: usize = 200;
/// After so many days its answers are called old.
pub const OLD_DAYS: i64 = 60;
const SCHEMA: u32 = 1;

/// The table's own word for a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// the makers support it
    Supported,
    /// it runs, the makers promise nothing
    Running,
    /// announced
    Planned,
    /// the anti-cheat does not work here
    Broken,
    /// the makers said no
    Denied,
    /// a word that came later
    Other,
}

impl Status {
    fn of(s: &str) -> Status {
        match s {
            "Supported" => Status::Supported,
            "Running" => Status::Running,
            "Planned" => Status::Planned,
            "Broken" => Status::Broken,
            "Denied" => Status::Denied,
            _ => Status::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    #[serde(default)]
    pub steam: Option<u32>,
    #[serde(default)]
    pub slug: String,
    pub status: Status,
    #[serde(default)]
    pub anticheats: Vec<String>,
    /// remarks, in English
    #[serde(default)]
    pub notes: Vec<String>,
    /// the day the entry was changed (2026-12-03), empty when it does not say
    #[serde(default)]
    pub changed: String,
}

/// What a setting is, where one is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// our guide to Easy Anti-Cheat
    Guide,
    /// an app of our catalogue plays it (see [`app_for`])
    App,
    /// another Proton than Steam's usual one
    Proton,
    /// a launch option
    Line,
    /// as the remark says
    Remark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Works,
    Setting(Way),
    /// the part with other players does not
    NotOnline,
    Unknown,
}

/// One word of letters and digits: "Tom Clancy's Rainbow Six® Siege" → "tomclancysrainbowsixsiege".
pub fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The game our own guide is about, whatever the table knows.
pub fn has_guide(name: &str) -> bool {
    matches!(plain(name).as_str(), "fortnite" | "fortnitebattleroyale")
}

/// Games that are played on Linux through an app of their own: its id in our catalogue, and whether
/// that is the makers' own game for Linux (else the app stands in for a Windows game).
pub fn app_for(name: &str) -> Option<(&'static str, bool)> {
    match plain(name).as_str() {
        "minecraft" | "minecraftjavaedition" => Some(("minecraft-launcher", true)),
        "roblox" => Some(("sober", false)),
        _ => None,
    }
}

/// What the remarks ask for.
fn asked(notes: &[String]) -> Option<Way> {
    let all = notes.join("\n").to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| all.contains(w));
    let word = |w: &str| all.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
    if has(&["%command%", "launch option", "launch parameter", "proton_", "winedlloverrides"]) {
        Some(Way::Line)
    } else if all.contains("proton") && (word("ge") || has(&["experimental", "glorious", "hotfix", "bleeding"])) {
        Some(Way::Proton)
    } else {
        has(&["require", "need to", "needs ", "must be"]).then_some(Way::Remark)
    }
}

pub fn judge(name: &str, e: Option<&Entry>) -> Verdict {
    let refused = e.is_some_and(|e| matches!(e.status, Status::Broken | Status::Denied));
    if has_guide(name) && !refused {
        return Verdict::Setting(Way::Guide);
    }
    match app_for(name) {
        Some((_, true)) => return Verdict::Works,
        Some((_, false)) => return Verdict::Setting(Way::App),
        None => {}
    }
    match e.map(|e| (e.status, asked(&e.notes))) {
        Some((Status::Supported | Status::Running, None)) => Verdict::Works,
        Some((Status::Supported | Status::Running, Some(w))) => Verdict::Setting(w),
        Some((Status::Broken | Status::Denied | Status::Planned, _)) => Verdict::NotOnline,
        Some((Status::Other, _)) | None => Verdict::Unknown,
    }
}

#[derive(Debug, Clone, Default)]
pub struct Table {
    /// when it was downloaded (Unix seconds)
    pub fetched: i64,
    games: Vec<Entry>,
    by_id: HashMap<u32, usize>,
    by_name: HashMap<String, usize>,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    schema: u32,
    source: String,
    licence: String,
    fetched: i64,
    games: Vec<Entry>,
}

/// Why there is no new table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// no curl on this PC
    NoCurl,
    Offline,
    /// the server answered with something else (its words, for the details)
    Server(String),
    /// what came is not the table
    Strange,
    /// it could not be kept
    Disk(String),
}

fn line(s: &str, most: usize) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(most).collect::<String>().trim().to_string()
}

/// `2026-12-03T02:13:03…` → `2026-12-03`
fn day(s: &str) -> String {
    let b = s.as_bytes();
    let ok = b.len() >= 10 && b[..10].iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() });
    if ok { s[..10].to_string() } else { String::new() }
}

/// One game of the table; None when it has no name or no status. Fields that came later or are of
/// another kind do no harm.
fn entry(v: &Value) -> Option<Entry> {
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    let name = line(text("name"), 200);
    if name.is_empty() || text("status").is_empty() {
        return None;
    }
    let steam = v.get("storeIds").and_then(|s| s.get("steam")).and_then(|s| s.as_u64().and_then(|n| n.try_into().ok()).or_else(|| s.as_str()?.trim().parse().ok()));
    let list = |k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let slug = text("slug");
    Some(Entry {
        name,
        steam,
        slug: if slug.len() <= 120 && slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { slug.to_string() } else { String::new() },
        status: Status::of(text("status")),
        anticheats: list("anticheats").iter().filter_map(Value::as_str).map(|s| line(s, 60)).filter(|s| !s.is_empty()).collect(),
        // (each is the remark and where it is from)
        notes: list("notes").iter().filter_map(|n| n.as_str().or_else(|| n.get(0)?.as_str())).map(|s| line(s, 400)).filter(|s| !s.is_empty()).take(6).collect(),
        changed: day(text("dateChanged")),
    })
}

impl Table {
    fn made(games: Vec<Entry>, fetched: i64) -> Table {
        let mut t = Table { fetched, ..Default::default() };
        for (i, g) in games.iter().enumerate() {
            if let Some(id) = g.steam {
                t.by_id.entry(id).or_insert(i);
            }
            let n = plain(&g.name);
            if !n.is_empty() {
                t.by_name.entry(n).or_insert(i);
            }
        }
        t.games = games;
        t
    }

    /// The downloaded file; `least`: with fewer games it is not the table.
    pub fn parse(bytes: &[u8], fetched: i64, least: usize) -> Option<Table> {
        let v: Vec<Value> = serde_json::from_slice(bytes).ok()?;
        let games: Vec<Entry> = v.iter().filter_map(entry).collect();
        (games.len() >= least.max(1)).then(|| Table::made(games, fetched))
    }

    pub fn len(&self) -> usize {
        self.games.len()
    }

    pub fn is_empty(&self) -> bool {
        self.games.is_empty()
    }

    /// A game of Steam: by its number, else by its very name where the table has no number for it.
    pub fn steam(&self, id: u32, name: &str) -> Option<&Entry> {
        let by_name = || self.by_name.get(&plain(name)).map(|i| &self.games[*i]).filter(|e| e.steam.is_none());
        self.by_id.get(&id).map(|i| &self.games[*i]).or_else(by_name)
    }

    /// Games with this in their name, the ones that begin with it first.
    pub fn search(&self, typed: &str, most: usize) -> Vec<&Entry> {
        let q = plain(typed);
        if q.is_empty() {
            return vec![];
        }
        let mut v: Vec<(usize, &Entry)> = self
            .games
            .iter()
            .filter_map(|g| {
                let n = plain(&g.name);
                let short: String = g.name.split_whitespace().filter_map(|w| w.chars().find(|c| c.is_alphanumeric())).flat_map(char::to_lowercase).collect();
                let rank = if n == q { 0 } else if n.starts_with(&q) { 1 } else if q.chars().count() > 1 && short == q { 2 } else if n.contains(&q) { 3 } else { return None };
                Some((rank, g))
            })
            .collect();
        v.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
        v.into_iter().take(most).map(|x| x.1).collect()
    }

    pub fn days(&self, now: i64) -> i64 {
        ((now - self.fetched) / 86_400).max(0)
    }

    pub fn is_old(&self, now: i64) -> bool {
        self.days(now) > OLD_DAYS
    }

    /// The copy on this PC (none, or one that cannot be read: it is downloaded again).
    pub fn kept() -> Option<Table> {
        Table::from_kept(&std::fs::read(file()).ok()?)
    }

    fn from_kept(bytes: &[u8]) -> Option<Table> {
        let k: Kept = serde_json::from_slice(bytes).ok()?;
        (k.schema == SCHEMA && !k.games.is_empty()).then(|| Table::made(k.games, k.fetched))
    }

    fn to_kept(&self) -> Vec<u8> {
        let k = Kept { schema: SCHEMA, source: SITE.into(), licence: "MIT, (c) 2021 Starz0r, Curve".into(), fetched: self.fetched, games: self.games.clone() };
        serde_json::to_vec(&k).unwrap_or_default()
    }

    /// Keep it: whole or not at all.
    fn keep(&self) -> std::io::Result<()> {
        let f = file();
        let new = f.with_extension(format!("new-{}", std::process::id()));
        std::fs::write(&new, self.to_kept()).and_then(|()| std::fs::rename(&new, &f)).inspect_err(|_| {
            let _ = std::fs::remove_file(&new);
        })
    }
}

fn file() -> PathBuf {
    crate::ttest::cache_dir().join("anticheat.json")
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The arguments: the address and nothing about the person or the PC. (`-q`: no settings file, which
/// could add a name; no redirects.)
fn curl_args() -> [&'static str; 11] {
    ["-q", "-fsS", "--proto", "=https", "--connect-timeout", "10", "--max-time", "60", "--user-agent", "curl", URL]
}

/// Download the table and keep it. Only after the person pressed the button that says so.
/// ANDALUS_CENTER_AC_TABLE=<file> stands in for the internet, `offline` for none (tests).
pub fn download() -> Result<Table, Fail> {
    if let Ok(f) = std::env::var("ANDALUS_CENTER_AC_TABLE") {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let b = std::fs::read(f).map_err(|_| Fail::Offline)?;
        let t = Table::parse(&b, now(), 1).ok_or(Fail::Strange)?;
        t.keep().map_err(|e| Fail::Disk(e.to_string()))?;
        return Ok(t);
    }
    let mut c = Command::new("curl").args(curl_args()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_| Fail::NoCurl)?;
    let mut body = vec![];
    let whole = c.stdout.take().is_some_and(|o| o.take(MOST + 1).read_to_end(&mut body).is_ok());
    if body.len() as u64 > MOST {
        let _ = c.kill();
        let _ = c.wait();
        return Err(Fail::Strange);
    }
    let mut said = String::new();
    if let Some(e) = c.stderr.take() {
        let _ = e.take(2000).read_to_string(&mut said);
    }
    let st = c.wait().map_err(|e| Fail::Server(e.to_string()))?;
    match st.code() {
        Some(0) if whole => {}
        // an answer that is a refusal, a broken certificate; everything else is the way there
        Some(22 | 35 | 51 | 58..=60) => return Err(Fail::Server(line(&said, 300))),
        _ => return Err(Fail::Offline),
    }
    let t = Table::parse(&body, now(), LEAST).ok_or(Fail::Strange)?;
    t.keep().map_err(|e| Fail::Disk(e.to_string()))?;
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The form of the real table, written by hand.
    const SAMPLE: &str = r#"[
      {"url":"","name":"Fortnite","logo":"","native":false,"status":"Running","reference":"","anticheats":["Easy Anti-Cheat"],"notes":[["Requires Secure Boot",""],["x",null]],"updates":[{"name":"a","date":"b","reference":""}],"storeIds":{"epic":{"namespace":"fn","slug":"fortnite"}},"slug":"fortnite","dateChanged":"2026-12-03T02:13:03.0000000-05:00"},
      {"name":"Apex Legends","status":"Denied","anticheats":["Easy Anti-Cheat"],"notes":[],"storeIds":{"steam":"1172470"},"slug":"apex-legends","dateChanged":"2024-11-01T00:00:00.000Z"},
      {"name":"Halo Infinite","status":"Supported","notes":[["Requires Patched Mesa & Proton GE",""]],"storeIds":{"steam":1240440},"slug":"halo infinite/..","dateChanged":"soon"},
      {"name":"Tom Clancy's Rainbow Six® Siege","status":"Denied","storeIds":{"steam":"359550"}},
      {"name":"War Thunder","status":"Supported","storeIds":{"steam":"236390"}},
      {"name":"New World","status":"Supported","storeIds":{}},
      {"name":"Escape from Tarkov","status":"Planned"},
      {"name":"Later Game","status":"Something new","storeIds":7,"notes":"?"},
      {"name":"","status":"Running"}, 5, null, {"status":"Running"}
    ]"#;

    fn t() -> Table {
        Table::parse(SAMPLE.as_bytes(), 1_000_000, 1).unwrap()
    }

    #[test]
    fn the_table_is_read_and_strange_entries_are_left_out() {
        let t = t();
        assert_eq!(t.len(), 8);
        let f = &t.search("fortnite", 5)[0];
        assert_eq!((f.changed.as_str(), f.notes.len(), f.slug.as_str()), ("2026-12-03", 2, "fortnite"));
        let h = t.steam(1240440, "").unwrap();
        assert_eq!((h.slug.as_str(), h.changed.as_str()), ("", ""), "no address and no date from strange words");
        for bad in ["", "<html>", "{}", "[]", "[1,2]", "[{\"name\":\"x\""] {
            assert!(Table::parse(bad.as_bytes(), 0, 1).is_none(), "{bad}");
        }
        assert!(Table::parse(SAMPLE.as_bytes(), 0, LEAST).is_none(), "far too small to be the table");
    }

    #[test]
    fn a_game_is_found_by_its_number_then_by_its_name() {
        let t = t();
        assert_eq!(t.steam(359550, "whatever").unwrap().status, Status::Denied);
        assert_eq!(t.steam(1063730, "New World").unwrap().status, Status::Supported);
        // the same name, but the table says it is another game
        assert!(t.steam(999, "War Thunder").is_none());
        assert!(t.steam(1, "ウマ娘").is_none() && t.steam(1, "™").is_none());
        let names = |q: &str| t.search(q, 9).iter().map(|e| e.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("rainbow six siege"), ["Tom Clancy's Rainbow Six® Siege"]);
        assert_eq!(names("wa"), ["War Thunder"]);
        assert_eq!(names("eft"), ["Escape from Tarkov"]);
        assert!(names("  ").is_empty() && names("::").is_empty());
    }

    #[test]
    fn the_answer_says_no_more_than_is_known() {
        let t = t();
        let of = |n: &str| judge(n, t.search(n, 1).first().copied());
        assert_eq!(of("Fortnite"), Verdict::Setting(Way::Guide));
        assert_eq!(of("Apex Legends"), Verdict::NotOnline);
        assert_eq!(of("Halo Infinite"), Verdict::Setting(Way::Proton));
        assert_eq!(of("War Thunder"), Verdict::Works);
        assert_eq!(of("Escape from Tarkov"), Verdict::NotOnline, "announced is not there");
        assert_eq!(of("Later Game"), Verdict::Unknown);
        assert_eq!(judge("Stardew Valley", None), Verdict::Unknown);
        // our guide needs no table, and is not offered against it
        assert_eq!(judge("FORTNITE", None), Verdict::Setting(Way::Guide));
        let no = Entry { status: Status::Denied, ..t.search("fortnite", 1)[0].clone() };
        assert_eq!(judge("Fortnite", Some(&no)), Verdict::NotOnline);
        let asks = |s: &str| asked(&[s.to_string()]);
        assert_eq!(asks("Use PROTON_USE_WINED3D=1 %command%"), Some(Way::Line));
        assert_eq!(asks("Requires Proton Experimental"), Some(Way::Proton));
        assert_eq!(asks("Requires joining the beta"), Some(Way::Remark));
        assert_eq!(asks("Works on Steam Deck. Proton is great, edge cases remain"), None);
    }

    #[test]
    fn the_kept_copy_has_its_date_and_source() {
        let k = t().to_kept();
        let back = Table::from_kept(&k).unwrap();
        assert_eq!((back.len(), back.fetched), (8, 1_000_000));
        assert_eq!(back.steam(1172470, "").unwrap().status, Status::Denied);
        assert!(String::from_utf8(k).unwrap().contains("MIT"));
        assert!(Table::from_kept(b"{\"schema\":1").is_none());
        assert!(Table::from_kept(br#"{"schema":2,"source":"","licence":"","fetched":1,"games":[]}"#).is_none());
        let day = 86_400;
        assert!(!back.is_old(1_000_000 + 60 * day) && back.is_old(1_000_000 + 61 * day));
        assert_eq!(back.days(5), 0, "a clock that went back");
    }

    #[test]
    fn nothing_about_the_person_is_sent() {
        let a = curl_args();
        assert_eq!(a[0], "-q", "first, or curl reads the person's settings");
        assert_eq!(a.iter().filter(|x| x.contains("://")).collect::<Vec<_>>(), [&URL]);
        assert!(!URL.contains('?') && !a.iter().any(|x| x.starts_with("-d") || x.starts_with("-H") || x.contains("cookie")));
    }
}
