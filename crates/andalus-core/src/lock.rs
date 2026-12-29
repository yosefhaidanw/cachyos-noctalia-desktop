//! pacman's lock: is something changing packages, or was the lock left behind? One is left by an
//! update that was cut off, and one comes back with every snapshot taken before an update (snap-pac
//! takes it while pacman holds the lock). Then nothing runs, and pacman refuses everything until it
//! is gone. When in doubt it is at work: a lock that is taken from a running pacman breaks packages.
//! (`data/troubleshoot/lib.sh`, `lock_state`, has the same rule: change both.)

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Lock {
    #[default]
    None,
    /// packages are being changed: wait
    AtWork,
    /// nothing runs, and nothing can be installed until it is gone
    LeftOver,
}

/// What the helper says of them.
pub const AT_WORK: &str = "pacman is busy: packages are being changed right now";
pub const LEFT_OVER: &str = "pacman is locked: /var/lib/pacman/db.lck is left over (Andalus Center removes it, under Updates)";

/// A lock younger than this may belong to a program that is not known here.
const FRESH: i64 = 600;

/// Programs that change packages, besides pacman itself. (The first ones also only look things up.)
const HELPERS: [&str; 5] = ["paru", "yay", "pikaur", "aura", "trizen"];
const OTHERS: [&str; 5] = ["makepkg", "pamac", "pamac-daemon", "octopi-helper", "packagekitd"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Worker {
    Nobody,
    /// a program that may be changing packages
    Maybe,
    /// pacman as root, or a program that has the lock open
    Sure,
}

/// The lock of this PC. (Reads /proc when there is one: off the window's thread.)
pub fn lock() -> Lock {
    lock_in(Path::new("/"))
}

pub fn lock_in(root: &Path) -> Lock {
    let file = root.join("var/lib/pacman/db.lck");
    let secs = |t: std::time::SystemTime| t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let made = match std::fs::symlink_metadata(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Lock::None,
        Err(_) => None,
        Ok(m) => m.modified().ok().map(secs),
    };
    let boot = std::fs::read_to_string(root.join("proc/stat")).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("btime ")?.trim().parse().ok()));
    let worker = worker(&root.join("proc"), &file);
    // (it went while we looked)
    if !file.exists() {
        return Lock::None;
    }
    made.map_or(Lock::AtWork, |made| decide(made, secs(std::time::SystemTime::now()), boot, worker))
}

fn decide(made: i64, now: i64, boot: Option<i64>, worker: Worker) -> Lock {
    // (from the future: the clock was changed, and its age says nothing)
    if worker == Worker::Sure || made > now {
        return Lock::AtWork;
    }
    // from before the PC started: whoever made it is gone, however young it is
    if boot.is_some_and(|b| made < b && b <= now) {
        return Lock::LeftOver;
    }
    if worker == Worker::Maybe || now - made < FRESH { Lock::AtWork } else { Lock::LeftOver }
}

fn worker(proc_: &Path, file: &Path) -> Worker {
    let mut best = Worker::Nobody;
    for e in std::fs::read_dir(proc_).into_iter().flatten().flatten() {
        if !e.file_name().as_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        let d: PathBuf = e.path();
        best = best.max(of(&d));
        // (as a user only one's own programs can be looked at; as root all)
        if best < Worker::Sure && std::fs::read_dir(d.join("fd")).into_iter().flatten().flatten().any(|f| std::fs::read_link(f.path()).is_ok_and(|t| t == file)) {
            best = Worker::Sure;
        }
        if best == Worker::Sure {
            break;
        }
    }
    best
}

fn of(d: &Path) -> Worker {
    let name = std::fs::read_to_string(d.join("comm")).unwrap_or_default();
    let name = name.trim();
    let args = || -> Vec<String> {
        let t = std::fs::read(d.join("cmdline")).unwrap_or_default();
        t.split(|b| *b == 0).skip(1).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect()
    };
    if name == "pacman" {
        // (only root's can take the lock; ours, on a copy of the lists, never does)
        let root = std::fs::read_to_string(d.join("status")).is_ok_and(|t| t.lines().any(|l| l.strip_prefix("Uid:").and_then(|u| u.split_whitespace().nth(1)) == Some("0")));
        if root && changes(&args(), false) { Worker::Sure } else { Worker::Nobody }
    } else if OTHERS.contains(&name) || (HELPERS.contains(&name) && changes(&args(), true)) {
        Worker::Maybe
    } else {
        Worker::Nobody
    }
}

