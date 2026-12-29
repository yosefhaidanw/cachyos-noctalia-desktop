//! Strings of the home page since the pool (pages/home.rs): key, English, Arabic; and its counted texts.
use super::plural::Plural;

pub const STRINGS: &[(&str, &str, &str)] = &[
    ("h7.repair", "Repair", "أصلحها"),
    ("h7.now", "Now", "الآن"),
    ("h7.minutes", "In use, last two minutes", "المستخدم في آخر دقيقتين"),
    ("h7.hand", "At hand", "في متناولك"),
    ("h7.lately", "Lately", "في الأيام الأخيرة"),
    ("h7.disk", "Disk", "القرص"),
    // a temperature and what it means: "64 °C, normal"
    ("h7.two", "{}, {}", "\u{200f}{}، {}"),
    ("h7.normal", "normal", "طبيعية"),
    ("h7.warm", "warm", "دافئة"),
    ("h7.hot", "very hot", "ساخنة جدًا"),
    ("h7.free", "{} free", "\u{200f}{} متاحة"),
    ("h7.offer", "You may like", "قد يعجبك"),
    ("h7.never", "Not checked for updates here yet", "لم نفحص التحديثات من هنا بعد"),
    ("h7.restart", "Restart to finish the last update", "أعد التشغيل لإكمال آخر تحديث"),
    ("h7.restart_d", "Until then a new device may not work", "قد لا يعمل جهاز جديد قبل ذلك"),
    ("h7.left_h", "{} h left", "بقي {} ساعة"),
    ("h7.left_m", "{} min left", "بقي {} دقيقة"),
];

pub const PLURALS: &[Plural] = &[(
    "h7.needs",
    ["One thing needs you", "{n} things need you"],
    ["لا شيء ينتظرك", "أمر واحد يحتاج إليك", "أمران يحتاجان إليك", "{n} أمور تحتاج إليك", "{n} أمرًا يحتاج إليك", "{n} أمر يحتاج إليك"],
)];
