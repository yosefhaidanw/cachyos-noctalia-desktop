//! Temperatures and fan speeds, read only (docs/15, phase F1).
//!
//! The kernel's drivers do the measuring; this reads what they publish in `/sys/class/hwmon`, the
//! same files `sensors`, CoolerControl and the KDE monitor read. Reading is not free of risk, so:
//!
//! * nothing is ever opened for writing, no driver is loaded, no program runs as root;
//! * a graphics card that sleeps is not read (a read wakes it on older kernels), and one that could
//!   sleep is read rarely: each read starts its idle time again and would keep it awake;
//! * spinning disks are not read: with some, a read keeps the disk from ever resting;
//! * every device has one thread for as long as the program runs, however often the page is opened:
//!   one that hangs holds up neither the window nor the others, and is not asked again until it
//!   has answered;
//! * a device that answers slowly is asked less often (at most 5 % of the time is spent reading);
//! * drivers known to misbehave when read are left alone ([`avoid`]);
//! * after sleep the devices get a few seconds before the first question;
//! * a failed read is "no value", never 0, and impossible values (0 °C, 127, 255, a limit of
//!   65261 °C) are not shown.
//!
//! Where the rules come from: the kernel's hwmon documentation and drivers, CoolerControl, bottom
//! and Mission Center (facts and ideas, no code); docs/15 lists them.
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

/// How often the processor and a graphics card that drives a screen are read.
pub const EVERY: Duration = Duration::from_secs(2);
/// Memory, network, a board's own chip.
const CALM: Duration = Duration::from_secs(5);
/// Drives: they change slowly, and each reading is a request that can end a drive's rest.
const DRIVE: Duration = Duration::from_secs(20);
/// NVIDIA: a program has to be started for each reading.
const NVIDIA: Duration = Duration::from_secs(5);
/// Boards and laptops: the answer comes from the firmware (ACPI, WMI, SMM), which takes its time.
const FIRMWARE: Duration = Duration::from_secs(10);
/// A state (warm, hot) counts once it has lasted this long: a short boost is no news.
const LASTS: Duration = Duration::from_secs(10);
/// A device that has not answered for this long is shown as not answering.
pub const STUCK: Duration = Duration::from_secs(6);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Cpu,
    Gpu,
    Memory,
    Drive,
    Board,
    Network,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Temp,
    /// revolutions per minute
    Fan,
    /// a fan's speed in per cent (NVIDIA's driver gives no revolutions)
    FanPercent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Heat {
    Normal,
    Warm,
    Hot,
}

/// What a reading is called: a key the window translates ("cpu", "core") and what goes in it
/// (a number, or the driver's own label).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub key: &'static str,
    pub arg: String,
}

fn name(key: &'static str, arg: impl ToString) -> Name {
    Name { key, arg: arg.to_string() }
}

/// One input of a device.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub kind: Kind,
    /// the attribute read ("temp1_input")
    pub file: String,
    pub name: Name,
    /// the one that stands for the device (the processor's own temperature, not core 7's)
    pub main: bool,
    /// °C from which it is warm / hot; None = no colour
    pub warm: Option<f64>,
    pub hot: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub dir: PathBuf,
    pub driver: String,
    pub group: Group,
    /// "Samsung SSD 990 PRO 1TB"; empty when the device has no name of its own
    pub title: String,
    pub inputs: Vec<Input>,
    /// listed, never read
    pub avoided: Option<Why>,
    /// it slept when it was found: its limits were not read (a read would wake it)
    pub partial: bool,
    /// a board's fan chip (nct67xx, it87): it lists every connector, used or not
    pub connectors: bool,
    /// NVIDIA's own driver: `dir` is the PCI device, its tool is asked (see [`NVIDIA_ASK`])
    pub smi: bool,
    /// the processor's maker gives no limit; its chips run at 95 °C by design (AMD)
    pub by_design: bool,
    pub every: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// not read yet
    Waiting,
    Ok,
    /// powered down; reading would wake it
    Asleep,
    /// asked, no answer yet
    Stuck,
    /// left alone on purpose
    Avoided(Why),
}

/// Why a device is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// its driver is known to disturb the fans
    Driver,
    /// a spinning disk would not come to rest
    Disk,
    /// a graphics card without a screen: reading would keep it awake
    Battery,
}

/// A device with its latest values (in the order of its inputs; None = no sensible value).
#[derive(Debug, Clone, PartialEq)]
pub struct Now {
    pub device: Arc<Device>,
    pub state: State,
    pub values: Vec<Option<f64>>,
    /// the highest temperature since the page was opened, per input
    pub peak: Vec<Option<f64>>,
    /// per input: how warm it has been for a while now
    pub heat: Vec<Heat>,
    /// a processor whose values have not moved at all for [`FROZEN`]: its sensor may have stopped
    pub frozen: bool,
    /// a graphics card's load and memory, asked for in the same visit as its temperatures
    pub load: Load,
}

/// What a graphics card's driver says about its work (amdgpu's files, NVIDIA's tool; Intel's
/// drivers publish it for root only). Read together with the temperatures, so that a card that may
/// fall asleep is not disturbed a second time.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Load {
    pub percent: Option<f64>,
    /// bytes
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
}

impl Load {
    /// Only what can be true: a memory of nothing, or more in use than there is, is no answer.
    fn checked(percent: Option<f64>, used: Option<u64>, total: Option<u64>) -> Load {
        let total = total.filter(|t| *t > 0);
        Load { percent: percent.filter(|p| (0.0..=100.0).contains(p)), vram_used: used.filter(|u| total.is_some_and(|t| *u <= t)), vram_total: total }
    }
}

/// Whether a device must not be read at all.
///
/// `asus_wmi_sensors` (ASUS X370/X399/B450/X470 boards): the kernel's documentation says that
/// polling can stop the fans, hold them at full speed or freeze the readings. `drivetemp` on a
/// spinning disk: some restart their rest timer with every reading.
fn avoid(dir: &Path, driver: &str) -> Option<Why> {
    let link = |p: &str| fs::read_link(dir.join(p)).ok().and_then(|l| l.file_name().map(|n| n.to_string_lossy().replace('-', "_")));
    let wmi = |n: &str| n.starts_with("asus_wmi_sensors") || n == "asus_sensors_wmi";
    if wmi(driver) || link("device/driver").is_some_and(|n| wmi(&n)) || link("device/driver/module").is_some_and(|n| wmi(&n)) {
        return Some(Why::Driver);
    }
    if driver == "drivetemp" {
        let ssd = fs::read_dir(dir.join("device/block")).is_ok_and(|r| r.flatten().any(|b| read(&b.path().join("queue/rotational")).as_deref() == Some("0")));
        return (!ssd).then_some(Why::Disk);
    }
    None
}

fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn milli(p: &Path) -> Option<f64> {
    read(p)?.parse::<f64>().ok().map(|v| v / 1000.0)
}

fn group_of(driver: &str) -> Group {
    match driver {
        "k10temp" | "zenpower" | "coretemp" | "fam15h_power" | "cpu_thermal" | "via_cputemp" => Group::Cpu,
        "amdgpu" | "radeon" | "nouveau" | "i915" | "xe" | "nvidia" => Group::Gpu,
        "spd5118" | "jc42" | "ddr5_temp" => Group::Memory,
        "nvme" | "drivetemp" => Group::Drive,
        d if d.starts_with("iwlwifi") || d.starts_with("mt7") || d.starts_with("ath1") || d.starts_with("rtw") => Group::Network,
        d if d.starts_with("r8169") || d.starts_with("igc") || d.starts_with("enp") || d.starts_with("eth") => Group::Network,
        d if d.starts_with("nct") || d.starts_with("it8") || d.starts_with("w836") || d.starts_with("f7") => Group::Board,
        "acpitz" | "pch_cannonlake" | "gigabyte_wmi" | "asusec" | "asus" | "asus_wmi_sensors" | "asus_wmi_ec_sensors" | "thinkpad" | "dell_smm"
        | "dell_ddv" | "hp" | "hp_wmi_sensors" | "applesmc" | "msi_wmi_platform" | "legion_hwmon" | "acer" | "surface_fan" | "framework_laptop"
        | "cros_ec" | "prom21_xhci" => Group::Board,
        d if d.starts_with("pch_") => Group::Board,
        _ => Group::Other,
    }
}

