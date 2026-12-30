//! The lab: looking into a Windows game that runs here with Proton. It is off until someone turns
//! it on in Settings.
//!
//! A program that is to see a game has to run in the same Wine session. Everything needed for that
//! (which Proton, which folder, which variables) is in the game's own processes, which belong to
//! the same person: Steam's files and the launch options are not touched, nothing asks for
//! administrator rights, and `ptrace_scope` stays as it is.
//!
//! Cheat Engine is not part of this project and is never downloaded by it: its licence allows only
//! the link to its own page. The person brings the installer or a folder.
use crate::steamlib;
use crate::winexe::{self, Version};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

/// The page the program comes from.
pub const SITE: &str = "https://www.cheatengine.org/downloads.php";
pub const EXE: &str = "cheatengine-x86_64.exe";

// ---- what runs ----

/// A game that runs now.
#[derive(Debug, Clone)]
pub struct Session {
    pub id: u32,
    pub proton: PathBuf,
    /// Proton's folder for this game (it has `pfx` in it)
    pub compat: PathBuf,
    /// the Windows program that was started
    pub exe: Option<PathBuf>,
    /// an anti-cheat that runs in it
    pub guard: Option<&'static str>,
    /// Cheat Engine is open in it
    pub open: bool,
    env: Vec<(OsString, OsString)>,
}

struct Proc {
    start: u64,
    args: Vec<OsString>,
    env: Vec<(OsString, OsString)>,
    /// the names of what it runs and has loaded, in small letters
    names: BTreeSet<String>,
    server: bool,
}

fn parts(b: &[u8]) -> Vec<OsString> {
    b.split(|c| *c == 0).filter(|p| !p.is_empty()).map(|p| OsString::from_vec(p.to_vec())).collect()
}

fn value<'a>(env: &'a [(OsString, OsString)], key: &str) -> Option<&'a OsStr> {
    env.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_os_str())
}

/// The last part of a path, Windows' or Linux', in small letters.
fn base(p: &str) -> String {
    p.rsplit(['/', '\\']).next().unwrap_or(p).to_lowercase()
}

/// The anti-cheat a file belongs to.
fn guard_of(name: &str) -> Option<&'static str> {
    let starts = |l: &[&str]| l.iter().any(|p| name.starts_with(p));
    if starts(&["easyanticheat", "start_protected_game"]) {
        Some("Easy Anti-Cheat")
    } else if starts(&["beclient", "beservice", "bedaisy"]) || name.ends_with("_be.exe") {
        Some("BattlEye")
    } else if starts(&["gameguard.des", "npggnt", "gamemon.des"]) {
        Some("nProtect GameGuard")
    } else if starts(&["xigncode", "x3.xem"]) {
        Some("XIGNCODE3")
    } else if starts(&["pnkbstra", "pnkbstrb"]) {
        Some("PunkBuster")
    } else {
        None
    }
}

fn is_engine(name: &str) -> bool {
    name.starts_with("cheatengine-") && name.ends_with(".exe")
}

/// One process of ours that belongs to a Proton folder.
fn proc_at(d: &Path, uid: u32) -> Option<(PathBuf, Proc)> {
    if std::fs::metadata(d).ok()?.uid() != uid {
        return None;
    }
    let env: Vec<(OsString, OsString)> = parts(&std::fs::read(d.join("environ")).ok()?)
        .into_iter()
        .filter_map(|e| {
            let b = e.as_bytes();
            let i = b.iter().position(|c| *c == b'=').filter(|i| *i > 0)?;
            Some((OsString::from_vec(b[..i].to_vec()), OsString::from_vec(b[i + 1..].to_vec())))
        })
        .collect();
    let compat = PathBuf::from(value(&env, "STEAM_COMPAT_DATA_PATH")?);
    let args = parts(&std::fs::read(d.join("cmdline")).ok()?);
    let stat = std::fs::read_to_string(d.join("stat")).ok()?;
    // (the name is in brackets and may have any sign in it)
    let start = stat.rsplit_once(')')?.1.split_whitespace().nth(19)?.parse().ok()?;
    let comm = std::fs::read(d.join("comm")).unwrap_or_default();
    let mut names = BTreeSet::new();
    // (only a program's own name: the arguments of Steam's helpers name every runtime there is)
    if let Some(a) = args.first().and_then(|a| a.to_str()).filter(|a| a.to_ascii_lowercase().ends_with(".exe")) {
        names.insert(base(a));
    }
    if let Ok(m) = std::fs::read(d.join("maps")) {
        for l in String::from_utf8_lossy(&m).lines() {
            if let Some(i) = l.find('/') {
                names.insert(base(&l[i..]));
            }
        }
    }
    Some((compat, Proc { start, args, env, names, server: comm.starts_with(b"wineserver") }))
}

