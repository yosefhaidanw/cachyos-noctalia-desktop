//! What a person calls what a run changed, from the notes of the run alone ([`crate::journal`]): for
//! runs whose own record is not there, and for changes made at once. And what a service of the system
//! is called. A file's or a key's name says nothing to anybody, so it is never given back.
use crate::journal::{self, Entry};
use crate::tweaks::{Action, Tweak};

/// What it was about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum About {
    /// a setting (its id)
    Tweak(String),
    /// one of a look group's options: which one cannot be told from the notes (the group's id)
    Look(String),
    /// packages that came
    Packages(Vec<String>),
    Removed(Vec<String>),
    /// a part of the desktop
    Place(Place),
    /// with no name in the settings: the kind of its note, and its key
    Other(String, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Login,
    Fonts,
    Pointer,
    Switcher,
    Keyboard,
    Screens,
    Power,
    Firewall,
    DefaultApps,
    Bluetooth,
}

/// Whether carrying out `a` would have noted this.
fn made(a: &Action, e: &Entry) -> bool {
    let k = e.key.as_str();
    match (a, e.kind.as_str()) {
        (Action::Kconfig { file, group, key, .. } | Action::KconfigUnset { file, group, key }, "kconfig") => journal::kconfig_key(file, &group.list(), key) == k,
        (Action::Service { unit, user, .. }, "service" | "user_service") => unit == k && *user == (e.kind == "user_service"),
        (Action::File { path, .. } | Action::Template { path, .. } | Action::RemoveFile { path }, "file" | "user_file") => same_path(path, k),
        (Action::Task { script }, "task") => script == k,
        (Action::Gsettings { schema, key, .. }, "gsettings") => k.split_once('|') == Some((schema, key)),
        (Action::Keyfile { path, section, key, .. }, "keyfile") => {
            let mut p = k.splitn(3, '|');
            p.next().is_some_and(|f| same_path(path, f)) && p.next() == Some(section) && p.next() == Some(key)
        }
        (Action::GroupAdd { group }, "group") => group == k,
        (Action::PrinterNames, crate::hosts::KIND) => true,
        (Action::Theme { kind, .. }, "theme") => kind == k,
        (Action::Shell { set, .. }, "shell") => set == k,
        _ => false,
    }
}

fn same_path(a: &str, b: &str) -> bool {
    a == b || crate::data::expand(a) == crate::data::expand(b)
}

/// The part of the desktop a key, a file or a kind of change belongs to.
fn place(e: &Entry) -> Option<Place> {
    let k = e.key.as_str();
    let starts = |l: &[&str]| l.iter().any(|p| k.starts_with(p));
    let ends = |l: &[&str]| l.iter().any(|p| k.to_lowercase().ends_with(p));
    Some(match e.kind.as_str() {
        "screens" => Place::Screens,
        "power_profile" => Place::Power,
        "ufw" | "ufw_state" => Place::Firewall,
        "default_app" => Place::DefaultApps,
        "file" if starts(&["/var/lib/andalus/login-screen", "/var/lib/plasmalogin/", "/etc/sddm", "/etc/plasmalogin", "/var/lib/sddm/"]) => Place::Login,
        "service" if k == "bluetooth.service" => Place::Bluetooth,
        "kconfig" if starts(&["kwinrc|TabBox"]) => Place::Switcher,
        "kconfig" if starts(&["kxkbrc|"]) => Place::Keyboard,
        "kconfig" | "gsettings" | "keyfile" if ends(&["|cursortheme", "|cursorsize", "|cursor-size", "|cursor-theme", "cursor-theme-size", "cursor-theme-name"]) => Place::Pointer,
        "kconfig" | "gsettings" | "keyfile" if ends(&["font", "font-name", "font_family", "font-family", "fixed"]) => Place::Fonts,
        "theme" if k == "cursor" => Place::Pointer,
        _ => return None,
    })
}

/// What each of them was about, each thing once, in their order.
pub fn about(entries: &[Entry], tweaks: &[Tweak]) -> Vec<About> {
    let mut v: Vec<About> = vec![];
    let mut within: Vec<(About, Place)> = vec![];
    for e in entries {
        let words = || e.key.split_whitespace().map(String::from).collect();
        let a = match e.kind.as_str() {
            "packages" => About::Packages(words()),
            "removed" => About::Removed(words()),
            _ => {
                // the smallest setting that does this: a large one does it among many things
                let mut by: Vec<&Tweak> = tweaks.iter().filter(|t| t.actions.iter().any(|a| made(a, e))).collect();
                by.sort_by_key(|t| t.actions.len());
                // (among many things it did: the part says more than the large setting's name)
                match (by.first().filter(|t| t.actions.len() == 1 || place(e).is_none()), place(e)) {
                    // (which font or pointer it was is not in the notes: a setting's name would say one)
                    (_, Some(p @ (Place::Fonts | Place::Pointer | Place::Switcher))) => About::Place(p),
                    (Some(t), p) => match (&t.choice, p) {
                        // (one setting alone writes this; of a group's options many do)
                        (None, _) => About::Tweak(t.id.clone()),
                        (Some(_), Some(p)) => About::Place(p),
                        (Some(g), None) => About::Look(g.clone()),
                    },
                    (None, Some(p)) => About::Place(p),
                    (None, None) => About::Other(e.kind.clone(), e.key.clone()),
                }
            }
        };
        if !v.contains(&a) {
            if let (About::Tweak(_), Some(p)) = (&a, place(e)) {
                within.push((a.clone(), p));
            }
            v.push(a);
        }
    }
    // ("Fonts" says it; one of the settings that write fonts besides it would say it twice)
    within.retain(|(_, p)| v.contains(&About::Place(*p)));
    v.retain(|a| !within.iter().any(|(t, _)| t == a));
    v
}

