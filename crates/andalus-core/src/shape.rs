//! What kind of PC this is, for the drawing on the home page, and how [`detect`] finds out.
//!
//! Read only, as the user, from what the kernel keeps in memory: no device is asked anything, no
//! program is started. The kind a PC reports about itself (`chassis_type`) is often wrong: a Steam
//! Deck says "Portable", most handhelds "Tablet", many mini PCs "Desktop". So it is one sign among
//! others, and the answer says how sure it is:
//!
//! * [`Sure::High`]: draw it;
//! * [`Sure::Medium`]: draw it, with a quiet "not the shape of your PC?";
//! * [`Sure::Low`]: a guess, or the neutral drawing: ask once.
//!
//! The person's own choice always wins; the window keeps it. Detect once at the start, not again
//! and again: the drawing must not change because something was unplugged.
//!
//! Where the order comes from: systemd's hostnamed and hw-probe (facts, no code). Only a desktop
//! was at hand; the rules for the other machines are from sources, not from trying them.
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    Tower,
    Laptop,
    Mini,
    Handheld,
    AllInOne,
    /// unknown: the parts without a case
    Neutral,
}

impl Shape {
    pub const ALL: [Shape; 6] = [Shape::Tower, Shape::Laptop, Shape::Mini, Shape::Handheld, Shape::AllInOne, Shape::Neutral];

    pub fn id(self) -> &'static str {
        match self {
            Shape::Tower => "tower",
            Shape::Laptop => "laptop",
            Shape::Mini => "mini",
            Shape::Handheld => "handheld",
            Shape::AllInOne => "aio",
            Shape::Neutral => "neutral",
        }
    }

    pub fn from_id(id: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|s| s.id() == id)
    }
}

/// A part of the PC that has its own page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Cpu,
    Gpu,
    Ram,
    Disk,
    Fans,
    Battery,
}

impl Part {
    pub const ALL: [Part; 6] = [Part::Cpu, Part::Gpu, Part::Ram, Part::Disk, Part::Fans, Part::Battery];

    pub fn id(self) -> &'static str {
        match self {
            Part::Cpu => "cpu",
            Part::Gpu => "gpu",
            Part::Ram => "ram",
            Part::Disk => "disk",
            Part::Fans => "fans",
            Part::Battery => "battery",
        }
    }

    pub fn from_id(id: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|s| s.id() == id)
    }
}

/// How far to trust the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Sure {
    Low,
    Medium,
    High,
}

/// What decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// `CHASSIS` in /etc/machine-info (`hostnamectl set-chassis`): somebody said so
    Said,
    /// a virtual machine or a container
    Virtual,
    /// a handheld known by name ("Steam Deck")
    Known(String),
    /// the kind the firmware reports (SMBIOS chassis type)
    Case(u8),
    /// its own battery, screen or lid
    Parts,
    /// a mobile processor without a separate graphics card in what calls itself a desktop
    MobileChip,
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub shape: Shape,
    pub sure: Sure,
    pub why: Why,
    /// a graphics card of its own, beside or instead of the processor's
    pub gpu: bool,
    /// Rings to draw on the graphics card. Only for the drawing, never to be said in words: Linux
    /// tells one speed per card, not how many fans it has.
    pub gpu_fans: u8,
    /// Rings to draw in the case (a laptop: all its fans). Only for the drawing, never to be said in
    /// words: boards report connectors, or nothing at all.
    pub case_fans: u8,
    /// a battery of its own (not a mouse's)
    pub battery: bool,
}

/// What [`decide`] judges by.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Signs {
    /// SMBIOS chassis type; None = missing
    case: Option<u8>,
    /// `CHASSIS=` of /etc/machine-info
    said: Option<String>,
    virt: bool,
    /// the handheld's name
    known: Option<String>,
    battery: bool,
    /// a connected built-in screen
    panel: bool,
    lid: bool,
    /// a keyboard on the old keyboard controller
    keyboard: bool,
    mobile: bool,
    gpu: bool,
}

fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// What is in a directory (empty when it is missing).
fn list(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// The kind of PC under `root` ("/"; tests and pictures use a made-up one).
pub fn detect(root: &Path) -> Found {
    let s = signs(root);
    let (shape, sure, why) = decide(&s);
    let fans = list(&root.join("sys/class/hwmon")).iter().filter(|d| !graphics(d)).map(|d| fan_inputs(d)).max().unwrap_or(0);
    let cards: Vec<PathBuf> = crate::sensors::display_devices(&root.join("sys/bus/pci/devices"));
    let on_card = cards.iter().flat_map(|c| list(&c.join("hwmon"))).map(|d| fan_inputs(&d)).max().unwrap_or(0);
    let (gpu_fans, case_fans) = rings(shape, s.gpu, on_card, fans);
    Found { shape, sure, why, gpu: s.gpu, gpu_fans, case_fans, battery: s.battery }
}

fn graphics(hwmon: &Path) -> bool {
    read(&hwmon.join("name")).is_some_and(|n| matches!(n.as_str(), "amdgpu" | "radeon" | "nouveau" | "i915" | "xe" | "nvidia"))
}

/// How many fan readings a driver lists. A listing: the device is not asked.
fn fan_inputs(hwmon: &Path) -> usize {
    list(hwmon).iter().filter(|f| Some(file_name(f)).is_some_and(|n| n.starts_with("fan") && n.ends_with("_input"))).count()
}

/// (rings on the card, rings in the case). Most drivers list one reading per card whatever it has
/// (only Intel's xe counts), and two fans are the commonest card; a tower gets the three front fans
/// of the drawing. A laptop with one reading may still have two fans, so a separate chip means two.
fn rings(shape: Shape, gpu: bool, on_card: usize, in_case: usize) -> (u8, u8) {
    let card = match (gpu, on_card) {
        (false, _) => 0,
        (true, 0 | 1) => 2,
        (true, n) => n.min(3) as u8,
    };
    match shape {
        Shape::Tower => (card, 3),
        Shape::Laptop => (0, if gpu || in_case > 1 { 2 } else { 1 }),
        Shape::Mini | Shape::Handheld | Shape::AllInOne => (0, 1),
        Shape::Neutral => (card, 1),
    }
}

fn decide(s: &Signs) -> (Shape, Sure, Why) {
    // somebody's own word first. "desktop" still leaves tower, mini and all-in-one to tell apart
    let mut case = s.case;
    let said = s.said.as_deref().unwrap_or_default();
    match said {
        "laptop" | "convertible" => return (Shape::Laptop, Sure::High, Why::Said),
        "vm" | "container" => return (Shape::Neutral, Sure::High, Why::Said),
        "tablet" | "handset" => case = Some(30),
        "server" => case = Some(17),
        "desktop" => case = case.filter(|c| matches!(c, 3..=7 | 13 | 15 | 16 | 24 | 35 | 36)).or(Some(3)),
        _ => {}
    }
    let desktop = matches!(said, "desktop" | "server");
    if s.virt {
        return (Shape::Neutral, Sure::High, Why::Virtual);
    }
    // before the reported kind: a Steam Deck says "Portable"
    if let Some(n) = &s.known {
        return (Shape::Handheld, Sure::High, Why::Known(n.clone()));
    }
    let portable = usize::from(s.battery) + usize::from(s.panel) + usize::from(s.lid);
    let c = case.unwrap_or(0);
    match c {
        // without any of the three: perhaps a mini PC built from a laptop's board
        8 | 9 | 10 | 14 | 31 | 32 => return (Shape::Laptop, if portable > 0 { Sure::High } else { Sure::Low }, Why::Case(c)),
        13 => return (Shape::AllInOne, Sure::High, Why::Case(c)),
        // a battery does not overrule this
        35 | 36 => return (Shape::Mini, Sure::High, Why::Case(c)),
        // a tablet with a keyboard, or a handheld that is not in the table. The keyboard alone is
        // weak: the extra buttons of several handhelds report as one
        11 | 30 if s.lid => return (Shape::Laptop, Sure::Medium, Why::Parts),
        11 | 30 if s.keyboard => return (Shape::Laptop, Sure::Low, Why::Parts),
        11 | 30 => return (Shape::Neutral, Sure::Low, Why::Case(c)),
        _ => {}
    }
    // what is left says little about itself: "Desktop", "Other", nothing
    if portable >= 2 && !desktop {
        return (Shape::Laptop, Sure::Medium, Why::Parts);
    }
    if s.panel && !s.battery && !s.lid {
        return (Shape::AllInOne, Sure::Medium, Why::Parts);
    }
    if matches!(c, 3..=7 | 15 | 16 | 17 | 23 | 24 | 28 | 29) {
        if s.mobile && !s.gpu {
            return (Shape::Mini, Sure::Low, Why::MobileChip);
        }
        return (Shape::Tower, if matches!(c, 6 | 7) || s.gpu { Sure::High } else { Sure::Medium }, Why::Case(c));
    }
    (Shape::Neutral, Sure::Low, if c > 2 { Why::Case(c) } else { Why::Nothing })
}

fn signs(root: &Path) -> Signs {
    let dmi = |f: &str| read(&root.join("sys/class/dmi/id").join(f));
    let named = |f: &str| dmi(f).filter(|n| !placeholder(n)).unwrap_or_default();
    let names = Names { vendor: named("sys_vendor"), product: named("product_name"), board: named("board_name"), board_vendor: named("board_vendor") };
    let cpu = fs::read_to_string(root.join("proc/cpuinfo")).unwrap_or_default();
    let input = fs::read_to_string(root.join("proc/bus/input/devices")).unwrap_or_default();
    Signs {
        case: dmi("chassis_type").and_then(|t| t.parse().ok()),
        said: fs::read_to_string(root.join("etc/machine-info")).ok().and_then(|t| said(&t)),
        virt: root.join("run/systemd/container").exists() || root.join(".dockerenv").exists() || virt(&names, &cpu),
        known: table().iter().find(|h| h.is(&names)).map(|h| h.name.clone()),
        battery: !batteries(root).is_empty(),
        panel: panel(root),
        lid: input.lines().any(|l| l.starts_with("N:") && l.contains("Lid Switch")),
        keyboard: input.lines().any(|l| l.starts_with("N:") && l.contains("AT Translated Set 2 keyboard")),
        mobile: mobile(cpu_model(&cpu).unwrap_or_default()),
        gpu: crate::sensors::display_devices(&root.join("sys/bus/pci/devices")).iter().any(|d| separate(d) == Some(true)),
    }
}

/// `CHASSIS=` of /etc/machine-info, lower case.
fn said(text: &str) -> Option<String> {
    let v = text.lines().filter_map(|l| l.trim().strip_prefix("CHASSIS=")).next_back()?;
    Some(v.trim().trim_matches(['"', '\'']).to_ascii_lowercase()).filter(|v| !v.is_empty())
}

pub(crate) fn cpu_model(info: &str) -> Option<&str> {
    info.lines().find_map(|l| l.strip_prefix("model name")?.split_once(':')).map(|(_, n)| n.trim()).filter(|n| !n.is_empty())
}

/// What makers leave in the firmware when they write no name.
fn placeholder(n: &str) -> bool {
    let l = n.trim().to_ascii_lowercase();
    ["default string", "to be filled by o.e.m", "system product name", "system manufacturer", "system version", "not applicable", "not specified", "undefined"].iter().any(|p| l.starts_with(p))
        || matches!(l.as_str(), "" | "oem" | "o.e.m." | "none" | "unknown" | "invalid" | "n/a" | "type1productconfigid" | "empty")
}

/// A machine that is not one: by the maker's name, else by the bit every hypervisor sets.
fn virt(n: &Names, cpuinfo: &str) -> bool {
    let makers = ["qemu", "vmware", "innotek", "xen", "bochs", "parallels", "bhyve", "amazon ec2", "google compute", "openstack", "ovirt"];
    let v = n.vendor.to_ascii_lowercase();
    let p = n.product.to_ascii_lowercase();
    makers.iter().any(|m| v.starts_with(m))
        || p == "virtualbox"
        || p.starts_with("vmware")
        || p.starts_with("kvm")
        || (v.starts_with("microsoft") && p == "virtual machine")
        || cpuinfo.lines().find(|l| l.starts_with("flags")).is_some_and(|l| l.split_whitespace().any(|f| f == "hypervisor"))
}

/// The PC's own batteries: not a mouse's (scope "Device"), not an empty bay, not the made-up one some
/// desktop boards report (its name contains "CRB").
pub(crate) fn batteries(root: &Path) -> Vec<PathBuf> {
    let mut v = list(&root.join("sys/class/power_supply"));
    v.retain(|d| {
        read(&d.join("type")).as_deref() == Some("Battery")
            && read(&d.join("scope")).as_deref() != Some("Device")
            && read(&d.join("present")).as_deref() != Some("0")
            && !file_name(d).contains("CRB")
            && !read(&d.join("model_name")).is_some_and(|n| n.contains("CRB"))
    });
    v
}

/// A built-in screen that is connected. (A connector alone may be an unused header on the board; the
/// kernel answers from memory, the graphics card is not asked.)
fn panel(root: &Path) -> bool {
    let inside = |n: &str| n.starts_with("card") && ["-eDP-", "-LVDS-", "-DSI-"].iter().any(|k| n.contains(k));
    list(&root.join("sys/class/drm")).iter().any(|c| inside(&file_name(c)) && read(&c.join("status")).as_deref() == Some("connected"))
}

/// A processor made for laptops and mini PCs, by the letters after its number: "8845HS", "125U",
/// "i7-1165G7", "N100", every "Ryzen AI" that is not a desktop G.
fn mobile(model: &str) -> bool {
    let intel = model.contains("Intel");
    let words = || model.split([' ', '-']).filter(|w| !w.is_empty());
    let after = |w: &str| {
        let at = w.find(|c: char| c.is_ascii_digit())?;
        let digits = w[at..].chars().take_while(char::is_ascii_digit).count();
        Some((at, digits, w[at + digits..].to_string()))
    };
    let number = |w: &str| {
        after(w).is_some_and(|(at, digits, end)| {
            (at == 0 && digits >= 3 && matches!(end.as_str(), "U" | "Y" | "H" | "HS" | "HX" | "HK" | "HQ" | "HX3D" | "M" | "MQ" | "MX"))
                || (intel && at == 0 && digits >= 3 && matches!(end.as_str(), "P" | "V" | "G1" | "G4" | "G7"))
                || (intel && matches!(w.chars().next(), Some('N' | 'J')) && at == 1 && (2..=4).contains(&digits) && end.is_empty())
        })
    };
    words().any(number) || (model.contains("Ryzen AI") && !words().any(|w| after(w).is_some_and(|(_, d, e)| d >= 3 && e.starts_with('G'))))
}

/// Whether a display controller is a card (or chip) of its own rather than part of the processor.
/// None = cannot be told. Asks the card nothing (`board_info` would: it reads the card's registers).
pub(crate) fn separate(dev: &Path) -> Option<bool> {
    let id = |d: &Path, f: &str| read(&d.join(f)).map(|v| v.trim_start_matches("0x").to_lowercase()).unwrap_or_default();
    match id(dev, "vendor").as_str() {
        "10de" => Some(true),
        // Intel's own graphics always sit in the same place
        "8086" => Some(!file_name(dev).ends_with(":00:02.0")),
        "1002" => {
            let hwmon = list(&dev.join("hwmon"));
            // the voltage of the processor's own north bridge: only its graphics have it
            if hwmon.iter().any(|h| h.join("in1_input").exists()) {
                return Some(false);
            }
            // a separate chip brings its own bridge, made by the graphics branch
            let up = fs::canonicalize(dev).ok().and_then(|d| d.parent().map(Path::to_path_buf));
            if up.is_some_and(|u| id(&u, "vendor") == "1002" && id(&u, "class").starts_with("0604")) {
                return Some(true);
            }
            hwmon.iter().any(|h| read(&h.join("name")).as_deref() == Some("amdgpu")).then_some(true)
        }
        // a virtual machine's, a server's remote console: neither a card nor in the processor
        _ => None,
    }
}

#[derive(Debug, Default)]
struct Names {
    vendor: String,
    product: String,
    board: String,
    board_vendor: String,
}

/// An entry of data/catalog/handhelds.toml (its header explains the fields).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Handheld {
    name: String,
    vendor: Option<String>,
    #[serde(default)]
    product: Vec<String>,
    #[serde(default)]
    board: Vec<String>,
    #[serde(default)]
    board_starts: Vec<String>,
    #[serde(default)]
    not_product: Vec<String>,
}

