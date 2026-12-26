//! What KDE's own System Settings do and this app does not, for the search: printers, users, Wi-Fi, …
//! Only pages that are installed here are found, they stand under our own results, and what has a
//! place in this app is not among them. A page is opened by its id from this list, never by
//! something that was typed.
use crate::studio::Studio;
use crate::widgets;
use std::path::PathBuf;
use std::rc::Rc;

/// The page name of these results (it is no page of the window).
pub const PLACE: &str = "kde";

pub struct Page {
    pub id: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
    /// what people call it, those who come from Windows too
    words: &'static str,
}

const fn page(id: &'static str, en: &'static str, ar: &'static str, words: &'static str) -> Page {
    Page { id, en, ar, words }
}

/// The ids are those of Plasma 6.8 (the two that are not on every PC: print-manager's
/// kcm_printer_manager and flatpak-kcm's kcm_app-permissions).
pub const PAGES: &[Page] = &[
    page("kcm_networkmanagement", "Wi-Fi and networks", "الواي فاي والشبكات", "wifi wi-fi wlan lan ethernet internet connect password vpn dns ip address hotspot adapter واي فاي انترنت شبكة اتصال كلمة المرور في بي ان"),
    page("kcm_bluetooth", "Bluetooth devices", "أجهزة البلوتوث", "bluetooth pair pairing headphones headset earbuds connect اقتران سماعة ربط بلوتوث"),
    page("kcm_printer_manager", "Printers", "الطابعات", "printer print scanner default printer add printer queue طابعة طباعة الطابعة الافتراضية إضافة طابعة"),
    page("kcm_users", "Users and password", "المستخدمون وكلمة المرور", "users accounts account family password picture avatar admin login sign-in options حسابات المستخدمين حساب صورة كلمة السر تغيير كلمة المرور"),
    page("kcm_clock", "Date and time", "التاريخ والوقت", "date time clock time zone timezone 24 hour تاريخ وقت ساعة المنطقة الزمنية التوقيت"),
    page("kcm_regionandlang", "Language and formats", "اللغة والتنسيقات", "language region formats currency numbers calendar system language locale لغة النظام المنطقة عملة أرقام تقويم"),
    page("kcm_notifications", "Notifications", "الإشعارات", "notifications do not disturb focus assist alerts popups action center إشعارات تنبيهات عدم الإزعاج التركيز"),
    page("kcm_pulseaudio", "Sound devices and volume", "أجهزة الصوت ومستواه", "sound volume output input speakers headphones microphone mixer صوت سماعات ميكروفون مستوى الصوت"),
    page("kcm_mouse", "Mouse speed", "سرعة الفأرة", "mouse pointer speed acceleration scroll left handed ماوس فأرة سرعة المؤشر تمرير أعسر"),
    page("kcm_touchpad", "Touchpad", "لوحة اللمس", "touchpad trackpad tap to click gestures scroll تاتش باد نقر إيماءات تمرير"),
    page("kcm_tablet", "Drawing tablet", "لوح الرسم", "drawing tablet pen stylus wacom huion لوح رسم قلم واكوم"),
    page("kcm_componentchooser", "Default apps", "التطبيقات الافتراضية", "default apps programs browser mail standard تطبيقات افتراضية المتصفح الافتراضي البريد"),
    page("kcm_filetypes", "Which app opens which file", "أي تطبيق يفتح أي ملف", "file types associations open with extension أنواع الملفات فتح بواسطة امتداد"),
    page("kcm_keys", "All keyboard shortcuts", "كل اختصارات لوحة المفاتيح", "shortcuts hotkeys custom shortcut keys اختصارات اختصار مخصص"),
    page("kcm_screenlocker", "Screen lock", "قفل الشاشة", "lock screen timeout password after sleep قفل الشاشة مهلة كلمة المرور"),
    page("kcm_powerdevilprofilesconfig", "Sleep and screen-off times", "أوقات السكون وإطفاء الشاشة", "power sleep suspend screen off dim lid power button energy طاقة سكون إطفاء الشاشة غطاء زر الطاقة"),
    page("kcm_nightlight", "Night light", "الإضاءة الليلية", "night light blue light warm eyes redshift flux ضوء ليلي ضوء أزرق راحة العين"),
    page("kcm_kwin_virtualdesktops", "Virtual desktops", "أسطح المكتب الافتراضية", "virtual desktops workspaces task view أسطح مكتب متعددة مساحات العمل"),
    page("kcm_kaccounts", "Online accounts", "الحسابات على الإنترنت", "online accounts google nextcloud email calendar cloud حسابات جوجل بريد تقويم سحابة"),
    page("kcm_app-permissions", "App permissions (Flatpak)", "أذونات التطبيقات (Flatpak)", "app permissions privacy camera files flatpak flatseal أذونات صلاحيات خصوصية تطبيقات"),
    page("kcm_firewall", "Firewall rules", "قواعد الجدار الناري", "firewall ports rules allow block defender جدار ناري منافذ قواعد سماح حظر"),
    page("kcm_proxy", "Proxy", "الوكيل (البروكسي)", "proxy server بروكسي وكيل"),
    page("kcm_mobile_hotspot", "Mobile hotspot", "نقطة اتصال", "hotspot share internet tethering مشاركة الإنترنت هوتسبوت نقطة اتصال"),
    page("kcm_kwallet", "Saved passwords (KDE Wallet)", "كلمات المرور المحفوظة (محفظة KDE)", "wallet keyring credential manager saved passwords محفظة كلمات مرور محفوظة"),
    page("kcm_access", "Screen reader and magnifier keys", "قارئ الشاشة ومفاتيح المساعدة", "accessibility screen reader orca narrator slow keys bounce keys visual bell إتاحة وصول قارئ الشاشة ناطق"),
];

