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
use crate::studio::Studio;
use crate::kit::*;
use crate::widgets::{self, label};
use super::eac_run::{self, What};
use adw::prelude::*;
use gtk::gio;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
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
/// So many steps has the guide.
pub const STEPS: usize = 7;
/// Their names, in turn.
const NAMES: [&str; STEPS] = ["eac.s_prep", "eac.s_fw1", "eac.s_setup", "eac.s_fw2", "eac.s_epic", "eac.s_boot", "eac.s_back"];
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

    /// Which of the steps are done; `ready`: the person has read what to have at hand. (The keys are
    /// changed already, or this is the EAC boot: then that is long past.)
    fn done(&self, ready: bool) -> [bool; STEPS] {
        [ready || self.ca_enrolled || self.in_eac, self.fw_ready(), self.setup_done(), self.secure_boot == Some(true), self.epic, false, false]
    }

    fn at(&self, ready: bool) -> usize {
        self.done(ready).iter().position(|d| !d).unwrap_or(5)
    }

    /// The step the person is at (0: the first).
    pub fn now(&self) -> usize {
        self.at(Answers::load().ready)
    }

    /// It was begun here already.
    pub fn started(&self) -> bool {
        self.anything_installed() || self.ca_enrolled || self.in_eac
    }
}

// ---------------------------------------------------------------- the answers

/// What the person told the guide, remembered in `~/.config/andalus/eac.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Answers {
    /// Windows is installed next to CachyOS
    pub windows: Option<bool>,
    /// "Before you start" was read: the keys and passphrases are at hand
    pub ready: bool,
}

impl Answers {
    fn path() -> std::path::PathBuf {
        crate::config::dir().join("eac.json")
    }

    pub fn load() -> Answers {
        // (one answer, asked again)
        andalus_core::keep::read_json(&Self::path()).0
    }

    fn save(&self) {
        crate::config::write("eac.json", serde_json::to_vec_pretty(self).map_err(|e| e.to_string()));
    }

    fn windows_or(&self, e: &Eac) -> bool {
        self.windows.unwrap_or_else(|| e.windows_detected())
    }
}

// ---------------------------------------------------------------- widgets

/// A command for the terminal: in a box of its own, left to right in Arabic too, with Copy at its
/// end; `main`: it is what is to be done now.
pub(super) fn command(cmd: &str, main: bool) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("line-box");
    b.add_css_class("eac-cmd");
    b.set_direction(gtk::TextDirection::Ltr);
    let l = label(cmd, &["lo-cmd"]);
    l.set_direction(gtk::TextDirection::Ltr);
    l.set_xalign(0.0);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    l.set_attributes(Some(&super::propwin::whole()));
    l.set_selectable(true);
    l.set_can_focus(false);
    l.set_hexpand(true);
    l.set_valign(gtk::Align::Center);
    // where a root command appears, say whose it is to run
    if cmd.starts_with("sudo ") {
        b.set_tooltip_text(Some(tr("p6.eac_root")));
    }
    b.append(&l);
    if main {
        let c = main_button(tr("g7.copy"));
        c.set_valign(gtk::Align::Center);
        c.update_property(&[gtk::accessible::Property::Label(&format!("{}: {cmd}", tr("g7.copy")))]);
        let text = cmd.to_string();
        c.connect_clicked(move |c| {
            c.clipboard().set_text(&text);
            c.set_tooltip_text(Some(tr("kit.copied")));
            crate::widgets::announce(c, tr("kit.copied"));
        });
        b.append(&c);
    } else {
        b.append(&copy_button(cmd, cmd));
    }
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

/// "Restart into the firmware settings", with a confirmation first.
fn firmware_button(st: &Rc<Studio>, b: &gtk::Button) {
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
}

/// A paragraph of a step.
fn say(body: &gtk::Box, text: &str) -> gtk::Label {
    let l = label(text, &["eac-p"]);
    body.append(&l);
    l
}

/// A button; `main`: the page's main one, what is to be done now.
fn stone(text: &str, main: bool) -> gtk::Button {
    if main { main_button(text) } else { button(text) }
}

/// Something to press, at the start of its line.
fn press(body: &gtk::Box, b: &gtk::Button) {
    b.set_halign(gtk::Align::Start);
    b.add_css_class("eac-press");
    body.append(b);
}