/// Proton and the program, from a command line: `… <folder>/proton waitforexitandrun <game> …`.
fn started(args: &[OsString]) -> Option<(PathBuf, Option<PathBuf>)> {
    let i = args.windows(2).position(|w| {
        let p = Path::new(&w[0]);
        p.is_absolute() && p.file_name() == Some(OsStr::new("proton")) && (w[1] == "waitforexitandrun" || w[1] == "run")
    })?;
    Some((PathBuf::from(&args[i]), args.get(i + 2).map(PathBuf::from)))
}

pub fn sessions() -> Vec<Session> {
    sessions_in(Path::new("/proc"))
}

fn sessions_in(proc: &Path) -> Vec<Session> {
    let Ok(uid) = std::fs::metadata("/proc/self").map(|m| m.uid()) else { return vec![] };
    let mut all: BTreeMap<PathBuf, Vec<Proc>> = BTreeMap::new();
    for e in std::fs::read_dir(proc).into_iter().flatten().flatten() {
        if e.file_name().as_bytes().iter().all(u8::is_ascii_digit) {
            if let Some((c, p)) = proc_at(&e.path(), uid) {
                all.entry(c).or_default().push(p);
            }
        }
    }
    all.into_iter().filter_map(|(compat, l)| session(compat, l)).collect()
}

fn session(compat: PathBuf, mut l: Vec<Proc>) -> Option<Session> {
    if !l.iter().any(|p| p.server) {
        return None;
    }
    // the outermost one: outside Steam's container, where its Proton is a file we see too
    l.sort_by_key(|p| p.start);
    let (p, (proton, exe)) = l.iter().find_map(|p| started(&p.args).filter(|(q, _)| q.is_file()).map(|s| (p, s)))?;
    // (the game is over and only what was opened beside it is left)
    // (and what Steam runs before a game's first start is not the game)
    if exe.as_ref().map(|e| base(&e.to_string_lossy())).is_some_and(|e| is_engine(&e) || e == "iscriptevaluator.exe") {
        return None;
    }
    let id = ["SteamAppId", "STEAM_COMPAT_APP_ID"].iter().filter_map(|k| value(&p.env, k)?.to_str()?.parse().ok()).find(|i| *i > 0).or_else(|| compat.file_name()?.to_str()?.parse().ok()).unwrap_or(0);
    let names = || l.iter().flat_map(|p| p.names.iter());
    Some(Session { id, proton, guard: names().find_map(|n| guard_of(n)), open: names().any(|n| is_engine(n)), exe: exe.filter(|e| e.is_absolute()), env: p.env.clone(), compat })
}

// ---- opening it there ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// the game is not there any more
    Over,
    /// this anti-cheat runs in it
    Guard(&'static str),
    /// it is open there already
    Open,
    /// the program or the table is not where it was
    Gone,
    Other(String),
}

/// A Linux path as Wine's programs see it.
fn windows(p: &Path) -> OsString {
    let mut v = b"Z:".to_vec();
    v.extend(p.as_os_str().as_bytes().iter().map(|c| if *c == b'/' { b'\\' } else { *c }));
    OsString::from_vec(v)
}

