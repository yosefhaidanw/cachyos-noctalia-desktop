//! The light behind the keys, through the kernel's own LED files (`/sys/class/leds/*kbd_backlight*`)
//! and nothing else: no OpenRGB, no SMBus, no embedded controller, no module of ours.
//!
//! - **Brightness** goes through logind, which lets the person at the PC set it without a password.
//! - **Colour** (`multi_intensity`) is a file only root may write. A colour picker that asks for the
//!   administrator's password each time is useless, so this one write has a root program of its own,
//!   `andalus-keylight`, with its own polkit action. It takes a [`Paint`] and can do nothing else;
//!   the helper that installs packages is another program and still asks every time.
//!
//! One owner at a time: KDE can colour the keys after its accent colour (`DeviceLedsAccentColored`).
//! While it does, nothing here writes a colour.
use crate::keyboard::{change, kconfig};
use crate::settings::{kread_opt, kwrite};
use crate::tweaks::{Action, UnitState};
use crate::{live, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Where the person's colour is kept: `~/.config/andalusrc [KeyboardLight] Colour=r,g,b`.
pub const FILE: &str = "andalusrc";
const GROUP: &str = "KeyboardLight";
const KEY: &str = "Colour";
/// KDE's switch "colour the keys like the accent colour" (kdeglobals [General], off by default).
pub const ACCENT: &str = "DeviceLedsAccentColored";

/// The one root program that writes a colour.
pub const PROGRAM: &str = "/usr/lib/andalus/andalus-keylight";
/// Puts the colour back once at sign-in.
const UNIT: &str = "andalus-keylight.service";

/// Longest text the root program reads, and the most lights in it (four zones and room to spare).
pub const MAX_INPUT: u64 = 2048;
const MAX_LIGHTS: usize = 8;

/// Red, green, blue; 0 to 255, whatever the light's own scale.
pub type Rgb = [u8; 3];

/// One light of the keyboard.
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    /// the kernel's name, "tpacpi::kbd_backlight"
    pub name: String,
    pub brightness: u32,
    pub max: u32,
    /// it can take a colour, and has this one now
    pub colour: Option<Rgb>,
}

/// A light behind the keys, by the kernel's naming (`device:colour:function`): `kbd_backlight`, a
/// second one `kbd_backlight_1`, and the zones of the proposed HP driver (`kbd_zoned_backlight-left`).
fn is_keys(name: &str) -> bool {
    let function = name.rsplit(':').next().unwrap_or("");
    ["kbd_backlight", "kbd_zoned_backlight"].iter().any(|f| function.strip_prefix(f).is_some_and(|r| r.is_empty() || r.starts_with(['_', '-'])))
}

fn leds(root: &Path) -> PathBuf {
    root.join("sys/class/leds")
}

fn number(p: &Path) -> Option<u32> {
    std::fs::read_to_string(p).ok()?.trim().parse().ok()
}

/// Every light behind the keys. Reading is free of side effects.
pub fn find(root: &Path) -> Vec<Light> {
    let mut v: Vec<Light> = std::fs::read_dir(leds(root))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_keys(n))
        .filter_map(|name| {
            let d = leds(root).join(&name);
            let max = number(&d.join("max_brightness")).filter(|m| *m > 0)?;
            Some(Light { brightness: number(&d.join("brightness"))?.min(max), max, colour: colour(&d), name })
        })
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

/// Where red, green and blue are in the light's list, and the most each takes. None: not a light
/// of exactly these three.
fn channels(d: &Path) -> Option<[(usize, u32); 3]> {
    let index = std::fs::read_to_string(d.join("multi_index")).ok()?;
    let names: Vec<&str> = index.split_whitespace().collect();
    if names.len() != 3 {
        return None;
    }
    // (since Linux 7.2; before, 255 is what the kernel's drivers take)
    let most: Vec<u32> = match std::fs::read_to_string(d.join("multi_max_intensity")) {
        Ok(t) => t.split_whitespace().map(|x| x.parse().ok()).collect::<Option<_>>()?,
        Err(_) => vec![255; 3],
    };
    let mut c = [(0, 0); 3];
    for (c, want) in c.iter_mut().zip(["red", "green", "blue"]) {
        let i = names.iter().position(|n| *n == want)?;
        *c = (i, *most.get(i).filter(|m| **m > 0)?);
    }
    Some(c)
}

