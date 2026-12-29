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
    // in short, for Home (glance.rs)
    ("gl7.sound", "{}, {}", "\u{200f}{}، {}"),
    ("gl7.no_sound", "No speakers found", "لا توجد سماعات"),
    ("gl7.off", "Off", "مطفأ"),
    ("gl7.unconnected", "Nothing connected", "لا شيء متصل"),
    ("gl7.stopped", "{} has stopped", "توقفت {}"),
    // what the sound comes from, where the device has no name of its own
    ("so.p_screen", "Screen or TV", "شاشة أو تلفاز"),
    ("so.p_speakers", "Built-in speakers", "سماعات الجهاز"),
    ("so.p_headphones", "Headphones", "سماعات الرأس"),
    ("so.p_line", "Speakers in the socket", "سماعات موصولة بالمنفذ"),
    ("so.p_digital", "Digital output", "مخرج رقمي"),
    ("so.p_mic", "Microphone", "ميكروفون"),
    ("so.p_mic_front", "Microphone at the front", "الميكروفون الأمامي"),
    ("so.p_mic_back", "Microphone at the back", "الميكروفون الخلفي"),
    ("so.p_line_in", "Sound from another device", "صوت من جهاز آخر"),
    ("so.p_other", "Sound device", "جهاز صوت"),
    // what is connected (pages/gear.rs)
    ("gr.pad", "It works without an app. Steam can change what its buttons do.", "تعمل بلا تطبيق، ويمكنك تغيير عمل أزرارها من Steam."),
    ("gr.c_driver", "More of its settings, such as speed. Needs a driver of its own", "إعدادات أكثر مثل السرعة، ويحتاج إلى تعريف خاص به"),
    ("gr.c_keys_lights", "What its buttons do, and its lights. Needs a service of its own", "عمل الأزرار والإضاءة، ويحتاج إلى خدمة خاصة به"),
];

pub const PLURALS: &[Plural] = &[
    ("gl7.connected", ["1 connected", "{n} connected"], ["لا شيء متصل", "جهاز واحد متصل", "جهازان متصلان", "{n} أجهزة متصلة", "{n} جهازًا متصلًا", "{n} جهاز متصل"]),
    ("gl7.waiting", ["1 print job waits", "{n} print jobs wait"], ["لا شيء ينتظر الطباعة", "مستند واحد ينتظر الطباعة", "مستندان ينتظران الطباعة", "{n} مستندات تنتظر الطباعة", "{n} مستندًا ينتظر الطباعة", "{n} مستند ينتظر الطباعة"]),
];
