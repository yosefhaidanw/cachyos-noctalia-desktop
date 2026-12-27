//! Fortnite / Easy Anti-Cheat: a short guided flow to CachyOS's EAC environment (a separate,
//! locked-down boot next to the normal one) and back.
//!
//! First one or two questions (what you want to play, whether Windows is on this PC: detected and
//! pre-selected, remembered in `~/.config/andalus/eac.json`), then only the steps that apply,
//! each with what this PC shows right now. Everything is read without root (sysfs, efivars, the
//! udev database, the pacman database). Three root steps run from here through the root helper
//! (eac_run.rs: the system update, the read-only `eac-status`, taking the setup out); the steps
//! that change the firmware (`eac-setup` itself, `eac-setup boot`, deleting the firmware boot
//! entry) stay commands to copy. Follows `eac-setup` from cachyos-settings and
//! https://wiki.cachyos.org/configuration/easy_anti_cheat/
use crate::engine::{self, Level};
use crate::i18n::{tr, trf};
use crate::court::{Areas, Plan, Track, GAP};
use crate::studio::Studio;
use crate::shelf::Shelf;
use crate::theme::Width;
use crate::widgets::{self, label};
use super::eac_run::{self, What};
use adw::prelude::*;
use gtk::{gio, glib};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

const EFI_GLOBAL: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";
const EFI_DB: &str = "d719b2cb-3d3a-4596-a3bc-dad00e67656f";
/// systemd's Boot Loader Interface (LoaderInfo, LoaderEntries)
const LOADER_GUID: &str = "4a67b082-0a4c-41cf-b6c7-440b29bb8c4f";
const EFIVARS: &str = "/sys/firmware/efi/efivars";
const MIN_SETTINGS: (u32, u32, u32) = (1, 4, 4);
const EPIC_URL: &str = "https://store.epicgames.com/download";
const WIKI_URL: &str = "https://wiki.cachyos.org/configuration/easy_anti_cheat/";
const GFN_URL: &str = "https://www.nvidia.com/geforce-now/download/";
const AWACY_URL: &str = "https://areweanticheatyet.com/";
/// eac-setup's entry in the application menu ("Reboot into Easy Anti-Cheat")
const LAUNCHER: &str = "/usr/local/share/applications/cachyos-eac-boot.desktop";
/// GPT partition types only Windows creates: Microsoft reserved, Windows recovery
const MS_RESERVED: &str = "e3c9e316-0b5c-4db8-817d-f92df00215ae";
const WIN_RECOVERY: &str = "de94bba4-06d1-4d40-a16a-bfd50179d6ac";

/// What this PC looks like for EAC, read without root. Serializable for `--eac-state` (prints it,
/// to check the detection on another machine) and `ANDALUS_CENTER_EAC_STATE=<file>` (renders the
/// page from it, for screenshots).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Eac {
    pub uefi: bool,
    pub secure_boot: Option<bool>,
    pub setup_mode: Option<bool>,
    pub tpm2: bool,
    pub iommu: bool,
    /// cachyos-settings version (without epoch / release) and whether it has eac-setup
    pub settings: Option<String>,
    pub settings_ok: bool,
    /// sbctl has made its own keys (/var/lib/sbctl; the keys themselves are root-only)
    pub sbctl_keys: bool,
    /// sbctl's own key is in the firmware's db (it signs the normal boot)
    pub own_key_enrolled: bool,
    /// the CachyOS EAC CA is in the firmware's db
    pub ca_enrolled: bool,
    /// Microsoft's Windows CA is in the db: Windows keeps starting with Secure Boot on
    pub ms_enrolled: bool,
    pub eac_kernel: bool,
    /// the CachyOS-signed systemd-boot package
    pub eac_sdboot: bool,
    /// other linux-cachyos-eac-* packages (NVIDIA, ZFS modules)
    pub eac_extra: Vec<String>,
    /// cachyos-eac-grub-hook (keeps the EAC kernel's copy on the ESP for GRUB)
    pub eac_grub_hook: bool,
    /// the "CachyOS EAC" firmware boot entry, with its number (Limine, rEFInd, GRUB)
    pub eac_entry: Option<String>,
    /// eac-setup's "Reboot into Easy Anti-Cheat" menu entry exists
    pub launcher: bool,
    /// this boot is the EAC environment
    pub in_eac: bool,
    /// the boot manager that started this system: limine, systemd-boot, grub, refind or ""
    pub boot_manager: String,
    /// where the EFI system partition is mounted
    pub esp: String,
    pub nvidia: bool,
    /// DKMS packages other than the NVIDIA driver (they do not load in the EAC boot)
    pub dkms: Vec<String>,
    /// signs of Windows on this PC
    pub win_entry: bool,
    pub win_parts: bool,
    pub bitlocker: bool,
    pub luks: bool,
    pub epic: bool,
    pub firmware_setup: bool,
    pub vendor: String,
}

fn efivar(name: &str, guid: &str) -> Option<Vec<u8>> {
    std::fs::read(format!("{EFIVARS}/{name}-{guid}")).ok().filter(|d| d.len() > 4).map(|d| d[4..].to_vec())
}

fn utf16(data: &[u8]) -> Vec<u16> {
    data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect()
}

/// The description of an EFI_LOAD_OPTION (Boot####): after attributes (4) and path length (2).
fn boot_label(data: &[u8]) -> String {
    let words: Vec<u16> = utf16(data.get(6..).unwrap_or_default()).into_iter().take_while(|w| *w != 0).collect();
    String::from_utf16_lossy(&words)
}

/// The file a load option starts (its device path's file node), lower case, e.g.
/// `\efi\limine\limine_x64.efi`; "" when it has none (a firmware app, the network).
fn boot_path(data: &[u8]) -> String {
    let plen = data.get(4..6).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let label_end = 6 + (boot_label(data).encode_utf16().count() + 1) * 2;
    let Some(mut dp) = data.get(label_end..label_end + plen) else { return String::new() };
    // device path nodes: type, subtype, length (u16), data; 4/4 is a file path
    while dp.len() >= 4 {
        let len = u16::from_le_bytes([dp[2], dp[3]]) as usize;
        if len < 4 || len > dp.len() {
            break;
        }
        if dp[0] == 4 && dp[1] == 4 {
            let w: Vec<u16> = utf16(&dp[4..len]).into_iter().take_while(|w| *w != 0).collect();
            return String::from_utf16_lossy(&w).to_lowercase();
        }
        if dp[0] == 0x7f {
            break;
        }
        dp = &dp[len..];
    }
    String::new()
}

/// As eac-setup tells them apart: by the entry's name and file.
fn boot_manager_of(text: &str) -> &'static str {
    let t = text.to_lowercase();
    if t.contains("cachyos-eac") || t.contains("cachyos eac") {
        ""
    } else if t.contains("limine") {
        "limine"
    } else if t.contains("refind") {
        "refind"
    } else if t.contains("grub") {
        "grub"
    } else if t.contains("systemd") {
        "systemd-boot"
    } else {
        ""
    }
}