/// The number at the end of a label or attribute name ("Tccd1", "Core 7", "temp3" → 1, 7, 3).
fn number(s: &str) -> String {
    let t = s.trim_end();
    let digits = t.chars().rev().take_while(char::is_ascii_digit).count();
    t[t.len() - digits..].to_string()
}

/// (name, is the main one) of an input.
fn name_of(driver: &str, group: Group, kind: Kind, n: u32, label: &str) -> (Name, bool) {
    let l = label.to_ascii_lowercase();
    if kind != Kind::Temp {
        return match group {
            Group::Gpu => (name("gpu_fan", if n > 1 { n.to_string() } else { String::new() }), n == 1),
            _ if l.contains("pump") => (name("pump", ""), true),
            _ if l.contains("cpu") => (name("cpu_fan", number(label)), true),
            _ if l.contains("gpu") => (name("gpu_fan", number(label)), true),
            _ if label.is_empty() || l.starts_with("fan") => (name("fan", n), true),
            _ => (name("raw", label), true),
        };
    }
    match group {
        Group::Cpu if matches!(l.as_str(), "tctl" | "tdie") || l.starts_with("package id") => (name("cpu", ""), true),
        Group::Cpu if l.starts_with("tccd") => (name("ccd", number(label)), false),
        _ if group != Group::Cpu && group != Group::Gpu && l == "gpu" => (name("gpu", ""), false),
        Group::Cpu if l.starts_with("core ") => (name("core", number(label)), false),
        Group::Cpu if label.is_empty() => (name("cpu", ""), n == 1),
        Group::Gpu if l == "edge" || l == "gpu core" || l == "pkg" || (label.is_empty() && n == 1) => (name("gpu", ""), true),
        Group::Gpu if l == "junction" => (name("gpu_hot", ""), false),
        Group::Gpu if l == "mctrl" => (name("gpu_mctrl", ""), false),
        Group::Gpu if l == "pcie" => (name("gpu_pcie", ""), false),
        Group::Gpu if l == "mem" || l == "vram" => (name("gpu_mem", ""), false),
        Group::Memory => (name("ram", ""), true),
        Group::Drive if n == 1 => (name("drive", ""), true),
        Group::Drive => (name("drive_part", number(label)), false),
        Group::Network => (name("chip", ""), n == 1),
        Group::Board if driver == "acpitz" => (name("system", ""), false),
        Group::Board if l == "vrm" => (name("vrm", ""), false),
        Group::Board if matches!(l.as_str(), "motherboard" | "systin") => (name("board", ""), false),
        Group::Board if l.starts_with("peci agent") || l.contains("tsi") => (name("cpu_board", ""), false),
        Group::Board if driver == "prom21_xhci" || l == "chipset" => (name("chipset", ""), true),
        Group::Board if driver.starts_with("pch_") => (name("chipset", ""), true),
        Group::Board if l == "cpu" || l.starts_with("cpu temp") => (name("cpu_board", ""), false),
        _ if label.is_empty() => (name("sensor", n), false),
        _ => (name("raw", label), false),
    }
}

/// °C at which a part is (warm, hot), from the limit its driver gives when that is believable,
/// else from what its makers allow. None = no colour: a board's sensors have no known limits.
fn limits(driver: &str, group: Group, key: &str, max: Option<f64>, crit: Option<f64>) -> (Option<f64>, Option<f64>) {
    let sane = |v: Option<f64>| v.filter(|t| (45.0..=125.0).contains(t));
    let (max, crit) = (sane(max), sane(crit));
    let from = |c: f64, warm: f64, hot: f64| (Some(c - warm), Some(c - hot));
    match (group, key) {
        // Intel gives the chip's own limit; AMD none: 95 °C is by design there
        (Group::Cpu, "cpu" | "core" | "ccd") => match crit {
            Some(c) => from(c, 15.0, 5.0),
            None => (Some(85.0), Some(95.0)),
        },
        (Group::Gpu, "gpu_hot") => from(crit.unwrap_or(110.0), 15.0, 5.0),
        (Group::Gpu, "gpu_mem") => from(crit.unwrap_or(108.0), 13.0, 5.0),
        // amdgpu's limit for the edge is the hot spot's
        (Group::Gpu, "gpu") => match crit.filter(|_| !matches!(driver, "amdgpu" | "radeon")) {
            Some(c) => from(c, 15.0, 5.0),
            None => (Some(80.0), Some(95.0)),
        },
        // only the first one: the others' limits are 65261 °C
        (Group::Drive, "drive") => match max.or(crit) {
            Some(m) => from(m, 10.0, 0.0),
            None if driver == "drivetemp" => (Some(60.0), Some(70.0)),
            None => (Some(70.0), Some(82.0)),
        },
        (Group::Memory, _) => (Some(60.0), Some(80.0)),
        _ => (None, None),
    }
}

/// Whether a value can be true: parts report 0, 127, 255 or -128 for "no sensor".
fn believable(kind: Kind, group: Group, v: f64) -> bool {
    match kind {
        // 65535 is an error; 0 is a fan that stands still
        Kind::Fan => (0.0..=30_000.0).contains(&v),
        Kind::FanPercent => (0.0..=100.0).contains(&v),
        Kind::Temp => match group {
            Group::Board | Group::Other => v > 5.0 && v < 126.0,
            _ => v > 0.0 && v < 126.0,
        },
    }
}

/// The part's own name, from what the kernel keeps in memory: no request goes to the device.
fn title_of(dir: &Path, group: Group) -> String {
    match group {
        Group::Cpu => {
            let info = fs::read_to_string(crate::live::root().join("proc/cpuinfo")).unwrap_or_default();
            info.lines().find_map(|l| l.strip_prefix("model name")?.split_once(':')).map(|(_, n)| n.trim().to_string()).unwrap_or_default()
        }
        Group::Gpu => crate::live::card_name(&dir.join("device")).unwrap_or_default(),
        _ => read(&dir.join("device/model")).unwrap_or_default(),
    }
}

/// "NVIDIA Corporation AD104 [GeForce RTX 4070]", as lspci names it, without asking the card (lspci
/// reads its configuration, which powers a sleeping card up). Empty when the list does not know it.
pub(crate) fn pci_name(dev: &Path) -> String {
    let id = |f: &str| read(&dev.join(f)).and_then(|v| v.strip_prefix("0x").map(str::to_lowercase)).unwrap_or_default();
    let (vendor, device) = (id("vendor"), id("device"));
    if vendor.is_empty() || device.is_empty() {
        return String::new();
    }
    fs::read("/usr/share/hwdata/pci.ids").ok().and_then(|b| pci_lookup(&String::from_utf8_lossy(&b), &vendor, &device)).unwrap_or_default()
}

/// The graphics cards, as the kernel lists them. Nothing here asks a card: `class`, `vendor` and
/// `device` are kept by the kernel (lspci reads each card's configuration, which wakes a sleeping one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// "Advanced Micro Devices, Inc. [AMD/ATI] Navi 48 [Radeon RX 9070 XT]", else "1002:7550"
    pub name: String,
    /// "1002"
    pub vendor: String,
    pub asleep: bool,
}

