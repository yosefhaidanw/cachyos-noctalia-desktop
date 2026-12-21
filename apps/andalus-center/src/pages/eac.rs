//! Fortnite / Easy Anti-Cheat: a step-by-step guide to CachyOS's EAC environment (a separate,
//! locked-down boot next to the normal one) and back. Everything shown is read without root
//! (sysfs, efivars, the pacman database); the root steps are commands to copy, never run by the
//! center. Follows `eac-setup` from cachyos-settings and https://wiki.cachyos.org/configuration/easy_anti_cheat/
use crate::engine::{self, Level};
use crate::i18n::{tr, trf};
use crate::studio::{Mode, Studio};
use crate::widgets::{self, label};
use adw::prelude::*;
use gtk::gio;
use std::path::Path;
use std::rc::Rc;

const EFI_GLOBAL: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";
const EFI_DB: &str = "d719b2cb-3d3a-4596-a3bc-dad00e67656f";
const EFIVARS: &str = "/sys/firmware/efi/efivars";
const MIN_SETTINGS: (u32, u32, u32) = (1, 4, 4);
const EPIC_URL: &str = "https://store.epicgames.com/download";
const WIKI_URL: &str = "https://wiki.cachyos.org/configuration/easy_anti_cheat/";
const GFN_URL: &str = "https://www.nvidia.com/geforce-now/download/";

/// What this PC looks like for EAC, read without root.
#[derive(Debug, Clone, Default)]
pub struct Eac {
    pub uefi: bool,
    pub secure_boot: Option<bool>,
    pub setup_mode: Option<bool>,
    pub tpm2: bool,
    pub iommu: bool,
    /// cachyos-settings version (without epoch / release) and whether it has eac-setup
    pub settings: Option<String>,
    pub settings_ok: bool,
    /// sbctl's keys exist (its directory; the keys themselves are root-only)
    pub sbctl_keys: bool,
    /// the CachyOS EAC CA is in the firmware's db (None: db not readable)
    pub ca_enrolled: Option<bool>,
    pub eac_kernel: bool,
    /// the "CachyOS EAC" firmware boot entry exists
    pub eac_entry: bool,
    /// this boot is the EAC environment
    pub in_eac: bool,
    pub nvidia: bool,
    /// DKMS packages other than the NVIDIA driver (they do not load in the EAC boot)
    pub dkms: Vec<String>,
    pub windows: bool,
    pub luks: bool,
    pub epic: bool,
    pub firmware_setup: bool,
    pub vendor: String,
}

fn efivar(name: &str, guid: &str) -> Option<Vec<u8>> {
    std::fs::read(format!("{EFIVARS}/{name}-{guid}")).ok().filter(|d| d.len() > 4).map(|d| d[4..].to_vec())
}

/// The description of an EFI_LOAD_OPTION (Boot####): after attributes (4) and path length (2).
fn boot_label(data: &[u8]) -> String {
    let words: Vec<u16> = data.get(6..).unwrap_or_default().as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|w| *w != 0).collect();
    String::from_utf16_lossy(&words)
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

impl Eac {
    pub fn read() -> Eac {
        let mut e = Eac { uefi: Path::new("/sys/firmware/efi").exists(), ..Default::default() };
        if e.uefi {
            e.secure_boot = efivar("SecureBoot", EFI_GLOBAL).map(|d| d.first() == Some(&1));
            e.setup_mode = efivar("SetupMode", EFI_GLOBAL).map(|d| d.first() == Some(&1));
            e.ca_enrolled = std::fs::read(format!("{EFIVARS}/db-{EFI_DB}")).ok().map(|d| d.windows(11).any(|w| w == b"CachyOS EAC"));
            if let Ok(rd) = std::fs::read_dir(EFIVARS) {
                for f in rd.flatten() {
                    let n = f.file_name().to_string_lossy().into_owned();
                    let is_boot = n.starts_with("Boot") && n.get(4..8).is_some_and(|h| h.chars().all(|c| c.is_ascii_hexdigit())) && n.ends_with(EFI_GLOBAL);
                    if !is_boot {
                        continue;
                    }
                    if let Some(d) = n.get(..8).and_then(|b| efivar(b, EFI_GLOBAL)) {
                        let l = boot_label(&d);
                        e.eac_entry |= l.contains("CachyOS EAC");
                        e.windows |= l.contains("Windows Boot Manager");
                    }
                }
            }
            // bit 0 of OsIndicationsSupported: the firmware can be asked to open its setup
            e.firmware_setup = efivar("OsIndicationsSupported", EFI_GLOBAL).is_some_and(|d| d.first().is_some_and(|b| b & 1 == 1));
        }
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
        e.nvidia = Path::new("/sys/module/nvidia").exists() || pkgs.iter().any(|(n, _)| n.starts_with("nvidia") && (n.ends_with("-dkms") || n.contains("utils")));
        e.dkms = pkgs.iter().filter(|(n, _)| n.ends_with("-dkms") && !n.starts_with("nvidia")).map(|(n, _)| n.clone()).collect();
        e.sbctl_keys = Path::new("/var/lib/sbctl/keys").exists() || Path::new("/var/lib/sbctl").exists();
        e.in_eac = std::fs::read_to_string("/proc/sys/kernel/osrelease").is_ok_and(|r| r.trim().ends_with("-cachyos-eac"));
        e.luks = std::fs::read_dir("/sys/block").is_ok_and(|rd| {
            rd.flatten().any(|b| std::fs::read_to_string(b.path().join("dm/uuid")).is_ok_and(|u| u.starts_with("CRYPT-LUKS")))
        });
        e.epic = has_epic();
        e.vendor = std::fs::read_to_string("/sys/class/dmi/id/board_vendor").unwrap_or_default().trim().to_string();
        e
    }

