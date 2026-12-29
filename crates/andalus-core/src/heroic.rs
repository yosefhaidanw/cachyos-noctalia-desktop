//! The games Heroic has installed on this PC (Epic, GOG, Amazon, and those added by hand), read
//! from the files Heroic keeps of them. Read only.
//!
//! Heroic keeps its sign-ins in the same folder. The files read here are named one by one in
//! [`FILES`], and [`read`] opens nothing that is not in that list.
//!
//! The form of the files: Heroic 2.22's own code (legendary's `installed.json` is a table by the
//! game's name, Heroic's stores have a list under "library", "games" or "installed").
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shop {
    Epic,
    Gog,
    Amazon,
    /// added to Heroic by hand
    Own,
}

impl Shop {
    /// Its name in Heroic's own addresses (`heroic://launch/<this>/<game>`).
    pub fn runner(self) -> &'static str {
        match self {
            Shop::Epic => "legendary",
            Shop::Gog => "gog",
            Shop::Amazon => "nile",
            Shop::Own => "sideload",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub shop: Shop,
    /// Heroic's name for it
    pub id: String,
    pub name: String,
    pub folder: PathBuf,
    /// the addresses its upright picture may have: Heroic keeps each under the SHA-256 of it ([`picture`])
    pub art: Vec<String>,
    /// when it was last played (Unix seconds; 0: not known)
    pub played: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Library {
    pub games: Vec<Game>,
    /// files that are there and could not be read
    pub broken: usize,
}

const EPIC: &str = "legendaryConfig/legendary/installed.json";
const EPIC_ALL: &str = "store_cache/legendary_library.json";
const GOG: &str = "gog_store/installed.json";
const GOG_ALL: &str = "store_cache/gog_library.json";
const AMAZON: &str = "nile_config/nile/installed.json";
const AMAZON_ALL: &str = "store_cache/nile_library.json";
const OWN: &str = "sideload_apps/library.json";
const PLAYED: &str = "store/timestamp.json";
/// Every file that is opened.
pub const FILES: [&str; 8] = [EPIC, EPIC_ALL, GOG, GOG_ALL, AMAZON, AMAZON_ALL, OWN, PLAYED];

/// A large library has some megabytes of descriptions.
const MOST: u64 = 48 << 20;
/// More games than anyone has.
const GAMES: usize = 5000;

/// Where Heroic keeps its things: the package, the Flatpak.
fn roots(home: &Path) -> Vec<PathBuf> {
    [".config/heroic", ".var/app/com.heroicgameslauncher.hgl/config/heroic"].iter().map(|d| home.join(d)).filter(|d| d.is_dir()).collect()
}

struct Files<'a> {
    root: &'a Path,
    broken: usize,
}

impl Files<'_> {
    fn read(&mut self, file: &'static str) -> Value {
        let p = self.root.join(file);
        if !FILES.contains(&file) || !std::fs::metadata(&p).is_ok_and(|m| m.is_file()) {
            return Value::Null;
        }
        let mut b = vec![];
        let whole = std::fs::File::open(&p).and_then(|f| f.take(MOST + 1).read_to_end(&mut b)).is_ok() && b.len() as u64 <= MOST;
        // (Heroic empties a file before it writes it anew)
        match serde_json::from_slice(&b) {
            Ok(v) if whole => v,
            _ if whole && b.is_empty() => Value::Null,
            _ => {
                self.broken += 1;
                Value::Null
            }
        }
    }
}

fn text(v: &Value, k: &str) -> String {
    let s: String = v.get(k).and_then(Value::as_str).unwrap_or_default().chars().map(|c| if c.is_control() { ' ' } else { c }).take(400).collect();
    s.trim().to_string()
}

fn yes(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten().take(GAMES)
}

/// What a store file says of its games, by Heroic's name for them.
fn known(v: &Value) -> BTreeMap<String, &Value> {
    let all = v.get("library").or(v.get("games")).unwrap_or(&Value::Null);
    list(all).map(|g| (text(g, "app_name"), g)).filter(|(id, _)| !id.is_empty()).collect()
}