pub fn graphics_cards() -> Vec<Card> {
    graphics_cards_in(Path::new("/sys/bus/pci/devices"))
}

/// The PCI devices that are display controllers: VGA (00), 3D (02) and other (80), as lspci names
/// them. Their class is kept by the kernel.
pub(crate) fn display_devices(root: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    dirs.retain(|d| read(&d.join("class")).is_some_and(|c| ["0x0300", "0x0302", "0x0380"].iter().any(|p| c.starts_with(p))));
    dirs.sort();
    dirs
}

fn graphics_cards_in(root: &Path) -> Vec<Card> {
    display_devices(root)
        .iter()
        .map(|d| {
            let id = |f: &str| read(&d.join(f)).map(|v| v.trim_start_matches("0x").to_lowercase()).unwrap_or_default();
            let (vendor, n) = (id("vendor"), pci_name(d));
            Card { name: if n.is_empty() { format!("{vendor}:{}", id("device")) } else { n }, asleep: asleep_at(d), vendor }
        })
        .collect()
}

pub(crate) fn pci_lookup(ids: &str, vendor: &str, device: &str) -> Option<String> {
    let mut l = ids.lines().skip_while(|l| !l.starts_with(vendor));
    let v = l.next()?[4..].trim();
    let d = l.take_while(|l| l.starts_with('\t') || l.starts_with('#')).find_map(|l| l.strip_prefix('\t')?.strip_prefix(device))?;
    Some(format!("{v} {}", d.trim()))
}

/// A laptop: by its case, or by a battery of its own (not a mouse's).
pub fn laptop() -> bool {
    laptop_at(&crate::live::root())
}

pub(crate) fn laptop_at(root: &Path) -> bool {
    let case = read(&root.join("sys/class/dmi/id/chassis_type")).is_some_and(|t| matches!(t.as_str(), "8" | "9" | "10" | "11" | "14" | "30" | "31" | "32"));
    case || fs::read_dir(root.join("sys/class/power_supply")).is_ok_and(|r| {
        r.flatten().any(|e| read(&e.path().join("type")).as_deref() == Some("Battery") && read(&e.path().join("scope")).as_deref() != Some("Device"))
    })
}

fn device(dir: &Path) -> Option<Device> {
    let driver = read(&dir.join("name"))?;
    let group = group_of(&driver);
    let avoided = avoid(dir, &driver);
    let partial = asleep(dir);
    let quiet = avoided.is_some() || partial;
    let mut found: Vec<(Kind, u32)> = vec![];
    for e in fs::read_dir(dir).ok()?.flatten() {
        let f = e.file_name().to_string_lossy().to_string();
        let Some(stem) = f.strip_suffix("_input") else { continue };
        for (k, p) in [(Kind::Temp, "temp"), (Kind::Fan, "fan")] {
            if let Some(n) = stem.strip_prefix(p).and_then(|n| n.parse().ok()) {
                found.push((k, n));
            }
        }
    }
    if found.is_empty() {
        return None;
    }
    found.sort();
    let mut inputs: Vec<Input> = found
        .into_iter()
        .filter_map(|(kind, n)| {
            let p = if kind == Kind::Temp { "temp" } else { "fan" };
            let get = |a: &str| if quiet { None } else { read(&dir.join(format!("{p}{n}_{a}"))) };
            let label = get("label").unwrap_or_default();
            if group == Group::Board && kind == Kind::Temp && floating(&label) {
                return None;
            }
            let (name, main) = name_of(&driver, group, kind, n, &label);
            let deg = |a: &str| if quiet { None } else { milli(&dir.join(format!("{p}{n}_{a}"))) };
            let (warm, hot) = if kind == Kind::Temp { limits(&driver, group, name.key, deg("max"), deg("crit")) } else { (None, None) };
            Some(Input { kind, file: format!("{p}{n}_input"), name, main, warm, hot })
        })
        .collect();
    // Tdie is the real one, Tctl what steers the fan (some Ryzens add 10 to 27 °C to it)
    if inputs.iter().filter(|i| i.name.key == "cpu").count() > 1 && driver != "coretemp" {
        let t = |i: &Input| read(&dir.join(i.file.replace("_input", "_label"))).is_some_and(|l| l == "Tctl");
        inputs.retain(|i| !t(i));
    }
    // an old Intel without "Package id": the hottest core stands for it
    if group == Group::Cpu && !inputs.iter().any(|i| i.main) {
        inputs.iter_mut().filter(|i| i.kind == Kind::Temp).for_each(|i| i.main = true);
    }
    let connectors = ["nct", "it8", "w83", "f7"].iter().any(|p| driver.starts_with(p));
    let every = match group {
        Group::Cpu | Group::Gpu => EVERY,
        Group::Board if !connectors => FIRMWARE,
        Group::Drive => DRIVE,
        _ => CALM,
    };
    let by_design = matches!(driver.as_str(), "k10temp" | "zenpower");
    Some(Device { dir: dir.to_path_buf(), title: title_of(dir, group), driver, group, inputs, avoided, partial, connectors, smi: false, by_design, every })
}

/// What is known of a device before it has been asked anything.
fn unknown(dir: &Path) -> Device {
    let driver = read(&dir.join("name")).unwrap_or_default();
    let group = group_of(&driver);
    Device { dir: dir.to_path_buf(), driver, group, title: String::new(), inputs: vec![], avoided: None, partial: false, connectors: false, smi: false, by_design: false, every: CALM }
}

/// Inputs a board chip has but the board maker often left unconnected: they float anywhere.
fn floating(label: &str) -> bool {
    label.starts_with("AUXTIN") || label.starts_with("Virtual_")
}

/// Whether the device is powered down. The kernel keeps these states itself; asking for them wakes
/// nothing.
pub(crate) fn asleep_at(dev: &Path) -> bool {
    !matches!(read(&dev.join("power/runtime_status")).as_deref(), None | Some("active" | "unsupported"))
        || !matches!(read(&dev.join("power_state")).as_deref(), None | Some("D0" | "unknown"))
}

/// The device itself, or the hardware it sits on: a network chip's sensor belongs to a part (the
/// PHY) that knows no sleep, while the card two levels up may be powered down.
fn asleep(dir: &Path) -> bool {
    let dev = dir.join("device");
    if asleep_at(&dev) {
        return true;
    }
    let Ok(real) = fs::canonicalize(&dev) else { return false };
    real.ancestors().skip(1).take(6).find(|a| a.join("power_state").exists()).is_some_and(asleep_at)
}

/// Whether the kernel may power this graphics card down when it idles: it is allowed to
/// (`control` = auto) and drives no screen. A desktop's card, with its monitor, never does.
fn may_sleep(dev: &Path) -> bool {
    if read(&dev.join("power/control")).as_deref() != Some("auto") || read(&dev.join("power/runtime_status")).as_deref() == Some("unsupported") {
        return false;
    }
    // a screen switched off (DPMS) lets the card sleep too
    let on = |c: &Path| read(&c.join("enabled")).as_deref() == Some("enabled") && matches!(read(&c.join("dpms")).as_deref(), None | Some("On"));
    let screen = |card: PathBuf| fs::read_dir(card).is_ok_and(|r| r.flatten().any(|c| on(&c.path())));
    !fs::read_dir(dev.join("drm")).is_ok_and(|r| r.flatten().any(|c| c.file_name().to_string_lossy().starts_with("card") && screen(c.path())))
}

/// How long to leave a graphics card alone between two readings, so it can still fall asleep:
/// three times its idle time, at least 15 s. None = it may be read at any time.
fn rest(dev: &Path) -> Option<Duration> {
    may_sleep(dev).then(|| {
        let ms = read(&dev.join("power/autosuspend_delay_ms")).and_then(|v| v.parse::<u64>().ok()).unwrap_or(5000);
        Duration::from_millis(ms * 3).clamp(Duration::from_secs(15), Duration::from_secs(120))
    })
}

