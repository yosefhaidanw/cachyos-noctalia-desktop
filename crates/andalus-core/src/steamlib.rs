//! The games Steam has installed on this PC, read from its own files: `libraryfolders.vdf` names
//! the library folders, each game has an `appmanifest_<number>.acf`. The native Steam and the one
//! from Flatpak. Read only: nothing is ever written there.
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Steam's text format ("key" "value", "key" { … }), as far as these files use it.
#[derive(Debug, Clone, PartialEq)]
pub enum Vdf {
    Text(String),
    /// in the order of the file
    Map(Vec<(String, Vdf)>),
}

impl Vdf {
    /// A key's value (Steam does not mind upper and lower case).
    pub fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Map(m) => m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            Vdf::Text(_) => None,
        }
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(Vdf::Text(t)) => Some(t),
            _ => None,
        }
    }
}

enum Token {
    Text(String),
    Open,
    Close,
}

struct Reader<'a> {
    rest: std::iter::Peekable<std::str::Chars<'a>>,
}

impl Reader<'_> {
    /// The next word or bracket; None at the end; an error for a text that never ends.
    fn next(&mut self) -> Result<Option<Token>, &'static str> {
        loop {
            match self.rest.next() {
                None => return Ok(None),
                Some(c) if c.is_whitespace() || c == '\u{feff}' => {}
                Some('/') if self.rest.peek() == Some(&'/') => {
                    while self.rest.next_if(|c| *c != '\n').is_some() {}
                }
                Some('{') => return Ok(Some(Token::Open)),
                Some('}') => return Ok(Some(Token::Close)),
                Some('"') => {
                    let mut s = String::new();
                    loop {
                        match self.rest.next() {
                            None => return Err("a text does not end"),
                            Some('"') => return Ok(Some(Token::Text(s))),
                            Some('\\') => match self.rest.next() {
                                Some('n') => s.push('\n'),
                                Some('t') => s.push('\t'),
                                Some(c) => s.push(c),
                                None => return Err("a text does not end"),
                            },
                            Some(c) => s.push(c),
                        }
                    }
                }
                Some(c) => {
                    let mut s = String::from(c);
                    while let Some(c) = self.rest.next_if(|c| !c.is_whitespace() && !matches!(c, '{' | '}' | '"')) {
                        s.push(c);
                    }
                    return Ok(Some(Token::Text(s)));
                }
            }
        }
    }

    fn map(&mut self, depth: usize) -> Result<Vdf, &'static str> {
        // (these files have three levels)
        if depth > 32 {
            return Err("too deep");
        }
        let mut m = vec![];
        loop {
            let key = match self.next()? {
                Some(Token::Text(k)) => k,
                Some(Token::Close) if depth > 0 => return Ok(Vdf::Map(m)),
                None if depth == 0 => return Ok(Vdf::Map(m)),
                None => return Err("the file is cut off"),
                Some(_) => return Err("a bracket without a name"),
            };
            let v = match self.next()? {
                Some(Token::Text(v)) => Vdf::Text(v),
                Some(Token::Open) => self.map(depth + 1)?,
                _ => return Err("a name without a value"),
            };
            m.push((key, v));
        }
    }
}

pub fn parse(text: &str) -> Result<Vdf, &'static str> {
    Reader { rest: text.chars().peekable() }.map(0)
}

/// A manifest is a few kilobytes; what is much larger is not one.
const MOST: u64 = 4 << 20;