fn version_tuple(v: &str) -> (u32, u32, u32) {
    let v = v.split_once(':').map_or(v, |(_, r)| r);
    let v = v.rsplit_once('-').map_or(v, |(l, _)| l);
    let mut it = v.split('.').map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

/// Installed packages from the pacman database: (name, version).
fn local_packages() -> Vec<(String, String)> {
    let Ok(rd) = std::fs::read_dir("/var/lib/pacman/local") else { return vec![] };
    rd.flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            // name-pkgver-pkgrel: the last two dashes
            let (rest, rel) = n.rsplit_once('-')?;
            let (name, ver) = rest.rsplit_once('-')?;
            Some((name.to_string(), format!("{ver}-{rel}")))
        })
        .collect()
}

fn has_epic() -> bool {
    let home = andalus_core::data::home();
    let dirs = [
        home.join(".local/share/applications"),
        "/usr/share/applications".into(),
        home.join(".local/share/flatpak/exports/share/applications"),
        "/var/lib/flatpak/exports/share/applications".into(),
    ];
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !n.ends_with(".desktop") {
                continue;
            }
            if n.contains("epic") || std::fs::read_to_string(e.path()).is_ok_and(|t| t.lines().any(|l| l.starts_with("Name=") && l.contains("Epic Games"))) {
                return true;
            }
        }
    }
    std::fs::read_dir(home.join("Applications")).is_ok_and(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().to_lowercase().contains("epic")))
}

/// Facts about each partition from the udev database (world-readable): file system and GPT type.
struct Part {
    fs: String,
    gpt_type: String,
}

fn partitions() -> Vec<Part> {
    let Ok(rd) = std::fs::read_dir("/sys/class/block") else { return vec![] };
    rd.flatten()
        .filter_map(|b| {
            let dev = std::fs::read_to_string(b.path().join("dev")).ok()?;
            let db = std::fs::read_to_string(format!("/run/udev/data/b{}", dev.trim())).ok()?;
            let val = |k: &str| db.lines().find_map(|l| l.strip_prefix(&format!("E:{k}="))).unwrap_or_default().to_string();
            Some(Part { fs: val("ID_FS_TYPE"), gpt_type: val("ID_PART_ENTRY_TYPE").to_lowercase() })
        })
        .collect()
}

/// Where the EFI system partition is mounted (/efi, /boot/efi or /boot), from /proc/self/mounts.
fn esp_mount() -> String {
    let m = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    for want in ["/efi", "/boot/efi", "/boot"] {
        if m.lines().any(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            f.len() > 2 && f[1] == want && f[2] == "vfat"
        }) {
            return want.to_string();
        }
    }
    String::new()
}

impl Eac {
    pub fn read() -> Eac {
        let mut e = Eac {
            uefi: Path::new("/sys/firmware/efi").exists(),
            in_eac: std::fs::read_to_string("/proc/sys/kernel/osrelease").is_ok_and(|r| r.trim().ends_with("-cachyos-eac")),
            ..Default::default()
        };
        if e.uefi {
            e.secure_boot = efivar("SecureBoot", EFI_GLOBAL).map(|d| d.first() == Some(&1));
            e.setup_mode = efivar("SetupMode", EFI_GLOBAL).map(|d| d.first() == Some(&1));
            // no db at all (Setup Mode, keys cleared): nothing is enrolled
            let db = efivar("db", EFI_DB).unwrap_or_default();
            let has = |s: &[u8]| db.windows(s.len()).any(|w| w == s);
            e.ca_enrolled = has(b"CachyOS EAC");
            e.ms_enrolled = has(b"Microsoft Windows Production PCA") || has(b"Windows UEFI CA");
            // sbctl's certificates are named "Database Key" (organisation "sbctl")
            e.own_key_enrolled = has(b"Database Key");
            let current = efivar("BootCurrent", EFI_GLOBAL).and_then(|d| d.get(..2).map(|b| format!("Boot{:04X}", u16::from_le_bytes([b[0], b[1]]))));
            let order: Vec<String> = efivar("BootOrder", EFI_GLOBAL)
                .map(|d| d.as_chunks::<2>().0.iter().map(|c| format!("Boot{:04X}", u16::from_le_bytes(*c))).collect())
                .unwrap_or_default();
            let mut entries: Vec<(String, String, String)> = vec![];
            if let Ok(rd) = std::fs::read_dir(EFIVARS) {
                for f in rd.flatten() {
                    let n = f.file_name().to_string_lossy().into_owned();
                    let is_boot = n.starts_with("Boot") && n.get(4..8).is_some_and(|h| h.chars().all(|c| c.is_ascii_hexdigit())) && n.ends_with(EFI_GLOBAL);
                    if !is_boot {
                        continue;
                    }
                    if let Some(d) = n.get(..8).and_then(|b| efivar(b, EFI_GLOBAL)) {
                        let (l, path) = (boot_label(&d), boot_path(&d));
                        if l.contains("CachyOS EAC") && path.contains("cachyos-eac") {
                            e.eac_entry = Some(n[4..8].to_uppercase());
                        }
                        e.win_entry |= l.contains("Windows Boot Manager") || path.contains("bootmgfw.efi");
                        entries.push((n[..8].to_string(), l, path));
                    }
                }
            }
            // the boot manager that started this system: the one that says so (systemd-boot and
            // Limine set LoaderInfo; in the EAC boot that is the EAC systemd-boot, which does not
            // count), else the entry that was started, else the first known one in BootOrder
            let info = efivar("LoaderInfo", LOADER_GUID).map(|d| String::from_utf16_lossy(&utf16(&d)).trim_end_matches('\0').to_string()).unwrap_or_default();
            if !e.in_eac {
                e.boot_manager = boot_manager_of(&info).to_string();
            }
            for num in current.iter().chain(order.iter()).filter(|_| e.boot_manager.is_empty()) {
                if let Some((_, l, p)) = entries.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(num)) {
                    let bm = boot_manager_of(&format!("{l} {p}"));
                    if !bm.is_empty() {
                        e.boot_manager = bm.to_string();
                        break;
                    }
                }
            }
            // bit 0 of OsIndicationsSupported: the firmware can be asked to open its setup
            e.firmware_setup = efivar("OsIndicationsSupported", EFI_GLOBAL).is_some_and(|d| d.first().is_some_and(|b| b & 1 == 1));
        }
        if e.boot_manager.is_empty() {
            // started through the fallback loader (\EFI\BOOT\BOOTX64.EFI): what is installed
            e.boot_manager = if Path::new("/etc/default/limine").exists() {
                "limine"
            } else if Path::new("/boot/grub/grub.cfg").exists() {
                "grub"
            } else {
                ""
            }
            .to_string();
        }
        e.esp = esp_mount();
        e.tpm2 = std::fs::read_to_string("/sys/class/tpm/tpm0/tpm_version_major").is_ok_and(|v| v.trim() == "2");
        // the firmware's IOMMU table (DMAR on Intel, IVRS on AMD), as eac-setup checks it
        e.iommu = std::fs::read_dir("/sys/firmware/acpi/tables").is_ok_and(|rd| {
            rd.flatten().any(|f| {
                let n = f.file_name().to_string_lossy().into_owned();
                n.starts_with("DMAR") || n.starts_with("IVRS")
            })
        });
        let pkgs = local_packages();
        if let Some((_, v)) = pkgs.iter().find(|(n, _)| n == "cachyos-settings") {
            e.settings_ok = version_tuple(v) >= MIN_SETTINGS && Path::new("/usr/bin/eac-setup").exists();
            let short = v.split_once(':').map_or(v.as_str(), |(_, r)| r);
            e.settings = Some(short.rsplit_once('-').map_or(short, |(l, _)| l).to_string());
        }
        e.eac_kernel = pkgs.iter().any(|(n, _)| n == "linux-cachyos-eac");
        e.eac_sdboot = pkgs.iter().any(|(n, _)| n == "systemd-boot-cachyos-signed");
        e.eac_extra = pkgs.iter().filter(|(n, _)| n.starts_with("linux-cachyos-eac-")).map(|(n, _)| n.clone()).collect();
        e.eac_extra.sort();
        e.eac_grub_hook = pkgs.iter().any(|(n, _)| n == "cachyos-eac-grub-hook");
        e.nvidia = Path::new("/sys/module/nvidia").exists() || pkgs.iter().any(|(n, _)| n.starts_with("nvidia") && (n.ends_with("-dkms") || n.contains("utils")));
        e.dkms = pkgs.iter().filter(|(n, _)| n.ends_with("-dkms") && !n.starts_with("nvidia")).map(|(n, _)| n.clone()).collect();
        e.sbctl_keys = Path::new("/var/lib/sbctl").exists();
        e.launcher = Path::new(LAUNCHER).exists();
        e.luks = std::fs::read_dir("/sys/block").is_ok_and(|rd| {
            rd.flatten().any(|b| std::fs::read_to_string(b.path().join("dm/uuid")).is_ok_and(|u| u.starts_with("CRYPT-LUKS")))
        });
        for p in partitions() {
            e.bitlocker |= p.fs.eq_ignore_ascii_case("bitlocker");
            e.win_parts |= p.gpt_type == MS_RESERVED || p.gpt_type == WIN_RECOVERY;
        }
        e.epic = has_epic();
        e.vendor = std::fs::read_to_string("/sys/class/dmi/id/board_vendor").unwrap_or_default().trim().to_string();
        e
    }

    pub fn windows_detected(&self) -> bool {
        self.win_entry || self.win_parts || self.bitlocker
    }

    /// The keys part is settled: the CA is trusted, or eac-setup can add it (Setup Mode, or
    /// sbctl's own keys are enrolled).
    fn keys_ready(&self) -> bool {
        self.ca_enrolled || self.setup_mode == Some(true) || (self.sbctl_keys && self.own_key_enrolled)
    }

    fn fw_ready(&self) -> bool {
        self.tpm2 && self.iommu && self.keys_ready()
    }

    /// eac-setup has run through: the CA is trusted, the EAC kernel and its boot are in place.
    fn setup_done(&self) -> bool {
        let entry = if self.boot_manager == "systemd-boot" { self.launcher } else { self.eac_entry.is_some() };
        self.ca_enrolled && self.eac_kernel && entry
    }

    /// Any part of an EAC setup is on this PC (something to remove).
    fn anything_installed(&self) -> bool {
        self.eac_kernel || self.eac_sdboot || self.eac_grub_hook || self.eac_entry.is_some() || self.launcher
    }

    /// The user has started on EAC already: the questions can be pre-answered.
    fn started(&self) -> bool {
        self.anything_installed() || self.ca_enrolled || self.in_eac
    }
}

