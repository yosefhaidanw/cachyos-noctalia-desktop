//! The disks of a Windows on this PC, for copying one's own files from them.
//!
//! The rule: nothing here ever writes to a Windows disk, repairs it, or opens it for writing.
//! [`list`] asks `lsblk`, which only reads what the kernel and udev know. Opening is udisks' work
//! (apps/andalus-center/src/udisks.rs), only when the person presses the button and with
//! [`OPTIONS`]; [`read_only`] then checks that the kernel really holds it read-only. A disk that
//! is locked by BitLocker or that Windows left asleep is explained, never forced.
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The only mount options there are.
pub const OPTIONS: &str = "ro";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ntfs,
    /// encrypted by Windows, and locked
    BitLocker,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// /dev/nvme0n1p3
    pub path: String,
    pub kind: Kind,
    /// the name it was given ("Windows", "Data"), or empty
    pub label: String,
    pub size: u64,
    pub model: String,
    pub uuid: String,
    /// where it is open already
    pub mounted: Option<String>,
}

const COLUMNS: &str = "PATH,FSTYPE,LABEL,PARTLABEL,PARTTYPE,PARTFLAGS,SIZE,UUID,MODEL,MOUNTPOINTS";
/// Partitions of the PC's maker and of Windows itself, with nothing of the person in them.
const NOT_FOR_PEOPLE: [&str; 3] = ["de94bba4-06d1-4d40-a16a-bfd50179d6ac", "c12a7328-f81f-11d2-ba4b-00a0c93ec93b", "e3c9e316-0b5c-4db8-817d-f92df00215ae"];
/// (the "System Reserved" partition of older installations has 100 to 600 MB)
const SMALL: u64 = 1 << 30;

fn words(v: &Value, k: &str) -> String {
    let s = v.get(k).and_then(Value::as_str).unwrap_or_default();
    s.chars().filter(|c| !c.is_control()).take(80).collect::<String>().trim().to_string()
}

fn walk(v: &Value, model: &str, depth: usize, out: &mut Vec<Disk>) {
    if depth > 8 {
        return;
    }
    let own = words(v, "model");
    let model = if own.is_empty() { model } else { &own };
    let kids: Vec<&Value> = v.get("children").and_then(Value::as_array).into_iter().flatten().collect();
    let kind = match words(v, "fstype").to_lowercase().as_str() {
        "ntfs" | "ntfs3" => Some(Kind::Ntfs),
        // (unlocked: what is in it is listed instead)
        "bitlocker" if kids.is_empty() => Some(Kind::BitLocker),
        _ => None,
    };
    let path = words(v, "path");
    let size = v.get("size").and_then(|s| s.as_u64().or_else(|| s.as_str()?.parse().ok())).unwrap_or(0);
    let hidden = NOT_FOR_PEOPLE.contains(&words(v, "parttype").to_lowercase().as_str()) || size < SMALL;
    if let Some(kind) = kind.filter(|_| !hidden && path.starts_with("/dev/")) {
        let label = words(v, "label");
        // ("Basic data partition" is what every one of them is called)
        let part = words(v, "partlabel");
        let label = if label.is_empty() && !part.eq_ignore_ascii_case("basic data partition") { part } else { label };
        let mounted = v.get("mountpoints").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).find(|m| m.starts_with('/')).map(str::to_string);
        out.push(Disk { path, kind, label, size, model: model.to_string(), uuid: words(v, "uuid"), mounted });
    }
    for k in kids {
        walk(k, model, depth + 1, out);
    }
}

/// What `lsblk -J -b` said.
pub fn parse(json: &str) -> Option<Vec<Disk>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let mut out = vec![];
    for d in v.get("blockdevices")?.as_array()? {
        walk(d, "", 0, &mut out);
    }
    // (one partition can stand under two parents)
    let mut seen = std::collections::HashSet::new();
    out.retain(|d| seen.insert(d.path.clone()));
    Some(out)
}

/// The Windows disks of this PC; None when it could not be asked.
/// ANDALUS_CENTER_WIN_DISKS=<file> stands in for lsblk's answer (pictures, tests).
pub fn list() -> Option<Vec<Disk>> {
    if let Some(f) = fake() {
        return parse(&std::fs::read_to_string(f).ok()?);
    }
    parse(&crate::system::output_c("lsblk", &["-J", "-b", "-o", COLUMNS], 10)?)
}

/// Nothing real is looked at or opened then.
pub fn fake() -> Option<PathBuf> {
    std::env::var_os("ANDALUS_CENTER_WIN_DISKS").filter(|v| !v.is_empty()).map(Into::into)
}

