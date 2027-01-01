//! Does an installation need the full system update first? The update is recommended and the
//! person's own choice; only where an installation would not be safe or not work without it does it
//! come along, with its reason.
//!
//! Installing from package lists that are newer than what is installed is a partial upgrade, which
//! Arch does not support. Lists that are as old as the system are fine: then a new program is the one
//! that was built for exactly this system. So it is needed when
//!
//! - the lists are newer than the system (`pacman -Qu` names something): the helper refuses too;
//! - graphics drivers are installed (they have to fit the kernel);
//! - the lists do not know a package, or name a file the servers no longer have.
//!
//! The last is asked of the servers the files would come from ([`missing`]): only whether the files
//! are there. No answer is no reason.
use crate::plan::Plan;
use crate::updates::{arrows, run, Ran};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Why the update has to come first this time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// so many installed packages are older than the lists
    Behind(usize),
    Drivers,
    /// these are not in the lists, or their files are not on the servers any more
    Old(Vec<String>),
}

/// Something is installed that wants the system and its lists to be in step.
pub fn installs(p: &Plan) -> bool {
    !p.pacman.is_empty() || !p.aur.is_empty() || p.has_drivers()
}

/// How many packages `pacman -Qu` names, without those the person holds back.
pub fn behind_in(text: &str) -> usize {
    arrows(text).iter().filter(|(_, held)| !held).count()
}

fn say(args: &[String], secs: u64) -> Option<(i32, String, String)> {
    match run(args, Duration::from_secs(secs), &AtomicBool::new(false)) {
        Ran::Done { code, out, err } => Some((code, out, err)),
        _ => None,
    }
}