// ---------------------------------------------------------------- the answers

/// What the person told the guide, remembered in `~/.config/andalus/eac.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Answers {
    /// "eac" (Fortnite, or another game that needs the EAC boot) or "proton" (another game)
    pub game: Option<String>,
    /// Windows is installed next to CachyOS
    pub windows: Option<bool>,
}

impl Answers {
    fn path() -> std::path::PathBuf {
        crate::config::dir().join("eac.json")
    }

    pub fn load() -> Answers {
        std::fs::read_to_string(Self::path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(p, b);
        }
    }

    /// The game answer to use: the saved one, else "eac" when the PC shows EAC work already.
    fn game_or(&self, e: &Eac) -> Option<&str> {
        self.game.as_deref().or(e.started().then_some("eac"))
    }

    fn windows_or(&self, e: &Eac) -> bool {
        self.windows.unwrap_or_else(|| e.windows_detected())
    }
}

// ---------------------------------------------------------------- widgets

#[derive(Clone, Copy, PartialEq)]
enum St {
    Done,
    Todo,
    You,
    Info,
    Blocked,
}

fn st_word(s: St) -> (&'static str, Level) {
    match s {
        St::Done => (tr("eac.st_done"), Level::Ok),
        St::Todo => (tr("eac.st_todo"), Level::Info),
        St::You => (tr("eac.st_you"), Level::Warn),
        St::Info => ("", Level::Info),
        St::Blocked => (tr("eac.st_blocked"), Level::Fail),
    }
}

/// A command to run in a terminal, with a copy button.
pub(super) fn command(st: &Rc<Studio>, cmd: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    b.add_css_class("cmd");
    b.set_direction(gtk::TextDirection::Ltr);
    // where a root command appears, say whose it is to run (not in the page intro)
    if cmd.starts_with("sudo ") {
        b.set_tooltip_text(Some(tr("p6.eac_root")));
    }
    let l = gtk::Label::new(Some(&format!("$ {cmd}")));
    // a command reads left to right in Arabic too
    l.set_direction(gtk::TextDirection::Ltr);
    l.set_selectable(true);
    l.set_xalign(0.0);
    l.set_hexpand(true);
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    b.append(&l);
    let copy = gtk::Button::from_icon_name("studio-edit-copy-symbolic");
    copy.add_css_class("flat");
    copy.set_valign(gtk::Align::Center);
    copy.set_tooltip_text(Some(tr("common.copy")));
    copy.update_property(&[gtk::accessible::Property::Label(&format!("{} {cmd}", tr("common.copy")))]);
    let w = Rc::downgrade(st);
    let text = cmd.to_string();
    copy.connect_clicked(move |b| {
        b.clipboard().set_text(&text);
        if let Some(st) = w.upgrade() {
            st.toast(tr("common.copied"));
        }
    });
    b.append(&copy);
    b
}

pub(super) fn open_uri(st: &Rc<Studio>, uri: &str) {
    let l = gtk::UriLauncher::new(uri);
    let st2 = st.clone();
    l.launch(Some(&st.win), gio::Cancellable::NONE, move |r| {
        if let Err(e) = r {
            st2.toast(&e.to_string());
        }
    });
}

fn link_button(st: &Rc<Studio>, text: &str, uri: &'static str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.set_halign(gtk::Align::Start);
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            open_uri(&st, uri);
        }
    });
    b
}