impl Handheld {
    fn is(&self, n: &Names) -> bool {
        let one = |l: &[String], v: &str| l.is_empty() || l.iter().any(|x| x == v);
        let says = self.vendor.is_some() || !self.product.is_empty() || !self.board.is_empty() || !self.board_starts.is_empty();
        says && self.vendor.as_ref().is_none_or(|v| v.eq_ignore_ascii_case(&n.vendor) || v.eq_ignore_ascii_case(&n.board_vendor))
            && one(&self.product, &n.product)
            && one(&self.board, &n.board)
            && (self.board_starts.is_empty() || self.board_starts.iter().any(|p| n.board.starts_with(p.as_str())))
            && !self.not_product.contains(&n.product)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    handheld: Vec<Handheld>,
}

fn parse_table(text: &str) -> crate::Result<Vec<Handheld>> {
    crate::data::parse_toml::<Table>(text, "handhelds.toml").map(|t| t.handheld)
}

/// The data file can be read (`andalus data check`).
pub fn check_table() -> crate::Result<()> {
    crate::data::read(&crate::data::dir().join("catalog/handhelds.toml")).and_then(|t| parse_table(&t)).map(|_| ())
}

/// The table: the data file, else the copy this program was built with.
fn table() -> &'static [Handheld] {
    static TABLE: OnceLock<Vec<Handheld>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let file = crate::data::read(&crate::data::dir().join("catalog/handhelds.toml")).and_then(|t| parse_table(&t));
        file.or_else(|_| parse_table(include_str!("../../../data/catalog/handhelds.toml"))).unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::fake::Tree;