    /// The keys part is settled: the CA is trusted, or eac-setup can add it (Setup Mode, or
    /// sbctl's own keys are enrolled).
    fn keys_ready(&self) -> bool {
        self.ca_enrolled == Some(true) || self.setup_mode == Some(true) || self.sbctl_keys
    }

    fn setup_done(&self) -> bool {
        self.eac_entry && self.eac_kernel
    }
}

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
fn command(st: &Rc<Studio>, cmd: &'static str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    b.add_css_class("cmd");
    b.set_direction(gtk::TextDirection::Ltr);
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
    copy.connect_clicked(move |b| {
        b.clipboard().set_text(cmd);
        if let Some(st) = w.upgrade() {
            st.toast(tr("common.copied"));
        }
    });
    b.append(&copy);
    b
}

fn open_uri(st: &Rc<Studio>, uri: &str) {
    let l = gtk::UriLauncher::new(uri);
    let st2 = st.clone();
    l.launch(Some(&st.win), gio::Cancellable::NONE, move |r| {
        if let Err(e) = r {
            st2.toast(&e.to_string());
        }
    });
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
        d.present(Some(&st.win));
    });
    b
}

/// One numbered step: number (or a check), title, status word, then its content.
fn step(n: usize, title: &str, s: St) -> (gtk::Box, gtk::Box) {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("card");
    card.add_css_class("inset");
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
    if s == St::Done {
        card.add_css_class("done");
    }
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.add_css_class("eac-step-body");
    body.set_margin_start(34);
    card.append(&body);
    (card, body)
}

fn p(body: &gtk::Box, text: &str) {
    body.append(&label(text, &["callout-text"]));
}

fn check_row(title: &str, value: &str, l: Level) -> adw::ActionRow {
    let r = widgets::action_row(title, value);
    r.add_prefix(&widgets::level_icon(l));
    r
}

