//! The small files that hold a person's choices: read so that a damaged one is never lost, written
//! so that there is never half of one.
//!
//! A file that is there but cannot be understood is moved beside itself as `<name>.broken` (the
//! next one as `.broken-2`, …) before anybody starts from the defaults: the first save would write
//! over it.
use crate::Result;
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};

/// A file that could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Damaged {
    pub file: PathBuf,
    /// where it is now; None: it could not be moved (it is still where it was)
    pub kept: Option<PathBuf>,
}

/// What `parse` makes of the file; the default where there is none, or none that can be read.
pub fn read<T: Default>(p: &Path, parse: impl FnOnce(&[u8]) -> Option<T>) -> (T, Option<Damaged>) {
    match std::fs::read(p) {
        Ok(b) => match parse(&b) {
            Some(v) => (v, None),
            None => (T::default(), Some(aside(p))),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (T::default(), None),
        Err(_) => (T::default(), Some(aside(p))),
    }
}

pub fn read_json<T: Default + DeserializeOwned>(p: &Path) -> (T, Option<Damaged>) {
    read(p, |b| serde_json::from_slice(b).ok())
}

/// Move the file to the first free `<name>.broken`.
pub fn aside(p: &Path) -> Damaged {
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
    let to = (1..1000).map(|n| p.with_file_name(if n == 1 { format!("{name}.broken") } else { format!("{name}.broken-{n}") })).find(|t| t.symlink_metadata().is_err());
    let kept = to.filter(|t| std::fs::rename(p, t).is_ok());
    Damaged { file: p.to_path_buf(), kept }
}

/// Write the whole file in one move (its folder is made): the old one or the new one is there,
/// whatever happens in between.
pub fn write(p: &Path, body: &[u8]) -> Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    crate::apply::write_atomic(p, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    type M = BTreeMap<String, u32>;

    #[test]
    fn a_damaged_file_is_kept_and_never_written_over() {
        let d = crate::scratch::Scratch::new("keep");
        let p = d.join("a/set.json");
        assert_eq!(read_json::<M>(&p), (M::new(), None), "no file is no damage");
        write(&p, b"{\"a\":1}").unwrap();
        assert_eq!(read_json::<M>(&p).0["a"], 1);
        for (n, half) in [("set.json.broken", "{\"a\":1"), ("set.json.broken-2", ""), ("set.json.broken-3", "\u{0}\u{0}")] {
            std::fs::write(&p, half).unwrap();
            let (v, bad) = read_json::<M>(&p);
            assert_eq!((v, bad.unwrap().kept), (M::new(), Some(p.with_file_name(n))));
            assert_eq!(std::fs::read_to_string(p.with_file_name(n)).unwrap(), half);
            assert_eq!(read_json::<M>(&p).1, None, "said once");
            write(&p, b"{}").unwrap();
        }
        assert_eq!(std::fs::read_to_string(p.with_file_name("set.json.broken")).unwrap(), "{\"a\":1");
        // nothing half written lies around
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 4);
    }

    #[test]
    fn a_failed_save_says_so_and_leaves_the_old_file() {
        use std::os::unix::fs::PermissionsExt;
        let d = crate::scratch::Scratch::new("keep-ro");
        let p = d.join("set.json");
        write(&p, b"old").unwrap();
        std::fs::set_permissions(&*d, std::fs::Permissions::from_mode(0o500)).unwrap();
        let r = write(&p, b"new");
        // (root writes anywhere)
        if std::fs::write(d.join("x"), "").is_err() {
            assert!(r.is_err());
            assert_eq!(std::fs::read(&p).unwrap(), b"old");
        }
        std::fs::set_permissions(&*d, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
}