/// For other readers of a card's temperature or load (Andalus Studio's cards): whether reading
/// `/sys/class/drm/cardN/device` or a hwmon's `device` now neither wakes it nor keeps it awake.
pub fn free_to_read(dev: &Path) -> bool {
    !asleep_at(dev) && !may_sleep(dev)
}

/// Read a device once.
pub fn sample(d: &Device) -> (State, Vec<Option<f64>>) {
    let (state, values, _) = visit(d);
    (state, values)
}

/// [`sample`], and a graphics card's load.
fn visit(d: &Device) -> (State, Vec<Option<f64>>, Load) {
    let none = || vec![None; d.inputs.len()];
    if let Some(w) = d.avoided {
        return (State::Avoided(w), none(), Load::default());
    }
    if d.smi {
        return sample_nvidia(d, laptop());
    }
    let mut out = Vec::with_capacity(d.inputs.len());
    for i in &d.inputs {
        // before every input: the device may fall asleep in between
        if asleep(&d.dir) {
            return (State::Asleep, none(), Load::default());
        }
        let v = read(&d.dir.join(&i.file)).and_then(|s| s.parse::<f64>().ok());
        let v = v.map(|v| if i.kind == Kind::Temp { v / 1000.0 } else { v });
        out.push(v.filter(|v| believable(i.kind, d.group, *v)));
    }
    let mut load = Load::default();
    if d.driver == "amdgpu" {
        let get = |f: &str| if asleep(&d.dir) { None } else { read(&d.dir.join("device").join(f)).and_then(|v| v.parse::<u64>().ok()) };
        load = Load::checked(get("gpu_busy_percent").map(|p| p as f64), get("mem_info_vram_used"), get("mem_info_vram_total"));
    }
    (State::Ok, out, load)
}

/// NVIDIA's own driver publishes no hwmon: its tool is asked instead. The tool keeps the card
/// awake (KDE bug 497024), so on a laptop only while the card drives a screen.
const NVIDIA_ASK: &str = "temperature.gpu,temperature.memory,fan.speed,utilization.gpu,memory.used,memory.total";

/// The cards of NVIDIA's own driver, from what the kernel keeps about PCI devices.
fn nvidia(pci: &Path) -> Vec<Device> {
    let link = |p: PathBuf| fs::read_link(p).ok().and_then(|l| l.file_name().map(|n| n.to_string_lossy().to_string()));
    let mut v: Vec<PathBuf> = fs::read_dir(pci).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.retain(|d| link(d.join("driver")).as_deref() == Some("nvidia") && read(&d.join("class")).is_some_and(|c| c.starts_with("0x03")));
    v.sort();
    let input = |kind, file: &str, key, main, (warm, hot): (Option<f64>, Option<f64>)| Input { kind, file: file.into(), name: name(key, ""), main, warm, hot };
    v.into_iter()
        .map(|dir| Device {
            title: String::new(),
            dir,
            driver: "nvidia".into(),
            group: Group::Gpu,
            inputs: vec![
                input(Kind::Temp, "temperature.gpu", "gpu", true, (Some(80.0), Some(90.0))),
                input(Kind::Temp, "temperature.memory", "gpu_mem", false, (Some(95.0), Some(103.0))),
                input(Kind::FanPercent, "fan.speed", "gpu_fan", true, (None, None)),
            ],
            avoided: None,
            partial: false,
            connectors: false,
            smi: true,
            by_design: false,
            every: NVIDIA,
        })
        .collect()
}

/// "45, [N/A], 30" → the values, in the order asked.
fn nvidia_values(line: &str) -> Vec<Option<f64>> {
    line.trim().split(',').map(|v| v.trim().parse().ok()).collect()
}

fn sample_nvidia(d: &Device, laptop: bool) -> (State, Vec<Option<f64>>, Load) {
    let none = vec![None; d.inputs.len()];
    if asleep_at(&d.dir) {
        return (State::Asleep, none, Load::default());
    }
    if laptop && may_sleep(&d.dir) {
        return (State::Avoided(Why::Battery), none, Load::default());
    }
    let bus = d.dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    // a made-up card brings its answer along; a real one has no such file
    let out = read(&d.dir.join("nvidia-smi")).or_else(|| crate::system::output("nvidia-smi", &["-i", &bus, &format!("--query-gpu={NVIDIA_ASK}"), "--format=csv,noheader,nounits"], 5));
    let mut v = out.as_deref().and_then(|o| o.lines().next()).map(nvidia_values).unwrap_or_default();
    let more = |i: usize| v.get(d.inputs.len() + i).copied().flatten();
    let mib = |i: usize| more(i).map(|m| (m * 1048576.0) as u64);
    let load = Load::checked(more(0), mib(1), mib(2));
    v.resize(d.inputs.len(), None);
    for (v, i) in v.iter_mut().zip(&d.inputs) {
        *v = v.filter(|x| believable(i.kind, d.group, *x));
    }
    (State::Ok, v, load)
}

pub fn heat(i: &Input, v: f64) -> Heat {
    match (i.warm, i.hot) {
        (_, Some(h)) if v >= h => Heat::Hot,
        (Some(w), _) if v >= w => Heat::Warm,
        _ => Heat::Normal,
    }
}

/// The devices of `/sys/class/hwmon`, by their real place (the numbers change: hwmon3 may be
/// another device after sleep). A listing only: no device is asked anything.
fn dirs(root: &Path) -> Vec<PathBuf> {
    fs::read_dir(root).map(|r| r.flatten().filter_map(|e| fs::canonicalize(e.path()).ok()).collect()).unwrap_or_default()
}

struct Slot {
    /// tells a device from another one that later took its place
    id: u64,
    now: Now,
    /// its inputs are known
    found: bool,
    /// when the read under way began
    asked: Option<Instant>,
    /// when the last one ended
    last: Option<Instant>,
    /// per input: since when it is at least warm / hot
    since: Vec<[Option<Instant>; 2]>,
    /// since when every value has been exactly the same
    same: Option<Instant>,
}

/// A processor's sensors always move a little (at least one of its cores, by at least a degree);
/// the same values for this long, while being read all the time, mean a sensor that stopped.
const FROZEN: Duration = Duration::from_secs(600);

impl Slot {
    fn new(id: u64, d: Arc<Device>, found: bool) -> Slot {
        let n = d.inputs.len();
        let now = Now { device: d, state: State::Waiting, values: vec![None; n], peak: vec![None; n], heat: vec![Heat::Normal; n], frozen: false, load: Load::default() };
        Slot { id, now, found, asked: Some(Instant::now()), last: None, since: vec![[None; 2]; n], same: None }
    }
    fn stuck(&self) -> bool {
        self.asked.is_some_and(|t| t.elapsed() > STUCK)
    }

    /// A reading that began at `began`; `gap`: nobody looked for a while, so nothing "lasted".
    fn put(&mut self, state: State, values: Vec<Option<f64>>, began: Instant, gap: bool) {
        self.asked = None;
        self.last = Some(Instant::now());
        self.now.state = state;
        for (p, v) in self.now.peak.iter_mut().zip(&values) {
            *p = match (*p, *v) {
                (Some(a), Some(b)) => Some(f64::max(a, b)),
                (a, b) => a.or(b),
            };
        }
        for ((h, s), (i, v)) in self.now.heat.iter_mut().zip(&mut self.since).zip(self.now.device.inputs.iter().zip(&values)) {
            let at = v.map_or(Heat::Normal, |v| heat(i, v));
            for (t, l) in s.iter_mut().zip([Heat::Warm, Heat::Hot]) {
                *t = if at >= l { t.filter(|_| !gap).or(Some(began)) } else { None };
            }
            let lasted = |t: Option<Instant>| t.is_some_and(|t| began.duration_since(t) >= LASTS);
            *h = if lasted(s[1]) { Heat::Hot } else if lasted(s[0]) { Heat::Warm } else { Heat::Normal };
        }
        let same = !gap && state == State::Ok && values == self.now.values && values.iter().any(Option::is_some);
        self.same = if same { self.same.or(Some(began)) } else { None };
        self.now.frozen = self.now.device.group == Group::Cpu && self.same.is_some_and(|t| began.duration_since(t) >= FROZEN);
        self.now.values = values;
    }
}