/// Do these arguments of pacman, or of a program that takes the same ones, change packages or the
/// lists? `alone`: what it means without an operation (paru then updates everything).
fn changes(args: &[String], alone: bool) -> bool {
    let mut all = String::new();
    for a in args.iter().take_while(|a| *a != "--") {
        if let Some(long) = a.strip_prefix("--") {
            all.push_str(match long.split('=').next().unwrap_or(long) {
                "sync" => "S",
                "upgrade" => "U",
                "remove" => "R",
                "database" => "D",
                "query" => "Q",
                "files" => "F",
                "deptest" => "T",
                "version" => "V",
                "help" => "h",
                "refresh" => "y",
                "search" | "info" | "list" | "groups" | "print" | "print-format" => "p",
                _ => "",
            });
        } else if let Some(short) = a.strip_prefix('-') {
            all.push_str(short);
        }
    }
    let has = |s: &str| all.contains(|c| s.contains(c));
    // (-G and -P: how paru and yay fetch build files and print)
    if has("QTVhGP") {
        false
    } else if has("y") {
        true
    } else if has("S") {
        !has("silgp")
    } else if has("R") {
        !has("p")
    } else {
        has("UD") || (alone && !has("F"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use std::time::{Duration, SystemTime};

    #[test]
    fn at_work_or_left_over() {
        use Worker::*;
        let (now, boot) = (100_000, Some(90_000));
        let d = |made, worker| decide(made, now, boot, worker);
        // made since the start: at work while a program runs, or while it is young
        assert_eq!(d(95_000, Maybe), Lock::AtWork);
        assert_eq!(d(95_000, Sure), Lock::AtWork);
        assert_eq!(d(now - 599, Nobody), Lock::AtWork);
        assert_eq!(d(now - 600, Nobody), Lock::LeftOver);
        // from before the start: left over, however young, whoever sits in the background
        assert_eq!(decide(now - 60, now, Some(now - 20), Nobody), Lock::LeftOver);
        assert_eq!(decide(now - 60, now, Some(now - 20), Maybe), Lock::LeftOver);
        // the clock went forward after the start: pacman runs and is believed
        assert_eq!(d(10, Sure), Lock::AtWork);
        // from the future; a start in the future says nothing; nor does an unknown one
        assert_eq!(d(now + 5, Nobody), Lock::AtWork);
        assert_eq!(decide(now - 60, now, Some(now + 50), Nobody), Lock::AtWork);
        assert_eq!(decide(now - 60, now, None, Nobody), Lock::AtWork);
        assert_eq!(decide(now - 700, now, None, Nobody), Lock::LeftOver);
    }

    #[test]
    fn looking_things_up_is_no_change() {
        let c = |s: &str, alone| changes(&s.split_whitespace().map(String::from).collect::<Vec<_>>(), alone);
        for yes in ["-Syu", "-S vlc", "--noconfirm -S vlc", "-Rns vlc", "-U /x.pkg.tar.zst", "-Sy", "-Fy", "-D --asdeps x", "--sync --refresh", "-Sc", "-Su --noconfirm --needed -- -Q"] {
            assert!(c(yes, false) && c(yes, true), "{yes}");
        }
        for no in ["-Q", "-Qu", "-Qkk", "-Si vlc", "-Ss vlc", "-Sl", "-Sp vlc", "-Rp vlc", "-F bin", "-T x", "-V", "--query --info x", "--sync --search x", "-S --print x"] {
            assert!(!c(no, false) && !c(no, true), "{no}");
        }
        // paru alone updates everything; pacman alone only complains
        assert!(c("", true) && !c("", false));
        assert!(c("vlc", true) && !c("-Gp vlc", true));
    }

    #[test]
    fn a_made_up_pc() {
        let t = Scratch::new("lock");
        let put = |p: &str, s: &str| {
            let p = t.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        };
        let now = SystemTime::now();
        let start = now.duration_since(UNIX_EPOCH).unwrap().as_secs() - 7200;
        put("proc/stat", &format!("cpu 1\nbtime {start}\n"));
        assert_eq!(lock_in(&t), Lock::None);
        put("var/lib/pacman/db.lck", "");
        let age = |s: u64| std::fs::File::options().write(true).open(t.join("var/lib/pacman/db.lck")).unwrap().set_modified(now - Duration::from_secs(s)).unwrap();
        let runs = |comm: &str, uid: u32, args: &str| {
            put("proc/77/comm", &format!("{comm}\n"));
            put("proc/77/status", &format!("Name:\t{comm}\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\n"));
            put("proc/77/cmdline", &format!("{comm}\0{}\0", args.replace(' ', "\0")));
        };
        assert_eq!(lock_in(&t), Lock::AtWork);
        age(3600);
        assert_eq!(lock_in(&t), Lock::LeftOver);
        // our own look at the packages, at the same moment, is no update
        for (comm, uid, args, is) in [
            ("pacman", 1000, "-Q", Lock::LeftOver),
            ("pacman", 1000, "-Sy --dbpath /x", Lock::LeftOver),
            ("pacman", 0, "-Qq", Lock::LeftOver),
            ("pacman", 0, "-Syu", Lock::AtWork),
            ("paru", 1000, "-Qua", Lock::LeftOver),
            ("paru", 1000, "", Lock::AtWork),
            ("packagekitd", 0, "", Lock::AtWork),
            ("bash", 1000, "", Lock::LeftOver),
        ] {
            runs(comm, uid, args);
            assert_eq!(lock_in(&t), is, "{comm} {args} as {uid}");
        }
        // a program that has it open
        std::fs::create_dir_all(t.join("proc/77/fd")).unwrap();
        std::os::unix::fs::symlink(t.join("var/lib/pacman/db.lck"), t.join("proc/77/fd/5")).unwrap();
        assert_eq!(lock_in(&t), Lock::AtWork);
        std::fs::remove_file(t.join("proc/77/fd/5")).unwrap();
        // back from a snapshot: made just before this start
        age(7300);
        assert_eq!(lock_in(&t), Lock::LeftOver);
    }
}
