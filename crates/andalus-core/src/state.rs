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
