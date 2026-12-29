//! What of this PC matters for games and is not read elsewhere: whether the games lie on a disk of
//! Windows, and whether a laptop has two graphics cards. Read only; `root` is "/" or a made-up PC.
use crate::steamlib::Library;
use std::path::{Path, PathBuf};

/// A disk of Windows with games on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsDisk {
    pub place: PathBuf,
    pub games: usize,
}

/// Is this a file system of Windows? (`fuseblk`: ntfs-3g, or exFAT through FUSE.) Proton needs names
/// and rights these do not have.
fn of_windows(fs: &str) -> bool {
    matches!(fs, "ntfs" | "ntfs3" | "fuseblk" | "exfat" | "vfat")
}

/// The places with a file system of Windows that hold Steam's games.
pub fn windows_disks(root: &Path, lib: &Library) -> Vec<WindowsDisk> {
    let mounts = crate::live::mount_points(root);
    let mut out: Vec<WindowsDisk> = vec![];
    for g in lib.games.iter().filter(|g| g.folder.is_absolute()) {
        let on = mounts.iter().filter(|(p, _)| g.folder.starts_with(p)).max_by_key(|(p, _)| p.as_os_str().len());
        let Some((place, _)) = on.filter(|(_, fs)| of_windows(fs)) else { continue };
        match out.iter_mut().find(|d| d.place == *place) {
            Some(d) => d.games += 1,
            None => out.push(WindowsDisk { place: place.clone(), games: 1 }),
        }
    }
    out
}

/// A laptop whose games may run on the slower of its two graphics cards: the name of the NVIDIA one.
/// A PC with a battery, an NVIDIA card and one of AMD or Intel; the kernel's driver is loaded for both.
pub fn second_card(root: &Path) -> Option<String> {
    if !crate::sensors::laptop_at(root) {
        return None;
    }
    let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default().trim().to_string();
    let cards: Vec<String> = std::fs::read_dir(root.join("sys/class/drm")).ok()?.flatten().filter(|e| e.file_name().to_str().and_then(|n| n.strip_prefix("card")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))).map(|e| read(e.path().join("device/vendor"))).collect();
    let has = |v: &str| cards.iter().any(|c| c == v);
    if !(has("0x10de") && (has("0x1002") || has("0x8086"))) {
        return None;
    }
    let named = std::fs::read_dir(root.join("proc/driver/nvidia/gpus")).into_iter().flatten().flatten().find_map(|e| {
        let t = read(e.path().join("information"));
        t.lines().find_map(|l| l.strip_prefix("Model:")).map(|m| m.trim().trim_start_matches("NVIDIA ").to_string())
    });
    Some(named.filter(|n| !n.is_empty() && !n.contains("Unknown")).unwrap_or_else(|| "NVIDIA".into()))
}

/// The newest Proton-GE Steam can use here ("GE-Proton11-6"): in Steam's folder for such versions or
/// the system's.
pub fn proton_ge(root: &Path, home: &Path) -> Option<String> {
    let numbers = |n: &str| -> Vec<u32> { n.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect() };
    let places = [
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        home.join(".var/app/com.valvesoftware.Steam/data/Steam"),
        root.join("usr/share/steam"),
    ];
    places
        .iter()
        .filter_map(|p| std::fs::read_dir(p.join("compatibilitytools.d")).ok())
        .flat_map(|d| d.flatten())
        .filter(|e| e.path().join("compatibilitytool.vdf").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("GE-Proton") || n.to_lowercase().starts_with("proton-ge"))
        .max_by_key(|n| numbers(n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use crate::steamlib::Game;

    #[test]
    fn the_newest_proton_ge_is_found() {
        let s = Scratch::new("proton-ge");
        let home = s.join("home/me");
        assert_eq!(proton_ge(&s, &home), None);
        for n in ["GE-Proton9-27", "GE-Proton11-6", "GE-Proton11-10", "LegacyRuntime"] {
            put(home.join(".local/share/Steam/compatibilitytools.d").join(n).join("compatibilitytool.vdf"), "x");
        }
        std::fs::create_dir_all(home.join(".local/share/Steam/compatibilitytools.d/GE-Proton99-1")).unwrap();
        assert_eq!(proton_ge(&s, &home).as_deref(), Some("GE-Proton11-10"), "half a download does not count");
    }

    fn put(p: PathBuf, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn games_on_a_disk_of_windows() {
        let r = Scratch::new("ready-disk");
        put(r.join("proc/self/mountinfo"), "1 1 0:37 / / rw - btrfs /dev/a rw\n2 1 8:1 / /mnt/My\\040Games rw - ntfs3 /dev/b rw\n3 2 8:2 / /mnt/My\\040Games/linux rw - ext4 /dev/c rw\n4 1 8:3 / /mnt/old rw - fuseblk /dev/d rw\n");
        let g = |f: &str| Game { folder: f.into(), ..Default::default() };
        let lib = Library { games: vec![g("/home/x/Steam/a"), g("/mnt/My Games/s/a"), g("/mnt/My Games/s/b"), g("/mnt/My Games/linux/c"), g("/mnt/older/d"), g("")], ..Default::default() };
        assert_eq!(windows_disks(&r, &lib), [WindowsDisk { place: "/mnt/My Games".into(), games: 2 }]);
        assert!(windows_disks(&r.join("nothing"), &lib).is_empty());
    }

    #[test]
    fn a_laptop_with_two_cards() {
        let r = Scratch::new("ready-cards");
        let card = |n: &str, v: &str| put(r.join(format!("sys/class/drm/{n}/device/vendor")), v);
        card("card0", "0x8086\n");
        card("card1", "0x10de\n");
        assert_eq!(second_card(&r), None, "not a laptop");
        put(r.join("sys/class/dmi/id/chassis_type"), "10\n");
        assert_eq!(second_card(&r).as_deref(), Some("NVIDIA"));
        put(r.join("proc/driver/nvidia/gpus/0000:01:00.0/information"), "Model: \t\t NVIDIA GeForce RTX 4060 Laptop GPU\nIRQ: 1\n");
        assert_eq!(second_card(&r).as_deref(), Some("GeForce RTX 4060 Laptop GPU"));
        std::fs::remove_dir_all(r.join("sys/class/drm/card0")).unwrap();
        card("card1-eDP-1", "0x8086\n");
        assert_eq!(second_card(&r), None, "a plug is not a card");
    }
}