/// A warning or a remark: its sign, a title, the whole text.
fn remark(warn: bool, title: &str, text: &str) -> Row {
    Row::new(Sign::Glyph(if warn { "warn" } else { "info" }), title, text)
}

/// What this PC shows for one thing: its name, what was read, and how that is in a sign.
pub(super) fn fact(body: &impl IsA<gtk::Box>, l: Level, title: &str, value: &str) -> Row {
    let g = match l {
        Level::Ok => "check",
        Level::Info => "clock",
        Level::Warn | Level::Fail => "warn",
    };
    let r = Row::new(Sign::Glyph(g), title, "");
    r.what_is(value, l);
    r.add_css_class("eac-fact");
    body.upcast_ref::<gtk::Box>().append(&r);
    r
}

fn ok_or(ok: bool, bad: Level) -> Level {
    if ok { Level::Ok } else { bad }
}

// ---------------------------------------------------------------- the questions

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

/// Shows or hides what only concerns a PC with Windows.
type Follows = Box<dyn Fn(bool)>;

/// The guide: seven steps as a path, the present one open, with the page's one main button in it.
pub struct Guide {
    st: std::rc::Weak<Studio>,
    head: Rc<Status>,
    page: Page,
    windows: RefCell<Vec<Follows>>,
    /// the PC is being read
    reading: Cell<bool>,
}

impl Guide {
    pub fn new(st: &Rc<Studio>) -> Rc<Guide> {
        let head = status(st);
        head.say(tr("eac.title"), tr("common.looking"));
        let again = button(tr("eac.recheck"));
        head.end(&again);
        let page = page(st, &head);
        page.put(&loading(STEPS));
        let g = Rc::new(Guide { st: Rc::downgrade(st), head, page, windows: RefCell::default(), reading: Cell::new(false) });
        let me = Rc::downgrade(&g);
        again.connect_clicked(move |_| {
            if let Some(g) = me.upgrade() {
                g.read();
            }
        });
        g.read();
        g
    }

    pub fn widget(&self) -> gtk::Widget {
        self.page.widget()
    }

    /// Read the PC (off the window's thread), then show the steps for it. What is there stays until then.
    fn read(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade().filter(|_| !self.reading.replace(true)) else { return };
        let me = Rc::downgrade(self);
        st.spawn(async move {
            let e = engine::bg(read_state).await;
            if let Some(g) = me.upgrade() {
                g.reading.set(false);
                g.fill(&Rc::new(e));
            }
        });
    }

    /// After a step the Center ran: read the PC again and show the page for it.
    fn recheck(self: &Rc<Self>) -> Rc<dyn Fn()> {
        let me = Rc::downgrade(self);
        Rc::new(move || {
            if let Some(g) = me.upgrade() {
                g.read();
            }
        })
    }

    /// `w` is only there with Windows on this PC.
    fn with_windows(&self, w: &impl IsA<gtk::Widget>) {
        let w = w.upcast_ref::<gtk::Widget>().downgrade();
        self.windows.borrow_mut().push(Box::new(move |on| {
            if let Some(w) = w.upgrade() {
                w.set_visible(on);
            }
        }));
    }

    fn follow(&self, windows: bool) {
        self.windows.borrow().iter().for_each(|f| f(windows));
    }

    fn fill(self: &Rc<Self>, e: &Rc<Eac>) {
        let Some(st) = self.st.upgrade() else { return };
        let a = Answers::load();
        self.page.clear();
        self.windows.borrow_mut().clear();
        // ---- where you are
        let now = e.at(a.ready);
        let (l, head, sub) = if e.in_eac {
            (Level::Ok, tr("eac.sum_in"), tr("eac.sum_in_d").to_string())
        } else if !e.uefi {
            (Level::Fail, tr("eac.sum_bios"), tr("eac.sum_bios_d").to_string())
        } else if e.setup_done() && e.secure_boot == Some(true) && e.tpm2 && e.iommu {
            (Level::Ok, tr("eac.sum_ready"), tr("eac.sum_ready_d").to_string())
        } else {
            (Level::Info, tr("eac.sum_todo"), trf("eac.sum_next", &[&tr(NAMES[now])]))
        };
        self.head.say(&format!("Fortnite: {head}"), &sub);
        self.head.level((l != Level::Info).then_some(l));
        if e.uefi {
            self.page.put(&self.steps(&st, e, &a, now));
        }
        self.page.put(&self.other_ways(&st));
        if e.uefi {
            self.page.put(&notes(e));
            if e.anything_installed() {
                self.page.put(&self.removal(&st, e));
            }
        }
        self.page.last(&links("", &[link_row(&st, Sign::Glyph("globe"), tr("eac.wiki"), &widgets::ltr(WIKI_URL), To::Web(WIKI_URL))]));
        self.follow(a.windows_or(e));
    }

