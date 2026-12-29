//! The updates of the whole system, from pacman's own log (everybody may read it): when, how many
//! packages, which snapshot was taken just before, how long the installing took. Read only.
use crate::updates::{self, Env, Kind, Need};

#[derive(Debug, Clone, PartialEq)]
pub struct SystemUpdate {
    /// when it was asked for
    pub at: i64,
    /// when its last step was done
    pub done: i64,
    pub packages: usize,
    /// each of them as the log says it: "mesa (1-1 -> 2-1)"
    pub what: Vec<String>,
    /// the parts a person would ask about first, if it brought any: kernel, graphics, desktop
    pub kinds: Vec<Kind>,
    /// what it needed to be in use
    pub need: Need,
    /// the snapshot that snap-pac took just before ("taken": snapper deletes old ones)
    pub snapshot: Option<u32>,
    /// seconds of installing, without the download and without waiting for an answer
    pub took: i64,
}

/// The updates in the log that brought something, newest first.
pub fn all(env: &Env) -> Vec<SystemUpdate> {
    let mut v = read(&crate::paclog::tail(&env.root), updates::running(env).1.as_deref());
    v.reverse();
    v
}

/// The newest one.
pub fn last(env: &Env) -> Option<SystemUpdate> {
    all(env).into_iter().next()
}

/// How long the installing took the last times, in seconds: the middle one of the last five.
pub fn usual(all: &[SystemUpdate]) -> Option<i64> {
    let mut v: Vec<i64> = all.iter().take(5).map(|u| u.took).collect();
    v.sort_unstable();
    v.get(v.len() / 2).copied()
}

fn read(log: &str, running: Option<&str>) -> Vec<SystemUpdate> {
    let mut out: Vec<SystemUpdate> = vec![];
    // (begun, snapshot, transaction since, names)
    let (mut begun, mut snapshot, mut since, mut names) = (None, None, None, Vec::<String>::new());
    let mut what = vec![];
    // the hooks after a transaction still belong to it
    let mut tail = false;
    for l in log.lines() {
        let Some(at) = crate::paclog::stamp(l) else { continue };
        let Some(text) = l.split_once("] [").map(|x| x.1) else { continue };
        if text.starts_with("PACMAN] Running") {
            (begun, snapshot, since, tail) = (None, None, None, false);
        } else if text.starts_with("PACMAN] starting full system upgrade") {
            begun = Some(at);
        } else if let Some(n) = text.strip_prefix("ALPM-SCRIPTLET] ==> root: ") {
            if since.is_none() && !tail {
                snapshot = n.trim().parse().ok();
            }
        } else if text.starts_with("ALPM] transaction started") {
            since = Some(at);
            names.clear();
            what.clear();
        } else if let Some(n) = text.strip_prefix("ALPM] upgraded ").or_else(|| text.strip_prefix("ALPM] installed ")) {
            names.extend(n.split(' ').next().map(String::from));
            what.push(n.to_string());
        } else if text.starts_with("ALPM] transaction completed") {
            if let (Some(b), Some(s), false) = (begun.take(), since.take(), names.is_empty()) {
                let has = |k: Kind| names.iter().any(|n| updates::kind(n, "", "") == k);
                let kinds = [Kind::Kernel, Kind::Graphics, Kind::Desktop].into_iter().filter(|k| has(*k)).collect();
                let need = names.iter().map(|n| updates::need(n, running)).max().unwrap_or(Need::Nothing);
                out.push(SystemUpdate { at: b, done: at, packages: names.len(), what: std::mem::take(&mut what), kinds, need, snapshot: snapshot.take(), took: at - s });
                tail = true;
            }
            since = None;
        } else if tail && text.starts_with("ALPM") {
            if let Some(u) = out.last_mut() {
                u.took += (at - u.done).max(0);
                u.done = u.done.max(at);
            }
        }
    }
    out
}

/// The newest snapshot that was taken around a change of programs, and when.
pub fn last_snapshot(env: &Env) -> Option<(u32, i64)> {
    crate::paclog::tail(&env.root).lines().rev().find_map(|l| Some((l.split_once("ALPM-SCRIPTLET] ==> root: ")?.1.trim().parse().ok()?, crate::paclog::stamp(l)?)))
}

/// What there is to go back to when an update went wrong.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Back {
    /// a snapshot is taken before every update
    pub before_each: bool,
    pub menu: Menu,
    /// the home folders lie beside the system: a snapshot of it does not hold them
    pub home_apart: bool,
}

/// Where a snapshot can be started from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Menu {
    /// Limine's menu lists the snapshots and can restore one
    Limine,
    /// GRUB's menu lists them
    Grub,
    /// no menu that lists them was found
    #[default]
    None,
}

