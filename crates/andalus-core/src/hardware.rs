//! What this laptop lets Linux do with its fans, power modes and keyboard light: read from the
//! board's name, the kernel's version and the files its drivers made, and a table of facts
//! (`data/hardware/laptops.toml`). Everything here reads. Nothing is ever written, and no fan is set.
use crate::keylight;
use serde::Deserialize;
use std::path::Path;
use std::sync::OnceLock;

/// The table this program understands.
const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Manual {
    Yes,
    Boost,
    Locked,
    No,
}

#[derive(Debug, Deserialize)]
struct Driver {
    hwmon: String,
    manual: Manual,
}

#[derive(Debug, Deserialize)]
struct Since {
    since: String,
    boards: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Hp {
    hwmon: String,
    never: Vec<String>,
    manual: Vec<Since>,
}

#[derive(Debug, Deserialize)]
struct Table {
    schema: u32,
    driver: Vec<Driver>,
    hp: Hp,
}

fn parse(text: &str) -> crate::Result<Table> {
    let t: Table = toml::from_str(text).map_err(|e| format!("laptops.toml: {e}"))?;
    if t.schema == SCHEMA { Ok(t) } else { Err(format!("laptops.toml: schema {} is not {SCHEMA}", t.schema)) }
}

/// Is the file itself in order ([`table`] would quietly use the built-in copy)?
pub fn check_table() -> crate::Result<()> {
    parse(&crate::data::read(&crate::data::dir().join("hardware/laptops.toml"))?).map(|_| ())
}

/// The data file, else the copy this program was built with.
fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let file = crate::data::read(&crate::data::dir().join("hardware/laptops.toml")).and_then(|t| parse(&t));
        file.or_else(|_| parse(include_str!("../../../data/hardware/laptops.toml"))).expect("the built-in table is tested")
    })
}

/// The five things one asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Speed,
    Modes,
    Full,
    Manual,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// a newer Linux can (or this one lacks the driver)
    NotHere,
    /// no list has this laptop
    Unknown,
}

/// Why, as a key for the page's text (`hw.<key>`), with one word for the text if it needs one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub what: What,
    pub answer: Answer,
    pub why: &'static str,
    pub arg: String,
}

/// What was read. No serial number, no name of the PC or its user.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub vendor: String,
    pub product: String,
    pub board: String,
    pub bios: String,
    pub kernel: String,
    /// (driver, its files that have to do with fans) for each sensors folder that has any, and for
    /// the laptop makers' own drivers
    pub fans: Vec<(String, Vec<String>)>,
    /// the firmware's power modes
    pub modes: Vec<String>,
    pub lights: Vec<keylight::Light>,
    /// kernel modules around fans that are loaded, the kernel's and others'
    pub modules: Vec<String>,
}

fn text(p: std::path::PathBuf) -> String {
    let t = std::fs::read_to_string(p).unwrap_or_default();
    // (firmware text goes to a terminal and a chat: plain characters only)
    t.trim().chars().filter(|c| !c.is_control()).take(80).collect()
}

fn names(d: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
    v.sort();
    v
}

/// `fan1_input`, `pwm1_enable`, `pwm1_auto_point1_pwm`, `fan1_boost`, `fan1_target`, …
fn about_fans(f: &str) -> bool {
    ["fan", "pwm"].iter().any(|p| f.strip_prefix(p).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())))
}

const MODULES: &[&str] = &["hp_wmi", "asus_wmi", "asus_nb_wmi", "alienware_wmi", "dell_smm_hwmon", "lenovo_wmi_other", "thinkpad_acpi", "ideapad_laptop", "cros_ec_hwmon", "acer_wmi", "msi_wmi_platform", "uniwill_laptop", "ohman_wmi", "omen_rgb_keyboard", "legion_laptop", "msi_ec", "nbfc", "ec_sys", "acpi_call"];