/// "Restart into the firmware settings", with a confirmation first.
fn firmware_button(st: &Rc<Studio>, e: &Eac) -> gtk::Button {
    let b = gtk::Button::with_label(tr("eac.fw_btn"));
    b.set_halign(gtk::Align::Start);
    b.set_sensitive(e.firmware_setup);
    if !e.firmware_setup {
        b.set_tooltip_text(Some(tr("eac.fw_unsupported")));
    }
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        let Some(st) = w.upgrade() else { return };
        let d = adw::AlertDialog::new(Some(tr("eac.fw_q")), Some(tr("eac.fw_q_d")));
        d.add_response("cancel", tr("common.cancel"));
        d.add_response("restart", tr("eac.fw_restart"));
        d.set_response_appearance("restart", adw::ResponseAppearance::Destructive);
        d.set_default_response(Some("cancel"));
        d.set_close_response("cancel");
        let st2 = st.clone();
        d.connect_response(None, move |_, r| {
            if r != "restart" {
                return;
            }
            if st2.fake.is_some() {
                st2.toast(tr("apply.simulated"));
                return;
            }
            // logind lets the user of the active session do this, without root
            match std::process::Command::new("systemctl").args(["reboot", "--firmware-setup"]).status() {
                Ok(s) if s.success() => {}
                Ok(s) => st2.toast(&format!("systemctl reboot --firmware-setup: {s}")),
                Err(err) => st2.toast(&format!("systemctl: {err}")),
            }
        });
        d.present(Some(&st.host));
    });
    b
}

/// One numbered step: number (or a check), title, status word, then its content.
/// Only what comes next is open; the details of the others open on demand.
fn step(n: usize, title: &str, s: St, open: bool) -> (gtk::Box, gtk::Box) {
    let card = super::home::room();
    card.add_css_class("eac-step");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let num = gtk::Stack::new();
    num.add_css_class("step-num");
    num.set_valign(gtk::Align::Center);
    num.add_named(&gtk::Label::new(Some(&n.to_string())), Some("num"));
    let ck = gtk::Image::from_icon_name("studio-object-select-symbolic");
    ck.set_pixel_size(12);
    num.add_named(&ck, Some("check"));
    num.set_visible_child_name(if s == St::Done { "check" } else { "num" });
    head.append(&num);
    let t = label(title, &["eac-step-title"]);
    t.set_hexpand(true);
    head.append(&t);
    let (word, lvl) = st_word(s);
    if !word.is_empty() {
        head.append(&widgets::status(word, lvl));
    }
    card.append(&head);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.add_css_class("eac-step-body");
    card.append(&body);
    if s == St::Done {
        card.add_css_class("done");
    }
    if !open {
        body.set_visible(false);
        let more = gtk::ToggleButton::builder().label(tr("tw6.details")).valign(gtk::Align::Center).build();
        more.add_css_class("flat");
        more.add_css_class("more-link");
        more.update_property(&[gtk::accessible::Property::Label(&format!("{}: {title}", tr("tw6.details")))]);
        let b = body.downgrade();
        more.connect_toggled(move |m| {
            if let Some(b) = b.upgrade() {
                b.set_visible(m.is_active());
            }
        });
        head.append(&more);
    }
    (card, body)
}

fn p(body: &gtk::Box, text: &str) {
    body.append(&label(text, &["callout-text"]));
}

/// What this PC shows for one thing: a status icon, its name, what was read.
fn fact(list: &Shelf, l: Level, title: &str, value: &str) {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    r.add_css_class("eac-fact");
    let i = widgets::level_icon(l);
    i.set_valign(gtk::Align::Start);
    i.set_margin_top(2);
    r.append(&i);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.append(&label(title, &["eac-fact-title"]));
    if !value.is_empty() {
        t.append(&label(value, &["eac-fact-value"]));
    }
    r.append(&t);
    list.put(&r);
}

fn facts(body: &gtk::Box) -> Shelf {
    let f = Shelf::new(22.0, 15.0);
    f.set_gaps(1.4, 0.5);
    f.add_css_class("eac-facts");
    body.append(&f);
    f
}

fn ok_or(ok: bool, bad: Level) -> Level {
    if ok { Level::Ok } else { bad }
}

// ---------------------------------------------------------------- the questions

/// One question with its answers as a segmented choice; `hint` says what was detected.
fn question(title: &str, hint: &str, options: &[(&str, &str)], chosen: Option<&str>, on: impl Fn(&str) + 'static) -> gtk::Box {
    let q = gtk::Box::new(gtk::Orientation::Vertical, 8);
    q.add_css_class("eac-question");
    q.append(&label(title, &["eac-q-title"]));
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let on = Rc::new(on);
    let mut first: Option<gtk::ToggleButton> = None;
    row.add_css_class("eac-answers");
    row.set_homogeneous(true);
    {
        // one under the other in the room, side by side over the whole width
        let r = row.downgrade();
        crate::theme::follow(&row, move |w| {
            if let Some(r) = r.upgrade() {
                r.set_orientation(if w == Width::Small { gtk::Orientation::Horizontal } else { gtk::Orientation::Vertical });
            }
        });
    }
    for (id, text) in options {
        // a choice card: a picture and the answer, so it reads as a choice, not a command
        let icon = match *id {
            "eac" => "studio-security-high-symbolic",
            "proton" => "studio-input-gaming-symbolic",
            "yes" => "studio-layers-symbolic",
            _ => "studio-computer-symbolic",
        };
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let pic = gtk::Image::from_icon_name(icon);
        pic.set_pixel_size(24);
        pic.add_css_class("eac-answer-pic");
        inner.append(&pic);
        let l = label(text, &["eac-answer-text"]);
        l.set_wrap(true);
        l.set_valign(gtk::Align::Center);
        inner.append(&l);
        let b = gtk::ToggleButton::new();
        b.set_child(Some(&inner));
        b.update_property(&[gtk::accessible::Property::Label(text)]);
        b.add_css_class("eac-answer");
        match &first {
            Some(f) => b.set_group(Some(f)),
            None => first = Some(b.clone()),
        }
        b.set_active(chosen == Some(*id));
        let (on, id) = (on.clone(), id.to_string());
        b.connect_toggled(move |b| {
            if b.is_active() {
                on(&id);
            }
        });
        row.append(&b);
    }
    q.append(&row);
    if !hint.is_empty() {
        q.append(&label(hint, &["eac-q-hint"]));
    }
    q
}

/// The detected reason for the Windows answer, in words.
fn windows_hint(e: &Eac) -> String {
    let mut why = vec![];
    if e.win_entry {
        why.push(tr("eac.why_entry"));
    }
    if e.bitlocker {
        why.push(tr("eac.why_bitlocker"));
    } else if e.win_parts {
        why.push(tr("eac.why_parts"));
    }
    if why.is_empty() {
        tr("eac.q_win_none").to_string()
    } else {
        trf("eac.q_win_found", &[&why.join(tr("eac.list_sep"))])
    }
}

// ---------------------------------------------------------------- the page

/// The page's state. The widgets' handlers hold it (strongly); it holds the widgets weakly, so
/// nothing keeps the page alive once it is closed.
struct Ctx {
    st: Rc<Studio>,
    e: Eac,
    a: RefCell<Answers>,
    /// the questions' card
    qbox: glib::WeakRef<gtk::Box>,
    /// the steps; filled again when an answer changes
    flow: glib::WeakRef<gtk::Box>,
}

impl Ctx {
    fn flow(&self) -> gtk::Box {
        self.flow.upgrade().unwrap_or_default()
    }