    fn dmi(case: &str, vendor: &str, product: &str, board: &str) -> Tree {
        Tree::new().file("sys/class/dmi/id/chassis_type", case).file("sys/class/dmi/id/sys_vendor", vendor).file("sys/class/dmi/id/product_name", product).file("sys/class/dmi/id/board_name", board)
    }
    fn answer(t: &Tree) -> (Shape, Sure) {
        let f = detect(t.path());
        (f.shape, f.sure)
    }
    const NVIDIA: [(&str, &str); 2] = [("class", "0x030000"), ("vendor", "0x10de")];
    const INTEL: [(&str, &str); 2] = [("class", "0x030000"), ("vendor", "0x8086")];

    #[test]
    fn a_tower_with_a_wireless_mouse() {
        let t = dmi("3", "Gigabyte Technology Co., Ltd.", "B850 AORUS", "B850 AORUS")
            .pci("0000:03:00.0", &NVIDIA)
            .files("sys/class/power_supply/hidpp_battery_0", &[("type", "Battery"), ("scope", "Device"), ("capacity", "16")]);
        let f = detect(t.path());
        assert_eq!((f.shape, f.sure, f.why, f.gpu, f.battery), (Shape::Tower, Sure::High, Why::Case(3), true, false));
        assert_eq!((f.gpu_fans, f.case_fans), (2, 3));
        // the battery some boards make up
        let t = dmi("3", "x", "y", "z").files("sys/class/power_supply/BAT0", &[("type", "Battery"), ("model_name", "CRB Battery 0")]);
        let f = detect(t.path());
        assert_eq!((f.shape, f.sure, f.battery, f.gpu_fans), (Shape::Tower, Sure::Medium, false, 0));
    }