fn colour(d: &Path) -> Option<Rgb> {
    let c = channels(d)?;
    let now: Vec<u32> = std::fs::read_to_string(d.join("multi_intensity")).ok()?.split_whitespace().map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let mut rgb = [0; 3];
    for (out, (i, most)) in rgb.iter_mut().zip(c) {
        *out = ((*now.get(i)?).min(most) as u64 * 255).div_ceil(most as u64).min(255) as u8;
    }
    Some(rgb)
}

/// What the root program is asked for: these lights, these colours. Nothing else can be said.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paint {
    pub lights: Vec<Dot>,
}

/// One light and its colour. Numbers over 255 or under 0 are no `u8` and end the reading.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dot {
    pub device: String,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Dot {
    /// The file to write and the text for it, after every check. `root` is "/" for the root program
    /// (never something the caller said).
    fn checked(&self, root: &Path) -> Result<(PathBuf, String)> {
        let n = &self.device;
        // a name of the LED class: no way out of the folder, nothing a shell or a log would mind
        if n.is_empty() || n.len() > 64 || n.starts_with(['.', '-']) || n.contains("..") || !n.bytes().all(|b| b.is_ascii_alphanumeric() || b":_-.".contains(&b)) {
            return Err(format!("not the name of a light: {n:?}"));
        }
        if !is_keys(n) {
            return Err(format!("{n} is not a light behind the keys"));
        }
        // the entry of the class is a link into /sys/devices that ends in …/leds/<name>
        let real = leds(root).join(n).canonicalize().map_err(|_| format!("there is no light {n}"))?;
        let devices = root.join("sys/devices").canonicalize().map_err(|e| format!("/sys/devices: {e}"))?;
        if !real.starts_with(&devices) || real.file_name() != Some(n.as_ref()) || real.parent().and_then(Path::file_name) != Some("leds".as_ref()) {
            return Err(format!("{n} is not a device of the kernel"));
        }
        let c = channels(&real).ok_or_else(|| format!("{n} has no colours that can be set"))?;
        let file = real.join("multi_intensity");
        if !std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_file()) {
            return Err(format!("{n} has no colours that can be set"));
        }
        let mut out = [0u32; 3];
        for ((i, most), v) in c.into_iter().zip([self.red, self.green, self.blue]) {
            out[i] = (v as u64 * most as u64 / 255) as u32;
        }
        Ok((file, format!("{} {} {}\n", out[0], out[1], out[2])))
    }
}

/// Check every light, then write: one bad entry and nothing is written.
pub fn paint(root: &Path, p: &Paint) -> Result<()> {
    if p.lights.is_empty() || p.lights.len() > MAX_LIGHTS {
        return Err("no lights, or too many".into());
    }
    let todo: Vec<(PathBuf, String)> = p.lights.iter().map(|d| d.checked(root)).collect::<Result<_>>()?;
    for (file, text) in todo {
        // (no create, no truncate: this only ever writes into a file the kernel made)
        let put = std::fs::OpenOptions::new().write(true).open(&file).and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()));
        put.map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(())
}

/// The request as the root program gets it on its standard input.
pub fn parse(text: &str) -> Result<Paint> {
    serde_json::from_str(text).map_err(|e| format!("not a colour: {e}"))
}

