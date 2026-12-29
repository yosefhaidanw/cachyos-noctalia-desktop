use super::*;
use crate::scratch::Scratch;

/// A made-up machine. Numbers of models are real ones (the lists are about them); addresses and
/// serial numbers are invented.
struct Pc<'a> {
    root: &'a Path,
    input: String,
}

const BOARD: &str = "/devices/pci0000:00/0000:00:01.0/usb1";
const SERIAL: &str = "SECRET-1234";

/// Bits as the kernel prints them.
fn mask(on: &[usize]) -> String {
    let n = on.iter().max().map_or(1, |m| m / 64 + 1);
    let mut w = vec![0u64; n];
    on.iter().for_each(|b| w[b / 64] |= 1 << (b % 64));
    w.iter().rev().map(|x| format!("{x:x}")).collect::<Vec<_>>().join(" ")
}

fn letters() -> Vec<usize> {
    (1..120).collect()
}

#[derive(Clone, Copy)]
enum N {
    Mouse,
    Keys,
    Volume,
    Pad,
    Pen,
    Touchpad,
    Touchscreen,
}

impl<'a> Pc<'a> {
    fn new(root: &'a Path, chassis: &str) -> Pc<'a> {
        let pc = Pc { root, input: String::new() };
        pc.put("sys/class/dmi/id/chassis_type", chassis);
        fs::create_dir_all(root.join("sys/bus/usb/devices")).unwrap();
        fs::create_dir_all(root.join("sys/class/power_supply")).unwrap();
        pc
    }

    fn put(&self, path: &str, text: &str) {
        let p = self.root.join(path.trim_start_matches('/'));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, format!("{text}\n")).unwrap();
    }

    fn link(&self, class: &str, to: &str) {
        let name = to.rsplit('/').next().unwrap();
        // (relative as the real ones are: the folder can be copied)
        let to = "../".repeat(class.split('/').count()) + &to[1..];
        std::os::unix::fs::symlink(&to, self.root.join("sys").join(class).join(name)).unwrap();
    }

    /// A USB device: its folder. `parts`: class, subclass, protocol of each.
    fn usb(&self, port: &str, id: &str, maker: &str, product: &str, parts: &[(u8, u8, u8)]) -> String {
        let d = format!("{BOARD}/{port}");
        let (v, p) = id.split_once(':').unwrap();
        for (f, t) in [("idVendor", v), ("idProduct", p), ("manufacturer", maker), ("product", product), ("serial", SERIAL), ("removable", "removable")] {
            self.put(&format!("sys{d}/{f}"), t);
        }
        for (i, (c, s, p)) in parts.iter().enumerate() {
            for (f, x) in [("bInterfaceClass", c), ("bInterfaceSubClass", s), ("bInterfaceProtocol", p)] {
                self.put(&format!("sys{d}/{port}:1.{i}/{f}"), &format!("{x:02x}"));
            }
        }
        self.link("bus/usb/devices", &d);
        d
    }

    fn hid(&self, under: &str, bus: u16, id: &str, n: u8, name: &str) -> String {
        let d = format!("{under}/{bus:04X}:{}.{n:04X}", id.to_uppercase());
        self.put(&format!("sys{d}/uevent"), &format!("DRIVER=hid-generic\nHID_NAME={name}\nHID_UNIQ={SERIAL}"));
        d
    }

