//! Which devices have their driver. Read from what the kernel keeps in /sys: no device is asked, a
//! sleeping graphics card stays asleep (`lspci` would wake it).
//!
//! A device without a driver is most often normal: a usual PC has a dozen of them (bridges, the memory
//! controller), printers and light controllers are served by programs. So only the kinds a person would
//! miss are looked at: graphics, network, sound, Bluetooth, cameras. For these, "it works" means: a
//! driver is bound, and it has made what it is there for (a network interface, a screen's node …).
use crate::sensors;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Graphics,
    Wifi,
    Cable,
    Sound,
    Bluetooth,
    Camera,
}

impl Kind {
    pub const ALL: [Kind; 6] = [Kind::Graphics, Kind::Wifi, Kind::Cable, Kind::Sound, Kind::Bluetooth, Kind::Camera];

    /// What its driver makes in the device's folder.
    fn makes(self) -> &'static [&'static str] {
        match self {
            Kind::Graphics => &["drm"],
            Kind::Wifi => &["net", "ieee80211"],
            Kind::Cable => &["net"],
            Kind::Sound => &["sound"],
            Kind::Bluetooth => &["bluetooth"],
            Kind::Camera => &["video4linux"],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Works,
    /// Linux as it is installed here knows no driver for it
    NoDriver,
    /// there is one, but the device does not run: most often its firmware is missing
    NotStarted,
    /// somebody switched its driver off (/etc/modprobe.d)
    SwitchedOff,
    /// kept for a virtual machine (vfio)
    KeptBack,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub kind: Kind,
    /// "Radeon RX 9070 XT", "Realtek RTL8922AE"
    pub name: String,
    /// maker and model, to ask or search with: "10ec:8922"
    pub id: String,
    pub driver: Option<String>,
    pub state: State,
    /// graphics: a card of its own, or a part of the processor; None = cannot be told
    pub separate: Option<bool>,
}

/// Which of NVIDIA's lines is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Newest,
    /// 580xx, for cards of before 2018
    Older,
    /// 470xx, the last one for its cards
    Last,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nvidia {
    pub version: String,
    pub line: Line,
    /// the installed one is another than the running one
    pub restart: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub devices: Vec<Device>,
    /// the running Linux is no longer installed: nothing plugged in now finds its driver
    pub restart: bool,
    pub nvidia: Option<Nvidia>,
    /// the parts that come with the system, with their versions: Linux, Mesa, the firmware
    pub versions: Vec<(&'static str, String)>,
}

impl Report {
    pub fn read() -> Report {
        Report::of(&crate::live::root())
    }

    fn of(root: &Path) -> Report {
        let release = read(&root.join("proc/sys/kernel/osrelease")).unwrap_or_default();
        let modules = root.join("usr/lib/modules").join(&release);
        let restart = !release.is_empty() && root.join("usr/lib/modules").is_dir() && !modules.join("modules.alias").exists();
        let mut devices = pci(root);
        devices.extend(usb(root));
        // sound that makes no sound is most often an output nothing is plugged into: only a PC
        // where none works has something to report
        if devices.iter().any(|d| d.kind == Kind::Sound && d.state == State::Works) {
            devices.retain(|d| d.kind != Kind::Sound || d.state != State::NotStarted);
        }
        if !restart {
            let known = fs::read_to_string(modules.join("modules.alias")).unwrap_or_default();
            let off = blocked(root);
            for d in devices.iter_mut().filter(|d| d.device.state == State::NoDriver) {
                let found = names_of(&known, &d.alias);
                d.device.state = match found.iter().filter(|m| !off.contains(m)).count() {
                    0 if found.is_empty() || d.device.kind == Kind::Graphics => State::NoDriver,
                    0 => State::SwitchedOff,
                    _ => State::NotStarted,
                };
            }
        }
        let mut devices: Vec<Device> = devices.into_iter().map(|d| d.device).collect();
        devices.sort_by_key(|d| d.kind);
        let mut versions = vec![];
        if !release.is_empty() {
            versions.push(("Linux", release.split('-').next().unwrap_or(&release).to_string()));
        }
        versions.extend([("Mesa", "mesa"), ("Firmware", "linux-firmware")].into_iter().filter_map(|(n, p)| Some((n, package(root, p)?))));
        Report { nvidia: nvidia(root), devices, restart, versions }
    }

    /// The devices that lack something.
    pub fn missing(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|d| matches!(d.state, State::NoDriver | State::NotStarted))
    }
}

/// A device and what the kernel calls it when it looks for a driver.
struct Found {
    device: Device,
    alias: String,
}

impl std::ops::Deref for Found {
    type Target = Device;
    fn deref(&self) -> &Device {
        &self.device
    }
}

fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn link(p: &Path) -> Option<String> {
    fs::read_link(p).ok()?.file_name().map(|n| n.to_string_lossy().into_owned())
}

fn list(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(p).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Whether the driver made one of `names` in the device's folder, or in one of a part of it (a
/// virtual card, an Intel sound chip).
fn made(dev: &Path, names: &[&str], deep: usize) -> bool {
    if names.iter().any(|n| dev.join(n).is_dir()) {
        return true;
    }
    // (links lead out of the device: only its own folders)
    deep > 0 && fs::read_dir(dev).is_ok_and(|r| r.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).any(|e| made(&e.path(), names, deep - 1)))
}

fn state_of(dev: &Path, kind: Kind, driver: Option<&str>) -> State {
    match driver {
        None => State::NoDriver,
        Some("vfio-pci") => State::KeptBack,
        // (its own part for the screen's node is another module)
        Some("nvidia") => State::Works,
        Some(_) if made(dev, kind.makes(), 2) => State::Works,
        Some(_) => State::NotStarted,
    }
}

fn pci(root: &Path) -> Vec<Found> {
    let ids = fs::read(root.join("usr/share/hwdata/pci.ids")).unwrap_or_default();
    let ids = String::from_utf8_lossy(&ids);
    let mut out = vec![];
    for real in list(&root.join("sys/bus/pci/devices")) {
        let dev = fs::canonicalize(&real).unwrap_or(real);
        let class = read(&dev.join("class")).unwrap_or_default();
        let kind = match class.get(2..6) {
            Some("0300" | "0302" | "0380") => Kind::Graphics,
            Some("0280" | "0d80") => Kind::Wifi,
            Some("0200") => Kind::Cable,
            // (0480, a helper chip for microphones, has none on most PCs)
            Some("0401" | "0403") => Kind::Sound,
            Some("0d11") => Kind::Bluetooth,
            _ => continue,
        };
        let id = |f: &str| read(&dev.join(f)).map(|v| v.trim_start_matches("0x").to_lowercase()).unwrap_or_default();
        let (vendor, model) = (id("vendor"), id("device"));
        let driver = link(&dev.join("driver"));
        let name = match kind {
            Kind::Graphics => crate::live::card_name(&dev).unwrap_or_default(),
            _ => sensors::pci_lookup(&ids, &vendor, &model).map(|n| short(&n)).unwrap_or_default(),
        };
        out.push(Found {
            alias: read(&dev.join("modalias")).unwrap_or_default(),
            device: Device { kind, name, id: format!("{vendor}:{model}"), state: state_of(&dev, kind, driver.as_deref()), driver, separate: if kind == Kind::Graphics { crate::shape::separate(&dev) } else { None } },
        });
    }
    out
}

fn usb(root: &Path) -> Vec<Found> {
    let mut out: Vec<(PathBuf, Found)> = vec![];
    let ids = std::cell::OnceCell::new();
    for real in list(&root.join("sys/bus/usb/devices")) {
        // (an interface: "6-9:1.0")
        if !real.file_name().is_some_and(|n| n.to_string_lossy().contains(':')) {
            continue;
        }
        let part = fs::canonicalize(&real).unwrap_or(real);
        let Some(dev) = part.parent().map(Path::to_path_buf) else { continue };
        let hex = |p: &Path, f: &str| read(&p.join(f)).unwrap_or_default().to_lowercase();
        let (vendor, model) = (hex(&dev, "idVendor"), hex(&dev, "idProduct"));
        let looked = || {
            let ids: &String = ids.get_or_init(|| String::from_utf8_lossy(&fs::read(root.join("usr/share/hwdata/usb.ids")).unwrap_or_default()).into_owned());
            sensors::pci_lookup(ids, &vendor, &model)
        };
        let driver = link(&part.join("driver"));
        let kind = match (hex(&part, "bInterfaceClass").as_str(), hex(&part, "bInterfaceSubClass").as_str(), hex(&part, "bInterfaceProtocol").as_str()) {
            ("01", "01", _) => Kind::Sound,
            ("0e", "01", _) => Kind::Camera,
            ("e0", "01", "01") => Kind::Bluetooth,
            // the maker's own kind: a Wi-Fi stick, if a driver made it one or its name says so
            ("ff", ..) if driver.is_some() && made(&part, &["ieee80211"], 0) => Kind::Wifi,
            ("ff", ..) if driver.is_none() && looked().is_some_and(|n| ["802.11", "WLAN", "Wi-Fi", "WiFi"].iter().any(|w| n.contains(w))) => Kind::Wifi,
            _ => continue,
        };
        // (its first part of a kind speaks for the device; one that is locked out is somebody's wish)
        if out.iter().any(|(d, f)| *d == dev && f.device.kind == kind) || read(&dev.join("authorized")).as_deref() == Some("0") {
            continue;
        }
        let said = [read(&dev.join("manufacturer")), read(&dev.join("product"))].map(Option::unwrap_or_default);
        let name = match said {
            [_, p] if p.is_empty() => looked().map(|n| short(&n)).unwrap_or_default(),
            [m, p] if m.is_empty() || p.to_lowercase().starts_with(&m.to_lowercase()) => p,
            [m, p] => format!("{} {p}", first_word(&m)),
        };
        let device = Device { kind, name, id: format!("{vendor}:{model}"), state: state_of(&part, kind, driver.as_deref()), driver, separate: None };
        out.push((dev, Found { alias: read(&part.join("modalias")).unwrap_or_default(), device }));
    }
    out.into_iter().map(|x| x.1).collect()
}

fn first_word(s: &str) -> &str {
    s.split([' ', ',']).next().unwrap_or(s)
}

/// "Realtek Semiconductor Co., Ltd. RTL8922AE 802.11be PCIe Wireless Network Adapter" → "Realtek
/// RTL8922AE 802.11be". The lists say maker and model without a mark between them.
fn short(full: &str) -> String {
    let maker = if full.starts_with("Advanced Micro Devices") { "AMD" } else { first_word(full) };
    let mut rest = full;
    for end in ["Ltd. ", "Inc. ", "Corporation ", "Corp. ", "Limited ", "GmbH ", "Technologies ", "subsidiaries "] {
        if let Some(i) = full.find(end).filter(|i| full.len() - i < rest.len() || rest.len() == full.len()) {
            rest = &full[i + end.len()..];
        }
    }
    if rest.len() == full.len() {
        rest = full[first_word(full).len()..].trim_start_matches([' ', ',']);
    }
    // the maker's own [tag], and what the row says already
    let rest = if rest.starts_with('[') { rest.split_once(']').map_or(rest, |x| x.1) } else { rest };
    let noise = ["PCIe", "PCI", "Express", "Wireless", "Network", "Ethernet", "Adapter", "Controller", "Audio", "NIC", "Connection"];
    let words: Vec<&str> = rest.split_whitespace().filter(|w| !noise.contains(w)).collect();
    [&[maker], words.as_slice()].concat().join(" ")
}

/// The modules that say they drive a device of this name.
fn names_of(known: &str, alias: &str) -> Vec<String> {
    if alias.is_empty() {
        return vec![];
    }
    let bus = alias.split(':').next().unwrap_or_default();
    let mut v: Vec<String> = known
        .lines()
        .filter_map(|l| l.strip_prefix("alias ")?.split_once(' '))
        .filter(|(p, _)| p.starts_with(bus) && fits(p.as_bytes(), alias.as_bytes()))
        .map(|(_, m)| m.trim().replace('-', "_"))
        .collect();
    v.dedup();
    v
}

/// `*` stands for anything (the lists use nothing else but a few [sets], which are not needed here).
fn fits(p: &[u8], s: &[u8]) -> bool {
    match p.first() {
        None => s.is_empty(),
        Some(b'*') => (0..=s.len()).any(|i| fits(&p[1..], &s[i..])),
        Some(c) => s.first() == Some(c) && fits(&p[1..], &s[1..]),
    }
}

/// The modules somebody (or a package) told Linux not to load.
fn blocked(root: &Path) -> Vec<String> {
    let mut v = vec![];
    for f in ["etc/modprobe.d", "usr/lib/modprobe.d"].iter().flat_map(|d| list(&root.join(d))) {
        for l in fs::read_to_string(f).unwrap_or_default().lines() {
            let w: Vec<&str> = l.split_whitespace().collect();
            if let ["blacklist", m] | ["install", m, "/bin/false" | "/usr/bin/false" | "/bin/true" | "/usr/bin/true", ..] = w[..] {
                v.push(m.replace('-', "_"));
            }
        }
    }
    v
}

/// The installed version of a package, from pacman's list: "26.3.3".
fn package(root: &Path, name: &str) -> Option<String> {
    let dir = list(&root.join("var/lib/pacman/local")).into_iter().find_map(|p| {
        let n = p.file_name()?.to_string_lossy().into_owned();
        // (name-version-release)
        let (rest, _) = n.rsplit_once('-')?;
        let (own, version) = rest.rsplit_once('-')?;
        (own == name).then(|| version.to_string())
    })?;
    Some(dir.rsplit(':').next().unwrap_or(&dir).to_string())
}

fn nvidia(root: &Path) -> Option<Nvidia> {
    let running = read(&root.join("sys/module/nvidia/version"))?;
    let has = [("nvidia-utils", Line::Newest), ("nvidia-580xx-utils", Line::Older), ("nvidia-470xx-utils", Line::Last)].into_iter().find_map(|(p, l)| Some((package(root, p)?, l)));
    let (installed, line) = has?;
    Some(Nvidia { restart: installed != running, version: running, line })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use std::os::unix::fs::symlink;

    struct Pc(Scratch);

    impl Pc {
        fn new() -> Pc {
            let p = Pc(Scratch::new("drivers"));
            p.put("proc/sys/kernel/osrelease", "9.9.1-2-x\n");
            p.put("usr/lib/modules/9.9.1-2-x/modules.alias", "# x\nalias pci:v000010ECd00008922sv*sd*bc*sc*i* rtw89_8922ae\nalias pci:v00008086d0000BBBBsv*sd*bc*sc*i* e1000e\nalias pci:v000010DEd*sv*sd*bc03sc*i* nouveau\n");
            p.put("usr/share/hwdata/pci.ids", "10ec  Realtek Semiconductor Co., Ltd.\n\t8922  RTL8922AE 802.11be PCIe Wireless Network Adapter\n8086  Intel Corporation\n\tbbbb  Ethernet Connection (7) I219-V\n");
            p.put("usr/share/hwdata/usb.ids", "0bda  Realtek Semiconductor Corp.\n\tb812  RTL88x2bu [AC1200 Techkey] 802.11ac WLAN Adapter\n\t0001  Card reader\n");
            p
        }

        fn at(&self, p: &str) -> PathBuf {
            self.0.join(p)
        }

        fn put(&self, p: &str, t: &str) {
            let f = self.at(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, t).unwrap();
        }

        /// class, maker, model, driver, what the driver made
        fn pci(&self, slot: &str, class: &str, v: &str, d: &str, driver: &str, made: &str) {
            let p = format!("sys/bus/pci/devices/{slot}");
            for (f, t) in [("class", class.to_string()), ("vendor", format!("0x{v}")), ("device", format!("0x{d}")), ("modalias", format!("pci:v0000{}d0000{}sv0sd0bc{}sc00i00", v.to_uppercase(), d.to_uppercase(), &class[2..4]))] {
                self.put(&format!("{p}/{f}"), &t);
            }
            if !driver.is_empty() {
                symlink(format!("/x/{driver}"), self.at(&format!("{p}/driver"))).unwrap();
            }
            if !made.is_empty() {
                fs::create_dir_all(self.at(&format!("{p}/{made}"))).unwrap();
            }
        }

        fn usb(&self, name: &str, id: (&str, &str), class: [&str; 3], driver: &str, made: &str) {
            let dev = format!("sys/devices/{name}");
            let part = format!("{dev}/{name}:1.0");
            self.put(&format!("{dev}/idVendor"), id.0);
            self.put(&format!("{dev}/idProduct"), id.1);
            for (f, t) in ["bInterfaceClass", "bInterfaceSubClass", "bInterfaceProtocol"].iter().zip(class) {
                self.put(&format!("{part}/{f}"), t);
            }
            if !driver.is_empty() {
                symlink(format!("/x/{driver}"), self.at(&format!("{part}/driver"))).unwrap();
            }
            if !made.is_empty() {
                fs::create_dir_all(self.at(&format!("{part}/{made}"))).unwrap();
            }
            fs::create_dir_all(self.at("sys/bus/usb/devices")).unwrap();
            symlink(self.at(&part), self.at(&format!("sys/bus/usb/devices/{name}:1.0"))).unwrap();
        }

        fn states(&self) -> Vec<(Kind, State)> {
            Report::of(&self.at("")).devices.iter().map(|d| (d.kind, d.state)).collect()
        }
    }

    #[test]
    fn a_usual_pc_has_nothing_to_report() {
        let p = Pc::new();
        // bridges, the memory's controller, a helper chip: no driver, and nobody misses one
        for (i, c) in ["0x060000", "0x060400", "0x080600", "0x0c0500", "0x048000", "0x130000"].iter().enumerate() {
            p.pci(&format!("0{i}"), c, "1022", "1480", "", "");
        }
        p.pci("20", "0x030000", "1002", "7550", "amdgpu", "drm/card1");
        p.pci("21", "0x028000", "10ec", "8922", "rtw89_8922ae", "net/wlan0");
        p.pci("22", "0x040300", "1022", "15e3", "snd_hda_intel", "sound/card0");
        // an output without a screen, an Intel chip whose card is one folder further
        p.pci("23", "0x040300", "1002", "ab40", "snd_hda_intel", "");
        p.pci("24", "0x040100", "8086", "7ad0", "sof-audio-pci", "skl_hda/sound/card1");
        p.usb("1-1", ("0bda", "0001"), ["ff", "00", "00"], "", "");
        p.usb("1-2", ("0bda", "0002"), ["07", "01", "02"], "", "");
        p.usb("1-3", ("0bda", "0003"), ["e0", "01", "01"], "btusb", "bluetooth/hci0");
        let r = Report::of(&p.at(""));
        assert_eq!(r.missing().count(), 0, "{r:?}");
        assert_eq!(r.devices.len(), 5);
        assert_eq!(r.devices[1].name, "Realtek RTL8922AE 802.11be");
        assert_eq!((r.restart, &r.versions[..]), (false, &[("Linux", "9.9.1".to_string())][..]));
    }

    #[test]
    fn what_is_missing_is_found() {
        let p = Pc::new();
        p.pci("01", "0x028000", "10ec", "1234", "", "");
        p.pci("02", "0x020000", "8086", "bbbb", "e1000e", "");
        p.usb("1-1", ("0bda", "b812"), ["ff", "00", "00"], "", "");
        p.usb("1-2", ("0bda", "5555"), ["0e", "01", "00"], "", "");
        use {Kind::*, State::*};
        assert_eq!(p.states(), [(Wifi, NoDriver), (Wifi, NoDriver), (Cable, NotStarted), (Camera, NoDriver)]);
        let p = Pc::new();
        // the driver is there and did not take it; then somebody switches it off
        p.pci("01", "0x028000", "10ec", "8922", "", "");
        p.pci("02", "0x030000", "10de", "2684", "vfio-pci", "");
        assert_eq!(p.states(), [(Graphics, KeptBack), (Wifi, NotStarted)]);
        p.put("etc/modprobe.d/x.conf", "# blacklist foo\nblacklist rtw89-8922ae\n");
        assert_eq!(p.states(), [(Graphics, KeptBack), (Wifi, SwitchedOff)]);
        // no sound at all is worth a word
        let p = Pc::new();
        p.pci("01", "0x040300", "1022", "15e3", "snd_hda_intel", "");
        assert_eq!(p.states(), [(Sound, NotStarted)]);
    }

    #[test]
    fn after_an_update_of_linux_it_says_restart() {
        let p = Pc::new();
        fs::rename(p.at("usr/lib/modules/9.9.1-2-x"), p.at("usr/lib/modules/9.9.2-1-x")).unwrap();
        assert!(Report::of(&p.at("")).restart);
    }

    #[test]
    fn nvidia_lines() {
        let line = |package: &str, runs: &str| {
            let p = Pc::new();
            p.put("sys/module/nvidia/version", runs);
            p.put(&format!("var/lib/pacman/local/{package}/desc"), "");
            Report::of(&p.at("")).nvidia
        };
        let is = |v: &str, line, restart| Some(Nvidia { version: v.into(), line, restart });
        assert_eq!(line("nvidia-utils-590.48.01-2", "590.48.01"), is("590.48.01", Line::Newest, false));
        assert_eq!(line("nvidia-580xx-utils-580.119.02-1", "580.119.02"), is("580.119.02", Line::Older, false));
        assert_eq!(line("nvidia-470xx-utils-470.256.02-3", "470.256.02"), is("470.256.02", Line::Last, false));
        assert_eq!(line("nvidia-utils-595.1-1", "590.48.01"), is("590.48.01", Line::Newest, true));
        // the free driver blocked, NVIDIA's own not there: that is no wish, it is a card without one
        let p = Pc::new();
        p.pci("01", "0x030000", "10de", "2684", "", "");
        p.put("usr/lib/modprobe.d/n.conf", "blacklist nouveau\n");
        assert_eq!(p.states(), [(Kind::Graphics, State::NoDriver)]);
    }

    #[test]
    fn names_as_people_say_them() {
        for (full, says) in [
            ("Realtek Semiconductor Co., Ltd. RTL8125 2.5GbE Controller", "Realtek RTL8125 2.5GbE"),
            ("Advanced Micro Devices, Inc. [AMD] Ryzen HD Audio Controller", "AMD Ryzen HD"),
            ("Advanced Micro Devices, Inc. [AMD/ATI] Navi 48 HDMI/DP Audio Controller", "AMD Navi 48 HDMI/DP"),
            ("Intel Corporation Wi-Fi 7(802.11be) AX1775*/AX1790*", "Intel Wi-Fi 7(802.11be) AX1775*/AX1790*"),
            ("Broadcom Inc. and subsidiaries BCM4360 802.11ac Dual Band Wireless Network Adapter", "Broadcom BCM4360 802.11ac Dual Band"),
            ("MEDIATEK Corp. MT7921 802.11ax PCI Express Wireless Network Adapter", "MEDIATEK MT7921 802.11ax"),
        ] {
            assert_eq!(short(full), says);
        }
    }

    #[test]
    #[ignore = "reads this PC"]
    fn this_pc() {
        println!("{:#?}", Report::read());
    }
}