/// Colour every light that takes one.
fn write_all(rgb: Rgb) -> Result<()> {
    let root = live::root();
    let lights: Vec<Dot> = find(&root).into_iter().filter(|l| l.colour.is_some()).take(MAX_LIGHTS).map(|l| Dot { device: l.name, red: rgb[0], green: rgb[1], blue: rgb[2] }).collect();
    if lights.is_empty() {
        return Ok(());
    }
    let p = Paint { lights };
    // a made-up machine: its files are ordinary ones
    if root != Path::new("/") {
        return paint(&root, &p);
    }
    use std::process::{Command, Stdio};
    // no agent of pkexec's own: either polkit allows it at once, or it is refused
    let mut c = Command::new("pkexec").args(["--disable-internal-agent", PROGRAM]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| format!("pkexec: {e}"))?;
    let body = serde_json::to_vec(&p).map_err(|e| e.to_string())?;
    if let Some(mut i) = c.stdin.take() {
        let _ = std::io::Write::write_all(&mut i, &body);
    }
    let out = c.wait_with_output().map_err(|e| format!("pkexec: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// How bright, 0 to the light's own `max`, for all of them alike (`part` 0 to 1).
pub fn set_brightness(part: f64) -> Result<()> {
    let root = live::root();
    for l in find(&root) {
        let v = (part.clamp(0.0, 1.0) * l.max as f64).round() as u32;
        if v == l.brightness {
            continue;
        }
        if root != Path::new("/") {
            std::fs::write(leds(&root).join(&l.name).join("brightness"), format!("{v}\n")).map_err(|e| e.to_string())?;
            continue;
        }
        let args = ["call", "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", "SetBrightness", "ssu", "leds", &l.name, &v.to_string()];
        crate::system::output("busctl", &args, 5).ok_or_else(|| format!("{}: logind refused", l.name))?;
    }
    Ok(())
}

/// The colour chosen here, if there is one.
pub fn chosen() -> Option<Rgb> {
    read_rgb(&kread_opt(FILE, GROUP, KEY)?)
}

fn read_rgb(s: &str) -> Option<Rgb> {
    let v: Vec<u8> = s.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
    v.try_into().ok()
}

/// Does KDE colour the keys after its accent colour?
pub fn kde_owns() -> bool {
    kread_opt("kdeglobals", "General", ACCENT).as_deref() == Some("true")
}

/// KDE's service for that is installed.
pub fn kde_can() -> bool {
    Path::new("/usr/lib/qt6/plugins/kf6/kded/kameleon.so").exists()
}

/// Write the chosen colour once; nothing when none was chosen here or KDE is the owner.
pub fn restore() -> Result<()> {
    match chosen() {
        Some(c) if !kde_owns() => write_all(c),
        _ => Ok(()),
    }
}

/// After a change of owner: KDE's service reads its switch first.
pub(crate) fn restore_after_kde() -> Result<()> {
    if chosen().is_none() || !find(&live::root()).iter().any(|l| l.colour.is_some()) {
        return Ok(());
    }
    std::thread::sleep(std::time::Duration::from_millis(250));
    restore()
}

/// This colour, now and after every sign-in, as a run of its own ([`crate::keyboard::undo`] puts
/// the old colour back). KDE lets go of the keys.
pub fn choose(rgb: Rgb) -> Result<String> {
    // Undo gives back what History holds from before: for the first colour that is the one the
    // keys have now
    let was = find(&live::root()).iter().find_map(|l| l.colour);
    // (tried first: a colour the PC refuses is not written down as chosen)
    write_all(rgb)?;
    if let (None, Some(was)) = (chosen(), was) {
        kwrite(FILE, GROUP, KEY, Some(&text(was)))?;
    }
    let mut steps = vec![];
    if kde_owns() {
        steps.push(kconfig("kdeglobals", "General", ACCENT, "false".into()));
    }
    steps.push(kconfig(FILE, GROUP, KEY, text(rgb)));
    if crate::tweaks::UnitNow::read(UNIT, true).is_some_and(|u| u.enabled == "disabled") {
        steps.push(crate::apply::UserStep { tweak: "keyboard".into(), action: Action::Service { unit: UNIT.into(), state: UnitState::Enabled, user: true }, notify: vec![] });
    }
    change(&steps)
}

/// KDE colours the keys from now on.
pub fn give_to_kde() -> Result<String> {
    change(&[kconfig("kdeglobals", "General", ACCENT, "true".into())])
}

fn text(c: Rgb) -> String {
    format!("{},{},{}", c[0], c[1], c[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::fake::Tree;

    /// A light as the kernel shows it: the class's link into /sys/devices.
    fn led(t: Tree, name: &str, files: &[(&str, &str)]) -> Tree {
        let d = format!("devices/platform/x/leds/{name}");
        t.files(&format!("sys/{d}"), files).link(&format!("sys/class/leds/{name}"), &format!("../../{d}"))
    }

    const COLOUR: &[(&str, &str)] = &[("brightness", "128"), ("max_brightness", "255"), ("multi_index", "green blue red"), ("multi_intensity", "10 20 30")];

    fn dot(device: &str) -> Paint {
        Paint { lights: vec![Dot { device: device.into(), red: 255, green: 128, blue: 0 }] }
    }

    fn intensity(t: &Tree, name: &str) -> String {
        std::fs::read_to_string(t.path().join("sys/class/leds").join(name).join("multi_intensity")).unwrap().trim().to_string()
    }

    #[test]
    fn lights_are_found_and_others_left_alone() {
        let t = led(Tree::new(), "tpacpi::kbd_backlight", &[("brightness", "1"), ("max_brightness", "2")]);
        let t = led(t, "hp::kbd_zoned_backlight-left", COLOUR);
        let t = led(t, "input3::capslock", &[("brightness", "0"), ("max_brightness", "1")]);
        let t = led(t, "platform::micmute", COLOUR);
        let v = find(t.path());
        assert_eq!(v.iter().map(|l| (l.name.as_str(), l.brightness, l.max, l.colour)).collect::<Vec<_>>(), [("hp::kbd_zoned_backlight-left", 128, 255, Some([30, 10, 20])), ("tpacpi::kbd_backlight", 1, 2, None)]);
        assert!(find(Tree::new().path()).is_empty());
    }

    #[test]
    fn a_colour_goes_in_the_lights_own_order_and_scale() {
        let t = led(Tree::new(), "a::kbd_backlight", COLOUR);
        paint(t.path(), &dot("a::kbd_backlight")).unwrap();
        assert_eq!(intensity(&t, "a::kbd_backlight"), "128 0 255");
        let t = led(led(Tree::new(), "b::kbd_backlight", COLOUR), "b::kbd_backlight", &[("multi_max_intensity", "50 50 100")]);
        paint(t.path(), &dot("b::kbd_backlight")).unwrap();
        assert_eq!(intensity(&t, "b::kbd_backlight"), "25 0 100");
    }

    #[test]
    fn the_colour_read_is_the_colour_written() {
        for most in ["255 255 255", "50 100 31"] {
            let t = led(led(Tree::new(), "b::kbd_backlight", COLOUR), "b::kbd_backlight", &[("multi_max_intensity", most)]);
            paint(t.path(), &dot("b::kbd_backlight")).unwrap();
            let once = intensity(&t, "b::kbd_backlight");
            let [red, green, blue] = find(t.path())[0].colour.unwrap();
            paint(t.path(), &Paint { lights: vec![Dot { device: "b::kbd_backlight".into(), red, green, blue }] }).unwrap();
            assert_eq!(intensity(&t, "b::kbd_backlight"), once, "undo gives the same light back ({most})");
        }
    }

    #[test]
    fn nothing_but_a_light_behind_the_keys_is_written() {
        let t = led(Tree::new(), "a::kbd_backlight", COLOUR);
        let t = led(t, "platform::micmute", COLOUR);
        let t = led(t, "plain::kbd_backlight", &[("brightness", "1"), ("max_brightness", "2")]);
        let t = led(t, "white::kbd_backlight", &[("brightness", "1"), ("max_brightness", "2"), ("multi_index", "red green blue white"), ("multi_intensity", "1 1 1 1")]);
        // links that lead elsewhere, a colour file that is a link, a folder that is no device
        let t = t.files("etc/leds/evil::kbd_backlight", COLOUR).link("sys/class/leds/evil::kbd_backlight", "../../../etc/leds/evil::kbd_backlight");
        let t = t.link("sys/class/leds/other::kbd_backlight", "../../devices/platform/x/leds/platform::micmute");
        let t = t.file("etc/shadow", "secret");
        let t = led(t, "link::kbd_backlight", &[("multi_index", "red green blue")]).link("sys/devices/platform/x/leds/link::kbd_backlight/multi_intensity", "../../../../../../etc/shadow");
        let t = t.files("sys/class/leds/folder::kbd_backlight", COLOUR);
        for bad in [
            "",
            ".",
            "..",
            "../../../etc/shadow",
            "a::kbd_backlight/..",
            "/sys/class/leds/a::kbd_backlight",
            "a::kbd_backlight\n",
            "a::kbd_backlight\0",
            "a::kbd_backlight ",
            "platform::micmute",
            "a::kbd_backlightx",
            "kbd_backlight:x",
            "plain::kbd_backlight",
            "white::kbd_backlight",
            "evil::kbd_backlight",
            "other::kbd_backlight",
            "link::kbd_backlight",
            "folder::kbd_backlight",
            "gone::kbd_backlight",
        ] {
            assert!(paint(t.path(), &dot(bad)).is_err(), "{bad:?} was let through");
        }
        assert_eq!(std::fs::read_to_string(t.path().join("etc/shadow")).unwrap(), "secret\n");
        // one bad light among good ones: none is written
        let mut p = dot("a::kbd_backlight");
        p.lights.extend(dot("platform::micmute").lights);
        assert!(paint(t.path(), &p).is_err());
        assert_eq!(intensity(&t, "a::kbd_backlight"), "10 20 30");
        assert!(paint(t.path(), &Paint { lights: vec![] }).is_err());
        assert!(paint(t.path(), &Paint { lights: vec![dot("a::kbd_backlight").lights[0].clone(); 9] }).is_err());
    }

    #[test]
    fn only_a_colour_can_be_said() {
        assert!(parse(r#"{"lights":[{"device":"a","red":1,"green":2,"blue":3}]}"#).is_ok());
        for bad in [
            "",
            "{}",
            "[]",
            r#"{"run":"1","ops":[{"op":"install","packages":["x"]}]}"#,
            r#"{"lights":[],"ops":[]}"#,
            r#"{"lights":[{"device":"a","red":256,"green":2,"blue":3}]}"#,
            r#"{"lights":[{"device":"a","red":-1,"green":2,"blue":3}]}"#,
            r#"{"lights":[{"device":"a","red":1.5,"green":2,"blue":3}]}"#,
            r#"{"lights":[{"device":"a","red":"1; x","green":2,"blue":3}]}"#,
            r#"{"lights":[{"device":"a","red":1,"green":2}]}"#,
            r#"{"lights":[{"device":"a","red":1,"green":2,"blue":3,"file":"brightness"}]}"#,
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    /// The password-free way leads to this one program, and to nobody but the person at the PC.
    #[test]
    fn polkit_lets_only_the_colour_through() {
        let ours = include_str!("../../../packaging/polkit/org.andalus.keylight.policy");
        assert_eq!(ours.matches("<action ").count(), 1);
        assert!(ours.contains(&format!("exec.path\">{PROGRAM}<")));
        assert!(ours.contains("<allow_any>no<") && ours.contains("<allow_inactive>no<") && ours.contains("<allow_active>yes<"));
        let helper = include_str!("../../../packaging/polkit/org.andalus.center.policy");
        assert_eq!(helper.matches(">auth_admin<").count(), 3, "the other helper asks every time");
        assert!(!helper.contains("keylight") && !helper.contains(">yes<"));
        assert_ne!(PROGRAM, crate::job::HELPER_PATH);
    }

    #[test]
    fn a_colour_is_three_numbers() {
        assert_eq!(read_rgb("1, 2,255"), Some([1, 2, 255]));
        assert!(read_rgb("1,2").is_none() && read_rgb("1,2,256").is_none() && read_rgb("1,2,3,4").is_none() && read_rgb("").is_none());
    }
}