    /// After a step the Center ran: read the PC again and show the page for it.
    fn recheck(self: &Rc<Self>) -> Rc<dyn Fn()> {
        let (st, qbox, flow) = (Rc::downgrade(&self.st), self.qbox.clone(), self.flow.clone());
        Rc::new(move || {
            if let (Some(st), Some(qbox), Some(flow)) = (st.upgrade(), qbox.upgrade(), flow.upgrade()) {
                load(&st, &qbox, &flow);
            }
        })
    }
}

fn fill(st: &Rc<Studio>, qbox: &gtk::Box, flow: &gtk::Box, e: Eac) {
    let ctx = Rc::new(Ctx { st: st.clone(), e, a: RefCell::new(Answers::load()), qbox: qbox.downgrade(), flow: flow.downgrade() });
    questions(&ctx);
    render(&ctx);
}

/// Remember an answer and show the flow for it (after the click has finished).
fn answer(c: &Rc<Ctx>, set: impl FnOnce(&mut Answers)) {
    set(&mut c.a.borrow_mut());
    c.a.borrow().save();
    let c = c.clone();
    glib::idle_add_local_once(move || {
        questions(&c);
        render(&c);
    });
}

fn questions(ctx: &Rc<Ctx>) {
    let Some(qbox) = ctx.qbox.upgrade() else { return };
    widgets::clear(&qbox);
    let e = &ctx.e;
    let a = ctx.a.borrow().clone();
    let game = a.game_or(e).map(str::to_string);
    let hint = if a.game.is_none() && game.is_some() { tr("eac.q_game_guess") } else { "" };
    let c = ctx.clone();
    qbox.append(&question(tr("eac.q_game"), hint, &[("eac", tr("eac.q_game_eac")), ("proton", tr("eac.q_game_other"))], game.as_deref(), move |id| {
        let id = id.to_string();
        answer(&c, move |a| a.game = Some(id));
    }));
    // whether Windows is here only matters for the EAC boot
    if game.as_deref() == Some("eac") {
        let win = a.windows_or(e);
        let c = ctx.clone();
        qbox.append(&question(tr("eac.q_win"), &windows_hint(e), &[("yes", tr("eac.q_win_yes")), ("no", tr("eac.q_win_no"))], Some(if win { "yes" } else { "no" }), move |id| {
            let yes = id == "yes";
            answer(&c, move |a| a.windows = Some(yes));
        }));
    }
}

fn recheck_button(ctx: &Rc<Ctx>) -> gtk::Button {
    let again = gtk::Button::with_label(tr("eac.recheck"));
    again.set_valign(gtk::Align::Center);
    again.add_css_class("ledge");
    let f = ctx.recheck();
    again.connect_clicked(move |b| {
        b.set_sensitive(false);
        f();
    });
    again
}

fn render(ctx: &Rc<Ctx>) {
    let flow = ctx.flow();
    widgets::clear(&flow);
    let a = ctx.a.borrow().clone();
    match a.game_or(&ctx.e) {
        None => {}
        Some("proton") => render_proton(ctx),
        Some(_) => render_eac(ctx, a.windows_or(&ctx.e)),
    }
}

/// Another game with Easy Anti-Cheat: nothing to set up.
fn render_proton(ctx: &Rc<Ctx>) {
    let st = &ctx.st;
    ctx.flow().append(&widgets::notice(Level::Ok, tr("eac.pr_title"), tr("eac.pr_d")));
    let g = widgets::group(tr("eac.pr_steps"), "");
    for (t, d) in [(tr("eac.pr_1"), tr("eac.pr_1_d")), (tr("eac.pr_2"), tr("eac.pr_2_d")), (tr("eac.pr_3"), tr("eac.pr_3_d"))] {
        let r = widgets::action_row(t, d);
        r.add_prefix(&widgets::level_icon(Level::Info));
        g.add(&r);
    }
    let awacy = widgets::action_row(tr("eac.pr_awacy"), &widgets::ltr(AWACY_URL));
    awacy.add_prefix(&widgets::sym("studio-web-browser-symbolic"));
    let b = widgets::row_button(tr("done.open"));
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            open_uri(&st, AWACY_URL);
        }
    });
    awacy.add_suffix(&b);
    awacy.set_activatable_widget(Some(&b));
    g.add(&awacy);
    ctx.flow().append(&g);
}