fn command(s: &Session, exe: &Path, table: Option<&Path>) -> Command {
    let mut c = Command::new(&s.proton);
    c.arg("run").arg(exe).args(table.map(windows)).env_clear();
    // (the overlays are the game's; and a second log would write over the game's own)
    c.envs(s.env.iter().filter(|(k, _)| k != "LD_PRELOAD" && k != "PROTON_LOG").map(|(k, v)| (k, v)));
    if let Some(d) = exe.parent() {
        c.current_dir(d);
    }
    c.process_group(0);
    c
}

pub fn log_file() -> PathBuf {
    cache().join("lab.log")
}

/// Open the program in the game that has this folder. Everything is looked at again right here:
/// what the page showed may be some seconds old.
pub fn open(compat: &Path, exe: &Path, table: Option<&Path>) -> Result<Child, Fail> {
    let s = sessions().into_iter().find(|s| s.compat == compat).ok_or(Fail::Over)?;
    if let Some(g) = s.guard {
        return Err(Fail::Guard(g));
    }
    if s.open {
        return Err(Fail::Open);
    }
    if !exe.is_file() || table.is_some_and(|t| !t.is_file()) {
        return Err(Fail::Gone);
    }
    let other = |e: std::io::Error| Fail::Other(e.to_string());
    std::fs::create_dir_all(cache()).map_err(other)?;
    let log = std::fs::File::create(log_file()).map_err(other)?;
    let err = log.try_clone().map_err(other)?;
    command(&s, exe, table).stdin(Stdio::null()).stdout(log).stderr(err).spawn().map_err(other)
}

/// A table that has a script of its own in it: a program, not only numbers.
pub fn has_script(table: &Path) -> bool {
    let mut b = vec![];
    let read = std::fs::File::open(table).and_then(|f| f.take(64 << 20).read_to_end(&mut b)).is_ok();
    let t = String::from_utf8_lossy(&b).to_lowercase();
    !read || t.contains("<luascript") || t.contains("{$lua}") || t.contains("<assemblerscript")
}

/// The version of the game a table was made for, and the game's program it opens. (Large tables say
/// so in their first script: `tablever=0x2000700000000`, `openProcess("game.exe")`.)
fn made_for(table: &Path) -> Option<(Version, String)> {
    let mut b = vec![];
    std::fs::File::open(table).and_then(|f| f.take(64 << 20).read_to_end(&mut b)).ok()?;
    let t = String::from_utf8_lossy(&b);
    let v = t.match_indices("tablever").find_map(|(i, w)| {
        let hex = t[i + w.len()..].trim_start().strip_prefix('=')?.trim_start().strip_prefix("0x")?;
        let n = hex.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(hex.len());
        u64::from_str_radix(&hex[..n], 16).ok().filter(|v| *v != 0).map(Version)
    })?;
    let exe = t.match_indices("openProcess(").find_map(|(i, w)| {
        let r = t[i + w.len()..].trim_start();
        let r = ["\"", "'", "&quot;", "&apos;"].iter().find_map(|q| r.strip_prefix(q))?;
        let n = r.to_lowercase().find(".exe")? + 4;
        r.get(..n).filter(|e| !e.contains(['/', '\\', '"', '\'', '\n'])).map(str::to_string)
    })?;
    Some((v, exe))
}

/// A table that was made for another version of the game than the one that is here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Misfit {
    pub table: Version,
    pub game: Version,
    /// a table beside it that is nearer to this game
    pub nearer: Option<PathBuf>,
}

/// None: it fits, or nobody can say.
pub fn misfit(table: &Path, g: &Place) -> Option<Misfit> {
    let (v, exe) = made_for(table)?;
    let game = winexe::version(&g.folder.as_ref()?.join(&exe))?;
    if v == game {
        return None;
    }
    let far = |v: Version| v.0.abs_diff(game.0);
    let beside = std::fs::read_dir(table.parent()?).into_iter().flatten().flatten().map(|e| e.path());
    let nearer = beside.filter(|p| kind(p, "ct") && p != table && p.is_file()).filter_map(|p| Some((far(made_for(&p).filter(|m| m.1 == exe)?.0), p))).filter(|(d, _)| *d < far(v)).min().map(|x| x.1);
    Some(Misfit { table: v, game, nearer })
}