fn words(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// What this PC itself knows, without any network.
pub fn here(p: &Plan) -> Option<Why> {
    if !installs(p) {
        return None;
    }
    if p.has_drivers() {
        return Some(Why::Drivers);
    }
    // (1 and no words: nothing is newer)
    let n = say(&words(&["pacman", "-Qu"]), 20).map_or(0, |(_, out, _)| behind_in(&out));
    (n > 0).then_some(Why::Behind(n))
}

/// A file pacman would download.
#[derive(Debug, Clone, PartialEq, Eq)]
struct File {
    repo: String,
    package: String,
    url: String,
}

/// `repo package url` lines, without what is in pacman's own folder already.
fn files(text: &str) -> Vec<File> {
    text.lines()
        .filter_map(|l| match l.split_whitespace().collect::<Vec<_>>().as_slice() {
            [repo, package, url] if url.starts_with("https://") || url.starts_with("http://") => Some(File { repo: repo.to_string(), package: package.to_string(), url: url.to_string() }),
            _ => None,
        })
        .collect()
}

/// The packages pacman does not know: "error: target not found: name".
fn unknown(err: &str) -> Vec<String> {
    err.lines().filter_map(|l| l.split_once("target not found: ")).map(|(_, p)| p.trim().to_string()).collect()
}

/// The places (`number code` lines of curl) where the server said that there is no such file.
fn not_there(text: &str) -> Vec<usize> {
    text.lines().filter_map(|l| l.trim().split_once(' ')).filter(|(_, code)| matches!(*code, "404" | "410")).filter_map(|(n, _)| n.parse().ok()).collect()
}

fn ask(urls: &[String]) -> Vec<usize> {
    // -q first: nobody's own curl settings; only the heads, nothing is downloaded
    let mut a = words(&["curl", "-q", "-sI", "-L", "--max-redirs", "5", "--proto", "=https,http", "--proto-redir", "=https,http", "--connect-timeout", "5", "--max-time", "12", "--parallel", "--parallel-max", "8", "-w", "%{urlnum} %{http_code}\\n"]);
    for u in urls {
        a.extend(["-o".into(), "/dev/null".into(), "--url".into(), u.clone()]);
    }
    // (its exit code tells of any one that did not answer: what the others said counts)
    say(&a, 20).map(|(_, out, _)| not_there(&out)).unwrap_or_default()
}

/// How many servers have to say that a file is gone: pacman goes on to the next one as well.
const SERVERS: usize = 3;

/// The packages that cannot be had with the lists of this PC (asks the servers; up to a minute when
/// they do not answer, mostly under a second). Empty: no reason for an update.
pub fn missing(packages: &[String]) -> Vec<String> {
    if packages.is_empty() {
        return vec![];
    }
    let mut a = words(&["pacman", "-Sp", "--needed", "--noconfirm", "--print-format", "%r %n %l", "--"]);
    a.extend(packages.iter().cloned());
    let Some((code, out, err)) = say(&a, 30) else { return vec![] };
    if code != 0 {
        // (any other trouble is no matter of the lists: pacman says it in the run)
        return unknown(&err);
    }
    let mut left = files(&out);
    let mut servers: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for turn in 0..SERVERS {
        let asked: Vec<(File, String)> = left
            .iter()
            .filter_map(|f| {
                let name = f.url.rsplit('/').next()?;
                if turn == 0 {
                    return Some((f.clone(), f.url.clone()));
                }
                let all = servers.entry(f.repo.clone()).or_insert_with(|| say(&words(&["pacman-conf", "--repo", &f.repo, "Server"]), 5).map(|(_, o, _)| o.lines().map(|l| l.trim().to_string()).filter(|l| l.starts_with("http")).collect()).unwrap_or_default());
                all.get(turn).map(|s| (f.clone(), format!("{}/{name}", s.trim_end_matches('/'))))
            })
            .collect();
        if asked.is_empty() {
            break;
        }
        let gone = ask(&asked.iter().map(|(_, u)| u.clone()).collect::<Vec<_>>());
        // one that has no further server stays as the last one said
        let ended: Vec<File> = left.iter().filter(|f| !asked.iter().any(|(a, _)| a == *f)).cloned().collect();
        left = gone.iter().filter_map(|i| asked.get(*i)).map(|(f, _)| f.clone()).chain(ended).collect();
        if left.is_empty() {
            break;
        }
    }
    left.into_iter().map(|f| f.package).collect()
}

/// Everything, the quick answer first. (May ask the servers.)
pub fn needed(p: &Plan) -> Option<Why> {
    here(p).or_else(|| Some(missing(&p.pacman)).filter(|v| !v.is_empty()).map(Why::Old))
}

/// What a failed installation said when the lists were too old for it: an update helps.
pub fn lists_too_old(said: &str) -> bool {
    let l = said.to_lowercase();
    l.contains("target not found") || l.contains("returned error: 404") || l.contains("returned error: 410") || l.contains(BEHIND)
}

/// The helper's own words when it refuses to install from lists that are newer than the system.
pub const BEHIND: &str = "the package lists are newer than this system";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_held_back_is_no_reason() {
        assert_eq!(behind_in("mesa 1:26.1-1 -> 1:26.2-1\nlinux 7.4-1 -> 7.5-1 [ignored]\n"), 1);
        assert_eq!(behind_in("linux 7.4-1 -> 7.5-1 [ignored]\n"), 0);
        assert_eq!(behind_in(""), 0);
    }

    #[test]
    fn only_what_installs_has_a_reason() {
        assert_eq!(here(&Plan::default()), None);
        assert_eq!(here(&Plan { drivers: true, ..Default::default() }), Some(Why::Drivers));
        assert!(installs(&Plan { aur: vec!["x".into()], ..Default::default() }));
        assert!(!installs(&Plan { flatpak: vec!["a.b.c".into()], ..Default::default() }), "a Flatpak brings its own parts");
    }

    #[test]
    fn what_pacman_and_the_servers_say() {
        let f = files("extra vlc https://m.example/extra/vlc-3-1-x86_64.pkg.tar.zst\nextra libmng file:///var/cache/pacman/pkg/libmng-2-1.pkg.tar.zst\n\n");
        assert_eq!(f.iter().map(|f| f.package.as_str()).collect::<Vec<_>>(), ["vlc"], "what is here already is not asked about");
        assert_eq!(unknown("error: target not found: foo\nerror: target not found: bar-git\n"), ["foo", "bar-git"]);
        assert!(unknown("error: failed to prepare transaction (conflicting dependencies)\n").is_empty());
        // no answer (000) and a busy server (503) are no reason
        assert_eq!(not_there("0 200\n1 404\n2 000\n3 503\n4 410\n"), [1, 4]);
    }

    #[test]
    fn a_failure_an_update_helps_with_is_known() {
        assert!(lists_too_old("error: failed retrieving file 'vlc-3.pkg.tar.zst' from m.example : The requested URL returned error: 404"));
        assert!(lists_too_old("error: target not found: vlc") && lists_too_old(&format!("not started: {BEHIND}")));
        assert!(!lists_too_old("Could not resolve host: m.example") && !lists_too_old("conflicting files"));
    }
}
