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
    ("profx.export_d", "Save your apps and settings to a file.", "احفظ تطبيقاتك وإعداداتك في ملف."),
    ("profx.done_export_d", "Save what you just set up as a profile file, to set up another PC the same way.", "احفظ ما جهّزته الآن في ملف شخصي لتجهيز حاسوب آخر بالطريقة نفسها."),
    ("profx.saved", "Profile saved", "حُفظ الملف الشخصي"),
    ("profx.saved_d", "To use it on another PC, copy the file there (USB stick, cloud, LocalSend), open Andalus Center → Profiles → Import a profile.", "لاستخدامه على حاسوب آخر، انسخ الملف إليه (ذاكرة USB أو التخزين السحابي أو LocalSend)، ثم افتح Andalus Center ← الملفات الشخصية ← استيراد ملف شخصي."),
    ("profx.open_folder", "Open folder", "فتح المجلد"),
    ("profx.file_note", "Andalus Center profile: open it in Andalus Center -> Profiles -> Import a profile.", "ملف شخصي من Andalus Center: افتحه من Andalus Center ← الملفات الشخصية ← استيراد ملف شخصي."),
    ("profx.file_note2", "Or on the command line: andalus plan <this file>", "أو من سطر الأوامر: andalus plan <هذا الملف>"),
];