pub fn back(env: &Env) -> Back {
    let there = |l: &[&str]| l.iter().any(|f| env.root.join(f).exists());
    let hook = there(&["usr/share/libalpm/hooks/05-snap-pac-pre.hook", "etc/pacman.d/hooks/05-snap-pac-pre.hook"]);
    // (a hook of the same name that leads to /dev/null switches it off)
    let off = std::fs::read_link(env.root.join("etc/pacman.d/hooks/05-snap-pac-pre.hook")).is_ok_and(|l| l.as_os_str() == "/dev/null");
    let here = |names: &[&str]| std::fs::read_dir(env.root.join("var/lib/pacman/local")).into_iter().flatten().flatten().any(|e| e.file_name().to_str().is_some_and(|n| names.iter().any(|p| n.strip_prefix(p).is_some_and(|r| r.starts_with('-') && r[1..].starts_with(|c: char| c.is_ascii_digit())))));
    let menu = if here(&["limine-snapper-sync"]) {
        Menu::Limine
    } else if here(&["grub-btrfs"]) {
        Menu::Grub
    } else {
        Menu::None
    };
    let home_apart = std::fs::read_to_string(env.root.join("proc/self/mountinfo")).is_ok_and(|t| t.lines().any(|l| l.split(' ').nth(4) == Some("/home")));
    Back { home_apart, before_each: hook && !off && there(&["etc/snapper/configs/root"]), menu }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    const LOG: &str = "[2026-12-20T10:00:00+0000] [PACMAN] Running 'pacman -Syu'
[2026-12-20T10:00:01+0000] [PACMAN] starting full system upgrade
[2026-12-20T10:02:00+0000] [ALPM] running '05-snap-pac-pre.hook'...
[2026-12-20T10:02:00+0000] [ALPM-SCRIPTLET] ==> root: 41
[2026-12-20T10:02:01+0000] [ALPM] transaction started
[2026-12-20T10:02:02+0000] [ALPM] upgraded linux-cachyos (7.0-1 -> 7.1-1)
[2026-12-20T10:02:05+0000] [ALPM] upgraded mesa (1-1 -> 2-1)
[2026-12-20T10:02:06+0000] [ALPM] installed newlib (1-1)
[2026-12-20T10:02:07+0000] [ALPM] transaction completed
[2026-12-20T10:02:20+0000] [ALPM] running 'zz-snap-pac-post.hook'...
[2026-12-20T10:02:20+0000] [ALPM-SCRIPTLET] ==> root: 42
[2026-12-21T10:00:00+0000] [PACMAN] Running 'pacman -Syu --noconfirm'
[2026-12-21T10:00:01+0000] [PACMAN] starting full system upgrade
[2026-12-21T10:00:02+0000] [PACMAN] Running 'pacman -S --needed --noconfirm -- vlc'
[2026-12-21T10:00:03+0000] [ALPM] transaction started
[2026-12-21T10:00:04+0000] [ALPM] installed vlc (3-1)
[2026-12-21T10:00:05+0000] [ALPM] transaction completed
[2026-12-22T10:00:01+0000] [PACMAN] starting full system upgrade
[2026-12-22T10:00:03+0000] [ALPM] transaction started
[2026-12-22T10:00:04+0000] [ALPM] upgraded nano (3-1 -> 4-1)
";

    #[test]
    fn the_log_says_when_how_much_and_what_was_before() {
        let v = read(LOG, None);
        // (one that found nothing, and one that broke off, are none)
        assert_eq!(v.len(), 1, "{v:?}");
        let u = &v[0];
        assert_eq!((u.packages, u.snapshot, u.took, u.done - u.at), (3, Some(41), 19, 139));
        let s = Scratch::new("sysupdates-log");
        std::fs::create_dir_all(s.join("var/log")).unwrap();
        std::fs::write(s.join("var/log/pacman.log"), LOG).unwrap();
        assert_eq!(last_snapshot(&Env::at(&s)).map(|x| x.0), Some(42));
        assert_eq!(last(&Env::at(&s)).map(|x| x.packages), Some(3));
        assert_eq!((u.kinds.clone(), u.need), (vec![Kind::Kernel, Kind::Graphics], Need::Restart));
    }

    #[test]
    fn the_way_back_is_only_named_where_it_is() {
        let s = Scratch::new("sysupdates");
        let put = |f: &str| {
            let p = s.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        };
        let env = Env::at(&s);
        assert_eq!(back(&env), Back::default());
        put("usr/share/libalpm/hooks/05-snap-pac-pre.hook");
        assert!(!back(&env).before_each, "snapper has no settings for the system");
        put("etc/snapper/configs/root");
        put("var/lib/pacman/local/grub-btrfs-support-1.0-1/desc");
        assert_eq!(back(&env), Back { before_each: true, ..Back::default() });
        put("var/lib/pacman/local/grub-btrfs-4.14-1/desc");
        assert_eq!(back(&env).menu, Menu::Grub);
        put("var/lib/pacman/local/limine-snapper-sync-1.2-1/desc");
        assert_eq!(back(&env).menu, Menu::Limine);
        std::fs::create_dir_all(s.join("etc/pacman.d/hooks")).unwrap();
        std::os::unix::fs::symlink("/dev/null", s.join("etc/pacman.d/hooks/05-snap-pac-pre.hook")).unwrap();
        assert!(!back(&env).before_each, "switched off");
    }
}