/// Steam's address that starts a game. One added by hand has a longer number there.
pub fn start_url(id: u32) -> String {
    let long = if id >= 1 << 31 { u64::from(id) << 32 | 1 << 25 } else { u64::from(id) };
    format!("steam://rungameid/{long}")
}

/// Changes when the file does: whoever trusted a table trusted what was in it then.
pub fn mark(table: &Path) -> Option<String> {
    let m = std::fs::metadata(table).ok().filter(|m| m.is_file())?;
    Some(format!("{}-{}.{}", m.len(), m.mtime(), m.mtime_nsec()))
}

// ---- the program ----

fn cache() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::data::home().join(".cache")).join("andalus")
}

/// Where the lab keeps its own things.
pub fn home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::data::home().join(".local/share")).join("andalus/lab")
}

/// What a file or a folder someone chose turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// the program, ready
    Engine(PathBuf),
    /// a Windows program that is (perhaps) its installer
    Setup(PathBuf),
    /// Cheat Engine for Linux: it does not run in the game's session
    Linux,
    /// a table
    Table,
    Nothing,
}

/// Walk a folder: not into links, not deeper than this, and not for ever.
fn walk(dir: &Path, depth: usize, left: &mut usize, hidden: bool, see: &mut dyn FnMut(&Path) -> bool) -> bool {
    let mut dirs = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if *left == 0 {
            return false;
        }
        *left -= 1;
        let Ok(t) = e.file_type() else { continue };
        if t.is_file() && see(&e.path()) {
            return true;
        }
        if t.is_dir() && depth > 0 && (hidden || !e.file_name().as_bytes().starts_with(b".")) {
            dirs.push(e.path());
        }
    }
    dirs.sort();
    dirs.iter().any(|d| walk(d, depth - 1, left, hidden, see))
}

fn named(p: &Path, name: &str) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

fn kind(p: &Path, k: &str) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case(k))
}

const ARCHIVES: [&str; 3] = ["zip", "7z", "rar"];

fn is_archive(p: &Path) -> bool {
    ARCHIVES.iter().any(|k| kind(p, k))
}

/// The program anywhere in a folder; else what the folder is instead.
pub fn in_folder(dir: &Path) -> Found {
    let (mut engine, mut linux, mut table) = (None, false, false);
    walk(dir, 5, &mut 40_000, true, &mut |p| {
        if named(p, EXE) {
            engine = Some(p.to_path_buf());
        }
        linux |= named(p, "cheatengine-x86_64");
        table |= kind(p, "ct");
        engine.is_some()
    });
    match engine {
        Some(e) => Found::Engine(e),
        None if linux => Found::Linux,
        None if table => Found::Table,
        None => Found::Nothing,
    }
}

/// A copy that lies where people put such things, so that nobody has to look for it.
pub fn around(home: &Path) -> Option<PathBuf> {
    let mut found = None;
    for d in ["Tools", "Downloads", "Games", "Apps", "Applications", "Documents", "Desktop", ".local/share/andalus/lab"] {
        if walk(&home.join(d), 3, &mut 20_000, false, &mut |p| {
            if named(p, EXE) {
                found = Some(p.to_path_buf());
            }
            found.is_some()
        }) {
            break;
        }
    }
    found
}

/// More than this in an archive is something else.
const UNPACKED: u64 = 2 << 30;