    fn node(&mut self, at: &str, bus: u16, id: &str, name: &str, uniq: &str, n: N) {
        let (v, p) = id.split_once(':').unwrap();
        let (mut prop, mut rel, mut abs) = (vec![], vec![], vec![]);
        let key: Vec<usize>;
        match n {
            N::Mouse => (key, rel) = ((0x110..0x118).collect(), vec![0, 1, 8]),
            N::Keys => key = letters(),
            N::Volume => key = vec![113, 114, 115],
            N::Pad => (key, abs) = ((0x130..0x13f).collect(), vec![0, 1, 3, 4]),
            N::Pen => (key, abs) = (vec![0x140, 0x14a, 0x14b], vec![0, 1, 24]),
            N::Touchpad => (key, abs, prop) = (vec![0x110, 0x145, 0x14a], vec![0, 1, 53], vec![0]),
            N::Touchscreen => (key, abs, prop) = (vec![0x14a], vec![0, 1, 53], vec![1]),
        }
        let i = self.input.matches("I: ").count();
        self.input += &format!("I: Bus={bus:04x} Vendor={v} Product={p} Version=0110\nN: Name=\"{name}\"\nP: Phys=usb/input0\nS: Sysfs={at}/input/input{i}\nU: Uniq={uniq}\nH: Handlers=event{i} \nB: PROP={}\nB: EV=1f\nB: KEY={}\nB: REL={}\nB: ABS={}\n\n", mask(&prop), mask(&key), mask(&rel), mask(&abs));
    }

    fn cell(&self, at: &str, name: &str, files: &[(&str, &str)]) {
        let d = format!("{at}/power_supply/{name}");
        self.put(&format!("sys{d}/type"), "Battery");
        self.put(&format!("sys{d}/serial_number"), SERIAL);
        files.iter().for_each(|(f, t)| self.put(&format!("sys{d}/{f}"), t));
        self.link("class/power_supply", &d);
    }

    fn upower(&self, text: &str) {
        self.put("upower.toml", text);
    }

    fn done(self) -> Vec<Device> {
        self.put("proc/bus/input/devices", self.input.trim_end());
        let v = read_with(self.root, &fake_power(self.root), &Table::parse(include_str!("../../../data/hardware/devices.toml")).unwrap());
        assert!(!format!("{v:?}").contains(SERIAL), "a serial number got out");
        assert!(!format!("{v:?}").to_lowercase().contains("00:00:5e"), "an address got out");
        v
    }
}

/// The case and what is not a device of the person's, as on every PC.
fn noise(pc: &mut Pc) {
    pc.node("/devices/platform/PNP0C0C:00", 0x19, "0000:0001", "Power Button", "", N::Volume);
    pc.node("/devices/virtual", 3, "0fac:0ade", "keyd virtual keyboard", "", N::Keys);
    pc.node("/devices/virtual", 3, "0fac:1ade", "keyd virtual pointer", "", N::Pad);
    let d = pc.usb("1-9", "26ce:01a2", "ASRock", "LED Controller", &[(3, 0, 0)]);
    let h = pc.hid(&format!("{d}/1-9:1.0"), 3, "26CE:01A2", 1, "ASRock LED Controller");
    pc.node(&h, 3, "26ce:01a2", "ASRock LED Controller", "", N::Pad);
    // the board's own lights and sound, a hub, a webcam with a button, a security key
    let d = pc.usb("1-10", "048d:5711", "ITE Tech. Inc.", "GIGABYTE Device", &[(3, 0, 0)]);
    pc.hid(&format!("{d}/1-10:1.0"), 3, "048D:5711", 2, "ITE Tech. Inc. GIGABYTE Device");
    pc.usb("1-11", "0db0:0b58", "Generic", "USB Audio", &[(1, 1, 0), (1, 2, 0)]);
    pc.usb("1-12", "05e3:0608", "", "USB2.0 Hub", &[(9, 0, 0)]);
    let d = pc.usb("1-13", "046d:085c", "", "C922 Pro Stream Webcam", &[(0x0e, 1, 0), (1, 1, 0)]);
    pc.node(&format!("{d}/1-13:1.0"), 3, "046d:085c", "C922 Pro Stream Webcam", "", N::Volume);
    let d = pc.usb("1-14", "1050:0407", "Yubico", "YubiKey OTP+FIDO+CCID", &[(3, 1, 1)]);
    let h = pc.hid(&format!("{d}/1-14:1.0"), 3, "1050:0407", 3, "Yubico YubiKey OTP+FIDO+CCID");
    pc.node(&h, 3, "1050:0407", "Yubico YubiKey OTP+FIDO+CCID", "", N::Keys);
}