/// Read it all. Off the UI thread.
pub fn read(root: &Path) -> Facts {
    let dmi = root.join("sys/class/dmi/id");
    let hw = root.join("sys/class/hwmon");
    let mut fans: Vec<(String, Vec<String>)> = names(&hw)
        .iter()
        .map(|h| (text(hw.join(h).join("name")), names(&hw.join(h)).into_iter().filter(|f| about_fans(f)).collect::<Vec<_>>()))
        .filter(|(n, f)| !f.is_empty() || *n == table().hp.hwmon || table().driver.iter().any(|d| d.hwmon == *n))
        .collect();
    fans.sort();
    let class = root.join("sys/class/platform-profile");
    let mut modes = text(root.join("sys/firmware/acpi/platform_profile_choices"));
    if modes.is_empty() {
        modes = names(&class).iter().map(|p| text(class.join(p).join("choices"))).find(|c| !c.is_empty()).unwrap_or_default();
    }
    Facts {
        vendor: text(dmi.join("sys_vendor")),
        product: text(dmi.join("product_name")),
        board: text(dmi.join("board_name")),
        bios: text(dmi.join("bios_version")),
        kernel: text(root.join("proc/sys/kernel/osrelease")),
        fans,
        modes: modes.split_whitespace().map(String::from).collect(),
        lights: keylight::find(root),
        modules: MODULES.iter().filter(|m| root.join("sys/module").join(m).is_dir()).map(|m| m.to_string()).collect(),
    }
}

/// Is this one of the PCs an app is made for? From the maker's name and the model's alone.
pub fn fits(f: crate::catalog::Fits, root: &Path) -> bool {
    match f {
        crate::catalog::Fits::Any => true,
        crate::catalog::Fits::HpGaming => {
            let dmi = root.join("sys/class/dmi/id");
            Facts { vendor: text(dmi.join("sys_vendor")), product: text(dmi.join("product_name")), ..Default::default() }.hp_gaming()
        }
    }
}

/// "7.4.0-1-cachyos" → (7, 4)
fn version(s: &str) -> Option<(u32, u32)> {
    let mut p = s.split(|c: char| !c.is_ascii_digit());
    Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
}

impl Facts {
    fn hp(&self) -> bool {
        matches!(self.vendor.to_ascii_lowercase().as_str(), "hp" | "hewlett-packard")
    }
    fn driver(&self, name: &str) -> Option<&Vec<String>> {
        self.fans.iter().find(|f| f.0 == name).map(|f| &f.1)
    }
    /// HP's laptops for games have colours behind the keys on nearly every model.
    fn hp_gaming(&self) -> bool {
        let p = self.product.to_ascii_lowercase();
        self.hp() && (p.contains("victus") || p.contains("omen"))
    }
    /// The keys may well have colours, and this Linux has no way to set them.
    pub fn colours_out_of_reach(&self) -> bool {
        self.hp_gaming() && !self.lights.iter().any(|l| l.colour.is_some())
    }

    /// The five lines, in the order of the page.
    pub fn lines(&self) -> Vec<Line> {
        let line = |what, answer, why, arg: &str| Line { what, answer, why, arg: arg.into() };
        let has = |f: &str| self.fans.iter().any(|x| x.1.iter().any(|n| n == f));
        let hp = self.hp().then(|| self.driver(&table().hp.hwmon));
        let mut v = vec![];

        v.push(if self.fans.iter().any(|f| f.1.iter().any(|n| n.ends_with("_input"))) {
            line(What::Speed, Answer::Yes, "speed_yes", "")
        } else if hp == Some(None) {
            line(What::Speed, Answer::NotHere, "driver_missing", "hp-wmi")
        } else {
            line(What::Speed, Answer::No, "speed_no", "")
        });

        v.push(if self.modes.len() > 1 { line(What::Modes, Answer::Yes, "modes_yes", "") } else { line(What::Modes, Answer::No, "modes_no", "") });

        // (the meaning of pwm1_enable = 0 is certain for HP's driver only)
        v.push(match hp {
            Some(Some(f)) if f.iter().any(|n| n == "pwm1_enable") => line(What::Full, Answer::Yes, "full_yes", ""),
            Some(_) => line(What::Full, Answer::NotHere, "driver_missing", "hp-wmi"),
            None => line(What::Full, Answer::Unknown, "unknown", ""),
        });

        v.push(if self.hp() { self.hp_manual() } else {
            // (a laptop has one of them; the curve in ASUS's firmware counts before the plain driver)
            let known = table().driver.iter().find(|d| self.driver(&d.hwmon).is_some());
            match known.map(|d| d.manual) {
                Some(Manual::Yes) if has("pwm1") || has("fan1_target") || has("pwm1_auto_point1_pwm") => line(What::Manual, Answer::Yes, "manual_yes", ""),
                Some(Manual::Boost) if has("fan1_boost") => line(What::Manual, Answer::Yes, "manual_boost", ""),
                Some(Manual::Locked) => line(What::Manual, Answer::No, "manual_locked", ""),
                Some(_) => line(What::Manual, Answer::No, "manual_no", ""),
                None => line(What::Manual, Answer::Unknown, "unknown", ""),
            }
        });

        v.push(if self.lights.iter().any(|l| l.colour.is_some()) {
            line(What::Light, Answer::Yes, "light_colour", "")
        } else if self.colours_out_of_reach() {
            line(What::Light, if self.lights.is_empty() { Answer::NotHere } else { Answer::Yes }, if self.lights.is_empty() { "light_hp" } else { "light_hp_white" }, "")
        } else if !self.lights.is_empty() {
            line(What::Light, Answer::Yes, "light_white", "")
        } else {
            line(What::Light, Answer::No, "light_no", "")
        });
        v
    }