/// Take an archive apart into a new folder of the lab. (bsdtar is pacman's own; it writes nothing
/// outside of the folder.)
fn extract(archive: &Path, to: &Path) -> Result<(), String> {
    let run = |args: &[&OsStr]| Command::new("bsdtar").args(args).stdin(Stdio::null()).stderr(Stdio::null()).env("LC_ALL", "C.UTF-8").output().map_err(|e| format!("bsdtar: {e}"));
    let list = run(&[OsStr::new("-tvf"), archive.as_os_str()])?;
    if !list.status.success() {
        return Err("the archive cannot be read".into());
    }
    let size: u64 = String::from_utf8_lossy(&list.stdout).lines().filter_map(|l| l.split_whitespace().nth(4)?.parse::<u64>().ok()).sum();
    if size > UNPACKED {
        return Err("the archive is too large".into());
    }
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let done = run(&[OsStr::new("-xf"), archive.as_os_str(), OsStr::new("-C"), to.as_os_str(), OsStr::new("--no-same-permissions")])?;
    if !done.status.success() {
        let _ = std::fs::remove_dir_all(to);
        return Err("the archive could not be unpacked".into());
    }
    Ok(())
}

fn new_folder(what: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    home().join(format!("{what}-{}-{}{}", stamp(), std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)))
}

/// What a downloaded file is; an archive is taken apart, and kept only with the program in it.
pub fn in_file(p: &Path) -> Result<Found, String> {
    in_file_at(p, &new_folder("cheat-engine"))
}

fn in_file_at(p: &Path, to: &Path) -> Result<Found, String> {
    if named(p, EXE) {
        return Ok(Found::Engine(p.to_path_buf()));
    }
    if named(p, "cheatengine-x86_64") {
        return Ok(Found::Linux);
    }
    if kind(p, "ct") {
        return Ok(Found::Table);
    }
    if !is_archive(p) {
        return Ok(if kind(p, "exe") { Found::Setup(p.to_path_buf()) } else { Found::Nothing });
    }
    extract(p, to)?;
    let found = in_folder(to);
    if !matches!(found, Found::Engine(_)) {
        let _ = std::fs::remove_dir_all(to);
    }
    Ok(found)
}

/// The tables of what was chosen as a table: the file itself, or those in an archive.
pub fn tables_in(p: &Path) -> Result<Vec<PathBuf>, String> {
    tables_at(p, &new_folder("table"))
}

fn tables_at(p: &Path, to: &Path) -> Result<Vec<PathBuf>, String> {
    if !is_archive(p) {
        return Ok(if kind(p, "ct") { vec![p.to_path_buf()] } else { vec![] });
    }
    extract(p, to)?;
    let mut v = vec![];
    walk(to, 5, &mut 40_000, true, &mut |f| {
        if kind(f, "ct") {
            v.push(f.to_path_buf());
        }
        false
    });
    if v.is_empty() {
        let _ = std::fs::remove_dir_all(to);
    }
    v.sort();
    Ok(v)
}

/// Why nothing came out of an installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotOut {
    /// it is only a downloader: the program itself lies at this address
    Loader(String),
    Other(String),
}

impl From<String> for NotOut {
    fn from(e: String) -> NotOut {
        NotOut::Other(e)
    }
}

