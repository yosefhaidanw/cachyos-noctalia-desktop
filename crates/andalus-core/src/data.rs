//! Where the data files live: `$ANDALUS_DATA`, else `/usr/share/andalus` (installed), else the
//! repository's `data/` (development builds), plus the repository root for files that tweaks
//! compare against (`system/`, `brave/`, `dotfiles/`).
use std::path::{Path, PathBuf};

#[cfg(not(andalus_packaged))]
fn repo_data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

/// The package (`RUSTFLAGS=--cfg andalus_packaged`, packaging/arch/PKGBUILD) has no repository to
/// fall back to, and no build path in its binaries.
#[cfg(andalus_packaged)]
fn repo_data() -> PathBuf {
    PathBuf::from("/usr/share/andalus")
}

static FORCED: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Pin the data directory (the root helper uses `/usr/share/andalus`, whatever the environment says).
pub fn force_dir(p: PathBuf) {
    let _ = FORCED.set(p);
}

pub fn dir() -> PathBuf {
    if let Some(p) = FORCED.get() {
        return p.clone();
    }
    if let Some(v) = std::env::var_os("ANDALUS_DATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(v);
    }
    // the unit tests check the repository's data, not an installed (older) copy
    #[cfg(all(test, not(andalus_packaged)))]
    return repo_data();
    #[allow(unreachable_code)]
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
    if d.join("system").is_dir() {
        return d;
    }
    match d.parent() {
        Some(p) if p.join("system").is_dir() => p.to_path_buf(),
        _ => d,
    }
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// Leave a folder that was deleted under us (an installer's download folder, for example), or any
/// folder with `always`: what we start inherits it, and a program without a folder may not work
/// (Ghostty 1.4 then drops all its settings and runs nothing).
pub fn settle_folder(always: bool) {
    let gone = std::env::current_dir().map_or(true, |d| !d.exists());
    if gone || always {
        let _ = std::env::set_current_dir(home()).or_else(|_| std::env::set_current_dir("/"));
    }
}

/// `~/x` → `$HOME/x`. A `~/` path that would leave the home directory (`..`) becomes an
/// impossible path, so it can never be written.
pub fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) if Path::new(rest).components().all(|c| matches!(c, std::path::Component::Normal(_))) => home().join(rest),
        Some(_) => PathBuf::from("/nonexistent/andalus-refused"),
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

#[cfg(test)]
mod tests {
    /// Every directory under `data/` goes into the package's /usr/share/andalus: v0.7.0 shipped
    /// without `data/appearance`, and every page of Andalus Center then failed to load its data.
    #[test]
    fn package_ships_every_data_dir() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(pkgbuild) = std::fs::read_to_string(root.join("packaging/arch/PKGBUILD")) else { return };
        let Ok(dirs) = std::fs::read_dir(root.join("data")) else { return };
        let line = pkgbuild.lines().find(|l| l.contains("cp -r") && l.contains("data/catalog")).expect("the PKGBUILD copies data/");
        for d in dirs.flatten().filter(|d| d.path().is_dir()) {
            let name = format!("data/{}", d.file_name().to_string_lossy());
            assert!(line.split_whitespace().any(|w| w == name), "packaging/arch/PKGBUILD does not install {name}");
        }
    }
}