    fn hp_manual(&self) -> Line {
        let line = |answer, why, arg: &str| Line { what: What::Manual, answer, why, arg: arg.into() };
        let t = &table().hp;
        let is = |b: &String| b.eq_ignore_ascii_case(&self.board);
        if let Some(s) = t.manual.iter().find(|s| s.boards.iter().any(is)) {
            let new = version(&self.kernel).zip(version(&s.since)).is_some_and(|(k, s)| k >= s);
            return match (new, self.driver(&t.hwmon)) {
                (false, _) => line(Answer::NotHere, "manual_newer", &s.since),
                (true, None) => line(Answer::NotHere, "driver_missing", "hp-wmi"),
                (true, Some(f)) if f.iter().any(|n| n == "pwm1") => line(Answer::Yes, "manual_yes", ""),
                // the list says yes, the file is not there: the file is right
                (true, Some(_)) => line(Answer::No, "manual_no", ""),
            };
        }
        if t.never.iter().any(is) { line(Answer::No, "manual_no", "") } else { line(Answer::Unknown, "manual_unlisted", &self.board) }
    }

    /// Plain text to copy: what step 0 of a test on a laptop needs, and nothing about the person.
    pub fn report(&self) -> String {
        format!("Andalus hardware report (read only; no serial numbers, no names of people or PCs)\n\n{}\nAndalus changes no fan.\n", self.facts())
    }