/// What the installer wrote down (in whatever letters): the address it wanted to fetch the program from.
fn wanted(log: &[u8]) -> Option<String> {
    let t = if log.starts_with(&[0xff, 0xfe]) || log.get(1) == Some(&0) {
        String::from_utf16_lossy(&log.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
    } else {
        String::from_utf8_lossy(log).into_owned()
    };
    t.lines().find_map(|l| {
        let l = &l[l.find("Downloading ")?..];
        let a = l[l.find("https://")?..].split([' ', '\t', '"', '\r']).next()?.trim_end_matches(':');
        let plain = a.len() < 400 && a.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~:/?#[]@!$&()*+,;=%".contains(&b));
        (plain && a.to_lowercase().contains(".exe")).then(|| a.to_string())
    })
}

/// Who signs the real program, whatever they are called this year.
pub const MAKER: &str = "Cheat Engine";

/// The program is its maker's own, and nobody changed it since.
pub fn is_genuine(exe: &Path) -> bool {
    winexe::signer(exe).is_some_and(|s| s == MAKER || s.starts_with("Cheat Engine "))
}

/// What the sandbox runs: no window is seen (but there is a desktop for them: the installer does not
/// go on without one), and no offer can be fetched without a network.
///
/// It is over when the installer's own log says so: what it leaves open (an error's window, the
/// program itself) would be waited for without end.
const UNPACK: &str = r#"set -e
wine reg add 'HKCU\Software\Wine\Drivers' /v Graphics /t REG_SZ /d null /f
wine explorer /desktop=lab,1024x768 /in/setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /NOICONS '/DIR=C:\lab' '/LOG=C:\lab.log' &
setup=$!
while kill -0 $setup && ! grep -qa 'Deinitializing Setup' "$WINEPREFIX/drive_c/lab.log"; do sleep 0.5; done
sleep 2
wineserver -k
"#;

fn sandbox(setup: &Path, work: &Path) -> Command {
    let mut c = Command::new("bwrap");
    c.args(["--unshare-all", "--die-with-parent", "--new-session", "--clearenv", "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp"]);
    c.args(["--ro-bind", "/usr", "/usr", "--symlink", "usr/bin", "/bin", "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib", "/lib64"]);
    for p in ["/etc/ld.so.cache", "/etc/ld.so.conf", "/etc/ld.so.conf.d", "/etc/fonts", "/etc/passwd"] {
        c.args(["--ro-bind-try", p, p]);
    }
    c.arg("--ro-bind").arg(setup).arg("/in/setup.exe").arg("--bind").arg(work).arg("/work");
    for (k, v) in [("PATH", "/usr/bin"), ("HOME", "/work"), ("WINEPREFIX", "/work/pfx"), ("LANG", "C.UTF-8"), ("WINEDEBUG", "-all"), ("WINEDLLOVERRIDES", "mscoree,mshtml,winedbg.exe=;winemenubuilder.exe=")] {
        c.args(["--setenv", k, v]);
    }
    c.args(["--chdir", "/work", "/usr/bin/sh", "-c", UNPACK]);
    c
}

/// Take the program out of its installer: in a Wine folder of its own that is thrown away after,
/// without the network and without a view of the home folder. Returns the program.
pub fn unpack(setup: &Path) -> Result<PathBuf, NotOut> {
    let mut head = [0u8; 2];
    std::fs::File::open(setup).and_then(|mut f| f.read_exact(&mut head)).map_err(|e| e.to_string())?;
    if &head != b"MZ" {
        return Err("not a Windows program".to_string().into());
    }
    let work = cache().join(format!("lab-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let done = (|| {
        let mut c = sandbox(setup, &work).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("bwrap: {e}"))?;
        let end = Instant::now() + Duration::from_secs(240);
        while c.try_wait().map_err(|e| e.to_string())?.is_none() {
            if Instant::now() > end {
                let _ = c.kill();
                let _ = c.wait();
                return Err(NotOut::Other("the installer did not finish".into()));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let disk = work.join("pfx/drive_c");
        // (where it was told to; or where it goes by itself)
        let from = match in_folder(&disk) {
            Found::Engine(e) => e.parent().map(Path::to_path_buf).ok_or_else(|| "?".to_string())?,
            _ => {
                let log = std::fs::read(disk.join("lab.log")).unwrap_or_default();
                return Err(wanted(&log).map_or_else(|| NotOut::Other(format!("{EXE} is not in it")), NotOut::Loader));
            }
        };
        // (a new folder each time: tables and settings may lie in the one before)
        let to = new_folder("cheat-engine");
        copy(&from, &to)?;
        // (its name as it is written there)
        match in_folder(&to) {
            Found::Engine(e) => Ok(e),
            _ => Err(NotOut::Other(to.display().to_string())),
        }
    })();
    let _ = std::fs::remove_dir_all(&work);
    done
}

// ---- a game's files ----

/// A game whose files can be looked at: Steam's, and those a person added to Steam.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub id: u32,
    pub name: String,
    /// where the game lies
    pub folder: Option<PathBuf>,
    /// Proton's folder for it
    pub compat: PathBuf,
}

/// Every game Proton has made a folder for, by name.
pub fn places(home: &Path) -> Vec<Place> {
    let mut v: Vec<Place> = steamlib::read_home(home)
        .games
        .into_iter()
        .filter(|g| g.tried)
        .map(|g| Place { id: g.id, name: g.name, folder: Some(g.folder).filter(|f| f.is_dir()), compat: g.compat })
        .chain(steamlib::shortcuts(home).into_iter().map(|s| Place { id: s.id, name: s.name, folder: s.exe.parent().filter(|p| p.is_dir()).map(Path::to_path_buf), compat: s.compat }))
        .collect();
    v.sort_by_key(|p| p.name.to_lowercase());
    v.dedup_by(|a, b| a.compat == b.compat);
    v
}

impl Place {
    /// A game that runs and is in none of Steam's lists: named after its program.
    pub fn of(s: &Session) -> Place {
        let name = s.exe.as_ref().and_then(|e| e.file_stem()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| s.id.to_string());
        Place { id: s.id, name, folder: s.exe.as_ref().and_then(|e| e.parent()).map(Path::to_path_buf), compat: s.compat.clone() }
    }

    /// Where Windows games keep saves and settings.
    pub fn saves(&self) -> Option<PathBuf> {
        let u = self.compat.join("pfx/drive_c/users/steamuser");
        u.is_dir().then_some(u)
    }

    fn has(&self, p: &Path) -> bool {
        [self.folder.as_deref(), Some(self.compat.as_path())].into_iter().flatten().filter_map(|d| d.canonicalize().ok()).any(|d| p.starts_with(&d))
    }

    fn key(&self) -> String {
        self.id.to_string()
    }
}

/// More than this is a whole game, not the files someone is about to change.
pub const MOST: u64 = 10 << 30;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Copy {
    /// where it was, and goes back to
    pub from: PathBuf,
    /// seconds since 1970
    pub at: u64,
    pub size: u64,
    /// made by itself, right before another copy was put back
    #[serde(default)]
    pub before: bool,
    #[serde(skip)]
    pub dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyFail {
    /// not one of this game's files
    Outside,
    /// more than MOST
    Large,
    /// no room on the disk
    Full,
    /// the game runs
    Runs,
    Other(String),
}

fn stamp() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn size(p: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(p) else { return 0 };
    if m.is_dir() {
        std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| size(&e.path())).sum()
    } else {
        m.len()
    }
}

/// Files and folders only; a link stays out (it may lead anywhere).
fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let say = |e: std::io::Error| format!("{}: {e}", from.display());
    let m = std::fs::symlink_metadata(from).map_err(say)?;
    if m.is_dir() {
        std::fs::create_dir_all(to).map_err(say)?;
        for e in std::fs::read_dir(from).map_err(say)? {
            let e = e.map_err(say)?;
            copy(&e.path(), &to.join(e.file_name()))?;
        }
    } else if m.is_file() {
        std::fs::copy(from, to).map_err(say)?;
        // (a file that may not be written could never be put back over)
        let _ = std::fs::set_permissions(to, std::fs::Permissions::from_mode(m.permissions().mode() | 0o600));
        if let (Ok(t), Ok(f)) = (m.modified(), std::fs::File::options().write(true).open(to)) {
            let _ = f.set_modified(t);
        }
    }
    Ok(())
}

