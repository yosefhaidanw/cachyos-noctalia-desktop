//! A folder for one test, gone when the test is over. It lies beside the test program (in cargo's
//! target folder), never in /tmp: that is memory on most systems, and what an interrupted run
//! leaves there stays until a restart. What such a run leaves here goes with the next one.
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Once;

pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Scratch {
        static N: AtomicU32 = AtomicU32::new(0);
        static SWEEP: Once = Once::new();
        let exe = std::env::current_exe().expect("the test program's path");
        let base = exe.parent().expect("the test program's folder").join("scratch");
        SWEEP.call_once(|| sweep(&base));
        let d = base.join(format!("{}-{}-{tag}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&d).expect("a folder for the test");
        Scratch(d)
    }
}

/// Remove what runs that are over have left.
fn sweep(base: &Path) {
    for e in std::fs::read_dir(base).into_iter().flatten().flatten() {
        let name = e.file_name();
        let pid = name.to_str().and_then(|n| n.split('-').next()).and_then(|p| p.parse::<u32>().ok());
        if pid.is_some_and(|p| !Path::new("/proc").join(p.to_string()).exists()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_stays_behind() {
        let d = Scratch::new("own");
        let p = d.to_path_buf();
        std::fs::write(d.join("f"), "x").unwrap();
        drop(d);
        assert!(!p.exists());
        // of a run that was cut off (no process has the highest number)
        let old = p.with_file_name(format!("{}-0-cut", u32::MAX));
        std::fs::create_dir_all(old.join("a")).unwrap();
        let mine = Scratch::new("mine");
        sweep(p.parent().unwrap());
        assert!(!old.exists() && mine.exists());
    }
}