    /// The same without its first and last line: a part of [`crate::report`] too.
    pub fn facts(&self) -> String {
        let or = |s: &str| if s.is_empty() { "?".to_string() } else { s.to_string() };
        let list = |v: &[String]| if v.is_empty() { "none".to_string() } else { v.join(" ") };
        let mut o = String::new();
        let mut row = |k: &str, v: String| o.push_str(&format!("{k:<14}{v}\n"));
        row("maker", or(&self.vendor));
        row("model", or(&self.product));
        row("board", or(&self.board));
        row("BIOS", or(&self.bios));
        row("Linux", or(&self.kernel));
        row("modules", list(&self.modules));
        row("power modes", list(&self.modes));
        if self.fans.is_empty() {
            row("fan files", "none".into());
        }
        for (n, f) in &self.fans {
            row("fan files", format!("{}: {}", or(n), list(f)));
        }
        if self.lights.is_empty() {
            row("key light", "none".into());
        }
        for l in &self.lights {
            row("key light", format!("{}: 0 to {}, {}", l.name, l.max, if l.colour.is_some() { "with colour" } else { "one colour" }));
        }
        o.push_str("\nWhat Linux allows here:\n");
        for l in self.lines() {
            let what = match l.what {
                What::Speed => "shows speed",
                What::Modes => "power modes",
                What::Full => "full speed",
                What::Manual => "manual speed",
                What::Light => "keyboard light",
            };
            let answer = match l.answer {
                Answer::Yes => "yes",
                Answer::No => "no",
                Answer::NotHere => "not on this Linux",
                Answer::Unknown => "not known",
            };
            let more = match l.why {
                "manual_newer" => format!(" (from Linux {})", l.arg),
                "driver_missing" => format!(" ({} gave no files)", l.arg),
                "manual_locked" => " (the driver keeps it off for safety)".into(),
                "manual_boost" => " (only faster than automatic)".into(),
                "light_hp" | "light_hp_white" => " (Linux cannot set the colours of HP's keys yet)".into(),
                _ => String::new(),
            };
            o.push_str(&format!("  {what:<16}{answer}{more}\n"));
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::fake::Tree;
    use Answer::*;

    fn pc(vendor: &str, product: &str, board: &str, kernel: &str) -> Tree {
        Tree::new()
            .files("sys/class/dmi/id", &[("sys_vendor", vendor), ("product_name", product), ("board_name", board), ("bios_version", "F.21"), ("product_serial", "SECRET1"), ("board_serial", "SECRET2"), ("product_uuid", "SECRET3")])
            .file("proc/sys/kernel/osrelease", kernel)
            .file("proc/sys/kernel/hostname", "SECRET4")
    }

    fn answers(t: &Tree) -> [Answer; 5] {
        let v = read(t.path()).lines();
        assert_eq!(v.iter().map(|l| l.what).collect::<Vec<_>>(), [What::Speed, What::Modes, What::Full, What::Manual, What::Light]);
        v.iter().map(|l| l.answer).collect::<Vec<_>>().try_into().unwrap()
    }

    fn why(t: &Tree, w: What) -> (&'static str, String) {
        let l = read(t.path()).lines().into_iter().find(|l| l.what == w).unwrap();
        (l.why, l.arg)
    }

    const HP: &[(&str, &str)] = &[("name", "hp"), ("fan1_input", "2100"), ("fan2_input", "0"), ("pwm1_enable", "2")];
    const MODES: (&str, &str) = ("sys/firmware/acpi/platform_profile_choices", "cool balanced performance");

    fn led(t: Tree, name: &str, colour: bool) -> Tree {
        let d = format!("sys/class/leds/{name}");
        let t = t.files(&d, &[("brightness", "1"), ("max_brightness", "2")]);
        if colour { t.files(&d, &[("multi_index", "red green blue"), ("multi_intensity", "1 2 3")]) } else { t }
    }

    #[test]
    fn who_an_app_for_hp_gaming_laptops_is_for() {
        use crate::catalog::Fits;
        let is = |v, p| fits(Fits::HpGaming, pc(v, p, "", "7.4.0").path());
        assert!(is("HP", "Victus by HP Gaming Laptop 16-s0xxx") && is("HP", "OMEN by HP Laptop 16"));
        assert!(!is("HP", "HP Pavilion 15") && !is("ASUS", "ROG STRIX X870E-E") && !is("", ""));
        assert!(fits(Fits::Any, pc("ASUS", "x", "", "7.4.0").path()));
    }

    #[test]
    fn a_victus_with_manual_speed() {
        let t = pc("HP", "Victus by HP Gaming Laptop 16-s0xxx", "8BD4", "7.4.0-1-cachyos").files("sys/class/hwmon/hwmon5", HP).file("sys/class/hwmon/hwmon5/pwm1", "90").file(MODES.0, MODES.1);
        assert_eq!(answers(&t), [Yes, Yes, Yes, Yes, NotHere]);
        assert_eq!(why(&t, What::Light).0, "light_hp");
        assert!(read(t.path()).colours_out_of_reach());
        // the same laptop with an older Linux
        let t = pc("HP", "Victus", "8bd4", "6.18.2-arch1-1").files("sys/class/hwmon/hwmon5", HP);
        assert_eq!(why(&t, What::Manual), ("manual_newer", "7.0".into()));
        // without the driver
        assert_eq!(answers(&pc("HP", "Victus", "8BD4", "7.4.0")), [NotHere, No, NotHere, NotHere, NotHere]);
    }

    #[test]
    fn a_victus_without_manual_speed_and_one_nobody_lists() {
        let t = pc("HP", "Victus by HP Laptop 16-e0xxx", "88F8", "7.4.0").files("sys/class/hwmon/hwmon5", HP).file(MODES.0, MODES.1);
        assert_eq!(answers(&t), [Yes, Yes, Yes, No, NotHere]);
        let t = pc("HP", "Victus", "8A4F", "7.4.0").files("sys/class/hwmon/hwmon5", HP);
        assert_eq!(why(&t, What::Manual), ("manual_unlisted", "8A4F".into()));
        // 8A3D is listed since 7.3, but wrong until 7.5
        let t = pc("HP", "Victus", "8A3D", "7.4.0").files("sys/class/hwmon/hwmon5", HP).file("sys/class/hwmon/hwmon5/pwm1", "0");
        assert_eq!(why(&t, What::Manual), ("manual_newer", "7.5".into()));
        // an HP for the office is not told about colours
        assert_eq!(why(&pc("HP", "HP EliteBook 840", "8AB3", "7.4.0"), What::Light).0, "light_no");
        // the day the driver has the colours
        let t = led(pc("HP", "Victus", "8BD4", "7.6.0"), "hp::kbd_backlight", true);
        assert_eq!(why(&t, What::Light).0, "light_colour");
    }

    #[test]
    fn other_makers() {
        let asus = led(pc("ASUSTeK COMPUTER INC.", "ROG Strix", "G513", "7.4.0"), "asus::kbd_backlight", false)
            .files("sys/class/hwmon/hwmon4", &[("name", "asus"), ("fan1_input", "2000"), ("pwm1_enable", "2")])
            .files("sys/class/hwmon/hwmon5", &[("name", "asus_custom_fan_curve"), ("pwm1_auto_point1_pwm", "3"), ("pwm1_enable", "2")])
            .file(MODES.0, MODES.1);
        assert_eq!(answers(&asus), [Yes, Yes, Unknown, Yes, Yes]);
        let thinkpad = led(pc("LENOVO", "21CB", "21CB", "7.4.0"), "tpacpi::kbd_backlight", false).files("sys/class/hwmon/hwmon4", &[("name", "thinkpad"), ("fan1_input", "0"), ("pwm1", "128"), ("pwm1_enable", "2")]).file(MODES.0, MODES.1);
        assert_eq!(answers(&thinkpad), [Yes, Yes, Unknown, No, Yes]);
        assert_eq!(why(&thinkpad, What::Manual).0, "manual_locked");
        let framework = led(pc("Framework", "Laptop 13", "FRAN", "7.4.0"), "chromeos::kbd_backlight", false).files("sys/class/hwmon/hwmon4", &[("name", "cros_ec"), ("fan1_input", "0"), ("pwm1", "0"), ("pwm1_enable", "2")]);
        assert_eq!(answers(&framework), [Yes, No, Unknown, Yes, Yes]);
        // (no manual speed in an older driver: the file is right)
        let framework = pc("Framework", "Laptop 13", "FRAN", "6.10.0").files("sys/class/hwmon/hwmon4", &[("name", "cros_ec"), ("fan1_input", "0")]);
        assert_eq!(why(&framework, What::Manual).0, "manual_no");
        let tuxedo = led(pc("TUXEDO", "Stellaris", "X", "7.4.0"), "rgb:kbd_backlight", true);
        assert_eq!(answers(&tuxedo), [No, No, Unknown, Unknown, Yes]);
        let desktop = pc("Gigabyte", "B650", "B650", "7.4.0").files("sys/class/hwmon/hwmon1", &[("name", "nct6799"), ("fan1_input", "900"), ("pwm1", "90")]);
        assert_eq!(answers(&desktop), [Yes, No, Unknown, Unknown, No]);
        assert_eq!(answers(&Tree::new()), [No, No, Unknown, Unknown, No], "nothing to read is no crash");
    }

    #[test]
    fn the_report_tells_nothing_about_the_person() {
        let t = led(pc("HP", "Victus\u{1b}[31m", "8BD4", "7.4.0"), "hp::kbd_backlight", false).files("sys/class/hwmon/hwmon5", HP).file("sys/module/hp_wmi/version", "1");
        let t = led(t, "AA:BB:CC:DD:EE:FF:rgb:indicator", true);
        let r = read(t.path()).report();
        assert!(r.contains("8BD4") && r.contains("F.21") && r.contains("hp_wmi") && r.contains("hp: fan1_input fan2_input pwm1_enable"), "{r}");
        assert!(!r.contains("SECRET") && !r.contains("AA:BB") && !r.contains('\u{1b}'), "{r}");
    }

    #[test]
    fn the_table_is_sound() {
        let t = parse(include_str!("../../../data/hardware/laptops.toml")).unwrap();
        let mut seen = std::collections::HashSet::new();
        for b in t.hp.manual.iter().flat_map(|s| &s.boards).chain(&t.hp.never) {
            assert!(b.len() == 4 && b.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()), "{b}");
            assert!(seen.insert(b), "{b} twice");
        }
        assert!(t.hp.manual.iter().all(|s| version(&s.since).is_some()));
        assert!(parse("schema = 2\ndriver = []\n[hp]\nhwmon='hp'\nnever=[]\nmanual=[]").is_err());
        assert_eq!((version("7.4.0-1-cachyos"), version("7.10-rc1"), version("x")), (Some((7, 4)), Some((7, 10)), None));
    }
}