/// The EAC environment, with only the steps that apply.
fn render_eac(ctx: &Rc<Ctx>, windows: bool) {
    let (st, e, flow) = (&ctx.st, &ctx.e, &ctx.flow());
    let sb_on = e.secure_boot == Some(true);
    let done = e.setup_done();
    let fw1 = e.fw_ready();

    // ---- where you are: the summary names the next step
    let todo = [(fw1, tr("eac.s_fw1")), (done, tr("eac.s_setup")), (sb_on, tr("eac.s_fw2")), (e.epic, tr("eac.s_epic")), (e.in_eac, tr("eac.s_boot"))];
    let next = todo.iter().find(|(d, _)| !d).map_or("", |(_, t)| *t);
    let (icon, head, sub) = if e.in_eac {
        (Level::Ok, tr("eac.sum_in"), tr("eac.sum_in_d").to_string())
    } else if !e.uefi {
        (Level::Fail, tr("eac.sum_bios"), tr("eac.sum_bios_d").to_string())
    } else if done && sb_on && e.tpm2 && e.iommu {
        (Level::Ok, tr("eac.sum_ready"), tr("eac.sum_ready_d").to_string())
    } else {
        (Level::Info, tr("eac.sum_todo"), trf("eac.sum_next", &[&next]))
    };
    let sum = widgets::notice(icon, head, &sub);
    sum.append(&recheck_button(ctx));
    flow.append(&sum);
    if !e.uefi {
        alternatives(ctx, windows);
        return;
    }

    let steps = crate::column::Cols::new();
    steps.add_css_class("eac-steps");
    let mut n = 0;
    let mut at = || {
        n += 1;
        n
    };

    // ---- before you start: only what concerns this PC
    let (c, b) = step(at(), tr("eac.s_prep"), St::Info, !done);
    p(&b, tr("eac.s_prep_d"));
    if windows {
        b.append(&widgets::notice(Level::Warn, tr("eac.bitlocker"), if e.bitlocker { tr("eac.bitlocker_on") } else { tr("eac.bitlocker_d") }));
    }
    if e.luks {
        b.append(&widgets::notice(Level::Warn, tr("eac.luks"), tr("eac.luks_d")));
    }
    steps.append(&c);

    // ---- firmware, part 1: TPM, IOMMU, Setup Mode
    let (c, b) = step(at(), tr("eac.s_fw1"), if fw1 { St::Done } else { St::You }, next == tr("eac.s_fw1"));
    let f = facts(&b);
    fact(&f, ok_or(e.tpm2, Level::Warn), "TPM 2.0", if e.tpm2 { tr("eac.tpm_ok") } else { tr("eac.tpm_no") });
    fact(&f, ok_or(e.iommu, Level::Warn), "IOMMU", if e.iommu { tr("eac.iommu_ok") } else { tr("eac.iommu_no") });
    let (kv, kl) = if e.ca_enrolled {
        (tr("eac.keys_ca"), Level::Ok)
    } else if e.setup_mode == Some(true) {
        (tr("eac.keys_setup"), Level::Ok)
    } else if e.sbctl_keys && e.own_key_enrolled {
        (tr("eac.keys_sbctl"), Level::Ok)
    } else {
        (tr("eac.keys_stock"), Level::Warn)
    };
    fact(&f, kl, tr("eac.keys"), kv);
    if !fw1 {
        p(&b, tr("eac.s_fw1_d"));
        if !e.keys_ready() {
            p(&b, tr("eac.s_fw1_setup"));
        }
        if e.vendor.to_lowercase().contains("micro-star") {
            b.append(&widgets::notice(Level::Info, "MSI", tr("eac.msi")));
        }
        b.append(&firmware_button(st, e));
    }
    steps.append(&c);

    // ---- eac-setup
    let s = if done {
        St::Done
    } else if !e.settings_ok {
        St::Blocked
    } else if !fw1 {
        St::Info
    } else {
        St::Todo
    };
    let (c, b) = step(at(), tr("eac.s_setup"), s, next == tr("eac.s_setup"));
    let f = facts(&b);
    match &e.settings {
        Some(v) if e.settings_ok => fact(&f, Level::Ok, "cachyos-settings", &trf("eac.settings_ok", &[&widgets::ltr(v)])),
        Some(v) => fact(&f, Level::Fail, "cachyos-settings", &trf("eac.settings_old", &[&widgets::ltr(v)])),
        None => fact(&f, Level::Fail, "cachyos-settings", tr("eac.settings_none")),
    }
    let (bm, bml) = match e.boot_manager.as_str() {
        "limine" => (trf("eac.bm_ok", &[&"Limine"]), Level::Ok),
        "systemd-boot" => (trf("eac.bm_ok", &[&"systemd-boot"]), Level::Ok),
        "refind" => (trf("eac.bm_ok", &[&"rEFInd"]), Level::Ok),
        "grub" => (tr("eac.bm_grub").to_string(), Level::Warn),
        _ => (tr("eac.bm_unknown").to_string(), Level::Warn),
    };
    fact(&f, bml, tr("eac.bm"), &bm);
    fact(&f, ok_or(e.ca_enrolled, Level::Info), tr("eac.f_ca"), if e.ca_enrolled { tr("eac.f_ca_yes") } else { tr("eac.f_ca_no") });
    fact(&f, ok_or(e.eac_kernel, Level::Info), tr("eac.f_kernel"), if e.eac_kernel { tr("eac.f_installed") } else { tr("eac.f_not_installed") });
    let (ev, el) = match (&e.eac_entry, e.in_eac) {
        (_, true) => (tr("eac.entry_in").to_string(), Level::Ok),
        (Some(num), _) => (trf("eac.entry_ok", &[&widgets::ltr(&format!("Boot{num}"))]), Level::Ok),
        (None, _) if e.boot_manager == "systemd-boot" && e.launcher => (tr("eac.entry_sdboot").to_string(), Level::Ok),
        _ => (tr("eac.entry_no").to_string(), Level::Info),
    };
    fact(&f, el, tr("eac.entry"), &ev);
    if e.nvidia {
        fact(&f, Level::Info, tr("eac.gpu"), tr("eac.gpu_nvidia"));
    }
    if !e.dkms.is_empty() {
        fact(&f, Level::Warn, tr("eac.dkms"), &trf("eac.dkms_d", &[&widgets::ltr(&e.dkms.join(", "))]));
    }
    if !done {
        if !e.settings_ok {
            p(&b, tr("eac.s_setup_update"));
            let items = vec![(eac_run::CHANGES, tr("eac7.update_i1").to_string()), (eac_run::STAYS, tr("eac7.update_i2").to_string())];
            let ok = if e.in_eac { Err(tr("eac7.not_in_eac")) } else { Ok(()) };
            b.append(&eac_run::run_box(st, What::Update, tr("eac7.update_btn"), &["sudo pacman -Syu".to_string()], items, ok, ctx.recheck()));
        }
        if !fw1 {
            p(&b, tr("eac.s_setup_wait"));
        }
        p(&b, tr("eac.s_setup_d"));
        b.append(&command(st, "sudo eac-setup"));
        // not run from here: it enrols keys in the firmware and makes its boot entry
        b.append(&manual_note(tr("eac7.setup_manual")));
        if windows {
            p(&b, tr("eac.s_setup_win"));
        }
        p(&b, tr("eac.s_setup_safe"));
    }
    steps.append(&c);

    // ---- firmware, part 2: Secure Boot on (and, with Windows, that it still starts)
    let (c, b) = step(at(), tr("eac.s_fw2"), if sb_on { St::Done } else if done { St::You } else { St::Info }, next == tr("eac.s_fw2"));
    let f = facts(&b);
    let (sv, sl) = match (e.secure_boot, e.setup_mode) {
        (Some(true), _) => (tr("eac.sb_on"), Level::Ok),
        (_, Some(true)) => (tr("eac.sb_setup"), Level::Info),
        (Some(false), _) => (tr("eac.sb_off"), Level::Info),
        _ => (tr("eac.unknown"), Level::Info),
    };
    fact(&f, sl, "Secure Boot", sv);
    if windows {
        let (mv, ml) = if e.ms_enrolled {
            (tr("eac.ms_yes"), Level::Ok)
        } else if e.setup_mode == Some(true) {
            (tr("eac.ms_setup"), Level::Info)
        } else {
            (tr("eac.ms_no"), Level::Warn)
        };
        fact(&f, ml, tr("eac.ms"), mv);
    }
    if !sb_on {
        p(&b, tr("eac.s_fw2_d"));
        if done {
            b.append(&firmware_button(st, e));
        }
    }
    if windows {
        p(&b, tr("eac.s_fw2_win"));
    }
    steps.append(&c);

    // ---- the launcher
    let (c, b) = step(at(), tr("eac.s_epic"), if e.epic { St::Done } else { St::Todo }, next == tr("eac.s_epic"));
    let f = facts(&b);
    fact(&f, ok_or(e.epic, Level::Info), "Epic Games Launcher", if e.epic { tr("eac.f_found") } else { tr("eac.f_not_found") });
    if !e.epic {
        p(&b, tr("eac.s_epic_d"));
        b.append(&link_button(st, tr("eac.s_epic_btn"), EPIC_URL));
    }
    steps.append(&c);

    // ---- into EAC, and the check there
    let (c, b) = step(at(), tr("eac.s_boot"), if e.in_eac { St::Done } else if done && sb_on && e.tpm2 && e.iommu { St::Todo } else { St::Info }, e.in_eac || next == tr("eac.s_boot"));
    p(&b, tr("eac.s_boot_d"));
    b.append(&command(st, "sudo eac-setup boot"));
    b.append(&manual_note(tr("eac7.boot_manual")));
    if e.launcher {
        p(&b, tr("eac.s_boot_menu"));
    }
    let bm = match e.boot_manager.as_str() {
        "limine" => "Limine",
        "refind" => "rEFInd",
        "grub" => "GRUB",
        _ => "",
    };
    if !bm.is_empty() {
        p(&b, &trf("eac.s_boot_menu_no", &[&bm]));
    }
    p(&b, tr("eac.s_status_d"));
    let ok = if e.settings_ok { Ok(()) } else { Err(tr("eac7.status_needs")) };
    b.append(&eac_run::run_box(st, What::Status, tr("eac7.status_btn"), &["sudo eac-status".to_string()], vec![], ok, ctx.recheck()));
    steps.append(&c);

    // ---- back
    let (c, b) = step(at(), tr("eac.s_back"), St::Info, e.in_eac);
    p(&b, tr("eac.s_back_d"));
    steps.append(&c);
    flow.append(&steps);

    // ---- taking it out again
    if e.anything_installed() {
        flow.append(&remove_card(ctx));
    }

    notes(ctx);
    alternatives(ctx, windows);
}