    /// The path. Done: a check. Now: its number filled, open. Later: its number in outline.
    fn steps(self: &Rc<Self>, st: &Rc<Studio>, e: &Rc<Eac>, a: &Answers, now: usize) -> gtk::Box {
        let g = group(tr("eac.path"), tr("eac.sub"));
        let done = e.done(a.ready);
        for (i, name) in NAMES.iter().enumerate() {
            let r = if done[i] { Row::new(Sign::Pic(check()), tr(name), "") } else { super::gameready::nth_row(i + 1, tr(name), "") };
            r.add_css_class("eac-step");
            let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
            body.add_css_class("eac-body");
            r.words(&[(tr("eac.st_done"), None, Level::Ok), (tr("eac.st_now"), None, Level::Ok), (tr("eac.st_later"), None, Level::Info)]);
            let here = i == now;
            if done[i] {
                r.add_css_class("done");
                r.state(tr("eac.st_done"), Level::Ok);
            } else if here {
                r.add_css_class("now");
                r.state(tr("eac.st_now"), Level::Ok);
            } else {
                r.add_css_class("later");
                r.state(tr("eac.st_later"), Level::Info);
            }
            match i {
                0 => self.prepare(e, a, &body, here),
                1 => {
                    // (what the Center cannot do for them)
                    if here {
                        r.set_what(tr("eac.st_you"));
                    }
                    firmware(st, e, &body, here);
                }
                2 => {
                    if here && !e.settings_ok {
                        r.what_is(tr("eac.st_blocked"), Level::Warn);
                    }
                    self.setup(st, e, &body, here);
                }
                3 => {
                    if here {
                        r.set_what(tr("eac.st_you"));
                    }
                    self.secure_boot(st, e, &body, here);
                }
                4 => epic(st, e, &body, here),
                5 => self.play(st, e, &body, here),
                _ => {
                    say(&body, tr("eac.s_back_d"));
                }
            }
            r.opens(&body);
            // (in the EAC boot the way back is what one needs next)
            r.open(here || e.in_eac && i >= 5);
            g.add(&r);
        }
        g.root
    }

    /// Before you start: only what concerns this PC, and whether Windows is here too (found by
    /// itself; the person can say otherwise).
    fn prepare(self: &Rc<Self>, e: &Rc<Eac>, a: &Answers, b: &gtk::Box, here: bool) {
        say(b, tr("eac.s_prep_d"));
        if e.luks {
            b.append(&remark(true, tr("eac.luks"), tr("eac.luks_d")));
        }
        let c = Rc::new(seg_row(tr("eac.q_win"), &windows_hint(e), &[("yes", tr("eac.q_win_yes")), ("no", tr("eac.q_win_no"))], if a.windows_or(e) { "yes" } else { "no" }));
        let me = Rc::downgrade(self);
        c.on_change(move |id| {
            if let Some(g) = me.upgrade() {
                let mut a = Answers::load();
                a.windows = Some(id == "yes");
                a.save();
                g.follow(id == "yes");
            }
        });
        b.append(c.widget());
        // (one of two remarks, in a place as high as the higher one: nothing under it moves)
        let s = gtk::Stack::builder().transition_type(gtk::StackTransitionType::None).build();
        for (id, r) in [("yes", remark(true, tr("eac.bitlocker"), tr(if e.bitlocker { "eac.bitlocker_on" } else { "eac.bitlocker_d" }))), ("no", remark(false, tr("eac.no_win"), tr("eac.no_win_d")))] {
            // (in a box: a row lies in one as the rows around it do)
            let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
            b.add_css_class("k-fold-in");
            b.append(&r);
            s.add_named(&b, Some(id));
        }
        b.append(&s);
        // (the choice lives as long as what follows it)
        self.windows.borrow_mut().push(Box::new(move |on| {
            let _ = &c;
            s.set_visible_child_name(if on { "yes" } else { "no" });
        }));
        if here {
            let go = main_button(tr("eac.ready_go"));
            let me = Rc::downgrade(self);
            go.connect_clicked(move |_| {
                if let Some(g) = me.upgrade() {
                    let mut a = Answers::load();
                    a.ready = true;
                    a.save();
                    g.read();
                }
            });
            press(b, &go);
        }
    }

