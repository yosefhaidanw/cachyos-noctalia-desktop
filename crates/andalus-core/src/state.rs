//! What Andalus remembers: `~/.local/state/andalus/`.
//!
//! - `runs/<unix-time>-<kind>.json`: every plan that was reviewed or applied, with its result,
//!   for the History page and for support.
//! - `journal.jsonl`: one line per change actually made, with the value from before it, so a tweak
//!   can be undone (WinUtil's `OriginalValue` idea). Written by the apply step (phase 3).
use crate::{data, Result};
use serde::Serialize;
use std::io::Write;
use std::path::PathBuf;

pub fn dir() -> PathBuf {
    match std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v).join("andalus"),
        None => data::home().join(".local/state/andalus"),
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Save a run record; returns its path.
pub fn record_run<T: Serialize>(kind: &str, value: &T) -> Result<PathBuf> {
    let d = dir().join("runs");
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let body = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    // two records in one second (Undo pressed twice) are two files: the second one over the first
    // made a run that was undone look as if it were still in effect
    let t = now();
    let mut n = 0;
    loop {
        let p = d.join(if n == 0 { format!("{t}-{kind}.json") } else { format!("{t}-{n}-{kind}.json") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(mut f) => {
                f.write_all(&body).map_err(|e| format!("{}: {e}", p.display()))?;
                return Ok(p);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
    }
}

/// Every record of this kind ("apply", "undo") that can be read.
pub fn records(kind: &str) -> Vec<serde_json::Value> {
    let end = format!("-{kind}.json");
    let Ok(rd) = std::fs::read_dir(dir().join("runs")) else { return vec![] };
    rd.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(&end)).filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok()).collect()
}

/// Change the record of `run` in its place (a run that went on).
pub fn amend_run(kind: &str, run: &str, f: impl FnOnce(&mut serde_json::Value)) {
    let end = format!("-{kind}.json");
    let files = std::fs::read_dir(dir().join("runs")).into_iter().flatten().flatten().map(|e| e.path());
    for p in files.filter(|p| p.to_string_lossy().ends_with(&end)) {
        let Some(mut v) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
        if v.get("run").and_then(|r| r.as_str()) == Some(run) {
            f(&mut v);
            if let Ok(b) = serde_json::to_vec_pretty(&v) {
                let _ = crate::apply::write_atomic(&p, &b);
            }
            return;
        }
    }
}

/// What becomes of a file's text from version N to N + 1 (None: nothing to change). The format of
/// the files here is the number of these steps.
type Step = fn(name: &str, text: &str) -> Option<String>;
const STEPS: &[Step] = &[renamed_ids];

/// 0 → 1: the options of the last look by the names of now.
fn renamed_ids(name: &str, text: &str) -> Option<String> {
    let mut v: serde_json::Value = serde_json::from_str(text).ok().filter(|_| name == "look-last.json")?;
    let mut changed = false;
    for o in v.get_mut("options")?.as_array_mut()? {
        let new = o.as_str().map(|id| data::current_id("tweak", id).to_string())?;
        changed |= o.as_str() != Some(&new);
        *o = new.into();
    }
    changed.then(|| v.to_string())
}

/// Bring the files of an older Andalus into the format of this one. The files that change are
/// copied to `before-<version>/` first. An error: a newer Andalus wrote them, and this one would
/// not understand (or spoil) what it says there. Cheap when there is nothing to do.
pub fn migrate() -> Result<()> {
    migrate_with(&dir(), STEPS)
}

fn migrate_with(d: &std::path::Path, steps: &[Step]) -> Result<()> {
    let mark = d.join("version");
    let have: u32 = match std::fs::read_to_string(&mark) {
        Ok(t) => t.trim().parse().map_err(|_| format!("{}: not a number", mark.display()))?,
        Err(_) => 0,
    };
    let want = steps.len() as u32;
    if have > want {
        return Err(t!("state_newer", "a newer Andalus was used here and wrote its history in a newer form: update Andalus, then try again").render(crate::l10n::session_lang()));
    }
    if have == want {
        return Ok(());
    }
    let err = |p: &std::path::Path, e: std::io::Error| format!("{}: {e}", p.display());
    if d.is_dir() {
        let keep = d.join(format!("before-{want}"));
        for name in ["journal.jsonl", "written.jsonl", "look-last.json"] {
            let f = d.join(name);
            let Ok(old) = std::fs::read_to_string(&f) else { continue };
            let new = steps[have as usize..].iter().fold(old.clone(), |t, s| s(name, &t).unwrap_or(t));
            if new != old {
                std::fs::create_dir_all(&keep).map_err(|e| err(&keep, e))?;
                // (a migration that was cut off: the first copy is the real one)
                if !keep.join(name).exists() {
                    std::fs::copy(&f, keep.join(name)).map_err(|e| err(&f, e))?;
                }
                crate::apply::write_atomic(&f, new.as_bytes())?;
            }
        }
    }
    std::fs::create_dir_all(d).map_err(|e| err(d, e))?;
    // last: until it is there the steps run again, on files they leave as they are
    crate::apply::write_atomic(&mark, format!("{want}\n").as_bytes())
}

#[derive(Debug, Serialize)]
pub struct JournalEntry<'a> {
    pub time: u64,
    pub tweak: &'a str,
    pub action: &'a str,
    /// the value / file content / unit state before the change (None = did not exist)
    pub before: Option<&'a str>,
}

pub fn journal(tweak: &str, action: &str, before: Option<&str>) -> Result<()> {
    let d = dir();
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let line = serde_json::to_string(&JournalEntry { time: now(), tweak, action, before }).map_err(|e| e.to_string())?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(d.join("journal.jsonl"))
        .map_err(|e| e.to_string())?;
    writeln!(f, "{line}").map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_files_are_brought_along_and_kept() {
        let s = crate::scratch::Scratch::new("state-migrate");
        let d = s.join("andalus");
        std::fs::create_dir_all(&d).unwrap();
        let old = "{\"run\":\"5\",\"options\":[\"look-buttons-macos\",\"look-icons-breeze\"]}";
        std::fs::write(d.join("look-last.json"), old).unwrap();
        std::fs::write(d.join("journal.jsonl"), "{\"run\":\"5\"}\n").unwrap();
        let read = |n: &str| std::fs::read_to_string(d.join(n)).unwrap();
        migrate_with(&d, STEPS).unwrap();
        assert!(read("look-last.json").contains("look-buttons-windows-plain"));
        assert_eq!(read("before-1/look-last.json"), old);
        assert!(!d.join("before-1/journal.jsonl").exists(), "what does not change is not copied");
        assert_eq!(read("version"), "1\n");
        // done once; a step added later starts from there
        std::fs::write(d.join("look-last.json"), old).unwrap();
        migrate_with(&d, STEPS).unwrap();
        assert_eq!(read("look-last.json"), old);
        fn two(name: &str, t: &str) -> Option<String> {
            (name == "journal.jsonl").then(|| t.replace("\"5\"", "\"6\""))
        }
        migrate_with(&d, &[renamed_ids, two]).unwrap();
        assert_eq!((read("journal.jsonl").as_str(), read("before-2/journal.jsonl").as_str(), read("version").as_str()), ("{\"run\":\"6\"}\n", "{\"run\":\"5\"}\n", "2\n"));
        // an older Andalus after that touches nothing
        assert!(migrate_with(&d, STEPS).is_err());
        // a new PC
        let n = s.join("new");
        migrate_with(&n, STEPS).unwrap();
        assert!(n.join("version").is_file());
    }
}
