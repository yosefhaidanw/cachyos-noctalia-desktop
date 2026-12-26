//! Strings added in the look QA pass (docs/14 M7): History's names for the look's journal kinds
//! (same format as strings.rs: key, English, Arabic).
pub const STRINGS: &[(&str, &str, &str)] = &[
    ("hist.k_gsettings", "GTK setting", "إعداد GTK"),
    ("hist.k_keyfile", "Setting in a file", "إعداد في ملف"),
    ("hist.k_theme", "Theme", "سمة"),
    ("hist.k_plymouth", "Boot splash", "شاشة الإقلاع"),
    ("hist.k_webapp", "Web app", "تطبيق ويب"),
    // what Undo puts back
    ("hist.u_restore", "its copy from before", "نسخته السابقة"),
    ("hist.u_remove", "removed (it did not exist before)", "يُحذف (لم يكن موجودًا من قبل)"),
    ("hist.u_unset", "unset (the default)", "غير مضبوط (الافتراضي)"),
    ("hist.u_task", "as it was before", "كما كان من قبل"),
    ("hist.undone", "Undone", "تم التراجع عنه"),
];