/// `\040` → a space, as the kernel writes paths.
fn unescape(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let oct = b.get(i + 1..i + 4).filter(|d| b[i] == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)));
        match oct {
            Some(d) => {
                out.push(d.iter().fold(0u32, |a, c| a * 8 + u32::from(c - b'0')) as u8);
                i += 4;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    out
}

/// Does the kernel hold what is mounted at `at` read-only (the whole file system, not only this way
/// to it)? None: nothing is mounted there. `info`: /proc/self/mountinfo.
pub fn read_only_in(info: &str, at: &str) -> Option<bool> {
    // (the last one lies on top)
    info.lines()
        .rev()
        .filter_map(|l| {
            let (a, b) = l.split_once(" - ")?;
            let point = a.split(' ').nth(4)?;
            (unescape(point) == at.as_bytes()).then(|| b.split(' ').nth(2).is_some_and(|o| o.split(',').any(|o| o == "ro")))
        })
        .next()
}

pub fn read_only(at: &str) -> Option<bool> {
    read_only_in(&std::fs::read_to_string("/proc/self/mountinfo").ok()?, at)
}

/// Folders with a person's files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Folder {
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
}

const FOLDERS: [(Folder, &str); 6] =
    [(Folder::Desktop, "Desktop"), (Folder::Documents, "Documents"), (Folder::Downloads, "Downloads"), (Folder::Pictures, "Pictures"), (Folder::Music, "Music"), (Folder::Videos, "Videos")];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub name: String,
    pub home: PathBuf,
    /// which folder, where, and whether it is the one OneDrive keeps
    pub folders: Vec<(Folder, PathBuf, bool)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inside {
    pub people: Vec<Person>,
    /// Windows did not shut down fully: what it wrote last may be missing here
    pub asleep: bool,
}

/// A real folder (Windows' old names are links to elsewhere).
fn is_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

/// Is there anything in it (what cannot be read is shown: the file manager says why)?
fn has_something(p: &Path) -> bool {
    std::fs::read_dir(p).map_or(true, |mut d| d.any(|e| e.map_or(true, |e| !e.file_name().eq_ignore_ascii_case("desktop.ini"))))
}

