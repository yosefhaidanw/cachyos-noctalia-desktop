//! What pacman's log says about full updates. The one reader of it for "after an update" (updates) and
//! for the report.
use crate::times;
use std::path::Path;

/// A full update that reached its end.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Full {
    /// when it was begun, seconds since 1970
    pub at: Option<i64>,
    /// the same by the clock on the wall: "2026-12-27" ("?": the line has no date)
    pub day: String,
    pub packages: usize,
    /// those of [`TELLING`]: package, old version, new version
    pub parts: Vec<(String, String, String)>,
}

/// Packages whose update often is what changed: the kernel, graphics, what runs inside the devices.
const TELLING: &[&str] = &["linux", "linux-lts", "linux-zen", "linux-hardened", "linux-cachyos", "linux-cachyos-lts", "linux-cachyos-bore", "linux-cachyos-eac", "mesa", "vulkan-radeon", "vulkan-intel", "nvidia-utils", "nvidia-open-dkms", "linux-firmware", "amd-ucode", "intel-ucode", "sof-firmware"];

/// The end of the log under `root`: months of updates. "": there is none.
pub fn tail(root: &Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let read = || {
        let mut f = std::fs::File::open(root.join("var/log/pacman.log")).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(4 << 20))).ok()?;
        let mut b = vec![];
        f.read_to_end(&mut b).ok()?;
        Some(String::from_utf8_lossy(&b).into_owned())
    };
    read().unwrap_or_default()
}

/// When a line was written.
pub fn stamp(l: &str) -> Option<i64> {
    times::iso(l.strip_prefix('[')?.split(']').next()?)
}

/// The full updates that reached their packages, the oldest first; not one that was only begun and
/// refused.
pub fn fulls(log: &str) -> Vec<Full> {
    let (mut all, mut now): (Vec<Full>, Option<Full>) = (vec![], None);
    for l in log.lines() {
        if l.contains("starting full system upgrade") {
            let day: String = l.trim_start_matches('[').chars().take(10).collect();
            let date = day.len() == 10 && day.bytes().all(|b| b.is_ascii_digit() || b == b'-');
            now = Some(Full { at: stamp(l), day: if date { day } else { "?".into() }, ..Default::default() });
        } else if l.contains("[PACMAN] Running") {
            now = None;
        } else if let (Some(u), Some((_, up))) = (now.as_mut(), l.split_once("[ALPM] upgraded ")) {
            u.packages += 1;
            if let Some((name, v)) = up.split_once(" (").filter(|(n, _)| TELLING.contains(n)) {
                if let Some((a, b)) = v.trim_end().trim_end_matches(')').split_once(" -> ") {
                    u.parts.push((name.into(), a.into(), b.into()));
                }
            }
        } else if l.contains("[ALPM] transaction completed") {
            all.extend(now.take());
        }
    }
    all
}

/// The last one that brought something new.
pub fn last_new(log: &str) -> Option<Full> {
    fulls(log).into_iter().rfind(|u| u.packages > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_updates_that_came_to_their_end() {
        let u = last_new(include_str!("../samples/trouble/pacman.log")).unwrap();
        assert!(u.packages > 0 && u.at.is_some() && u.day.starts_with("20"));
        // begun and never finished
        assert_eq!(last_new("[2026-12-26T08:30:00+0300] [PACMAN] starting full system upgrade\n"), None);
        assert_eq!(last_new(""), None);
        // one that found nothing new is an update, but no news
        let log = "[2026-12-01T10:00:00+0000] [PACMAN] starting full system upgrade\n[2026-12-01T10:00:09+0000] [ALPM] upgraded mesa (1 -> 2)\n[2026-12-01T10:00:10+0000] [ALPM] transaction completed\n[2026-12-02T10:00:00+0000] [PACMAN] starting full system upgrade\n[2026-12-02T10:00:10+0000] [ALPM] transaction completed\n";
        assert_eq!(fulls(log).len(), 2);
        assert_eq!(last_new(log).unwrap().day, "2026-12-01");
    }
}