/// The kinds of trouble real desks have: a receiver, a mouse that is also a keyboard, a headset.
fn desktop(root: &Path) -> Vec<Device> {
    let mut pc = Pc::new(root, "3");
    noise(&mut pc);
    let d = pc.usb("1-1.3", "046d:c547", "Logitech", "USB Receiver", &[(3, 1, 2), (3, 1, 1), (3, 0, 0)]);
    for i in 0..2 {
        pc.hid(&format!("{d}/1-1.3:1.{i}"), 3, "046D:C547", 4 + i, "Logitech USB Receiver");
    }
    let r = pc.hid(&format!("{d}/1-1.3:1.2"), 3, "046D:C547", 6, "Logitech USB Receiver");
    let m = pc.hid(&r, 3, "046D:409F", 7, "Logitech G502 X LS");
    pc.node(&m, 3, "046d:409f", "Logitech G502 X LS", SERIAL, N::Mouse);
    pc.node(&m, 3, "046d:409f", "Logitech G502 X LS", SERIAL, N::Keys);
    pc.cell(&m, "hidpp_battery_0", &[("online", "1"), ("capacity", "40"), ("status", "Discharging")]);
    let d = pc.usb("1-1.2", "2b89:3632", "CX", "UGREEN Slim Mouse", &[(3, 1, 1), (3, 1, 2)]);
    let a = pc.hid(&format!("{d}/1-1.2:1.0"), 3, "2B89:3632", 8, "CX UGREEN Slim Mouse");
    let b = pc.hid(&format!("{d}/1-1.2:1.1"), 3, "2B89:3632", 9, "CX UGREEN Slim Mouse");
    pc.node(&a, 3, "2b89:3632", "CX UGREEN Slim Mouse", "", N::Keys);
    pc.node(&b, 3, "2b89:3632", "CX UGREEN Slim Mouse", "", N::Mouse);
    pc.node(&b, 3, "2b89:3632", "CX UGREEN Slim Mouse Consumer Control", "", N::Volume);
    // a keyboard with a mouse in it (its entries are called so)
    let d = pc.usb("1-2", "1b1c:1b49", "Corsair", "Corsair Gaming K70 RGB MK.2 Mechanical Gaming Keyboard", &[(3, 1, 1), (3, 0, 0)]);
    let h = pc.hid(&format!("{d}/1-2:1.0"), 3, "1B1C:1B49", 10, "Corsair Corsair Gaming K70 RGB MK.2 Mechanical Gaming Keyboard");
    pc.node(&h, 3, "1b1c:1b49", "Corsair Corsair Gaming K70 RGB MK.2 Mechanical Gaming Keyboard", "", N::Keys);
    pc.node(&h, 3, "1b1c:1b49", "Corsair Corsair Gaming K70 RGB MK.2 Mechanical Gaming Keyboard Mouse", "", N::Mouse);
    let d = pc.usb("1-4", "03f0:03cc", "HP, Inc", "HyperX Cloud III", &[(1, 1, 0), (1, 2, 0), (3, 0, 0)]);
    let h = pc.hid(&format!("{d}/1-4:1.2"), 3, "03F0:03CC", 11, "HP, Inc HyperX Cloud III");
    pc.node(&h, 3, "03f0:03cc", "HP, Inc HyperX Cloud III Consumer Control", "000000000000", N::Volume);
    pc.upower("[[device]]\npath = \"hidpp_battery_0\"\nkind = 5\nmodel = \"Logitech G502 X LS\"\npercent = 95.0\nlevel = 1\nstate = 2\npresent = true");
    pc.done()
}