fn fill(st: &Rc<Studio>, body: &gtk::Box, e: &Eac) {
    // ---- where you are
    let steps_left = [
        e.tpm2 && e.iommu && e.keys_ready(),
        e.settings_ok,
        e.setup_done(),
        e.secure_boot == Some(true),
        e.epic,
        e.in_eac,
    ]
    .iter()
    .filter(|d| !**d)
    .count();
    let (icon, head, sub) = if e.in_eac {
        (Level::Ok, tr("eac.sum_in"), tr("eac.sum_in_d").to_string())
    } else if !e.uefi {
        (Level::Fail, tr("eac.sum_bios"), tr("eac.sum_bios_d").to_string())
    } else if e.setup_done() && e.secure_boot == Some(true) {
        (Level::Ok, tr("eac.sum_ready"), tr("eac.sum_ready_d").to_string())
    } else {
        (Level::Info, tr("eac.sum_todo"), trf("eac.sum_todo_d", &[&steps_left]))
    };
    let sum = widgets::notice(icon, head, &sub);
    let again = gtk::Button::with_label(tr("eac.recheck"));
    again.set_valign(gtk::Align::Center);
    let w = Rc::downgrade(st);
    let b2 = body.clone();
    again.connect_clicked(move |b| {
        let Some(st) = w.upgrade() else { return };
        b.set_sensitive(false);
        load(&st, &b2);
    });
    sum.append(&again);
    body.append(&sum);

    // ---- 1. this PC
    let g = widgets::group(tr("eac.checks"), tr("eac.checks_d"));
    let yes_no = |ok: bool, y: &str, n: &str| (if ok { y.to_string() } else { n.to_string() }, if ok { Level::Ok } else { Level::Warn });
    let (v, _) = yes_no(e.uefi, tr("eac.uefi_ok"), tr("eac.uefi_no"));
    g.add(&check_row(tr("eac.uefi"), &v, if e.uefi { Level::Ok } else { Level::Fail }));
    let (v, l2) = yes_no(e.tpm2, tr("eac.tpm_ok"), tr("eac.tpm_no"));
    g.add(&check_row(tr("eac.tpm"), &v, l2));
    let (v, l3) = yes_no(e.iommu, tr("eac.iommu_ok"), tr("eac.iommu_no"));
    g.add(&check_row(tr("eac.iommu"), &v, l3));
    let (sb, sbl) = match (e.secure_boot, e.setup_mode) {
        (Some(true), _) => (tr("eac.sb_on").to_string(), Level::Ok),
        (_, Some(true)) => (tr("eac.sb_setup").to_string(), Level::Info),
        (Some(false), _) => (tr("eac.sb_off").to_string(), Level::Warn),
        _ => (tr("eac.unknown").to_string(), Level::Info),
    };
    g.add(&check_row(tr("eac.sb"), &sb, sbl));
    let keys = match (e.ca_enrolled, e.sbctl_keys) {
        (Some(true), _) => (tr("eac.keys_ca").to_string(), Level::Ok),
        (_, true) => (tr("eac.keys_sbctl").to_string(), Level::Info),
        _ => (tr("eac.keys_stock").to_string(), Level::Info),
    };
    g.add(&check_row(tr("eac.keys"), &keys.0, keys.1));
    let set = match &e.settings {
        Some(v) if e.settings_ok => (trf("eac.settings_ok", &[&widgets::ltr(v)]), Level::Ok),
        Some(v) => (trf("eac.settings_old", &[&widgets::ltr(v)]), Level::Fail),
        None => (tr("eac.settings_none").to_string(), Level::Fail),
    };
    g.add(&check_row("cachyos-settings", &set.0, set.1));
    let (gv, gl) = if e.nvidia { (tr("eac.gpu_nvidia"), Level::Warn) } else { (tr("eac.gpu_ok"), Level::Ok) };
    g.add(&check_row(tr("eac.gpu"), gv, gl));
    if !e.dkms.is_empty() {
        g.add(&check_row(tr("eac.dkms"), &trf("eac.dkms_d", &[&widgets::ltr(&e.dkms.join(", "))]), Level::Warn));
    }
    let (ev, el) = if e.in_eac {
        (tr("eac.entry_in"), Level::Ok)
    } else if e.setup_done() {
        (tr("eac.entry_ok"), Level::Ok)
    } else {
        (tr("eac.entry_no"), Level::Info)
    };
    g.add(&check_row(tr("eac.entry"), ev, el));
    body.append(&g);

    // ---- the steps
    let steps = gtk::Box::new(gtk::Orientation::Vertical, 12);
    steps.append(&label(tr("eac.steps"), &["heading"]));
    let mut n = 0;
    let mut next = || {
        n += 1;
        n
    };

    // prepare
    let (c, b) = step(next(), tr("eac.s_prep"), St::You);
    p(&b, tr("eac.s_prep_d"));
    if e.windows {
        b.append(&widgets::notice(Level::Warn, tr("eac.bitlocker"), tr("eac.bitlocker_d")));
    }
    if e.luks {
        b.append(&widgets::notice(Level::Warn, tr("eac.luks"), tr("eac.luks_d")));
    }
    steps.append(&c);

    // firmware, part 1
    let fw1 = e.tpm2 && e.iommu && e.keys_ready();
    let (c, b) = step(next(), tr("eac.s_fw1"), if fw1 { St::Done } else { St::You });
    p(&b, tr("eac.s_fw1_d"));
    if !e.keys_ready() {
        p(&b, tr("eac.s_fw1_setup"));
    } else if e.sbctl_keys && e.setup_mode != Some(true) {
        p(&b, tr("eac.s_fw1_sbctl"));
    }
    if e.vendor.to_lowercase().contains("micro-star") {
        b.append(&widgets::notice(Level::Info, "MSI", tr("eac.msi")));
    }
    if !fw1 {
        b.append(&firmware_button(st, e));
    }
    steps.append(&c);

    // eac-setup
    let s = if e.setup_done() {
        St::Done
    } else if !e.settings_ok {
        St::Blocked
    } else {
        St::Todo
    };
    let (c, b) = step(next(), tr("eac.s_setup"), s);
    if !e.settings_ok {
        p(&b, tr("eac.s_setup_update"));
        b.append(&command(st, "sudo pacman -Syu"));
    }
    p(&b, tr("eac.s_setup_d"));
    b.append(&command(st, "sudo eac-setup"));
    if e.sbctl_keys && e.ca_enrolled != Some(true) {
        p(&b, tr("eac.s_setup_sbctl"));
        let l = label("sbctl enroll-keys --append --partial db --custom --ignore-immutable", &["mono", "dim"]);
        l.set_direction(gtk::TextDirection::Ltr);
        l.set_selectable(true);
        b.append(&l);
    }
    p(&b, tr("eac.s_setup_safe"));
    steps.append(&c);

    // firmware, part 2: Secure Boot on
    let sb_on = e.secure_boot == Some(true);
    let (c, b) = step(next(), tr("eac.s_fw2"), if sb_on { St::Done } else { St::You });
    p(&b, tr("eac.s_fw2_d"));
    if !sb_on {
        b.append(&firmware_button(st, e));
    }
    steps.append(&c);

    // the launcher
    let (c, b) = step(next(), tr("eac.s_epic"), if e.epic { St::Done } else { St::Todo });
    p(&b, tr("eac.s_epic_d"));
    let open = gtk::Button::with_label(tr("eac.s_epic_btn"));
    open.set_halign(gtk::Align::Start);
    let w = Rc::downgrade(st);
    open.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            open_uri(&st, EPIC_URL);
        }
    });
    b.append(&open);
    steps.append(&c);

    // into EAC
    let (c, b) = step(next(), tr("eac.s_boot"), if e.in_eac { St::Done } else { St::Todo });
    p(&b, tr("eac.s_boot_d"));
    b.append(&command(st, "sudo eac-setup boot"));
    p(&b, tr("eac.s_boot_limine"));
    steps.append(&c);

    // check inside
    let (c, b) = step(next(), tr("eac.s_status"), if e.in_eac { St::You } else { St::Info });
    p(&b, tr("eac.s_status_d"));
    b.append(&command(st, "sudo eac-status"));
    steps.append(&c);

    // back
    let (c, b) = step(next(), tr("eac.s_back"), St::Info);
    p(&b, tr("eac.s_back_d"));
    steps.append(&c);
    body.append(&steps);

    // ---- honest notes
    let warn = widgets::group(tr("eac.notes"), "");
    for (t, d) in [
        (tr("eac.n_tourn"), tr("eac.n_tourn_d")),
        (tr("eac.n_bios"), tr("eac.n_bios_d")),
        (tr("eac.n_nvidia"), tr("eac.n_nvidia_d")),
        (tr("eac.n_ban"), tr("eac.n_ban_d")),
        (tr("eac.n_never"), tr("eac.n_never_d")),
    ] {
        let r = widgets::action_row(t, d);
        r.add_prefix(&widgets::level_icon(Level::Info));
        warn.add(&r);
    }
    let wiki = widgets::action_row(tr("eac.wiki"), WIKI_URL);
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
    body.append(&warn);

    // ---- other ways to play
    let alt = widgets::group(tr("eac.alt"), tr("eac.alt_d"));
    let win = widgets::action_row(tr("eac.alt_win"), tr("eac.alt_win_d"));
    win.add_prefix(&widgets::sym("studio-computer-symbolic"));
    alt.add(&win);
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
    body.append(&alt);
}

