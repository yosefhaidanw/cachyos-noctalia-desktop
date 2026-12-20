//! Where the data files live: `$ANDALUS_DATA`, else `/usr/share/andalus` (installed), else the
//! repository's `data/` (development builds), plus the repository root for files that tweaks
//! compare against (`system/`, `brave/`, `dotfiles/`).
use std::path::{Path, PathBuf};

fn repo_data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

pub fn dir() -> PathBuf {
    if let Some(v) = std::env::var_os("ANDALUS_DATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(v);
    }
    let sys = PathBuf::from("/usr/share/andalus");
    if sys.join("catalog/apps.toml").exists() {
        return sys;
    }
    repo_data()
}

/// Root that relative `source` paths of tweaks resolve against: the data dir's parent in the
/// repository (so `system/etc/keyd/default.conf` works), or the data dir itself when installed.
pub fn files_root() -> PathBuf {
    let d = dir();
    match d.parent() {
        Some(p) if p.join("system").is_dir() => p.to_path_buf(),
        _ => d,
    }
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

pub fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None => PathBuf::from(p),
    }
}

/// Every `*.toml` in a directory, sorted (missing directory = none).
pub fn tomls(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

pub fn read(p: &Path) -> crate::Result<String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}