/// Taking the EAC setup out again (tested in a VM with Limine; docs/06): the firmware entry by
/// the person (a command to copy: the Center never changes firmware variables), then the rest in
/// one Remove through the root helper, with the commands it stands for one click away.
fn remove_card(ctx: &Rc<Ctx>) -> gtk::Box {
    let (st, e) = (&ctx.st, &ctx.e);
    let card = super::home::room();
    card.add_css_class("eac-step");
    let ex = gtk::Expander::new(None);
    ex.set_label_widget(Some(&label(tr("eac.rm"), &["eac-step-title"])));
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_margin_top(10);
    p(&b, tr("eac.rm_d"));
    if let Some(num) = &e.eac_entry {
        p(&b, tr("eac.rm_entry"));
        b.append(&command(st, &format!("sudo efibootmgr -b {num} -B")));
        b.append(&manual_note(tr("eac7.rm_entry_manual")));
    }
    let (items, cmds) = removal_list(e);
    p(&b, tr("eac7.rm_rest"));
    let ok = if e.in_eac {
        Err(tr("eac7.not_in_eac"))
    } else if e.eac_entry.is_some() {
        Err(tr("eac7.rm_entry_first"))
    } else {
        Ok(())
    };
    b.append(&eac_run::run_box(st, What::Remove, tr("eac7.remove_btn"), &cmds, items, ok, ctx.recheck()));
    p(&b, tr("eac.rm_keys"));
    ex.set_child(Some(&b));
    if std::env::var("ANDALUS_CENTER_EAC_RUN").is_ok_and(|v| v.starts_with("remove")) {
        ex.set_expanded(true);
    }
    card.append(&ex);
    card
}

/// What Remove takes out on this PC, in words for the confirmation, and as the commands it stands
/// for (the root helper finds the same itself: andalus_core::eac::removal).
fn removal_list(e: &Eac) -> (Vec<(&'static str, String)>, Vec<String>) {
    let mut items = vec![];
    let mut cmds = vec![];
    let mut pkgs: Vec<&str> = vec![];
    if e.eac_kernel {
        pkgs.push("linux-cachyos-eac");
    }
    pkgs.extend(e.eac_extra.iter().map(String::as_str));
    if e.eac_grub_hook {
        pkgs.push("cachyos-eac-grub-hook");
    }
    // with systemd-boot as the system's own boot manager the signed one stays (it is what starts
    // the PC under Secure Boot now; andalus_core::eac::removal keeps it too)
    if e.eac_sdboot && e.boot_manager != "systemd-boot" {
        pkgs.push("systemd-boot-cachyos-signed");
    }
    if !pkgs.is_empty() {
        items.push((eac_run::GOES, trf("eac7.rm_i_pkgs", &[&widgets::ltr(&pkgs.join(", "))])));
        cmds.push(format!("sudo pacman -Rns {}", pkgs.join(" ")));
    }
    let esp = if e.esp.is_empty() { "/boot" } else { e.esp.as_str() };
    let files = if e.boot_manager == "systemd-boot" {
        // its loader/ directory is the system's own boot menu: only the EAC entry goes
        vec![format!("{esp}/loader/entries/cachyos-eac.conf")]
    } else {
        // this systemd-boot only starts EAC: its directory and its loader.conf go too; with GRUB
        // also the EAC kernel's copy on the ESP
        let mut f = vec![format!("{esp}/EFI/cachyos-eac"), format!("{esp}/loader/entries/cachyos-eac.conf"), format!("{esp}/loader/loader.conf")];
        let id = std::fs::read_to_string("/etc/machine-id").unwrap_or_default();
        if e.boot_manager == "grub" && !id.trim().is_empty() {
            f.push(format!("{esp}/{}/linux-cachyos-eac", id.trim()));
        }
        f
    };
    items.push((eac_run::GOES, trf("eac7.rm_i_files", &[&widgets::ltr(&files.join(", "))])));
    items.push((eac_run::GOES, tr("eac7.rm_i_launcher").to_string()));
    cmds.push(format!("sudo rm -rf {} {LAUNCHER}", files.join(" ")));
    if e.boot_manager == "grub" {
        // GRUB lists the firmware entries in its menu: build it again without "CachyOS EAC"
        items.push((eac_run::CHANGES, tr("eac7.rm_i_grub").to_string()));
        cmds.push("sudo grub-mkconfig -o /boot/grub/grub.cfg".into());
    }
    items.push((eac_run::STAYS, tr("eac7.rm_i_kept").to_string()));
    (items, cmds)
}

/// A quiet line under a command the Center does not run itself, saying why.
fn manual_note(text: &str) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    r.add_css_class("eac-manual");
    let i = gtk::Image::from_icon_name("studio-utilities-terminal-symbolic");
    i.add_css_class("dimmed");
    i.set_valign(gtk::Align::Start);
    i.set_margin_top(1);
    r.append(&i);
    let l = label(text, &["eac-manual-text"]);
    l.set_wrap(true);
    l.set_hexpand(true);
    r.append(&l);
    r
}

fn notes(ctx: &Rc<Ctx>) {
    let (st, e) = (&ctx.st, &ctx.e);
    let warn = widgets::group(tr("eac.notes"), "");
    let mut items = vec![(tr("eac.n_tourn"), tr("eac.n_tourn_d")), (tr("eac.n_bios"), tr("eac.n_bios_d"))];
    if e.nvidia || !e.dkms.is_empty() {
        items.push((tr("eac.n_nvidia"), tr("eac.n_nvidia_d")));
    }
    items.push((tr("eac.n_ban"), tr("eac.n_ban_d")));
    if e.boot_manager == "limine" {
        items.push((tr("eac.n_never"), tr("eac.n_never_d")));
    }
    for (t, d) in items {
        let r = widgets::action_row(t, d);
        r.add_prefix(&widgets::level_icon(Level::Info));
        warn.add(&r);
    }
    let wiki = widgets::action_row(tr("eac.wiki"), &widgets::ltr(WIKI_URL));
    wiki.add_prefix(&widgets::sym("studio-web-browser-symbolic"));
    let wb = widgets::row_button(tr("done.open"));
    let w = Rc::downgrade(st);
    wb.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            open_uri(&st, WIKI_URL);
        }
    });
    wiki.add_suffix(&wb);
    wiki.set_activatable_widget(Some(&wb));
    warn.add(&wiki);
    ctx.flow().append(&warn);
}