    /// eac-setup itself.
    fn setup(self: &Rc<Self>, st: &Rc<Studio>, e: &Eac, b: &gtk::Box, here: bool) {
        match &e.settings {
            Some(v) if e.settings_ok => fact(b, Level::Ok, "cachyos-settings", &trf("eac.settings_ok", &[&widgets::ltr(v)])),
            Some(v) => fact(b, Level::Fail, "cachyos-settings", &trf("eac.settings_old", &[&widgets::ltr(v)])),
            None => fact(b, Level::Fail, "cachyos-settings", tr("eac.settings_none")),
        };
        let (bm, bml) = match e.boot_manager.as_str() {
            "limine" => (trf("eac.bm_ok", &[&"Limine"]), Level::Ok),
            "systemd-boot" => (trf("eac.bm_ok", &[&"systemd-boot"]), Level::Ok),
            "refind" => (trf("eac.bm_ok", &[&"rEFInd"]), Level::Ok),
            "grub" => (tr("eac.bm_grub").to_string(), Level::Warn),
            _ => (tr("eac.bm_unknown").to_string(), Level::Warn),
        };
        fact(b, bml, tr("eac.bm"), &bm);
        fact(b, ok_or(e.ca_enrolled, Level::Info), tr("eac.f_ca"), if e.ca_enrolled { tr("eac.f_ca_yes") } else { tr("eac.f_ca_no") });
        fact(b, ok_or(e.eac_kernel, Level::Info), tr("eac.f_kernel"), if e.eac_kernel { tr("eac.f_installed") } else { tr("eac.f_not_installed") });
        let (ev, el) = match (&e.eac_entry, e.in_eac) {
            (_, true) => (tr("eac.entry_in").to_string(), Level::Ok),
            (Some(num), _) => (trf("eac.entry_ok", &[&widgets::ltr(&format!("Boot{num}"))]), Level::Ok),
            (None, _) if e.boot_manager == "systemd-boot" && e.launcher => (tr("eac.entry_sdboot").to_string(), Level::Ok),
            _ => (tr("eac.entry_no").to_string(), Level::Info),
        };
        fact(b, el, tr("eac.entry"), &ev);
        if e.nvidia {
            fact(b, Level::Info, tr("eac.gpu"), tr("eac.gpu_nvidia")).set_glyph("info");
        }
        if !e.dkms.is_empty() {
            fact(b, Level::Warn, tr("eac.dkms"), &trf("eac.dkms_d", &[&widgets::ltr(&e.dkms.join(", "))]));
        }
        if e.setup_done() {
            return;
        }
        if !e.settings_ok {
            say(b, tr("eac.s_setup_update"));
            let items = vec![(eac_run::CHANGES, tr("eac7.update_i1").to_string()), (eac_run::STAYS, tr("eac7.update_i2").to_string())];
            let ok = if e.in_eac { Err(tr("eac7.not_in_eac")) } else { Ok(()) };
            b.append(&eac_run::run_box(st, What::Update, stone(tr("eac7.update_btn"), here), &["sudo pacman -Syu".to_string()], items, ok, self.recheck()));
        }
        if !e.fw_ready() {
            say(b, tr("eac.s_setup_wait"));
        }
        say(b, tr("eac.s_setup_d"));
        b.append(&command("sudo eac-setup", here && e.settings_ok));
        // not run from here: it enrols keys in the firmware and makes its boot entry
        say(b, tr("eac7.setup_manual"));
        self.with_windows(&say(b, tr("eac.s_setup_win")));
        say(b, tr("eac.s_setup_safe"));
    }