    #[test]
    fn a_laptop_with_and_without_its_battery() {
        let t = dmi("10", "LENOVO", "82XX", "LNVNB").pci("0000:00:02.0", &INTEL).pci("0000:01:00.0", &NVIDIA);
        assert_eq!(answer(&t), (Shape::Laptop, Sure::Low), "no battery, no screen, no lid");
        let t = t.files("sys/class/power_supply/BAT0", &[("type", "Battery"), ("present", "1")]);
        let f = detect(t.path());
        assert_eq!((f.shape, f.sure, f.gpu, f.battery, f.case_fans), (Shape::Laptop, Sure::High, true, true, 2));
        // the battery taken out: the lid is still there, so is the shape
        let t = t.file("sys/class/power_supply/BAT0/present", "0").file("proc/bus/input/devices", "N: Name=\"Lid Switch\"");
        assert_eq!(answer(&t), (Shape::Laptop, Sure::High));
        assert!(!detect(t.path()).battery);
    }

    #[test]
    fn a_laptop_that_calls_itself_a_desktop() {
        let t = dmi("3", "Google", "Eve", "Eve").files("sys/class/power_supply/BAT0", &[("type", "Battery")]).file("sys/class/drm/card0-eDP-1/status", "connected");
        assert_eq!(answer(&t), (Shape::Laptop, Sure::Medium));
        let t = t.file("etc/machine-info", "PRETTY_HOSTNAME=x\nCHASSIS=\"desktop\"\n");
        assert_eq!(answer(&t), (Shape::Tower, Sure::Medium), "somebody said it is none");
    }