fn alternatives(ctx: &Rc<Ctx>, windows: bool) {
    let st = &ctx.st;
    let alt = widgets::group(tr("eac.alt"), tr("eac.alt_d"));
    if windows {
        let win = widgets::action_row(tr("eac.alt_win"), tr("eac.alt_win_d"));
        win.add_prefix(&widgets::sym("studio-computer-symbolic"));
        alt.add(&win);
    }
    let gfn = widgets::action_row("GeForce NOW", tr("eac.alt_gfn_d"));
    gfn.add_prefix(&widgets::sym("studio-web-browser-symbolic"));
    let gb = widgets::row_button(tr("done.open"));
    let w = Rc::downgrade(st);
    gb.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            open_uri(&st, GFN_URL);
        }
    });
    gfn.add_suffix(&gb);
    gfn.set_activatable_widget(Some(&gb));
    alt.add(&gfn);
    ctx.flow().append(&alt);
}

/// The PC as read now, or as given by ANDALUS_CENTER_EAC_STATE=<file.json> (screenshots).
fn read_state() -> Eac {
    if let Some(p) = std::env::var_os("ANDALUS_CENTER_EAC_STATE") {
        match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
            Ok(e) => return e,
            Err(err) => eprintln!("andalus-center: ANDALUS_CENTER_EAC_STATE: {err}"),
        }
    }
    Eac::read()
}

/// `andalus-center --eac-state`: what the guide reads on this PC, as JSON.
pub fn print_state() {
    match serde_json::to_string_pretty(&Eac::read()) {
        Ok(s) => println!("{s}"),
        Err(e) => eprintln!("andalus-center: {e}"),
    }
}

/// Read the PC (off the UI thread), then show the questions and the steps for it.
fn load(st: &Rc<Studio>, qbox: &gtk::Box, flow: &gtk::Box) {
    widgets::clear(flow);
    flow.append(&widgets::spinner_box(tr("common.looking")));
    let (st2, q, f) = (st.clone(), qbox.clone(), flow.clone());
    st.spawn(async move {
        let e = engine::bg(read_state).await;
        fill(&st2, &q, &f, e);
    });
}

/// What is to be played, answered before the guide opens (on the Games page).
pub fn play(game: &str) {
    let mut a = Answers::load();
    a.game = Some(game.to_string());
    a.save();
}

/// c: the steps, q: the questions.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Fr(1.0)], map: &[&["q"], &["c"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(22.0)], rows: &[Auto, Fr(1.0)], map: &[&["c", "q"], &["c", "."]] };
    if w == Width::Small { &S } else { &N }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let page = Areas::new(GAP, plan);
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.append(&super::title(tr("eac.title"), tr("eac.sub")));
    let flow = gtk::Box::new(gtk::Orientation::Vertical, 0);
    flow.add_css_class("eac-flow");
    c.append(&flow);
    let q = super::home::room();
    q.add_css_class("eac-questions");
    q.set_valign(gtk::Align::Start);
    page.put("c", &c);
    page.put("q", &q);
    load(st, &q, &flow);
    super::scrolls(&page)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An EFI_LOAD_OPTION: attributes, path length, the label, then the device path.
    fn load_option(label: &str, file: &str) -> Vec<u8> {
        let mut fp: Vec<u8> = vec![4, 4, 0, 0];
        for w in file.encode_utf16().chain([0]) {
            fp.extend(w.to_le_bytes());
        }
        let n = fp.len() as u16;
        fp[2..4].copy_from_slice(&n.to_le_bytes());
        fp.extend([0x7f, 0xff, 4, 0]);
        let mut d = vec![1u8, 0, 0, 0];
        d.extend((fp.len() as u16).to_le_bytes());
        for w in label.encode_utf16().chain([0]) {
            d.extend(w.to_le_bytes());
        }
        d.extend(fp);
        d
    }

    #[test]
    fn versions_and_labels() {
        assert!(version_tuple("1:1.4.9-1") >= MIN_SETTINGS);
        assert!(version_tuple("1.4.4-2") >= MIN_SETTINGS);
        assert!(version_tuple("1:1.4.3-1") < MIN_SETTINGS);
        assert!(version_tuple("1:1.10.0-1") >= MIN_SETTINGS);
        // attributes 1, path length 0, "Hi\0"
        let d = [1u8, 0, 0, 0, 0, 0, b'H', 0, b'i', 0, 0, 0];
        assert_eq!(boot_label(&d), "Hi");
        assert_eq!(boot_path(&d), "");
        let d = load_option("CachyOS EAC", "\\EFI\\cachyos-eac\\systemd-bootx64.efi");
        assert_eq!(boot_label(&d), "CachyOS EAC");
        assert_eq!(boot_path(&d), "\\efi\\cachyos-eac\\systemd-bootx64.efi");
        assert_eq!(boot_manager_of(&format!("{} {}", boot_label(&d), boot_path(&d))), "");
        let d = load_option("Limine", "\\EFI\\limine\\limine_x64.efi");
        assert_eq!(boot_manager_of(&format!("{} {}", boot_label(&d), boot_path(&d))), "limine");
        assert_eq!(boot_manager_of("Windows Boot Manager \\efi\\microsoft\\boot\\bootmgfw.efi"), "");
    }

    #[test]
    fn answers_follow_the_pc_until_given() {
        let mut e = Eac::default();
        let a = Answers::default();
        // nothing known: ask
        assert_eq!(a.game_or(&e), None);
        assert!(!a.windows_or(&e));
        // EAC work on this PC: the EAC path is pre-selected; Windows from what was found
        e.eac_kernel = true;
        e.bitlocker = true;
        assert_eq!(a.game_or(&e), Some("eac"));
        assert!(a.windows_or(&e));
        // what the person said wins
        let a = Answers { game: Some("proton".into()), windows: Some(false) };
        assert_eq!(a.game_or(&e), Some("proton"));
        assert!(!a.windows_or(&e));
    }

    #[test]
    fn progress() {
        let mut e = Eac { uefi: true, tpm2: true, iommu: true, setup_mode: Some(true), ..Default::default() };
        assert!(e.fw_ready());
        assert!(!e.setup_done());
        // after eac-setup with Limine: keys enrolled, Setup Mode over, the firmware entry exists
        e.setup_mode = Some(false);
        e.ca_enrolled = true;
        e.own_key_enrolled = true;
        e.sbctl_keys = true;
        e.eac_kernel = true;
        e.boot_manager = "limine".into();
        assert!(!e.setup_done());
        e.eac_entry = Some("000A".into());
        assert!(e.setup_done() && e.fw_ready());
        // systemd-boot has no firmware entry: eac-setup's menu entry tells it
        let s = Eac { ca_enrolled: true, eac_kernel: true, boot_manager: "systemd-boot".into(), launcher: true, ..Default::default() };
        assert!(s.setup_done());
        // the serialized state reads back (--eac-state / ANDALUS_CENTER_EAC_STATE)
        let j = serde_json::to_string(&e).unwrap();
        let back: Eac = serde_json::from_str(&j).unwrap();
        assert_eq!(back.eac_entry.as_deref(), Some("000A"));
        let partial: Eac = serde_json::from_str(r#"{"uefi":true}"#).unwrap();
        assert!(partial.uefi && !partial.tpm2);
    }
}