/// Read the PC (off the UI thread) and fill `body` below the title.
fn load(st: &Rc<Studio>, body: &gtk::Box) {
    // keep the title block (the first child), replace the rest
    let mut c = body.first_child().and_then(|f| f.next_sibling());
    while let Some(w) = c {
        c = w.next_sibling();
        body.remove(&w);
    }
    let spin = widgets::spinner_box(tr("common.looking"));
    body.append(&spin);
    let (st2, b) = (st.clone(), body.clone());
    st.spawn(async move {
        let e = engine::bg(Eac::read).await;
        b.remove(&spin);
        fill(&st2, &b, &e);
    });
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("eac.title"), tr("eac.sub"));
    load(st, &body);
    if st.mode.get() == Mode::Wizard {
        // reached from Gaming: Back returns there
        st.show_back(true);
        st.show_next(false);
    }
    sc.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_and_labels() {
        assert!(version_tuple("1:1.4.9-1") >= MIN_SETTINGS);
        assert!(version_tuple("1.4.4-2") >= MIN_SETTINGS);
        assert!(version_tuple("1:1.4.3-1") < MIN_SETTINGS);
        assert!(version_tuple("1:1.10.0-1") >= MIN_SETTINGS);
        // attributes 1, path length 0, "Hi\0"
        let d = [1u8, 0, 0, 0, 0, 0, b'H', 0, b'i', 0, 0, 0];
        assert_eq!(boot_label(&d), "Hi");
    }
}