    #[test]
    fn handhelds_by_name() {
        let deck = dmi("8", "Valve", "Jupiter", "Jupiter").files("sys/class/power_supply/BAT1", &[("type", "Battery")]);
        let f = detect(deck.path());
        assert_eq!((f.shape, f.sure, f.why), (Shape::Handheld, Sure::High, Why::Known("Steam Deck".into())));
        for (case, vendor, product, board) in [
            ("30", "ASUSTeK COMPUTER INC.", "ROG Ally RC71L_RC71L", "RC71L"),
            ("30", "LENOVO", "83E1", "LNVNB161216"),
            ("3", "ONE-NETBOOK", "ONEXPLAYER F1", "ONEXPLAYER F1"),
            ("10", "AYANEO", "GEEK 1S", "GEEK 1S"),
            ("10", "Ayn", "Loki Max", "Loki Max"),
        ] {
            assert_eq!(answer(&dmi(case, vendor, product, board)), (Shape::Handheld, Sure::High), "{product}");
        }
        // the same makers' other machines
        assert_eq!(answer(&dmi("35", "AYANEO", "AM01", "AM01")).0, Shape::Mini);
        assert_eq!(answer(&dmi("10", "GPD", "G1619-04", "G1619-04")).0, Shape::Laptop);
        assert_eq!(answer(&dmi("30", "LENOVO", "20XX", "20XX")), (Shape::Neutral, Sure::Low));
    }

    #[test]
    fn small_and_flat_ones() {
        assert_eq!(answer(&dmi("35", "Intel", "NUC", "NUC")), (Shape::Mini, Sure::High));
        let t = dmi("3", "Beelink", "SER8", "SER8").file("proc/cpuinfo", "model name\t: AMD Ryzen 7 8845HS w/ Radeon 780M Graphics").pci("0000:c5:00.0", &[("class", "0x030000"), ("vendor", "0x1002"), ("hwmon/hwmon3/in1_input", "700")]);
        let f = detect(t.path());
        assert_eq!((f.shape, f.sure, f.why, f.gpu), (Shape::Mini, Sure::Low, Why::MobileChip, false));
        assert_eq!(answer(&dmi("13", "HP", "AiO", "x")), (Shape::AllInOne, Sure::High));
        // one that calls itself a desktop but has a screen
        assert_eq!(answer(&dmi("3", "HP", "x", "x").file("sys/class/drm/card0-eDP-1/status", "connected")), (Shape::AllInOne, Sure::Medium));
        assert_eq!(answer(&dmi("3", "HP", "x", "x").file("sys/class/drm/card0-eDP-1/status", "disconnected")), (Shape::Tower, Sure::Medium));
    }

    #[test]
    fn a_virtual_machine_has_no_case() {
        let f = detect(dmi("1", "QEMU", "Standard PC (Q35 + ICH9, 2009)", "").path());
        assert_eq!((f.shape, f.sure, f.why), (Shape::Neutral, Sure::High, Why::Virtual));
        assert_eq!(answer(&dmi("3", "Microsoft Corporation", "Virtual Machine", "Virtual Machine")).0, Shape::Neutral);
        assert_ne!(answer(&dmi("9", "Microsoft Corporation", "Surface Laptop 5", "Surface Laptop 5")).0, Shape::Neutral);
        assert_eq!(answer(&dmi("3", "", "", "").file("proc/cpuinfo", "model name\t: x\nflags\t\t: fpu hypervisor sse")).1, Sure::High);
    }