fn laptop(root: &Path) -> Vec<Device> {
    let mut pc = Pc::new(root, "10");
    pc.put("sys/class/power_supply/BAT0/type", "Battery");
    pc.put("sys/class/power_supply/BAT0/capacity", "71");
    pc.node("/devices/platform/i8042/serio0", 0x11, "0001:0001", "AT Translated Set 2 keyboard", "", N::Keys);
    // the mouse that is not there, the touchpad's own second entry, and a touchscreen
    pc.node("/devices/platform/i8042/serio1", 0x11, "0002:0001", "PS/2 Generic Mouse", "", N::Mouse);
    let h = pc.hid("/devices/platform/AMDI0010:00/i2c-0/i2c-ELAN0412:00", 0x18, "04F3:3162", 1, "ELAN0412:00 04F3:3162");
    pc.node(&h, 0x18, "04f3:3162", "ELAN0412:00 04F3:3162 Mouse", "", N::Mouse);
    pc.node(&h, 0x18, "04f3:3162", "ELAN0412:00 04F3:3162 Touchpad", "", N::Touchpad);
    let h = pc.hid("/devices/platform/AMDI0010:01/i2c-1/i2c-ELAN9008:00", 0x18, "04F3:2C82", 2, "ELAN9008:00 04F3:2C82");
    pc.node(&h, 0x18, "04f3:2c82", "ELAN9008:00 04F3:2C82", "", N::Touchscreen);
    let d = pc.usb("1-1", "046d:c08b", "Logitech", "G502 HERO Gaming Mouse", &[(3, 1, 2), (3, 0, 0)]);
    let h = pc.hid(&format!("{d}/1-1:1.0"), 3, "046D:C08B", 3, "Logitech G502 HERO Gaming Mouse");
    pc.node(&h, 3, "046d:c08b", "Logitech G502 HERO Gaming Mouse", "", N::Mouse);
    pc.node(&h, 3, "046d:c08b", "Logitech G502 HERO Gaming Mouse Keyboard", "", N::Keys);
    let d = pc.usb("1-2", "256c:006d", "HUION", "Huion Tablet_H640P", &[(3, 1, 2)]);
    let h = pc.hid(&format!("{d}/1-2:1.0"), 3, "256C:006D", 4, "HUION Huion Tablet_H640P");
    pc.node(&h, 3, "256c:006d", "HUION Huion Tablet_H640P Pen", "", N::Pen);
    // the same model on every cheap receiver: nobody knows what is behind it
    let d = pc.usb("1-3", "1ea7:0066", "SHARKOON Technologies GmbH", "2.4G Receiver", &[(3, 1, 1), (3, 1, 2)]);
    let h = pc.hid(&format!("{d}/1-3:1.0"), 3, "1EA7:0066", 5, "SHARKOON Technologies GmbH 2.4G Receiver");
    pc.node(&h, 3, "1ea7:0066", "SHARKOON Technologies GmbH 2.4G Receiver", "", N::Keys);
    pc.node(&h, 3, "1ea7:0066", "SHARKOON Technologies GmbH 2.4G Receiver Mouse", "", N::Mouse);
    pc.done()
}

fn handheld(root: &Path) -> Vec<Device> {
    let mut pc = Pc::new(root, "8");
    pc.put("sys/class/dmi/id/sys_vendor", "Valve");
    pc.put("sys/class/dmi/id/product_name", "Jupiter");
    pc.put("sys/class/dmi/id/board_name", "Jupiter");
    pc.put("sys/class/power_supply/BAT1/type", "Battery");
    let d = pc.usb("1-3", "28de:1205", "Valve Software", "Steam Deck Controller", &[(3, 1, 2), (3, 1, 1), (3, 0, 0)]);
    for (i, n) in [(0, N::Mouse), (1, N::Keys)] {
        let h = pc.hid(&format!("{d}/1-3:1.{i}"), 3, "28DE:1205", i + 1, "Valve Software Steam Deck Controller");
        pc.node(&h, 3, "28de:1205", "Valve Software Steam Deck Controller", "", n);
    }
    pc.node("/devices/platform/i8042/serio0", 0x11, "0001:0001", "AT Translated Set 2 keyboard", "", N::Keys);
    let d = pc.usb("1-4", "045e:0b12", "Microsoft", "Controller", &[(255, 71, 208)]);
    pc.node(&format!("{d}/1-4:1.0"), 3, "045e:0b12", "Microsoft Xbox Series S|X Controller", "", N::Pad);
    pc.done()
}