fn read(p: &Path) -> Option<String> {
    // (never a pipe or a device that would keep us waiting)
    if !std::fs::metadata(p).ok()?.is_file() {
        return None;
    }
    let mut b = vec![];
    std::fs::File::open(p).ok()?.take(MOST + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 <= MOST).then(|| String::from_utf8_lossy(&b).into_owned())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Game {
    /// Steam's number for it
    pub id: u32,
    pub name: String,
    /// Proton has made a folder for it here: it was started at least once with Proton
    pub tried: bool,
    /// where it lies
    pub folder: PathBuf,
    /// Proton's folder for it (there when `tried`)
    pub compat: PathBuf,
    /// when it was last played (Unix seconds; 0: never, or Steam does not say)
    pub played: i64,
}

/// A game someone added to Steam by hand ("non-Steam game").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub id: u32,
    pub name: String,
    pub exe: PathBuf,
    pub compat: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Library {
    /// Steam has been started on this PC (else there is nothing to read)
    pub steam: bool,
    /// somebody has signed in there: Steam made a folder for the account. (Only the folder's name is
    /// looked at; what is in it, and Steam's lists of accounts, are not opened.)
    pub signed_in: bool,
    pub games: Vec<Game>,
    /// files that could not be read as a game
    pub broken: usize,
    /// library folders that are not there now (a disk that is not connected)
    pub away: usize,
}

const FLATPAK: &str = ".var/app/com.valvesoftware.Steam";

/// Where Steam keeps its things, with the home folder that Steam itself sees there.
fn roots(home: &Path) -> Vec<(PathBuf, Option<PathBuf>)> {
    let flat = home.join(FLATPAK);
    let mut out: Vec<(PathBuf, Option<PathBuf>)> = vec![];
    for (p, inside) in [
        (home.join(".local/share/Steam"), None),
        (home.join(".steam/steam"), None),
        (home.join(".steam/root"), None),
        (flat.join(".local/share/Steam"), Some(flat.clone())),
        (flat.join("data/Steam"), Some(flat.clone())),
        (home.join("snap/steam/common/.local/share/Steam"), None),
    ] {
        // (.steam/steam is a link to the first one)
        let Ok(p) = p.canonicalize() else { continue };
        if p.join("steamapps").is_dir() && !out.iter().any(|(q, _)| *q == p) {
            out.push((p, inside));
        }
    }
    out
}

/// The library folders a `libraryfolders.vdf` names: today's form, and the one before 2021.
fn folders(v: &Vdf) -> Vec<String> {
    let Some(Vdf::Map(m)) = v.get("libraryfolders") else { return vec![] };
    m.iter()
        .filter(|(k, _)| k.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|(_, v)| match v {
            Vdf::Text(p) => Some(p.clone()),
            v => v.text("path").map(str::to_string),
        })
        .filter(|p| p.starts_with('/'))
        .collect()
}

/// Steam's own helpers, which lie among the games.
fn is_tool(id: u32, name: &str) -> bool {
    [228980, 3086180].contains(&id) || name.starts_with("Steam Linux Runtime") || name.starts_with("Steamworks Common") || name.starts_with("Proton ") && name[7..].starts_with(|c: char| c.is_ascii_digit()) || ["Proton Experimental", "Proton Hotfix", "Proton Next"].iter().any(|p| name.starts_with(p)) || name.starts_with("Proton EasyAntiCheat") || name.starts_with("Proton BattlEye")
}

fn manifest(text: &str) -> Option<Game> {
    let v = parse(text).ok()?;
    let a = v.get("AppState")?;
    let id = a.text("appid")?.trim().parse().ok().filter(|i| *i > 0)?;
    // (a name is one line, whatever is in the file)
    let name: String = a.text("name")?.chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect();
    let name = name.trim().to_string();
    // (one folder's name: nothing that leads elsewhere)
    let dir = a.text("installdir").filter(|d| !d.is_empty() && *d != ".." && !d.contains('/')).unwrap_or_default();
    let played = a.text("LastPlayed").and_then(|t| t.trim().parse().ok()).filter(|t| *t > 0).unwrap_or(0);
    (!name.is_empty()).then_some(Game { id, name, folder: dir.into(), played, ..Default::default() })
}

pub fn read_home(home: &Path) -> Library {
    let mut lib = Library::default();
    let mut games: BTreeMap<u32, Game> = BTreeMap::new();
    let mut done: Vec<PathBuf> = vec![];
    for (root, inside) in roots(home) {
        lib.steam = true;
        lib.signed_in |= std::fs::read_dir(root.join("userdata")).is_ok_and(|d| d.flatten().any(|e| e.file_name().to_str().is_some_and(|n| n != "0" && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))));
        let mut dirs = vec![root.clone()];
        for f in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
            let Some(v) = read(&root.join(f)).and_then(|t| parse(&t).ok()) else { continue };
            for p in folders(&v) {
                let p = PathBuf::from(p);
                // the Flatpak has a home folder of its own under the name of the real one
                let own = inside.as_ref().and_then(|i| p.strip_prefix(home).ok().map(|r| i.join(r))).filter(|q| q.is_dir());
                dirs.push(own.unwrap_or(p));
            }
        }
        for d in dirs {
            let apps = d.join("steamapps");
            let Ok(real) = apps.canonicalize() else {
                if !done.contains(&apps) {
                    lib.away += 1;
                    done.push(apps);
                }
                continue;
            };
            if done.contains(&real) {
                continue;
            }
            for e in std::fs::read_dir(&real).into_iter().flatten().flatten() {
                let n = e.file_name();
                let n = n.to_string_lossy();
                if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
                    continue;
                }
                match read(&e.path()).as_deref().and_then(manifest) {
                    Some(g) if is_tool(g.id, &g.name) => {}
                    Some(mut g) => {
                        g.compat = real.join(format!("compatdata/{}", g.id));
                        g.tried = g.compat.join("pfx").is_dir();
                        if !g.folder.as_os_str().is_empty() {
                            g.folder = real.join("common").join(&g.folder);
                        }
                        let had = games.entry(g.id).or_insert_with(|| g.clone());
                        let played = had.played.max(g.played);
                        if g.tried && !had.tried {
                            *had = g;
                        }
                        had.played = played;
                    }
                    None => lib.broken += 1,
                }
            }
            done.push(real);
        }
    }
    lib.games = games.into_values().collect();
    lib
}