    #[test]
    fn names_nobody_filled_in_and_nothing_at_all() {
        let t = dmi("3", "To Be Filled By O.E.M.", "Default string", "Default string");
        assert_eq!(answer(&t), (Shape::Tower, Sure::Medium));
        assert_eq!(answer(&dmi("2", "System manufacturer", "System Product Name", "x")), (Shape::Neutral, Sure::Low));
        let f = detect(Tree::new().path());
        assert_eq!(f, Found { shape: Shape::Neutral, sure: Sure::Low, why: Why::Nothing, gpu: false, gpu_fans: 0, case_fans: 1, battery: false });
        assert_eq!(answer(&dmi("not a number", "x", "y", "z")), (Shape::Neutral, Sure::Low));
    }

    #[test]
    fn a_users_word_and_a_tablet() {
        let t = dmi("35", "x", "y", "z").file("etc/machine-info", "CHASSIS=laptop");
        assert_eq!((answer(&t), detect(t.path()).why), ((Shape::Laptop, Sure::High), Why::Said));
        let t = dmi("35", "x", "y", "z").file("etc/machine-info", "CHASSIS=desktop");
        assert_eq!(answer(&t).0, Shape::Mini, "\"desktop\" does not say which");
        let t = dmi("30", "x", "y", "z").file("proc/bus/input/devices", "N: Name=\"AT Translated Set 2 keyboard\"");
        assert_eq!(answer(&t), (Shape::Laptop, Sure::Low));
        let t = t.file("proc/bus/input/devices", "N: Name=\"Lid Switch\"");
        assert_eq!(answer(&t), (Shape::Laptop, Sure::Medium));
    }

    #[test]
    fn processors_for_laptops() {
        for m in ["AMD Ryzen 7 8845HS w/ Radeon 780M Graphics", "Intel(R) Core(TM) Ultra 5 125U", "12th Gen Intel(R) Core(TM) i7-12700H", "Intel(R) N100", "AMD Ryzen AI 9 HX 370 w/ Radeon 890M", "11th Gen Intel(R) Core(TM) i7-1165G7 @ 2.80GHz", "AMD Ryzen 9 7945HX3D 16-Core Processor", "Intel(R) Celeron(R) J4125 CPU @ 2.00GHz"] {
            assert!(mobile(m), "{m}");
        }
        for m in ["AMD Ryzen 7 9800X3D 8-Core Processor", "Intel(R) Core(TM) i7-14700K", "AMD Ryzen 7 5700G with Radeon Graphics", "Intel(R) Core(TM) Ultra 9 285K", "AMD EPYC 7543P 32-Core Processor", "AMD Ryzen 5 3600 6-Core Processor", "Intel(R) Xeon(R) CPU E5-2670 v3 @ 2.30GHz", ""] {
            assert!(!mobile(m), "{m}");
        }
    }

    #[test]
    fn separate_or_part_of_the_processor() {
        let card = |addr: &str, files: &[(&str, &str)]| {
            let t = Tree::new().pci(addr, files);
            separate(&t.path().join("sys/bus/pci/devices").join(addr))
        };
        assert_eq!(card("0000:00:02.0", &INTEL), Some(false));
        assert_eq!(card("0000:03:00.0", &INTEL), Some(true), "Arc");
        assert_eq!(card("0000:03:00.0", &[("vendor", "0x1002"), ("class", "0x030000"), ("hwmon/hwmon1/name", "amdgpu")]), Some(true));
        assert_eq!(card("0000:03:00.0", &[("vendor", "0x1002"), ("class", "0x030000"), ("hwmon/hwmon1/name", "amdgpu"), ("hwmon/hwmon1/in1_input", "1")]), Some(false));
        assert_eq!(card("0000:03:00.0", &[("vendor", "0x1002"), ("class", "0x030000")]), None);
        assert_eq!(card("0000:00:01.0", &[("vendor", "0x1af4"), ("class", "0x038000")]), None, "a virtual machine's");
    }

    #[test]
    fn the_table_is_sound() {
        let t = parse_table(include_str!("../../../data/catalog/handhelds.toml")).unwrap();
        assert!(t.len() > 8);
        let nobody = Names::default();
        assert!(t.iter().all(|h| !h.is(&nobody)), "an entry that says nothing would match every PC");
    }
}