fn bluetooth(root: &Path) -> Vec<Device> {
    let mut pc = Pc::new(root, "3");
    noise(&mut pc);
    let uhid = "/devices/virtual/misc/uhid";
    let k = pc.hid(uhid, 5, "046D:B35B", 1, "MX Keys");
    pc.node(&k, 5, "046d:b35b", "MX Keys Keyboard", "00:00:5e:00:53:01", N::Keys);
    pc.node(&k, 5, "046d:b35b", "MX Keys Mouse", "00:00:5e:00:53:01", N::Mouse);
    pc.cell(&k, "hid-00:00:5e:00:53:01-battery", &[("capacity", "18"), ("status", "Discharging")]);
    let m = pc.hid(uhid, 5, "046D:B034", 2, "MX Master 3S");
    pc.node(&m, 5, "046d:b034", "MX Master 3S", "00:00:5e:00:53:02", N::Mouse);
    pc.node(&m, 5, "046d:b034", "MX Master 3S", "00:00:5e:00:53:02", N::Keys);
    let c = pc.hid(uhid, 5, "054C:0CE6", 3, "DualSense Wireless Controller");
    pc.node(&c, 5, "054c:0ce6", "DualSense Wireless Controller", "00:00:5e:00:53:03", N::Pad);
    pc.node(&c, 5, "054c:0ce6", "DualSense Wireless Controller Touchpad", "00:00:5e:00:53:03", N::Touchpad);
    pc.cell(&c, "ps-controller-battery-00:00:5e:00:53:03", &[("capacity", "60"), ("status", "Charging")]);
    pc.node("/devices/virtual", 5, "054c:0df0", "WH-1000XM5 (AVRCP)", "00:00:5e:00:53:04", N::Volume);
    let dev = |a: &str, kind: u32, model: &str, percent: u32| format!("[[device]]\npath = \"/org/bluez/hci0/dev_00_00_5E_00_53_{a}\"\nkind = {kind}\nmodel = \"{model}\"\npercent = {percent}.0\nlevel = 1\nstate = 0\npresent = true\n");
    // (a phone is no device of this page; the loudspeaker has no buttons, only UPower knows it)
    pc.upower(&[dev("02", 5, "MX Master 3S", 75), dev("04", 19, "WH-1000XM5", 80), dev("05", 18, "Kitchen", 50), dev("06", 8, "Phone", 33)].concat());
    pc.done()
}

fn none(root: &Path) -> Vec<Device> {
    let mut pc = Pc::new(root, "3");
    noise(&mut pc);
    pc.done()
}

type Sample = fn(&Path) -> Vec<Device>;
const SAMPLES: [(&str, Sample); 5] = [("desktop", desktop), ("laptop", laptop), ("handheld", handheld), ("bluetooth", bluetooth), ("none", none)];

/// "Name | Kind | Link | battery | app"
fn lines(tag: &str, f: Sample) -> Vec<String> {
    let s = Scratch::new(tag);
    let t = Table::parse(include_str!("../../../data/hardware/devices.toml")).unwrap();
    f(&s).iter().map(|d| {
        let b = match d.battery {
            None => "-".into(),
            Some(Battery::Away) => "away".into(),
            Some(Battery::Has { left: Left::Percent(p), charge }) => format!("{p} {charge:?}"),
            Some(Battery::Has { left: Left::Level(l), charge }) => format!("{l:?} {charge:?}"),
        };
        format!("{} | {:?} | {:?} | {b} | {}", d.name, d.kind, d.link, t.app(d).map_or("-", |f| &f.app))
    }).collect()
}

