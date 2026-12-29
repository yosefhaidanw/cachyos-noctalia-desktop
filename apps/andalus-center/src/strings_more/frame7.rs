//! Strings of the frame (rail, tabs, the bar for what waits, search) and of Andalus's own settings.
//! Same format as strings.rs (key, English, Arabic). `<name>_s`: a place's or a part's name where the
//! whole one has no room.
pub const STRINGS: &[(&str, &str, &str)] = &[
    ("fr.back_to", "Back to {}", "رجوع إلى {}"),
    ("ev.mouse_tab_s", "Mouse", "الفأرة"),
    ("ev.night_s", "Night", "الليل"),
    ("dev.keyboard_s", "Keyboard", "المفاتيح"),
    // the rail
    ("or.network_s", "Network", "الشبكة"),
    ("or.undo_s", "Updates", "التحديثات"),
    ("or.settings_s", "Settings", "الإعدادات"),
    // the tabs
    ("or.get_s", "Get", "تثبيت"),
    ("or.defaults_s", "Defaults", "الافتراضية"),
    ("or.startup_s", "Startup", "بدء التشغيل"),
    ("or.windows_s", "From Windows", "من ويندوز"),
    ("or.taskbar_s", "Taskbar", "الشريط"),
    ("or.icons_s", "Icons", "الأيقونات"),
    ("or.fonts_s", "Text", "النص"),
    ("or.effects_s", "Motion", "الحركة"),
    ("or.inside_s", "Apps", "التطبيقات"),
    ("or.login_s", "Sign-in", "الدخول"),
    ("or.access_s", "Easier", "السهولة"),
    ("or.whole_s", "All", "الكل"),
    ("or.phone_s", "Phone", "الهاتف"),
    ("or.gaming_s", "Settings", "الإعدادات"),
    ("or.heat_s", "Heat", "الحرارة"),
    ("or.power_s", "Power", "الطاقة"),
    ("or.copies_s", "Backups", "النسخ"),
    ("or.setups_s", "My setup", "إعداداتي"),
    ("or.symptom_s", "What is wrong?", "ما الذي لا يعمل؟"),
    ("or.report_s", "Report", "تقرير"),
    ("or.map_s", "Where is it?", "أين أجده؟"),
];
