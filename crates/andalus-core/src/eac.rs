//! Easy Anti-Cheat: what CachyOS's `eac-setup` (cachyos-settings) put on this PC, so the Center
//! can take it out again through the root helper ([`crate::job::RootOp::EacRemove`]).
//!
//! The same code makes the Center's confirmation (what will change) and the helper's work, so the
//! two cannot differ. Only a fixed set is ever touched:
//!
//! - the packages eac-setup installs ([`eac_package`]), but not the CachyOS-signed systemd-boot
//!   where systemd-boot is the system's own boot manager (eac-setup made it the one that starts);
//! - on the EFI system partition: `loader/entries/cachyos-eac.conf`, and where systemd-boot is
//!   only there for EAC (Limine, rEFInd, GRUB) its own `EFI/cachyos-eac/` and the
//!   `loader/loader.conf` eac-setup wrote (only when it still says `default cachyos-eac.conf`);
//!   with GRUB also the EAC kernel's copy in `<machine-id>/linux-cachyos-eac/`;
//! - the app-menu entry eac-setup created ([`LAUNCHER`]);
//! - with GRUB, its menu built again (`grub-mkconfig`).
//!
//! Never: firmware variables (the "CachyOS EAC" boot entry is deleted by the person, with the
//! command the Center shows; the helper refuses while it exists), the Secure Boot keys, other boot
//! managers' files, Windows' files, BitLocker.
use std::path::{Path, PathBuf};

/// eac-setup's entry in the application menu ("Reboot into Easy Anti-Cheat")
pub const LAUNCHER: &str = "/usr/local/share/applications/cachyos-eac-boot.desktop";
/// the label of eac-setup's firmware boot entry
pub const EAC_LABEL: &str = "CachyOS EAC";

/// A package eac-setup installs: the only ones [`crate::job::RootOp::EacRemove`] removes.
pub fn eac_package(name: &str) -> bool {
    name == "linux-cachyos-eac" || name.starts_with("linux-cachyos-eac-") || name == "cachyos-eac-grub-hook" || name == "systemd-boot-cachyos-signed"
}

/// Where the EFI system partition is mounted (/efi, /boot/efi or /boot), from a mounts table
/// (`/proc/self/mounts`): a vfat file system on one of those.
pub fn esp_mount(mounts: &str) -> Option<String> {
    ["/efi", "/boot/efi", "/boot"]
        .into_iter()
        .find(|want| {
            mounts.lines().any(|l| {
                let f: Vec<&str> = l.split_whitespace().collect();
                f.len() > 2 && f[1] == *want && f[2] == "vfat"
            })
        })
        .map(str::to_string)
}

/// What taking the EAC setup out changes on this PC.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Removal {
    /// installed EAC packages
    pub packages: Vec<String>,
    /// files and directories, absolute (as seen from `/`)
    pub paths: Vec<String>,
    /// the GRUB menu lists "CachyOS EAC": build it again
    pub grub_menu: bool,
}

impl Removal {
    pub fn is_empty(&self) -> bool {
        self.packages.is_empty() && self.paths.is_empty() && !self.grub_menu
    }
}

fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// systemd-boot is this PC's own boot manager (not only eac-setup's copy for EAC): its files are
/// in `EFI/systemd`, or its menu has entries other than EAC's.
fn system_sdboot(esp: &Path) -> bool {
    if exists(&esp.join("EFI/systemd")) {
        return true;
    }
    std::fs::read_dir(esp.join("loader/entries")).is_ok_and(|rd| {
        rd.flatten().any(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n.ends_with(".conf") && n != "cachyos-eac.conf"
        })
    })
}