/// Put a copy back: each file beside its place first and then in it, so none is ever half there.
/// What came later and is not in the copy stays.
fn back(from: &Path, to: &Path) -> Result<(), String> {
    let say = |e: std::io::Error| format!("{}: {e}", to.display());
    if std::fs::symlink_metadata(to).is_ok_and(|m| m.is_symlink()) {
        return Err(format!("{}: a link", to.display()));
    }
    if from.is_dir() {
        std::fs::create_dir_all(to).map_err(say)?;
        for e in std::fs::read_dir(from).map_err(say)? {
            let e = e.map_err(say)?;
            back(&e.path(), &to.join(e.file_name()))?;
        }
        return Ok(());
    }
    let mut n = to.file_name().unwrap_or_default().to_os_string();
    n.push(".andalus-new");
    let new = to.with_file_name(n);
    copy(from, &new).and_then(|()| std::fs::rename(&new, to).map_err(say)).inspect_err(|_| {
        let _ = std::fs::remove_file(&new);
    })
}

fn free(p: &Path) -> Option<u64> {
    crate::system::output_c("df", &["-B1", "--output=avail", &p.to_string_lossy()], 5)?.lines().last()?.trim().parse().ok()
}

/// Keep a copy of a file or a folder of this game.
pub fn keep(g: &Place, path: &Path) -> Result<Copy, CopyFail> {
    keep_in(&home(), g, path, false)
}