#[derive(Default)]
pub(crate) struct Shared {
    slots: Mutex<BTreeMap<PathBuf, Slot>>,
    /// the devices were looked for once: without one there is nothing to wait for
    looked: AtomicBool,
    gate: Gate,
}

/// Holds the readers back while nobody looks (these, and the ones of [`crate::live`]).
#[derive(Default)]
pub(crate) struct Gate {
    state: Mutex<Watched>,
    wake: Condvar,
}

#[derive(Default)]
struct Watched {
    stop: bool,
    /// the pages that can be seen now; none = nothing is read
    eyes: usize,
}

impl Gate {
    /// Sleep for `d`, then for as long as nobody looks. None = time to stop; Some(true) = there was
    /// a break (nobody looked, or the computer slept).
    pub(crate) fn pause(&self, d: Duration) -> Option<bool> {
        let (mono, wall) = (Instant::now(), SystemTime::now());
        if !self.wait(d) {
            return None;
        }
        let mut gap = false;
        {
            let g = self
                .wake
                .wait_while(self.state(), |g| {
                    let idle = g.eyes == 0 && !g.stop;
                    gap |= idle;
                    idle
                })
                .unwrap_or_else(|e| e.into_inner());
            if g.stop {
                return None;
            }
        }
        // the computer slept meanwhile (the wall clock went on, ours did not): devices are still
        // coming back, and some answer nonsense or not at all
        let slept = wall.elapsed().unwrap_or_default().saturating_sub(mono.elapsed()) > Duration::from_secs(3);
        if slept && !self.wait(Duration::from_secs(5)) {
            return None;
        }
        Some(gap || slept)
    }
    fn state(&self) -> std::sync::MutexGuard<'_, Watched> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn wait(&self, d: Duration) -> bool {
        !self.wake.wait_timeout_while(self.state(), d, |g| !g.stop).unwrap_or_else(|e| e.into_inner()).0.stop
    }
    pub(crate) fn look(&self, more: bool) {
        let mut g = self.state();
        g.eyes = if more { g.eyes + 1 } else { g.eyes.saturating_sub(1) };
        self.wake.notify_all();
    }
    pub(crate) fn stop(&self) {
        self.state().stop = true;
        self.wake.notify_all();
    }
}

impl Shared {
    fn slots(&self) -> std::sync::MutexGuard<'_, BTreeMap<PathBuf, Slot>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Work on the slot of device `id`; None = that device is gone (another may have its place).
    fn mine<T>(&self, dir: &Path, id: u64, f: impl FnOnce(&mut Slot) -> T) -> Option<T> {
        self.slots().get_mut(dir).filter(|s| s.id == id).map(f)
    }

    fn pending(&self) -> bool {
        let m = self.slots();
        !self.looked.load(Ordering::SeqCst) || m.values().any(|s| s.now.state == State::Waiting && !s.stuck())
    }

    pub(crate) fn latest(&self) -> Vec<Now> {
        let m = self.slots();
        let mut v: Vec<Now> = m
            .values()
            .filter(|s| s.found || s.stuck())
            .map(|s| {
                let mut n = s.now.clone();
                if s.stuck() {
                    n.state = State::Stuck;
                    n.values.iter_mut().for_each(|v| *v = None);
                    n.heat.iter_mut().for_each(|h| *h = Heat::Normal);
                    n.load = Load::default();
                }
                n
            })
            .collect();
        v.sort_by(|a, b| (a.device.group, &a.device.driver, &a.device.dir).cmp(&(b.device.group, &b.device.driver, &b.device.dir)));
        v
    }
}

/// Finds the devices and gives each its thread. One for the whole program (tests make their own).
struct Reader(Arc<Shared>);

impl Reader {
    fn new(root: PathBuf, pci: PathBuf) -> Reader {
        let sh = Arc::new(Shared::default());
        let s = sh.clone();
        std::thread::spawn(move || {
            let mut id = 0;
            // devices come and go (a USB receiver, a driver loaded later, another place after sleep)
            while s.gate.pause(Duration::ZERO).is_some() {
                let here = dirs(&root);
                let cards = nvidia(&pci);
                let mut m = s.slots();
                m.retain(|p, _| here.contains(p) || cards.iter().any(|c| c.dir == *p));
                let all = here.into_iter().map(|d| (d, None)).chain(cards.into_iter().map(|c| (c.dir.clone(), Some(c))));
                for (d, card) in all {
                    if !m.contains_key(&d) {
                        id += 1;
                        let first = card.clone().unwrap_or_else(|| unknown(&d));
                        m.insert(d.clone(), Slot::new(id, Arc::new(first), false));
                        let s = s.clone();
                        std::thread::spawn(move || watch(&s, &d, id, card));
                    }
                }
                s.looked.store(true, Ordering::SeqCst);
                drop(m);
                if !s.gate.wait(Duration::from_secs(5)) {
                    return;
                }
            }
        });
        Reader(sh)
    }
}

impl Reader {
    fn of(root: &Path) -> Reader {
        Reader::new(root.join("sys/class/hwmon"), root.join("sys/bus/pci/devices"))
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.0.gate.stop();
    }
}

/// Somebody who looks at the values. The devices are read while at least one can see them.
pub struct Monitor {
    sh: Arc<Shared>,
    visible: std::cell::Cell<bool>,
    _own: Option<Reader>,
}

impl Monitor {
    pub fn start() -> Monitor {
        static READER: OnceLock<Reader> = OnceLock::new();
        let r = READER.get_or_init(|| match std::env::var_os("ANDALUS_HWMON") {
            // screenshots and tests: made-up devices
            Some(d) => Reader::new(d.into(), PathBuf::new()),
            None => Reader::of(&crate::live::root()),
        });
        // "highest" counts from here
        for s in r.0.slots().values_mut() {
            s.now.peak.iter_mut().for_each(|p| *p = None);
        }
        Monitor::on(r.0.clone(), None)
    }

    fn on(sh: Arc<Shared>, own: Option<Reader>) -> Monitor {
        sh.gate.look(true);
        Monitor { sh, visible: std::cell::Cell::new(true), _own: own }
    }

    #[cfg(test)]
    fn start_in(root: PathBuf) -> Monitor {
        let r = Reader::new(root, PathBuf::new());
        Monitor::on(r.0.clone(), Some(r))
    }

    /// The devices of a made-up machine.
    #[cfg(test)]
    pub(crate) fn of(root: &Path) -> Monitor {
        let r = Reader::of(root);
        Monitor::on(r.0.clone(), Some(r))
    }

    /// The values without the eyes: for a thread that must not keep the readers going.
    pub(crate) fn shared(&self) -> Arc<Shared> {
        self.sh.clone()
    }

    /// Whether somebody can see the values; while nobody can, nothing is read.
    pub fn set_visible(&self, visible: bool) {
        if self.visible.replace(visible) != visible {
            self.sh.gate.look(visible);
        }
    }

    /// Whether the devices are still being looked for, or one has not given its first answer yet (and
    /// is not given up on). A PC without any is not pending for long.
    pub fn pending(&self) -> bool {
        self.sh.pending()
    }