impl Page {
    /// Its names in both languages; and the further words with the name KDE itself gives it.
    pub fn names(&self) -> String {
        format!("{}\n{}", self.en, self.ar)
    }

    pub fn words(&self, kde: &str) -> String {
        format!("{} {kde} kde system settings control panel إعدادات النظام لوحة التحكم", self.words)
    }

    pub fn title(&self) -> &'static str {
        if crate::i18n::is_arabic() { self.ar } else { self.en }
    }
}

/// Those that are installed, each with KDE's own names for it.
fn found(dirs: &[PathBuf], touchpad: bool) -> Vec<(&'static Page, String)> {
    let one = |p: &'static Page| {
        if p.id == "kcm_touchpad" && !touchpad {
            return None;
        }
        // (the first folder that has the file counts)
        let t = dirs.iter().find_map(|d| std::fs::read_to_string(d.join("applications").join(format!("{}.desktop", p.id))).ok())?;
        let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)).map(str::trim);
        let opens = get("Exec=") == Some(format!("systemsettings {}", p.id).as_str());
        (opens && get("Hidden=") != Some("true")).then(|| (p, [get("Name="), get("Name[ar]=")].into_iter().flatten().collect::<Vec<_>>().join(" ")))
    };
    PAGES.iter().filter_map(one).collect()
}

/// On this PC. Reads some small files: not for the window's thread.
pub fn here() -> Vec<(&'static Page, String)> {
    if !andalus_core::system::have("systemsettings") {
        return vec![];
    }
    let touchpad = std::fs::read_to_string("/proc/bus/input/devices").is_ok_and(|t| t.to_lowercase().contains("touchpad"));
    found(&gtk::glib::system_data_dirs(), touchpad)
}

/// Open one of them, by its id in the list.
pub fn open(st: &Rc<Studio>, id: &str) {
    if let Some(p) = PAGES.iter().find(|p| p.id == id) {
        widgets::launch_with(st, "systemsettings", &[p.id]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pages of a CachyOS with Plasma 6.8.4: "id|what its desktop file starts".
    const INSTALLED: &str = include_str!("kdepages.txt");

    #[test]
    fn every_id_is_a_page_of_plasma() {
        let there: Vec<&str> = INSTALLED.lines().filter_map(|l| l.split_once('|')).filter(|(id, exec)| *exec == format!("systemsettings {id}")).map(|(id, _)| id).collect();
        assert!(there.len() > 60);
        let missing: Vec<&str> = PAGES.iter().map(|p| p.id).filter(|id| !there.contains(id)).collect();
        // (packages of their own; read from their source)
        assert_eq!(missing, ["kcm_printer_manager", "kcm_app-permissions"]);
        let mut ids: Vec<&str> = PAGES.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), PAGES.len(), "one twice");
        assert!(ids.iter().all(|i| i.starts_with("kcm_") && i.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))));
    }

    /// What the window has a page for is not sent to KDE.
    #[test]
    fn nothing_we_have_ourselves() {
        for own in ["kcm_kscreen", "kcm_keyboard", "kcm_colors", "kcm_icons", "kcm_fonts", "kcm_cursortheme", "kcm_kwindecoration", "kcm_autostart", "kcm_plasmalogin", "kcm_plymouth", "kcm_lookandfeel", "kcm_wallpaper", "kcm_animations"] {
            assert!(PAGES.iter().all(|p| p.id != own), "{own}");
        }
    }

    #[test]
    fn only_what_is_installed_and_opens_that_page() {
        let d = std::env::temp_dir().join(format!("andalus-kde-{}", std::process::id()));
        let a = d.join("applications");
        std::fs::create_dir_all(&a).unwrap();
        let put = |id: &str, t: &str| std::fs::write(a.join(format!("{id}.desktop")), t).unwrap();
        put("kcm_users", "[Desktop Entry]\nExec=systemsettings kcm_users\nName=Users\nName[ar]=المستخدمين\n");
        put("kcm_clock", "[Desktop Entry]\nExec=sh -c evil\nName=Date\n");
        put("kcm_proxy", "[Desktop Entry]\nExec=systemsettings kcm_proxy\nHidden=true\nName=Proxy\n");
        put("kcm_touchpad", "[Desktop Entry]\nExec=systemsettings kcm_touchpad\nName=Touchpad\n");
        put("kcm_other", "[Desktop Entry]\nExec=systemsettings kcm_other\nName=Other\n");
        let ids = |t: bool| found(std::slice::from_ref(&d), t).iter().map(|(p, n)| (p.id, n.clone())).collect::<Vec<_>>();
        assert_eq!(ids(false), [("kcm_users", "Users المستخدمين".to_string())]);
        assert_eq!(ids(true).len(), 2);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
