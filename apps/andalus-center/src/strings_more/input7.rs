//! Strings of Screens, Night light, Keyboard and Mouse. Same format as strings.rs (key, English,
//! Arabic).

pub const STRINGS: &[(&str, &str, &str)] = &[
    ("in.k_langkeys", "Key to switch the language", "مفتاح تبديل اللغة"),
    ("in.on", "on", "يعمل"),
    ("in.off", "off", "متوقف"),
    ("in.old_way", "Alt + Shift + Tab switches too. Turn it off and on to end that.", "يبدّل أيضًا مع Alt + Shift + Tab. أوقفه ثم شغّله لينتهي ذلك."),
    // night light: the day
    ("in.now", "now {}", "الآن {}"),
    ("in.day_sun", "Sunset {}, sunrise {}", "الغروب {}، الشروق {}"),
    ("in.day_warm", "The screen is warm from {} to {}", "الشاشة دافئة من {} إلى {}"),
    ("in.day_would", "Off. It would be warm from {} to {}", "متوقفة. لو شغّلتها لكان الدفء من {} إلى {}"),
    ("in.day_all", "The screen is warm all day", "الشاشة دافئة طوال اليوم"),
    // mouse: try it
    ("in.try_page", "A page to scroll", "صفحة للتمرير"),
    ("in.try_scroll", "Scroll here", "مرّر هنا"),
    ("in.press", "Press here", "اضغط هنا"),
    ("in.click", "Click", "نقرة"),
    ("in.double", "Double-click", "نقر مزدوج"),
    ("in.apart", "Two clicks, {} s apart", "نقرتان بينهما {} ثانية"),
    ("in.right", "Right click", "نقر أيمن"),
    ("in.middle", "Middle click", "نقر أوسط"),
    ("in.other", "Another button", "زر آخر"),
    ("in.more_time", "More time for it", "وقت أطول لها"),
    ("in.for_mouse", "This is for the mouse", "هذا الحقل للفأرة"),
];

pub const PLURALS: &[super::plural::Plural] = &[
    ("in.lines", ["1 line", "{n} lines"], ["لا أسطر", "سطر واحد", "سطران", "{n} أسطر", "{n} سطرًا", "{n} سطر"]),
];