    /// The latest values; never waits for a device.
    pub fn latest(&self) -> Vec<Now> {
        self.sh.latest()
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.set_visible(false);
    }
}

/// One device's thread.
fn watch(sh: &Shared, dir: &Path, id: u64, card: Option<Device>) {
    // a disk just plugged in: its block device (does it spin?) comes a moment later
    if read(&dir.join("name")).as_deref() == Some("drivetemp") && !dir.join("device/block").exists() && !sh.gate.wait(Duration::from_secs(3)) {
        return;
    }
    let card = card.map(|mut c| {
        c.title = pci_name(&c.dir);
        c
    });
    let Some(mut dev) = card.or_else(|| device(dir)).map(Arc::new) else {
        // no temperature and no fan (a mouse's battery): nothing to show, and never "not answering"
        sh.mine(dir, id, |s| {
            s.asked = None;
            s.now.state = State::Ok;
        });
        return;
    };
    if sh.mine(dir, id, |s| *s = Slot::new(id, dev.clone(), true)).is_none() {
        return;
    }
    let mut gap = false;
    loop {
        // it woke up: now its limits can be read. (It may be on its way out: then try later.)
        if dev.partial && !asleep(dir) {
            if let Some(d) = device(dir) {
                dev = Arc::new(d);
                if sh.mine(dir, id, |s| *s = Slot::new(id, dev.clone(), true)).is_none() {
                    return;
                }
            }
        }
        let began = Instant::now();
        if sh.mine(dir, id, |s| s.asked = Some(began)).is_none() {
            return;
        }
        let (state, values, load) = visit(&dev);
        let took = began.elapsed();
        let put = |s: &mut Slot| {
            s.put(state, values, began, gap);
            s.now.load = load;
        };
        if sh.mine(dir, id, put).is_none() || dev.avoided.is_some() {
            return;
        }
        // a card that could sleep needs its rest; a slow device is asked less often: at most a
        // twentieth of the time goes to reading it
        let hw = if dev.smi { dir.to_path_buf() } else { dir.join("device") };
        let every = match dev.group {
            Group::Gpu if state == State::Ok => rest(&hw).unwrap_or(dev.every).max(dev.every),
            _ => dev.every,
        };
        match sh.gate.pause(every.max(took * 20).min(Duration::from_secs(120))) {
            Some(g) => gap = g,
            None => return,
        }
    }
}

/// What the whole says, for the headline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overall {
    /// (device, input): it has been that way for a while
    Hot(usize, usize),
    Warm(usize, usize),
    /// warm just now; a short boost, or the start of more
    Rising,
    Normal,
    /// the processor gives no value
    NoCpu,
    /// the processor's values have stood still for too long to be believed
    Frozen,
    /// this device was asked and does not answer (a graphics card)
    Silent(usize),
    /// values, but nothing to compare them with
    NoLimits,
}