/// What [`crate::job::RootOp::EacRemove`] takes out, as found under `root` (`/`, or a test
/// directory): `mounts` is the mounts table, `installed` the installed package names,
/// `machine_id` the contents of /etc/machine-id.
pub fn removal(root: &Path, mounts: &str, installed: &[String], machine_id: &str) -> Removal {
    let mut r = Removal { packages: installed.iter().filter(|p| eac_package(p)).cloned().collect(), ..Default::default() };
    r.packages.sort();
    let at = |abs: &str| root.join(abs.trim_start_matches('/'));
    let grub = exists(&at("/boot/grub/grub.cfg"));
    if let Some(esp) = esp_mount(mounts) {
        let e = at(&esp);
        let mut cand: Vec<String> = vec![format!("{esp}/loader/entries/cachyos-eac.conf")];
        if system_sdboot(&e) {
            // eac-setup put the CachyOS-signed systemd-boot in place of the system's own; without
            // the package, the next `bootctl update` would install an unsigned one that Secure
            // Boot then refuses to start
            r.packages.retain(|p| p != "systemd-boot-cachyos-signed");
        } else {
            cand.push(format!("{esp}/EFI/cachyos-eac"));
            // eac-setup's own menu settings: only while they are still its words
            let lc = format!("{esp}/loader/loader.conf");
            if std::fs::read_to_string(at(&lc)).is_ok_and(|t| t.lines().any(|l| l.split_whitespace().collect::<Vec<_>>() == ["default", "cachyos-eac.conf"])) {
                cand.push(lc);
            }
        }
        let id = machine_id.trim();
        if grub && !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()) {
            cand.push(format!("{esp}/{id}/linux-cachyos-eac"));
        }
        r.paths.extend(cand.into_iter().filter(|p| exists(&at(p))));
    }
    if exists(&at(LAUNCHER)) {
        r.paths.push(LAUNCHER.to_string());
    }
    r.grub_menu = grub && std::fs::read(at("/boot/grub/grub.cfg")).is_ok_and(|b| b.windows(EAC_LABEL.len()).any(|w| w == EAC_LABEL.as_bytes()));
    r
}

/// A path [`removal`] may name (checked again by the helper before it deletes anything): the
/// launcher, or one of the EAC files on the ESP mounted at `esp`.
pub fn removable(path: &str, esp: &str) -> bool {
    if path == LAUNCHER {
        return true;
    }
    let Some(rest) = path.strip_prefix(esp).and_then(|r| r.strip_prefix('/')) else { return false };
    if Path::new(rest).components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return false;
    }
    match rest {
        "loader/entries/cachyos-eac.conf" | "EFI/cachyos-eac" | "loader/loader.conf" => true,
        r => r.split_once('/').is_some_and(|(id, tail)| tail == "linux-cachyos-eac" && !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit())),
    }
}

/// One line of `eac-status`: "[ OK ] Secure Boot is enabled" → (Ok, "Secure Boot is enabled").
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StatusMark {
    Ok,
    Warn,
    Fail,
    /// a hint under the line before
    Hint,
}

pub fn status_line(line: &str) -> Option<(StatusMark, String)> {
    for (p, m) in [("[ OK ]", StatusMark::Ok), ("[WARN]", StatusMark::Warn), ("[FAIL]", StatusMark::Fail)] {
        if let Some(r) = line.strip_prefix(p) {
            return Some((m, r.trim().to_string()));
        }
    }
    let t = line.trim();
    (line.starts_with("       ") && !t.is_empty()).then(|| (StatusMark::Hint, t.to_string()))
}