/// `shortcuts.vdf` is Steam's other form: a byte for the kind, the key, the value.
fn binary(b: &mut &[u8], depth: usize) -> Option<Vec<(String, Vdf)>> {
    fn word(b: &mut &[u8]) -> Option<String> {
        let i = b.iter().position(|c| *c == 0)?;
        let s = String::from_utf8_lossy(&b[..i]).into_owned();
        *b = &b[i + 1..];
        Some(s)
    }
    let mut m = vec![];
    while let Some((kind, rest)) = b.split_first() {
        *b = rest;
        if *kind == 8 {
            return Some(m);
        }
        let key = word(b)?;
        let v = match kind {
            0 if depth < 8 => Vdf::Map(binary(b, depth + 1)?),
            1 => Vdf::Text(word(b)?),
            2 => {
                let (n, rest) = b.split_first_chunk::<4>()?;
                *b = rest;
                Vdf::Text(u32::from_le_bytes(*n).to_string())
            }
            _ => return None,
        };
        m.push((key, v));
    }
    (depth == 0).then_some(m)
}

/// The games added by hand that Proton has made a folder for.
pub fn shortcuts(home: &Path) -> Vec<Shortcut> {
    let mut out: Vec<Shortcut> = vec![];
    for (root, _) in roots(home) {
        for u in std::fs::read_dir(root.join("userdata")).into_iter().flatten().flatten() {
            let p = u.path().join("config/shortcuts.vdf");
            if !std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() <= MOST) {
                continue;
            }
            let Ok(b) = std::fs::read(&p) else { continue };
            let Some(Vdf::Map(l)) = binary(&mut b.as_slice(), 0).and_then(|m| m.into_iter().next()).map(|m| m.1) else { continue };
            for (_, s) in l {
                let Some(id) = s.text("appid").and_then(|i| i.parse().ok()).filter(|i| *i > 0) else { continue };
                let name: String = s.text("AppName").unwrap_or_default().chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect();
                let compat = root.join(format!("steamapps/compatdata/{id}"));
                if !name.trim().is_empty() && compat.join("pfx").is_dir() && !out.iter().any(|o| o.id == id) {
                    out.push(Shortcut { id, name: name.trim().into(), exe: s.text("Exe").unwrap_or_default().trim_matches('"').into(), compat });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    fn put(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn game(dir: &Path, id: u32, name: &str) {
        put(&dir.join(format!("steamapps/appmanifest_{id}.acf")), &format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"UserConfig\"\n\t{{\n\t}}\n}}\n"));
    }

    fn names(l: &Library) -> Vec<&str> {
        l.games.iter().map(|g| g.name.as_str()).collect()
    }

    #[test]
    fn several_folders_and_the_flatpak() {
        let h = Scratch::new("steam");
        let (steam, second) = (h.join(".local/share/Steam"), h.join("disk/Games"));
        game(&steam, 730, "Counter-Strike 2");
        game(&steam, 1493710, "Proton Experimental");
        game(&steam, 1628350, "Steam Linux Runtime 3.0 (sniper)");
        game(&second, 620, "Portal 2");
        game(&second, 730, "Counter-Strike 2");
        std::fs::create_dir_all(second.join("steamapps/compatdata/620/pfx")).unwrap();
        put(&steam.join("steamapps/libraryfolders.vdf"), &format!("\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\"\t\"{}\"\n}}\n\"1\"\n{{\n\"path\" \"{}\"\n\"apps\" {{ \"620\" \"1\" }}\n}}\n\"2\" {{ \"path\" \"/nowhere/at/all\" }}\n}}", steam.display(), second.display()));
        // the usual link to the same place: no game twice
        std::fs::create_dir_all(h.join(".steam")).unwrap();
        std::os::unix::fs::symlink(&steam, h.join(".steam/steam")).unwrap();
        // the Flatpak names its folder as it sees it
        let flat = h.join(FLATPAK).join(".local/share/Steam");
        game(&flat, 413150, "Stardew Valley");
        put(&flat.join("steamapps/libraryfolders.vdf"), &format!("\"LibraryFolders\" {{ \"contentstatsid\" \"-5\" \"0\" {{ \"path\" \"{}\" }} \"1\" \"{}\" }}", steam.display(), second.display()));
        let l = read_home(&h);
        assert_eq!(names(&l), ["Portal 2", "Counter-Strike 2", "Stardew Valley"]);
        assert_eq!((l.steam, l.broken, l.away), (true, 0, 1));
        assert!(l.games[0].tried && !l.games[1].tried);
    }

    #[test]
    fn a_broken_file_does_not_hide_the_others() {
        let h = Scratch::new("steam-broken");
        assert_eq!(read_home(&h), Library::default(), "no Steam");
        let steam = h.join(".local/share/Steam");
        std::fs::create_dir_all(steam.join("steamapps")).unwrap();
        assert_eq!(read_home(&h), Library { steam: true, ..Default::default() }, "Steam without a game");
        std::fs::create_dir_all(steam.join("userdata/0")).unwrap();
        assert!(!read_home(&h).signed_in, "nobody's folder");
        std::fs::create_dir_all(steam.join("userdata/1234")).unwrap();
        assert!(read_home(&h).signed_in);
        game(&steam, 10, "لعبة \\\"الفناء\\\" ウマ娘");
        for (id, t) in [(11, "\"AppState\" { \"appid\" \"11\" \"name\" \"Cut"), (12, ""), (13, "\"AppState\" { \"appid\" \"x\" \"name\" \"No number\" }"), (14, "\"AppState\" { \"appid\" \"14\" \"name\" \"  \" }")] {
            put(&steam.join(format!("steamapps/appmanifest_{id}.acf")), t);
        }
        put(&steam.join("steamapps/appmanifest_15.acf"), &"{".repeat(100_000));
        put(&steam.join("steamapps/appmanifest_16.acf"), &"\"a\" {".repeat(100_000));
        std::fs::write(steam.join("steamapps/appmanifest_17.acf"), [0xff, 0xfe, 0, 1]).unwrap();
        put(&steam.join("steamapps/libraryfolders.vdf"), "\"libraryfolders\" { \"0\"");
        let l = read_home(&h);
        assert_eq!(names(&l), ["لعبة \"الفناء\" ウマ娘"]);
        assert_eq!(l.broken, 7);
    }

    #[test]
    fn when_a_game_was_played() {
        let of = |t: &str| manifest(&format!("\"AppState\" {{ \"appid\" \"5\" \"name\" \"X\" {t} }}")).unwrap().played;
        assert_eq!((of("\"LastPlayed\" \"1798569000\""), of("\"LastPlayed\" \"0\""), of("\"LastPlayed\" \"soon\""), of("")), (1_798_569_000, 0, 0, 0));
        // the same game in two folders: the later day counts
        let h = Scratch::new("steam-played");
        let (steam, flat) = (h.join(".local/share/Steam"), h.join(FLATPAK).join(".local/share/Steam"));
        for (d, t) in [(&steam, 50), (&flat, 90)] {
            put(&d.join("steamapps/appmanifest_5.acf"), &format!("\"AppState\" {{ \"appid\" \"5\" \"name\" \"X\" \"LastPlayed\" \"{t}\" }}"));
        }
        assert_eq!(read_home(&h).games[0].played, 90);
    }

    #[test]
    fn games_added_by_hand() {
        let h = Scratch::new("steam-short");
        let steam = h.join(".local/share/Steam");
        for id in [2567791199u32, 5] {
            std::fs::create_dir_all(steam.join(format!("steamapps/compatdata/{id}/pfx"))).unwrap();
        }
        let one = |n: &str, id: u32, name: &str, exe: &str| [b"\0", n.as_bytes(), b"\0\x02appid\0", &id.to_le_bytes(), b"\x01AppName\0", name.as_bytes(), b"\0\x01Exe\0", exe.as_bytes(), b"\0\0tags\0\x08\x08"].concat();
        let all = [b"\0shortcuts\0".to_vec(), one("0", 2567791199, "My Game", "\"/g/My Game/run.exe\""), one("1", 9, "Native", "/usr/bin/x"), b"\x08\x08".to_vec()].concat();
        let p = steam.join("userdata/1/config/shortcuts.vdf");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, &all).unwrap();
        let l = shortcuts(&h);
        assert_eq!(l.iter().map(|s| (s.id, s.name.as_str(), s.exe.to_str().unwrap())).collect::<Vec<_>>(), [(2567791199, "My Game", "/g/My Game/run.exe")]);
        // cut anywhere: nothing falls over
        for n in 0..all.len() {
            std::fs::write(&p, &all[..n]).unwrap();
            let _ = shortcuts(&h);
        }
        std::fs::write(&p, b"\0a".repeat(9000)).unwrap();
        assert!(shortcuts(&h).is_empty());
    }

    #[test]
    fn only_steams_own_tools_are_left_out() {
        assert!(is_tool(3086180, "Proton Voice Files"));
        assert!(is_tool(2805730, "Proton 9.0 (Beta)") && is_tool(1826330, "Proton EasyAntiCheat Runtime") && is_tool(228980, "Steamworks Common Redistributables"));
        assert!(!is_tool(1, "Proton Pulse") && !is_tool(2, "Portal"));
    }
}