pub fn overall(all: &[Now]) -> Overall {
    let find = |h: Heat| all.iter().enumerate().find_map(|(d, n)| n.heat.iter().position(|x| *x == h).map(|i| (d, i)));
    if let Some((d, i)) = find(Heat::Hot) {
        return Overall::Hot(d, i);
    }
    if let Some((d, i)) = find(Heat::Warm) {
        return Overall::Warm(d, i);
    }
    let judged = |n: &Now| n.device.inputs.iter().zip(&n.values).filter(|(i, v)| i.hot.is_some() && v.is_some()).count();
    if all.iter().any(|n| n.device.inputs.iter().zip(&n.values).any(|(i, v)| v.is_some_and(|v| heat(i, v) > Heat::Normal))) {
        return Overall::Rising;
    }
    let cpus: Vec<&Now> = all.iter().filter(|n| n.device.group == Group::Cpu).collect();
    if !cpus.is_empty() && !cpus.iter().any(|n| judged(n) > 0) {
        return Overall::NoCpu;
    }
    // "normal" is only said about values that are alive
    if cpus.iter().any(|n| n.frozen) {
        return Overall::Frozen;
    }
    if let Some(d) = all.iter().position(|n| n.device.group == Group::Gpu && n.state == State::Stuck) {
        return Overall::Silent(d);
    }
    if !cpus.is_empty() {
        return Overall::Normal;
    }
    if all.iter().any(|n| judged(n) > 0) { Overall::Normal } else { Overall::NoLimits }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up /sys/class/hwmon: (dir, [(file, content)]).
    fn tree(tag: &str, devs: &[(&str, &[(&str, &str)])]) -> crate::scratch::Scratch {
        let root = crate::scratch::Scratch::new(tag);
        for (d, files) in devs {
            for (f, c) in *files {
                let p = root.join(d).join(f);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(p, format!("{c}\n")).unwrap();
            }
        }
        root
    }

    #[test]
    fn reads_a_desktop() {
        let root = tree(
            "desk",
            &[
                ("hwmon0", &[("name", "k10temp"), ("temp1_input", "56750"), ("temp1_label", "Tctl"), ("temp3_input", "39750"), ("temp3_label", "Tccd1")]),
                (
                    "hwmon1",
                    &[
                        ("name", "nvme"),
                        ("device/model", "Samsung SSD 990 PRO 1TB   "),
                        ("temp1_input", "34850"),
                        ("temp1_label", "Composite"),
                        ("temp1_max", "81850"),
                        ("temp2_input", "36850"),
                        ("temp2_label", "Sensor 1"),
                        ("temp2_max", "65261850"),
                    ],
                ),
            ],
        );
        let cpu = device(&root.join("hwmon0")).unwrap();
        assert_eq!(cpu.inputs[0].name.key, "cpu");
        assert!(cpu.inputs[0].main && !cpu.inputs[1].main);
        assert_eq!(cpu.inputs[1].name, name("ccd", 1));
        assert_eq!(sample(&cpu), (State::Ok, vec![Some(56.75), Some(39.75)]));
        let ssd = device(&root.join("hwmon1")).unwrap();
        assert_eq!(ssd.title, "Samsung SSD 990 PRO 1TB");
        assert_eq!((ssd.inputs[0].warm, ssd.inputs[0].hot), (Some(71.85), Some(81.85)));
        // 65261 °C is not a limit
        assert_eq!(ssd.inputs[1].hot, None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_sleeping_card_is_not_read() {
        let root = tree(
            "sleep",
            &[("hwmon0", &[("name", "amdgpu"), ("device/power/runtime_status", "suspended"), ("temp1_input", "40000"), ("temp1_label", "edge"), ("temp1_crit", "100000")])],
        );
        let d = device(&root.join("hwmon0")).unwrap();
        assert!(d.partial, "limits and labels are left for later");
        assert_eq!(sample(&d), (State::Asleep, vec![None]));
        fs::write(root.join("hwmon0/device/power/runtime_status"), "active").unwrap();
        let d = device(&root.join("hwmon0")).unwrap();
        assert!(!d.partial);
        assert_eq!(sample(&d), (State::Ok, vec![Some(40.0)]));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_known_troublemaker_is_left_alone() {
        let root = tree("avoid", &[("hwmon0", &[("name", "asus_wmi_sensors"), ("fan1_input", "900")])]);
        let d = device(&root.join("hwmon0")).unwrap();
        assert_eq!(sample(&d).0, State::Avoided(Why::Driver));
        fs::remove_dir_all(root).unwrap();
        // by its kernel module, whatever it calls itself
        let root = tree("avoid2", &[("hwmon0", &[("name", "asus"), ("fan1_input", "900"), ("device/x", "")])]);
        std::os::unix::fs::symlink("../bus/wmi/drivers/asus_wmi_sensors", root.join("hwmon0/device/driver")).unwrap();
        assert_eq!(device(&root.join("hwmon0")).unwrap().avoided, Some(Why::Driver));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_spinning_disk_is_left_alone_an_ssd_is_read() {
        let d = |rot: &str| -> Option<Why> {
            let root = tree(&format!("disk{rot}"), &[("hwmon0", &[("name", "drivetemp"), ("temp1_input", "33000"), ("device/block/sda/queue/rotational", rot)])]);
            let d = device(&root.join("hwmon0")).unwrap();
            fs::remove_dir_all(root).unwrap();
            d.avoided
        };
        assert_eq!(d("1"), Some(Why::Disk));
        assert_eq!(d("0"), None);
    }

    #[test]
    fn a_card_that_may_sleep_gets_its_rest() {
        let base = [("device/power/control", "auto"), ("device/power/runtime_status", "active"), ("device/power_state", "D0"), ("device/power/autosuspend_delay_ms", "8000")];
        let with = |tag: &str, more: (&str, &str)| {
            let mut f = base.to_vec();
            f.push(more);
            tree(tag, &[("h", &f)])
        };
        let laptop = with("rest1", ("device/drm/card0/card0-DP-1/enabled", "disabled"));
        assert_eq!(rest(&laptop.join("h/device")), Some(Duration::from_secs(24)));
        assert!(!free_to_read(&laptop.join("h/device")));
        let desktop = with("rest2", ("device/drm/card0/card0-DP-1/enabled", "enabled"));
        assert_eq!(rest(&desktop.join("h/device")), None);
        assert!(free_to_read(&desktop.join("h/device")));
        // powered off through the PCI state alone
        fs::write(desktop.join("h/device/power_state"), "D3cold").unwrap();
        assert!(!free_to_read(&desktop.join("h/device")));
        for r in [laptop, desktop] {
            fs::remove_dir_all(r).unwrap();
        }
    }

    #[test]
    fn nothing_is_read_while_the_window_is_hidden() {
        let root = tree("hidden", &[("hwmon0", &[("name", "k10temp"), ("temp1_input", "50000"), ("temp1_label", "Tctl")])]);
        let m = Monitor::start_in(root.to_path_buf());
        std::thread::sleep(Duration::from_millis(300));
        m.set_visible(false);
        fs::write(root.join("hwmon0/temp1_input"), "60000").unwrap();
        std::thread::sleep(EVERY + Duration::from_millis(300));
        assert_eq!(m.latest()[0].values, [Some(50.0)]);
        m.set_visible(true);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(m.latest()[0].values, [Some(60.0)]);
        drop(m);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_cards_load_comes_with_its_temperature() {
        let root = tree(
            "load",
            &[("hwmon0", &[("name", "amdgpu"), ("temp1_input", "40000"), ("device/gpu_busy_percent", "7"), ("device/mem_info_vram_used", "2321158144"), ("device/mem_info_vram_total", "17095983104")])],
        );
        let d = device(&root.join("hwmon0")).unwrap();
        assert_eq!(visit(&d).2, Load { percent: Some(7.0), vram_used: Some(2321158144), vram_total: Some(17095983104) });
        fs::create_dir_all(root.join("hwmon0/device/power")).unwrap();
        fs::write(root.join("hwmon0/device/power/runtime_status"), "suspended").unwrap();
        assert_eq!(visit(&d).2, Load::default(), "asleep: not asked");
        fs::remove_dir_all(root).unwrap();
        // NVIDIA's tool, in the same answer
        let root = tree("nvload", &[("0000:01:00.0", &[("class", "0x030000"), ("nvidia-smi", "45, [N/A], 30, 12, 1024, 8192")])]);
        std::os::unix::fs::symlink("../drivers/nvidia", root.join("0000:01:00.0/driver")).unwrap();
        let (state, values, load) = sample_nvidia(&nvidia(&root)[0], false);
        assert_eq!((state, values), (State::Ok, vec![Some(45.0), None, Some(30.0)]));
        assert_eq!(load, Load { percent: Some(12.0), vram_used: Some(1 << 30), vram_total: Some(8 << 30) });
        fs::remove_dir_all(root).unwrap();
        assert_eq!(Load::checked(Some(255.0), Some(5), Some(0)), Load::default());
    }

    #[test]
    fn nvidia_answers() {
        assert_eq!(nvidia_values("45, [N/A], 30\n"), [Some(45.0), None, Some(30.0)]);
        // a laptop's card without a screen: the tool is not even started
        let root = tree("nv", &[("0000:01:00.0", &[("class", "0x030000"), ("power/control", "auto"), ("power/runtime_status", "active"), ("power_state", "D0")])]);
        std::os::unix::fs::symlink("../drivers/nvidia", root.join("0000:01:00.0/driver")).unwrap();
        let v = nvidia(&root);
        assert_eq!(v.len(), 1);
        assert_eq!(sample_nvidia(&v[0], true).0, State::Avoided(Why::Battery));
        fs::write(root.join("0000:01:00.0/power/runtime_status"), "suspended").unwrap();
        assert_eq!(sample(&v[0]).0, State::Asleep);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn tdie_wins_over_tctl_and_floating_inputs_are_left_out() {
        let root = tree(
            "names",
            &[
                ("a", &[("name", "k10temp"), ("temp1_input", "77000"), ("temp1_label", "Tctl"), ("temp2_input", "50000"), ("temp2_label", "Tdie")]),
                ("b", &[("name", "nct6799"), ("temp1_input", "33000"), ("temp1_label", "SYSTIN"), ("temp3_input", "99000"), ("temp3_label", "AUXTIN0"), ("fan2_input", "1200")]),
            ],
        );
        let a = device(&root.join("a")).unwrap();
        assert_eq!(a.inputs.iter().map(|i| i.file.as_str()).collect::<Vec<_>>(), ["temp2_input"]);
        let b = device(&root.join("b")).unwrap();
        assert_eq!(b.inputs.iter().map(|i| i.name.key).collect::<Vec<_>>(), ["board", "fan"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_device_that_hangs_holds_up_nobody() {
        // a pipe without a writer blocks its reader, like a driver that never answers
        let root = tree("hang", &[("hwmon0", &[("name", "nct6775")]), ("hwmon1", &[("name", "k10temp"), ("temp1_input", "50000"), ("temp1_label", "Tctl")])]);
        let pipe = root.join("hwmon0/temp1_input");
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        let m = Monitor::start_in(root.to_path_buf());
        std::thread::sleep(Duration::from_millis(400));
        let v = m.latest();
        assert_eq!(v.iter().find(|n| n.device.driver == "k10temp").unwrap().values, [Some(50.0)]);
        assert_eq!(v.iter().find(|n| n.device.driver == "nct6775").unwrap().state, State::Waiting);
        assert!(m.pending());
        let t = Instant::now();
        drop(m);
        assert!(t.elapsed() < Duration::from_millis(200), "closing the page does not wait for it");
        // let the reader go
        let _ = fs::OpenOptions::new().write(true).open(&pipe);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_pc_without_sensors_is_not_waited_for() {
        let root = tree("none", &[]);
        let m = Monitor::start_in(root.to_path_buf());
        let t = Instant::now();
        while m.pending() {
            assert!(t.elapsed() < Duration::from_secs(5), "still waiting for the first device");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(m.latest().is_empty());
        drop(m);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nonsense_is_not_shown() {
        for v in [0.0, 127.0, 127.5, 255.0, -128.0, -273.15] {
            assert!(!believable(Kind::Temp, Group::Board, v), "{v}");
        }
        assert!(!believable(Kind::Temp, Group::Cpu, 0.0));
        assert!(believable(Kind::Fan, Group::Gpu, 0.0), "a fan that stands still");
        assert!(!believable(Kind::Fan, Group::Board, 65535.0));
    }

    #[test]
    fn a_device_replaced_by_another_does_not_mix_with_it() {
        // the old thread rests for 10 s (firmware); meanwhile the place is taken by a device with
        // more inputs: the old one must neither write into it nor go on reading
        let root = tree("swap", &[("hwmon0", &[("name", "hp"), ("fan1_input", "900")])]);
        let sh = Arc::new(Shared::default());
        sh.gate.look(true);
        let dir = root.join("hwmon0");
        sh.slots().insert(dir.clone(), Slot::new(1, Arc::new(unknown(&dir)), false));
        assert!(sh.mine(&dir, 1, |_| ()).is_some());
        sh.slots().insert(dir.clone(), Slot::new(2, Arc::new(unknown(&dir)), false));
        watch(&sh, &dir, 1, None); // returns at once: not its place any more
        assert!(!sh.slots()[&dir].found);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn opening_the_page_again_asks_a_hung_device_no_second_time() {
        let root = tree("again", &[("hwmon0", &[("name", "hp"), ("temp1_input", "1")])]);
        let pipe = root.join("hwmon0/temp1_input");
        fs::remove_file(&pipe).unwrap();
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        let r = Reader::new(root.to_path_buf(), PathBuf::new());
        let threads = || fs::read_dir("/proc/self/task").unwrap().flatten().filter(|t| read(&t.path().join("wchan")).is_some_and(|w| w.contains("fifo"))).count();
        for _ in 0..10 {
            let m = Monitor::on(r.0.clone(), None);
            std::thread::sleep(Duration::from_millis(30));
            drop(m);
        }
        // (other tests may hang a reader of their own; ten visits must not add ten)
        assert!(threads() <= 3, "{} readers hang", threads());
        assert_eq!(r.0.slots().len(), 1);
        assert_eq!(r.0.gate.state().eyes, 0);
        let _ = fs::OpenOptions::new().write(true).open(&pipe);
        drop(r);
        fs::remove_dir_all(root).unwrap();
    }

    fn slot(inputs: &[(&'static str, Option<f64>)], group: Group) -> Slot {
        let mut d = unknown(Path::new("/nonexistent"));
        d.group = group;
        d.inputs = inputs.iter().map(|(k, hot)| Input { kind: Kind::Temp, file: String::new(), name: name(k, ""), main: true, warm: hot.map(|h| h - 10.0), hot: *hot }).collect();
        Slot::new(1, Arc::new(d), true)
    }

    #[test]
    fn hot_means_hot_for_a_while() {
        let mut s = slot(&[("cpu", Some(95.0))], Group::Cpu);
        let t = Instant::now();
        s.put(State::Ok, vec![Some(96.0)], t, false);
        assert_eq!(s.now.heat, [Heat::Normal]);
        assert_eq!(overall(&[s.now.clone()]), Overall::Rising, "not \"normal\" at 96");
        s.put(State::Ok, vec![Some(96.0)], t + LASTS, false);
        assert_eq!(overall(&[s.now.clone()]), Overall::Hot(0, 0));
        // nobody looked in between: it did not last
        let mut s = slot(&[("cpu", Some(95.0))], Group::Cpu);
        s.put(State::Ok, vec![Some(96.0)], t, false);
        s.put(State::Ok, vec![Some(96.0)], t + LASTS * 3, true);
        assert_eq!(s.now.heat, [Heat::Normal]);
    }

    #[test]
    fn normal_is_only_said_when_it_is_known() {
        let cpu = slot(&[("cpu", Some(95.0))], Group::Cpu);
        let mut board = slot(&[("sensor", None)], Group::Board);
        board.put(State::Ok, vec![Some(118.0)], Instant::now(), false);
        assert_eq!(overall(&[cpu.now.clone(), board.now.clone()]), Overall::NoCpu);
        assert_eq!(overall(&[board.now.clone()]), Overall::NoLimits);
        let mut cpu = cpu;
        cpu.put(State::Ok, vec![Some(50.0)], Instant::now(), false);
        assert_eq!(overall(&[cpu.now.clone(), board.now.clone()]), Overall::Normal);
        // a graphics card that does not answer: not "all is well"
        let mut gpu = slot(&[("gpu", Some(100.0))], Group::Gpu);
        gpu.now.state = State::Stuck;
        assert_eq!(overall(&[cpu.now.clone(), gpu.now.clone()]), Overall::Silent(1));
        gpu.now.state = State::Asleep;
        assert_eq!(overall(&[cpu.now.clone(), gpu.now]), Overall::Normal, "asleep is fine");
    }

    #[test]
    fn a_frozen_processor_sensor_is_not_normal() {
        let t = Instant::now();
        let mut cpu = slot(&[("cpu", Some(95.0)), ("ccd", Some(95.0))], Group::Cpu);
        let mut at = |s: u64, v: f64, gap: bool| {
            cpu.put(State::Ok, vec![Some(50.0), Some(v)], t + Duration::from_secs(s), gap);
            overall(&[cpu.now.clone()])
        };
        at(0, 48.0, false);
        assert_eq!(at(2, 48.0, false), Overall::Normal);
        assert_eq!(at(300, 48.0, false), Overall::Normal);
        assert_eq!(at(700, 48.0, false), Overall::Frozen);
        assert_eq!(at(702, 48.1, false), Overall::Normal, "one value moved: alive");
        at(704, 48.1, false);
        assert_eq!(at(2000, 48.1, true), Overall::Normal, "nobody looked in between: nothing is known");
        // the other parts may stand still (a board's sensor at 30 °C all day)
        let mut board = slot(&[("sensor", Some(90.0))], Group::Board);
        for s in [0, 2, 700] {
            board.put(State::Ok, vec![Some(30.0)], t + Duration::from_secs(s), false);
        }
        assert_eq!(overall(&[board.now]), Overall::Normal);
    }

    #[test]
    fn graphics_cards_are_listed_without_asking_them() {
        let root = tree("cards", &[
            ("0000:03:00.0", &[("class", "0x030000"), ("vendor", "0xffff"), ("device", "0xeeee"), ("power/runtime_status", "suspended")]),
            ("0000:04:00.0", &[("class", "0x040300"), ("vendor", "0x1002"), ("device", "0xab40")]),
            ("0000:65:00.0", &[("class", "0x038000"), ("vendor", "0xffff"), ("device", "0xdddd")]),
        ]);
        let v = graphics_cards_in(&root);
        assert_eq!(v.iter().map(|c| (c.name.as_str(), c.asleep)).collect::<Vec<_>>(), [("ffff:eeee", true), ("ffff:dddd", false)]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn pci_names() {
        let ids = "# list\n10de  NVIDIA Corporation\n\t2786  AD104 [GeForce RTX 4070]\n\t\t10de 1  sub\n1002  AMD\n\t2786  Other\n";
        assert_eq!(pci_lookup(ids, "10de", "2786").unwrap(), "NVIDIA Corporation AD104 [GeForce RTX 4070]");
        assert_eq!(pci_lookup(ids, "10de", "9999"), None);
    }

    #[test]
    fn a_network_chip_on_a_sleeping_card_is_not_read() {
        let root = tree("nic", &[("card", &[("power_state", "D3hot"), ("mdio/phy/power/runtime_status", "unsupported"), ("mdio/phy/hwmon/hwmon0/name", "r8169_0_a00:00"), ("mdio/phy/hwmon/hwmon0/temp1_input", "40000")])]);
        let h = root.join("card/mdio/phy/hwmon/hwmon0");
        std::os::unix::fs::symlink("../..", h.join("device")).unwrap();
        assert!(asleep(&h));
        fs::write(root.join("card/power_state"), "D0").unwrap();
        assert!(!asleep(&h));
        fs::remove_dir_all(root).unwrap();
    }
}