fn keep_in(root: &Path, g: &Place, path: &Path, before: bool) -> Result<Copy, CopyFail> {
    let other = |e: std::io::Error| CopyFail::Other(e.to_string());
    let from = path.canonicalize().map_err(other)?;
    if !g.has(&from) {
        return Err(CopyFail::Outside);
    }
    let size = size(&from);
    if size > MOST {
        return Err(CopyFail::Large);
    }
    let all = root.join("copies").join(g.key());
    std::fs::create_dir_all(&all).map_err(other)?;
    if free(&all).is_some_and(|f| f < size + (1 << 30)) {
        return Err(CopyFail::Full);
    }
    let at = stamp();
    let dir = (0..1000).map(|i| all.join(format!("{at}-{i}"))).find(|d| std::fs::create_dir(d).is_ok()).ok_or_else(|| CopyFail::Other(all.display().to_string()))?;
    let c = Copy { from: from.clone(), at, size, before, dir: dir.clone() };
    // (the note comes last: a copy without one was interrupted and is not offered)
    let done = copy(&from, &dir.join("data")).and_then(|()| toml::to_string(&c).map_err(|e| e.to_string())).and_then(|t| std::fs::write(dir.join("copy.toml"), t).map_err(|e| e.to_string()));
    if let Err(e) = done {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(CopyFail::Other(e));
    }
    Ok(c)
}

/// This game's copies, the newest first.
pub fn copies(g: &Place) -> Vec<Copy> {
    copies_in(&home(), g)
}

fn copies_in(root: &Path, g: &Place) -> Vec<Copy> {
    let mut v: Vec<Copy> = std::fs::read_dir(root.join("copies").join(g.key()))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let mut c: Copy = toml::from_str(&std::fs::read_to_string(e.path().join("copy.toml")).ok()?).ok()?;
            c.dir = e.path();
            Some(c)
        })
        .collect();
    v.sort_by(|a, b| (b.at, &b.dir).cmp(&(a.at, &a.dir)));
    v
}

/// Put a copy back. What is there now is kept as a copy first.
pub fn put_back(g: &Place, c: &Copy) -> Result<(), CopyFail> {
    if sessions().iter().any(|s| s.compat == g.compat) {
        return Err(CopyFail::Runs);
    }
    put_back_in(&home(), g, c)
}

fn put_back_in(root: &Path, g: &Place, c: &Copy) -> Result<(), CopyFail> {
    // (the note is a file like any other: where it says it goes is looked at again)
    let up = c.from.ancestors().find_map(|p| p.canonicalize().ok());
    if !c.from.is_absolute() || c.from.components().any(|p| p == std::path::Component::ParentDir) || !up.is_some_and(|p| c.from.starts_with(&p) && g.has(&p)) {
        return Err(CopyFail::Outside);
    }
    if c.from.exists() {
        keep_in(root, g, &c.from, true)?;
    }
    back(&c.dir.join("data"), &c.from).map_err(CopyFail::Other)
}

#[cfg(test)]
#[path = "lab_tests.rs"]
mod tests;