/// 2026-12-29T18:30:00.000Z in seconds.
fn seconds(t: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| t.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    if !(1970..3000).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(crate::times::days(y, m, d) * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60)
}

/// The addresses under which Heroic may have kept the picture (`getImageFormatting` in its code).
fn art(shop: Shop, info: Option<&Value>) -> Vec<String> {
    let Some(a) = info.map(|i| text(i, "art_square")).filter(|a| a.starts_with("http")) else { return vec![] };
    if shop == Shop::Epic { vec![format!("{a}?h=800&resize=1&w=600"), format!("{a}?h=400&resize=1&w=300"), a] } else { vec![a] }
}

fn one_root(root: &Path, lib: &mut Library) {
    let mut f = Files { root, broken: 0 };
    let played = f.read(PLAYED);
    let mut add = |shop: Shop, id: String, name: String, folder: String, info: Option<&Value>| {
        let name = if name.is_empty() { info.map(|i| text(i, "title")).unwrap_or_default() } else { name };
        if id.is_empty() || name.is_empty() || lib.games.iter().any(|g| g.shop == shop && g.id == id) {
            return;
        }
        let at = played.get(&id).map(|p| text(p, "lastPlayed")).and_then(|t| seconds(&t)).unwrap_or(0);
        lib.games.push(Game { shop, name, folder: folder.into(), art: art(shop, info), played: at, id });
    };
    let (here, all) = (f.read(EPIC), f.read(EPIC_ALL));
    let all = known(&all);
    for (key, g) in here.as_object().into_iter().flatten().take(GAMES).filter(|(_, g)| !yes(g, "is_dlc")) {
        add(Shop::Epic, key.clone(), text(g, "title"), text(g, "install_path"), all.get(key).copied());
    }
    let (here, all) = (f.read(GOG), f.read(GOG_ALL));
    let all = known(&all);
    for g in list(here.get("installed").unwrap_or(&Value::Null)).filter(|g| !yes(g, "is_dlc")) {
        let id = text(g, "appName");
        let info = all.get(&id).copied();
        add(Shop::Gog, id, String::new(), text(g, "install_path"), info);
    }
    let (here, all) = (f.read(AMAZON), f.read(AMAZON_ALL));
    let all = known(&all);
    for g in list(&here) {
        let id = text(g, "id");
        let info = all.get(&id).copied();
        add(Shop::Amazon, id, String::new(), text(g, "path"), info);
    }
    let own = f.read(OWN);
    for g in list(own.get("games").unwrap_or(&Value::Null)) {
        add(Shop::Own, text(g, "app_name"), text(g, "title"), text(g, "folder_name"), Some(g));
    }
    lib.broken += f.broken;
}

pub fn read(home: &Path) -> Library {
    let mut lib = Library::default();
    for r in roots(home) {
        one_root(&r, &mut lib);
    }
    lib.games.sort_by_cached_key(|g| g.name.to_lowercase());
    lib
}