/// What of a person's there is on an opened disk. It only looks.
pub fn inside(root: &Path) -> Inside {
    let mut out = Inside::default();
    let mut mark = [0u8; 4];
    out.asleep = std::fs::File::open(root.join("hiberfil.sys")).and_then(|mut f| f.read_exact(&mut mark)).is_ok() && mark.eq_ignore_ascii_case(b"hibr");
    for e in std::fs::read_dir(root.join("Users")).into_iter().flatten().flatten() {
        let home = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if !is_dir(&home) || ["default", "default user", "all users", "public", "defaultuser0", "wdagutilityaccount"].contains(&name.to_lowercase().as_str()) {
            continue;
        }
        let mut drives: Vec<PathBuf> = std::fs::read_dir(&home).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("OneDrive")).map(|e| e.path()).filter(|p| is_dir(p)).collect();
        drives.sort();
        let mut folders = vec![];
        for (f, n) in FOLDERS {
            let places = std::iter::once((home.join(n), false)).chain(drives.iter().map(|d| (d.join(n), true)));
            folders.extend(places.filter(|(p, _)| is_dir(p) && has_something(p)).map(|(p, cloud)| (f, p, cloud)));
        }
        out.people.push(Person { name, home, folders });
    }
    out.people.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    const LSBLK: &str = r#"{"blockdevices":[
      {"path":"/dev/nvme0n1","fstype":null,"label":null,"partlabel":null,"parttype":null,"size":1000204886016,"uuid":null,"model":"Sample SSD 1TB","mountpoints":[null],"children":[
        {"path":"/dev/nvme0n1p1","fstype":"vfat","label":"SYSTEM","partlabel":"EFI system partition","parttype":"c12a7328-f81f-11d2-ba4b-00a0c93ec93b","size":104857600,"uuid":"AAAA-0001","model":null,"mountpoints":[null]},
        {"path":"/dev/nvme0n1p2","fstype":null,"parttype":"e3c9e316-0b5c-4db8-817d-f92df00215ae","size":16777216},
        {"path":"/dev/nvme0n1p3","fstype":"ntfs","label":null,"partlabel":"Basic data partition","parttype":"ebd0a0a2-b9e5-4433-87c0-68b6b72699c7","size":"500000000000","uuid":"01D0","model":null,"mountpoints":[null]},
        {"path":"/dev/nvme0n1p4","fstype":"ntfs","label":"Recovery","parttype":"DE94BBA4-06D1-4D40-A16A-BFD50179D6AC","size":2000000000},
        {"path":"/dev/nvme0n1p5","fstype":"btrfs","label":"linux","size":400000000000,"mountpoints":["/","/home"]}]},
      {"path":"/dev/sda","size":2000000000000,"model":"Sample HDD","children":[
        {"path":"/dev/sda1","fstype":"ntfs","label":"System Reserved","size":104857600},
        {"path":"/dev/sda2","fstype":"ntfs","label":"ألعاب","size":1000000000000,"mountpoints":["/run/media/me/games"]},
        {"path":"/dev/sda3","fstype":"BitLocker","label":null,"size":500000000000,"mountpoints":[null]},
        {"path":"/dev/sda4","fstype":"BitLocker","size":500000000000,"children":[{"path":"/dev/mapper/bitlk-1","fstype":"ntfs","label":"Open","size":499000000000}]}]}]}"#;

    #[test]
    fn only_disks_with_a_persons_files_are_listed() {
        let v = parse(LSBLK).unwrap();
        assert_eq!(v.iter().map(|d| d.path.as_str()).collect::<Vec<_>>(), ["/dev/nvme0n1p3", "/dev/sda2", "/dev/sda3", "/dev/mapper/bitlk-1"]);
        assert_eq!((v[0].label.as_str(), v[0].size, v[0].model.as_str()), ("", 500_000_000_000, "Sample SSD 1TB"));
        assert_eq!(v[1].mounted.as_deref(), Some("/run/media/me/games"));
        assert_eq!(v[2].kind, Kind::BitLocker);
        assert!(parse("").is_none() && parse("{}").is_none());
        assert_eq!(parse("{\"blockdevices\":[]}"), Some(vec![]));
    }

    #[test]
    fn read_only_is_what_the_kernel_says_of_the_file_system() {
        let info = "36 25 259:3 / /run/media/me/My\\040Disk ro,nosuid shared:1 - ntfs3 /dev/nvme0n1p3 ro,uid=1000\n\
                    37 25 259:4 / /mnt/bind ro,relatime - ntfs3 /dev/sda2 rw,uid=1000\n\
                    38 25 259:5 / /mnt/twice rw - ntfs3 /dev/a ro\n39 25 259:6 / /mnt/twice rw - ntfs3 /dev/b rw,errors=remount-ro\n";
        assert_eq!(read_only_in(info, "/run/media/me/My Disk"), Some(true));
        assert_eq!(read_only_in(info, "/mnt/bind"), Some(false), "only this way to it is read-only");
        assert_eq!(read_only_in(info, "/mnt/twice"), Some(false), "the one on top counts; remount-ro is not ro");
        assert_eq!(read_only_in(info, "/elsewhere"), None);
        assert_eq!(OPTIONS, "ro");
    }

    #[test]
    fn a_persons_folders_are_found_and_nothing_is_changed() {
        let d = Scratch::new("windisk");
        for p in ["Users/Public/Documents", "Users/Default/Desktop", "Users/سارة/Documents/work", "Users/سارة/Pictures", "Users/سارة/OneDrive - School/Desktop/a", "Users/سارة/Downloads/x", "Users/Empty"] {
            std::fs::create_dir_all(d.join(p)).unwrap();
        }
        std::fs::write(d.join("Users/سارة/Pictures/desktop.ini"), "x").unwrap();
        std::fs::write(d.join("Users/desktop.ini"), "x").unwrap();
        std::os::unix::fs::symlink("/etc", d.join("Users/All Users")).unwrap();
        std::os::unix::fs::symlink("/etc", d.join("Users/سارة/Music")).unwrap();
        let i = inside(&d);
        assert_eq!(i.people.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Empty", "سارة"]);
        assert_eq!(i.people[1].folders.iter().map(|f| (f.0, f.2)).collect::<Vec<_>>(), [(Folder::Desktop, true), (Folder::Documents, false), (Folder::Downloads, false)]);
        assert!(!i.asleep);
        for (mark, asleep) in [("hibr....", true), ("HIBR", true), ("wake", false), ("\0\0\0\0", false), ("hi", false)] {
            std::fs::write(d.join("hiberfil.sys"), mark).unwrap();
            assert_eq!(inside(&d).asleep, asleep, "{mark:?}");
        }
        assert_eq!(inside(&d.join("nothing")), Inside::default());
    }
}