/// The services people meet, by what they do ("X has stopped", "توقفت خدمة X" are sentences): (beginning of the unit's name, English, Arabic). Many
/// units describe themselves by their own file name, or for administrators.
const SERVICES: &[(&str, &str, &str)] = &[
    ("bluetooth", "Bluetooth", "البلوتوث"),
    ("NetworkManager-wait-online", "Waiting for the network at start", "انتظار الشبكة عند الإقلاع"),
    ("NetworkManager", "The network", "الشبكة"),
    ("wpa_supplicant", "Wi-Fi", "الواي فاي"),
    ("iwd", "Wi-Fi", "الواي فاي"),
    ("systemd-resolved", "Finding internet addresses", "البحث عن عناوين الإنترنت"),
    ("systemd-timesyncd", "Setting the clock", "ضبط الساعة"),
    ("chronyd", "Setting the clock", "ضبط الساعة"),
    ("avahi-daemon", "Finding devices nearby", "العثور على الأجهزة القريبة"),
    ("cups", "Printing", "الطباعة"),
    ("pipewire", "Sound", "الصوت"),
    ("wireplumber", "Sound", "الصوت"),
    ("pulseaudio", "Sound", "الصوت"),
    ("power-profiles-daemon", "The power mode", "وضع الجهاز"),
    ("tuned", "The power mode", "وضع الجهاز"),
    ("ufw", "The firewall", "الجدار الناري"),
    ("firewalld", "The firewall", "الجدار الناري"),
    ("snapper", "Taking snapshots", "اللقطات التلقائية"),
    ("fstrim", "Care of the SSD", "العناية بقرص SSD"),
    ("tailscaled", "Tailscale", "Tailscale"),
    ("docker", "Docker", "Docker"),
    ("libvirtd", "The virtual machine service", "الأجهزة الافتراضية"),
    ("sshd", "Remote login (SSH)", "الدخول عن بُعد (SSH)"),
    ("smb", "Folder sharing", "المجلدات المشاركة"),
    ("nmb", "Folder sharing", "المجلدات المشاركة"),
    ("ananicy-cpp", "Priority for the program in front", "أولوية البرنامج الذي أمامك"),
    ("scx", "The processor's scheduler", "مُجدوِل المعالج"),
    ("keyd", "The Win key", "مفتاح Win"),
    ("fwupd", "The firmware updater", "تحديثات برامج العتاد"),
    ("udisks2", "Opening of USB disks", "فتح أقراص USB"),
    ("lactd", "The graphics card's control", "التحكم بكرت الشاشة"),
    ("plasma-plasmashell", "The desktop", "سطح المكتب"),
    ("plasma-kwin", "The drawing of windows", "النوافذ والمؤثرات"),
    ("plasma-powerdevil", "Power and brightness control", "الطاقة والسطوع"),
    ("xdg-desktop-portal", "The link between apps and the desktop", "ربط التطبيقات بسطح المكتب"),
    ("andalus-shortcuts", "The repair of shortcuts", "إصلاح الاختصارات"),
];

/// What a service is for, in English and Arabic. None: it is not a known one.
pub fn service(unit: &str) -> Option<(&'static str, &'static str)> {
    let fits = |p: &str| unit.strip_prefix(p).is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric()));
    SERVICES.iter().find(|s| fits(s.0)).map(|s| (s.1, s.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(kind: &str, key: &str) -> Entry {
        Entry::new("1", kind, key, None)
    }

    #[test]
    fn a_change_is_called_by_its_setting() {
        crate::data::force_dir(std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data")));
        let all = crate::tweaks::load().unwrap();
        let of = |l: &[Entry]| about(l, &all);
        assert_eq!(of(&[e("kconfig", "kdeglobals|KDE|AnimationDurationFactor")]), [About::Tweak("less-motion".into())]);
        assert_eq!(of(&[e("task", "mangohud-config.sh")]), [About::Tweak("mangohud-config".into())]);
        assert_eq!(of(&[e("file", "/var/lib/andalus/login-screen.conf"), e("file", "/var/lib/plasmalogin/.config/kdeglobals")]), [About::Place(Place::Login)], "two files, one thing");
        assert_eq!(of(&[e("kconfig", "kdeglobals|General|font"), e("kconfig", "kdeglobals|WM|activeFont"), e("keyfile", "~/.config/noctalia/config.toml|shell|font_family")]), [About::Place(Place::Fonts)]);
        assert_eq!(of(&[e("theme", "cursor"), e("gsettings", "org.gnome.desktop.interface|cursor-size")]), [About::Place(Place::Pointer)]);
        assert_eq!(of(&[e("packages", "vlc mpv")]), [About::Packages(vec!["vlc".into(), "mpv".into()])]);
        // each unknown one counts
        assert_eq!(of(&[e("kconfig", "somerc|A|b"), e("kconfig", "somerc|A|c")]), [About::Other("kconfig".into(), "somerc|A|b".into()), About::Other("kconfig".into(), "somerc|A|c".into())]);
    }

    #[test]
    fn a_service_is_called_by_what_it_does() {
        assert_eq!(service("bluetooth.service").map(|s| s.0), Some("Bluetooth"));
        assert_eq!(service("pipewire-pulse.service").map(|s| s.0), Some("Sound"));
        assert_eq!(service("NetworkManager-wait-online.service").map(|s| s.0), Some("Waiting for the network at start"));
        assert_eq!(service("smbios-thing.service"), None, "another word");
        assert_eq!(service("home-made.service"), None);
    }
}