#[test]
fn a_desk_with_a_receiver_a_headset_and_a_keyboard() {
    assert_eq!(lines("desk", desktop), [
        "Logitech G502 X LS | Mouse | Receiver | 95 Discharging | solaar",
        "UGREEN Slim Mouse | Mouse | Usb | - | -",
        "Corsair Gaming K70 RGB MK.2 Mechanical Gaming Keyboard | Keyboard | Usb | - | openrgb",
        "HyperX Cloud III | Headset | Cable | - | headsetcontrol",
    ]);
}

#[test]
fn a_laptop_has_its_own_keyboard_and_touchpad_last() {
    assert_eq!(lines("lap", laptop), [
        "Logitech G502 HERO Gaming Mouse | Mouse | Usb | - | piper",
        "Huion Tablet H640P | Tablet | Usb | - | -",
        " | Receiver | Receiver | - | -",
        " | Keyboard | Inside | - | -",
        " | Touchpad | Inside | - | -",
    ]);
}

#[test]
fn a_handheld_has_a_controller_and_no_keyboard() {
    assert_eq!(lines("hand", handheld), ["Xbox Series controller | Controller | Cable | - | -", " | Controller | Inside | - | -"]);
}

#[test]
fn bluetooth_devices_are_real_ones_among_the_made_up() {
    assert_eq!(lines("blue", bluetooth), [
        "MX Master 3S | Mouse | Bluetooth | 75 Unknown | piper",
        "MX Keys | Keyboard | Bluetooth | 18 Discharging | solaar",
        "WH-1000XM5 | Headset | Bluetooth | 80 Unknown | -",
        "Kitchen | Sound | Bluetooth | 50 Unknown | -",
        "PlayStation 5 controller | Controller | Bluetooth | 60 Charging | -",
    ]);
}

#[test]
fn lights_cameras_keys_and_programs_are_no_devices() {
    assert_eq!(lines("none", none), Vec::<String>::new());
    assert!(read(Path::new("/nonexistent"), &[]).is_empty());
}

#[test]
fn a_mouse_that_is_off_shows_no_old_number() {
    let s = Scratch::new("off");
    desktop(&s);
    let cell = s.join("sys/class/power_supply/hidpp_battery_0");
    fs::write(cell.join("online"), "0\n").unwrap();
    let on = read(&s, &[]);
    assert_eq!(read(&s, &fake_power(&s))[0].battery, Some(Battery::Away));
    // without UPower the kernel's own word counts, a rough one too
    fs::write(cell.join("online"), "1\n").unwrap();
    assert!(on[0] != read(&s, &[])[0] && on[0].like(&read(&s, &[])[0]) && !on[0].like(&on[1]));
    assert_eq!(read(&s, &[])[0].battery, Some(Battery::Has { left: Left::Percent(40), charge: Charge::Discharging }));
    fs::remove_file(cell.join("capacity")).unwrap();
    assert_eq!(read(&s, &[])[0].battery, None);
    fs::write(cell.join("capacity_level"), "Low\n").unwrap();
    assert_eq!(read(&s, &[])[0].battery, Some(Battery::Has { left: Left::Level(Level::Low), charge: Charge::Discharging }));
}

#[test]
fn what_is_plugged_in_changes_the_print_and_nothing_else_does() {
    let s = Scratch::new("print");
    desktop(&s);
    let a = print(&s);
    fs::write(s.join("sys/class/power_supply/hidpp_battery_0/capacity"), "39\n").unwrap();
    assert_eq!(print(&s), a);
    fs::remove_file(s.join("sys/bus/usb/devices/1-4")).unwrap();
    assert_ne!(print(&s), a);
}