/// PathBuf of an absolute path under `root`.
pub fn under(root: &Path, abs: &str) -> PathBuf {
    root.join(abs.trim_start_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("andalus-eac-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn touch(root: &Path, abs: &str, text: &str) {
        let p = under(root, abs);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    const MOUNTS: &str = "/dev/vda2 / btrfs rw 0 0\n/dev/vda1 /boot vfat rw 0 0\n";
    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn the_esp_is_a_vfat_mount() {
        assert_eq!(esp_mount(MOUNTS).as_deref(), Some("/boot"));
        assert_eq!(esp_mount("/dev/a /boot/efi vfat rw 0 0\n/dev/b /boot ext4 rw 0 0").as_deref(), Some("/boot/efi"));
        assert_eq!(esp_mount("/dev/b /boot ext4 rw 0 0"), None);
    }

    #[test]
    fn limine_setup_is_taken_out_whole() {
        let r = tmp("limine");
        touch(&r, "/boot/EFI/cachyos-eac/systemd-bootx64.efi", "x");
        touch(&r, "/boot/EFI/limine/limine_x64.efi", "x");
        touch(&r, "/boot/EFI/Microsoft/Boot/bootmgfw.efi", "x");
        touch(&r, "/boot/loader/entries/cachyos-eac.conf", "title CachyOS (EAC)");
        touch(&r, "/boot/loader/loader.conf", "default cachyos-eac.conf\ntimeout 0\n");
        touch(&r, &format!("/boot/{ID}/linux-cachyos-eac/vmlinuz"), "x");
        touch(&r, LAUNCHER, "[Desktop Entry]");
        let installed: Vec<String> = ["linux-cachyos", "linux-cachyos-eac", "linux-cachyos-eac-nvidia-open", "systemd-boot-cachyos-signed", "limine"].map(String::from).to_vec();
        let x = removal(&r, MOUNTS, &installed, ID);
        assert_eq!(x.packages, ["linux-cachyos-eac", "linux-cachyos-eac-nvidia-open", "systemd-boot-cachyos-signed"]);
        // Limine keeps the kernel in <machine-id>/: its hook handles that copy, not this
        assert_eq!(x.paths, ["/boot/loader/entries/cachyos-eac.conf", "/boot/EFI/cachyos-eac", "/boot/loader/loader.conf", LAUNCHER]);
        assert!(!x.grub_menu);
        for p in &x.paths {
            assert!(removable(p, "/boot"), "{p}");
        }
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn systemd_boot_keeps_its_own_menu() {
        let r = tmp("sdboot");
        touch(&r, "/boot/EFI/systemd/systemd-bootx64.efi", "x");
        touch(&r, "/boot/loader/entries/cachyos-eac.conf", "x");
        touch(&r, "/boot/loader/entries/linux-cachyos.conf", "x");
        touch(&r, "/boot/loader/loader.conf", "default cachyos-eac.conf\n");
        let installed: Vec<String> = ["linux-cachyos-eac", "systemd-boot-cachyos-signed"].map(String::from).to_vec();
        let x = removal(&r, MOUNTS, &installed, ID);
        assert_eq!(x.paths, ["/boot/loader/entries/cachyos-eac.conf"]);
        // the signed systemd-boot is now the system's boot manager: it stays
        assert_eq!(x.packages, ["linux-cachyos-eac"]);
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn grub_gets_its_kernel_copy_and_menu() {
        let r = tmp("grub");
        let m = "/dev/vda1 /boot/efi vfat rw 0 0\n";
        touch(&r, "/boot/efi/EFI/cachyos-eac/systemd-bootx64.efi", "x");
        touch(&r, "/boot/efi/loader/loader.conf", "timeout 3\n");
        touch(&r, &format!("/boot/efi/{ID}/linux-cachyos-eac/vmlinuz"), "x");
        touch(&r, "/boot/grub/grub.cfg", "menuentry 'CachyOS EAC (EFI BootNext)' {}");
        let x = removal(&r, m, &["cachyos-eac-grub-hook".into(), "grub".into()], ID);
        assert_eq!(x.packages, ["cachyos-eac-grub-hook"]);
        // a loader.conf that is not eac-setup's stays
        assert_eq!(x.paths, ["/boot/efi/EFI/cachyos-eac".to_string(), format!("/boot/efi/{ID}/linux-cachyos-eac")]);
        assert!(x.grub_menu);
        let _ = std::fs::remove_dir_all(&r);
        assert!(removal(&tmp("none"), MOUNTS, &[], ID).is_empty());
    }

    #[test]
    fn only_eac_files_are_removable() {
        assert!(removable("/boot/EFI/cachyos-eac", "/boot"));
        assert!(removable(&format!("/efi/{ID}/linux-cachyos-eac"), "/efi"));
        for p in ["/boot/EFI/Microsoft", "/boot/EFI/cachyos-eac/../Microsoft", "/boot/EFI", "/boot", "/boot/loader", "/etc/passwd", "/boot/x/linux-cachyos-eac", "/efi/EFI/cachyos-eac"] {
            assert!(!removable(p, "/boot"), "{p}");
        }
        assert!(!eac_package("linux-cachyos") && !eac_package("systemd") && eac_package("linux-cachyos-eac-zfs"));
    }

    #[test]
    fn eac_status_lines() {
        assert_eq!(status_line("[ OK ] Secure Boot is enabled"), Some((StatusMark::Ok, "Secure Boot is enabled".into())));
        assert_eq!(status_line("[FAIL] The TPM event log is missing"), Some((StatusMark::Fail, "The TPM event log is missing".into())));
        assert_eq!(status_line("       Enable it in the firmware"), Some((StatusMark::Hint, "Enable it in the firmware".into())));
        assert_eq!(status_line("Error: sbctl is missing"), None);
    }
}