    /// Firmware, part 2: Secure Boot on (and, with Windows, that it still starts).
    fn secure_boot(&self, st: &Rc<Studio>, e: &Eac, b: &gtk::Box, here: bool) {
        let on = e.secure_boot == Some(true);
        let (v, l) = match (e.secure_boot, e.setup_mode) {
            (Some(true), _) => (tr("eac.sb_on"), Level::Ok),
            (_, Some(true)) => (tr("eac.sb_setup"), Level::Info),
            (Some(false), _) => (tr("eac.sb_off"), Level::Info),
            _ => (tr("eac.unknown"), Level::Info),
        };
        fact(b, l, "Secure Boot", v);
        let (v, l) = if e.ms_enrolled {
            (tr("eac.ms_yes"), Level::Ok)
        } else if e.setup_mode == Some(true) {
            (tr("eac.ms_setup"), Level::Info)
        } else {
            (tr("eac.ms_no"), Level::Warn)
        };
        self.with_windows(&fact(b, l, tr("eac.ms"), v));
        if !on {
            say(b, tr("eac.s_fw2_d"));
            if e.setup_done() {
                to_firmware(st, e, b, here);
            }
        }
        self.with_windows(&say(b, tr("eac.s_fw2_win")));
    }

    /// Into the EAC environment, and the check there.
    fn play(self: &Rc<Self>, st: &Rc<Studio>, e: &Eac, b: &gtk::Box, here: bool) {
        say(b, tr("eac.s_boot_d"));
        b.append(&command("sudo eac-setup boot", here && !e.in_eac));
        say(b, tr("eac7.boot_manual"));
        if e.launcher {
            say(b, tr("eac.s_boot_menu"));
        }
        let bm = match e.boot_manager.as_str() {
            "limine" => "Limine",
            "refind" => "rEFInd",
            "grub" => "GRUB",
            _ => "",
        };
        if !bm.is_empty() {
            say(b, &trf("eac.s_boot_menu_no", &[&bm]));
        }
        say(b, tr("eac.s_status_d"));
        let ok = if e.settings_ok { Ok(()) } else { Err(tr("eac7.status_needs")) };
        b.append(&eac_run::run_box(st, What::Status, stone(tr("eac7.status_btn"), here && e.in_eac), &["sudo eac-status".to_string()], vec![], ok, self.recheck()));
    }

    /// Taking the EAC setup out again (tested in a VM with Limine; docs/06): the firmware entry by
    /// the person (a command to copy: the Center never changes firmware variables), then the rest in
    /// one Remove through the root helper, with the commands it stands for one click away.
    fn removal(self: &Rc<Self>, st: &Rc<Studio>, e: &Eac) -> gtk::Box {
        let g = group("", "");
        let f = g.fold(tr("eac.rm"), "");
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("eac-body");
        say(&b, tr("eac.rm_d"));
        if let Some(num) = &e.eac_entry {
            say(&b, tr("eac.rm_entry"));
            b.append(&command(&format!("sudo efibootmgr -b {num} -B"), false));
            say(&b, tr("eac7.rm_entry_manual"));
        }
        let (items, cmds) = removal_list(e);
        say(&b, tr("eac7.rm_rest"));
        let ok = if e.in_eac {
            Err(tr("eac7.not_in_eac"))
        } else if e.eac_entry.is_some() {
            Err(tr("eac7.rm_entry_first"))
        } else {
            Ok(())
        };
        b.append(&eac_run::run_box(st, What::Remove, button(tr("eac7.remove_btn")), &cmds, items, ok, self.recheck()));
        say(&b, tr("eac.rm_keys"));
        f.add(&b);
        f.open(std::env::var("ANDALUS_CENTER_EAC_RUN").is_ok_and(|v| v.starts_with("remove")));
        g.root
    }

    fn other_ways(&self, st: &Rc<Studio>) -> gtk::Box {
        let g = group(tr("eac.alt"), tr("eac.alt_d"));
        let r = do_row(Sign::Glyph("globe"), "GeForce NOW", tr("eac.alt_gfn_d"), tr("done.open"));
        let w = Rc::downgrade(st);
        r.on_press(move || {
            if let Some(st) = w.upgrade() {
                open_uri(&st, GFN_URL);
            }
        });
        g.add(&r.row);
        // (always there, so that nothing moves with the answer; only dimmed without Windows)
        let win = Row::new(Sign::Glyph("window"), tr("eac.alt_win"), tr("eac.alt_win_d"));
        win.words(&[(tr("eac.here"), None, Level::Info), (tr("eac.not_here"), None, Level::Info)]);
        g.add(&win);
        let win = win.downgrade();
        self.windows.borrow_mut().push(Box::new(move |on| {
            if let Some(r) = win.upgrade() {
                r.state(tr(if on { "eac.here" } else { "eac.not_here" }), Level::Info);
            }
        }));
        g.root
    }
}