/// The picture Heroic has kept under this SHA-256 (64 digits, small letters).
pub fn picture(home: &Path, sha256: &str) -> Option<PathBuf> {
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    roots(home).into_iter().map(|r| r.join("images-cache").join(sha256)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    fn put(p: PathBuf, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn full(root: &Path) {
        put(root.join(EPIC), r#"{"Quail":{"app_name":"Quail","title":"Hill Climb","install_path":"/g/Hill","is_dlc":false},"QuailMap":{"title":"Map pack","is_dlc":true},"Bad":7}"#);
        put(root.join(EPIC_ALL), r#"{"library":[{"app_name":"Quail","title":"Hill Climb","art_square":"https://cdn.example/q.jpg"},{"app_name":"NotHere","title":"Not installed"}]}"#);
        put(root.join(GOG), r#"{"installed":[{"appName":"1207","install_path":"/g/Witch","platform":"windows"},{"appName":"9","install_path":"/g/x"}]}"#);
        put(root.join(GOG_ALL), r#"{"games":[{"app_name":"1207","title":"A Witch's\nTale","art_square":"https://img.example/w.jpg"}]}"#);
        put(root.join(AMAZON), r#"[{"id":"amzn1.x","path":"/g/Puzzle"}]"#);
        put(root.join(AMAZON_ALL), r#"{"library":[{"app_name":"amzn1.x","title":"Puzzle"}]}"#);
        put(root.join(OWN), r#"{"games":[{"app_name":"abc","title":"لعبتي","art_square":"file:///x.png","folder_name":"/g/own"}]}"#);
        put(root.join(PLAYED), r#"{"1207":{"firstPlayed":"2026-01-01T00:00:00.000Z","lastPlayed":"2026-12-29T18:30:00.000Z"},"Quail":{"lastPlayed":""}}"#);
    }

    #[test]
    fn every_shop_in_one_list() {
        let h = Scratch::new("heroic");
        assert_eq!(read(&h), Library::default(), "no Heroic");
        full(&h.join(".config/heroic"));
        let l = read(&h);
        assert_eq!(l.games.iter().map(|g| (g.shop, g.name.as_str())).collect::<Vec<_>>(), [(Shop::Gog, "A Witch's Tale"), (Shop::Epic, "Hill Climb"), (Shop::Amazon, "Puzzle"), (Shop::Own, "لعبتي")]);
        assert_eq!(l.broken, 0);
        assert_eq!(l.games[0].played, 1_798_569_000);
        assert_eq!((l.games[1].played, l.games[1].art.len(), l.games[3].art.len()), (0, 3, 0));
        assert_eq!(l.games[1].art[1], "https://cdn.example/q.jpg?h=400&resize=1&w=300");
        // the Flatpak beside it: no game twice
        full(&h.join(".var/app/com.heroicgameslauncher.hgl/config/heroic"));
        assert_eq!(read(&h).games.len(), 4);
    }

    #[test]
    fn broken_files_give_no_games_and_no_fall() {
        let h = Scratch::new("heroic-broken");
        let root = h.join(".config/heroic");
        for bad in ["", "{", "[]", "7", "{\"installed\":{}}", "{\"games\":[1,{}]}", "null"] {
            for f in FILES {
                put(root.join(f), bad);
            }
            let l = read(&h);
            assert!(l.games.is_empty(), "{bad}");
            assert_eq!(l.broken, if bad == "{" { FILES.len() } else { 0 }, "{bad}");
        }
        std::fs::remove_file(root.join(GOG)).unwrap();
        std::fs::create_dir(root.join(GOG)).unwrap();
        assert!(read(&h).games.is_empty());
    }

    /// Heroic's sign-ins are in user.json (Epic, Amazon) and in config.json of its shop folders.
    #[test]
    fn no_file_with_a_sign_in_is_named_here() {
        for f in FILES {
            let name = f.rsplit('/').next().unwrap();
            assert!(["installed.json", "legendary_library.json", "gog_library.json", "nile_library.json", "library.json", "timestamp.json"].contains(&name), "{f}");
        }
        let code = include_str!("heroic.rs").split("mod tests").next().unwrap();
        let said: Vec<&str> = code.split('"').skip(1).step_by(2).filter(|s| s.contains(".json")).collect();
        assert_eq!(said, FILES, "every file name in the code is in the list");
        for secret in ["user.json\"", "config.json\"", "zoom", "token", "read_dir"] {
            assert!(!code.contains(secret), "{secret}");
        }
    }

    #[test]
    fn a_picture_is_only_looked_for_by_its_number() {
        let h = Scratch::new("heroic-pic");
        let sha = "ab".repeat(32);
        put(h.join(".config/heroic/images-cache").join(&sha), "x");
        assert!(picture(&h, &sha).is_some());
        assert!(picture(&h, "../../secret").is_none() && picture(&h, &"/".repeat(64)).is_none());
    }

    #[test]
    fn dates() {
        assert_eq!(seconds("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(seconds("2024-02-29T12:00:00.000Z"), Some(1_709_208_000));
        assert!(seconds("").is_none() && seconds("yesterday at noon").is_none() && seconds("٢٠٢٦-١٢").is_none());
    }
}
