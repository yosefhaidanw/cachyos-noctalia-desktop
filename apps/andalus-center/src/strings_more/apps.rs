//! Strings added for the apps work (same format as strings.rs: key, English, Arabic).
pub const STRINGS: &[(&str, &str, &str)] = &[
    // the Andalus choice (Apps, Gaming, System, Desktop)
    ("preset.andalus", "Andalus apps", "تطبيقات أندلس"),
    // default apps by role
    ("roles.title", "Default apps", "التطبيقات الافتراضية"),
    // review
    ("rev.why_you", "You chose to remove it", "اخترت إزالته"),
    ("rev.default_kept", "Stays installed, no longer the default: {}", "يبقى مثبّتًا دون أن يكون افتراضيًا: {}"),
    // Steam launch option
    // profiles: where an export goes and what it is for
    ("profx.done_export_d", "As one small file, to set up another PC the same way.", "في ملف صغير، لتجهيز حاسوب آخر بالطريقة نفسها."),
    ("profx.saved", "Your setup is saved", "حُفظ إعدادك"),
    ("profx.saved_d", "On the other PC open Andalus Center, “Updates & undo”, “Take my setup along”, and press “Open a setup file…”.", "على الحاسوب الآخر افتح مركز أندلس، ثم «التحديثات والتراجع»، ثم «نقل إعداداتي»، واضغط «افتح ملف إعداد…»."),
    ("profx.open_folder", "Open folder", "فتح المجلد"),
    ("profx.file_note", "A setup from Andalus Center. To open it: Updates & undo > Take my setup along > Open a setup file", "إعداد من مركز أندلس. لفتحه: التحديثات والتراجع ← نقل إعداداتي ← افتح ملف إعداد"),
    ("profx.file_note2", "Or on the command line: andalus plan <this file>", "أو من سطر الأوامر: andalus plan <هذا الملف>"),
];