/// The button into the firmware settings, or why there is none and which key does it.
fn to_firmware(st: &Rc<Studio>, e: &Eac, b: &gtk::Box, here: bool) {
    let go = stone(tr("eac.fw_btn"), here);
    go.set_sensitive(e.firmware_setup);
    firmware_button(st, &go);
    press(b, &go);
    if !e.firmware_setup {
        say(b, tr("eac.fw_unsupported"));
    }
}

/// Firmware, part 1: TPM, IOMMU, Setup Mode.
fn firmware(st: &Rc<Studio>, e: &Eac, b: &gtk::Box, here: bool) {
    fact(b, ok_or(e.tpm2, Level::Warn), "TPM 2.0", if e.tpm2 { tr("eac.tpm_ok") } else { tr("eac.tpm_no") });
    fact(b, ok_or(e.iommu, Level::Warn), "IOMMU", if e.iommu { tr("eac.iommu_ok") } else { tr("eac.iommu_no") });
    let (v, l) = if e.ca_enrolled {
        (tr("eac.keys_ca"), Level::Ok)
    } else if e.setup_mode == Some(true) {
        (tr("eac.keys_setup"), Level::Ok)
    } else if e.sbctl_keys && e.own_key_enrolled {
        (tr("eac.keys_sbctl"), Level::Ok)
    } else {
        (tr("eac.keys_stock"), Level::Warn)
    };
    fact(b, l, tr("eac.keys"), v);
    if e.fw_ready() {
        return;
    }
    say(b, tr("eac.s_fw1_d"));
    if !e.keys_ready() {
        say(b, tr("eac.s_fw1_setup"));
    }
    if e.vendor.to_lowercase().contains("micro-star") {
        b.append(&remark(false, "MSI", tr("eac.msi")));
    }
    to_firmware(st, e, b, here);
}

/// The launcher the game comes through.
fn epic(st: &Rc<Studio>, e: &Eac, b: &gtk::Box, here: bool) {
    fact(b, ok_or(e.epic, Level::Info), "Epic Games Launcher", if e.epic { tr("eac.f_found") } else { tr("eac.f_not_found") });
    if e.epic {
        return;
    }
    say(b, tr("eac.s_epic_d"));
    let go = stone(tr("eac.s_epic_btn"), here);
    let w = Rc::downgrade(st);
    go.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            open_uri(&st, EPIC_URL);
        }
    });
    press(b, &go);
}

/// The sign of a step that is done: a check, as large as the numbers of the others.
fn check() -> gtk::Widget {
    let b = gtk::CenterBox::new();
    b.set_center_widget(Some(&crate::glyph::Glyph::new("check", 17)));
    b.add_css_class("nth");
    b.add_css_class("g7-nth");
    b.upcast()
}

fn notes(e: &Eac) -> gtk::Box {
    let g = group(tr("eac.notes"), "");
    let mut items = vec![("eac.n_tourn", "eac.n_tourn_d"), ("eac.n_bios", "eac.n_bios_d")];
    if e.nvidia || !e.dkms.is_empty() {
        items.push(("eac.n_nvidia", "eac.n_nvidia_d"));
    }
    items.push(("eac.n_ban", "eac.n_ban_d"));
    if e.boot_manager == "limine" {
        items.push(("eac.n_never", "eac.n_never_d"));
    }
    for (t, d) in items {
        g.add(&Row::new(Sign::None, tr(t), tr(d)));
    }
    g.root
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

/// The PC as read now, or as given by ANDALUS_CENTER_EAC_STATE=<file.json> (screenshots).
pub fn read_state() -> Eac {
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
        assert!(!a.windows_or(&e) && !e.started());
        assert_eq!((e.at(false), e.at(true)), (0, 1), "first what to have at hand");
        // Windows from what was found
        e.eac_kernel = true;
        e.bitlocker = true;
        assert!(a.windows_or(&e) && e.started());
        // what the person said wins
        let a = Answers { windows: Some(false), ..Default::default() };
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
        assert_eq!(e.at(false), 3, "the keys are changed: Secure Boot is next");
        e.secure_boot = Some(true);
        assert_eq!(e.at(false), 4);
        e.epic = true;
        assert_eq!(e.at(false), 5, "ready to play");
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