/// The sound part of a headset's description, and that of a webcam's microphone.
#[test]
fn headphones_say_so_in_their_description() {
    let head = |terminal: u16| {
        let t = terminal.to_le_bytes();
        let mut b = vec![18, 1, 0, 2, 0, 0, 0, 64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 9, 2, 0, 0, 1, 1, 0, 0x80, 50];
        b.extend([9, 4, 0, 0, 0, 1, 1, 0, 0]);
        b.extend([12, 0x24, 2, 1, 1, 1, 0, 2, 3, 0, 0, 0]);
        b.extend([9, 0x24, 3, 3, t[0], t[1], 0, 2, 0]);
        b
    };
    assert!(worn(&head(0x0302)) && worn(&head(0x0402)));
    assert!(!worn(&head(0x0301)), "a loudspeaker");
    // cut off, or nonsense: no answer, no crash
    let whole = head(0x0302);
    (0..whole.len()).for_each(|n| { worn(&whole[..n]); });
    assert!(!worn(&[0, 0, 0]) && !worn(&[255; 40]));
}

#[test]
fn names_are_plain() {
    for (product, maker, name) in [
        ("G502 HERO Gaming Mouse", "Logitech", "Logitech G502 HERO Gaming Mouse"),
        ("HyperX Cloud III", "HP, Inc", "HyperX Cloud III"),
        ("Razer  DeathAdder V2 ", "Razer", "Razer DeathAdder V2"),
        ("Microsoft® Nano Transceiver v1.0", "Microsoft", "Microsoft Nano Transceiver v1.0"),
        ("USB Keyboard", "SEMICO", "USB Keyboard"),
        ("", "Logitech", ""),
    ] {
        assert_eq!(plain(product, maker), name);
    }
    assert!(says_nothing("USB Keyboard") && says_nothing("Wireless Controller") && !says_nothing("Razer Mouse"));
}

/// What needs a driver of its own, or is good for few, is never told as the app made for it.
#[test]
fn one_more_app_stands_aside() {
    let t = table();
    let of = |kind, usb: &str| {
        let d = Device { kind, link: Link::Cable, id: id(usb), ..Default::default() };
        (t.app(&d).map(|f| f.app.as_str()), t.aside(&d).map(|f| f.app.as_str()))
    };
    assert_eq!(of(Kind::Controller, "2dc8:0001"), (None, Some("antimicrox")));
    assert_eq!(of(Kind::Mouse, "1532:0084"), (Some("openrgb"), Some("openrazer")));
    assert_eq!(of(Kind::Keyboard, "1b1c:1b13"), (Some("openrgb"), Some("ckb-next")));
    assert_eq!(of(Kind::Mouse, "046d:c08b"), (Some("piper"), None));
}

#[test]
fn the_table_is_strict() {
    let good = include_str!("../../../data/hardware/devices.toml");
    Table::parse(good).unwrap();
    for (from, to) in [
        ("schema = 1", "schema = 2"),
        ("\"046d:c08b\"", "\"046D:C08B\""),
        ("\"046d:c08b\"", "\"46d:c08b\""),
        ("\"046d:c08b\"", "\"046d:c08c\""),
        ("read = \"2026-12-27\"", "read = \"today\""),
        ("source = \"https", "source = \"http"),
        ("can = [\"buttons\", \"speed\"]", "can = []"),
        ("can = [\"buttons\", \"speed\"]", "can = [\"magic\"]"),
        ("all = true", "all = false"),
        ("why = ", "reason = "),
    ] {
        assert!(good.contains(from), "{from}");
        assert!(Table::parse(&good.replacen(from, to, 1)).is_err(), "{from} -> {to}");
    }
}

/// `ANDALUS_SAMPLES=<folder>`: the made-up machines as folders, for pictures.
#[test]
fn samples_for_pictures() {
    let Some(to) = std::env::var_os("ANDALUS_SAMPLES").map(PathBuf::from) else { return };
    for (name, f) in SAMPLES {
        let d = to.join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        f(&d);
    }
}
