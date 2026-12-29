//! Strings of Sound, Bluetooth, what is connected now, and printers. (key, English, Arabic).
use super::plural::Plural;

pub const STRINGS: &[(&str, &str, &str)] = &[
    // the volume (dial.rs)
    ("so.volume_of", "Volume, {}", "مستوى الصوت، {}"),
    ("so.mute", "Mute", "كتم الصوت"),
    ("so.unmute", "Unmute", "إلغاء الكتم"),
    ("so.muted", "Muted", "مكتوم"),
    ("so.loud", "Louder than normal: may crackle.", "أعلى من المعتاد، وقد يتشوّش الصوت."),
    ("so.loud_back", "Back to 100%", "العودة إلى 100٪"),
];

pub const PLURALS: &[Plural] = &[];
