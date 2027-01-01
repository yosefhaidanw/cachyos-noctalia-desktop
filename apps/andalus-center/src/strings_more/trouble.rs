//! Strings of the Troubleshoot and Game launch options pages (key, English, Arabic). The tools'
//! own names and findings are in data/troubleshoot/manifest.toml.
pub const STRINGS: &[(&str, &str, &str)] = &[
    // ---------------------------------------------------------------- Troubleshoot
    ("ts.details", "Details", "التفاصيل"),
    ("ts.lv_ok", "Fine", "سليم"),
    ("ts.lv_info", "Note", "ملاحظة"),
    ("ts.lv_warn", "Look at this", "يستحق الانتباه"),
    ("ts.lv_fail", "Problem", "مشكلة"),
    ("ts.no_helper", "This fix needs the installed Andalus Center package (its root helper).", "يحتاج هذا الإصلاح إلى حزمة مركز الأندلس المثبّتة (مساعدها بصلاحيات المدير)."),
    ("ts.cancelled", "Cancelled: the password was not given.", "أُلغي: لم تُدخل كلمة المرور."),
    ("ts.failed", "The fix did not finish; see Details.", "لم يكتمل الإصلاح؛ انظر التفاصيل."),
    ("ts.confirm_go", "Go ahead", "متابعة"),
    ("ts.confirm_remove", "Remove", "حذف"),
    ("ts.confirm_none", "Nothing is selected.", "لم يُختر أي شيء."),
    ("ts.pw_note", "Your password is asked next.", "ستُطلب كلمة المرور بعد ذلك."),
    ("ts.install_note", "The system is only updated first if this PC needs that for it. Then it takes a few minutes.", "لا يُحدَّث النظام أولًا إلا إذا لزم ذلك هذا الحاسوب، وعندها يستغرق الأمر بضع دقائق."),
    // ---------------------------------------------------------------- Game launch options
    ("lo.copy", "Copy", "نسخ"),
    // builder options
    ("lo.o_wayland", "Native Wayland", "Wayland الأصلي"),
    ("lo.o_wayland_d", "Runs the game without XWayland; HDR turns it on too", "يشغّل اللعبة دون XWayland؛ ويفعّله HDR أيضًا"),
    ("lo.o_fsr4", "FSR 4 upgrade", "الترقية إلى FSR 4"),
    ("lo.o_dlss", "DLSS upgrade", "ترقية DLSS"),
    ("lo.o_dlss_d", "Games use the newest DLSS files", "تستعمل الألعاب أحدث ملفات DLSS"),
    ("lo.o_fsr1", "FSR 1 upscaling", "التكبير عبر FSR 1"),
    ("lo.o_fsr1_d", "Set a lower resolution in the game; it is sharpened up", "اختر دقة أقل في اللعبة وتُكبَّر بوضوح"),
    ("lo.o_cache", "Per-game shader cache", "ذاكرة ظلال لكل لعبة"),
    ("lo.o_cache_d", "Keeps shaders next to the game", "يحفظ الظلال بجانب اللعبة"),
    // ready lines
    // MangoHud
    ("lo.k_toggle", "Show or hide", "إظهار أو إخفاء"),
    ("lo.k_position", "Move to another corner", "النقل إلى زاوية أخرى"),
    ("lo.k_limit", "Switch the frame limit", "تبديل حد الإطارات"),
    ("lo.k_log", "Start or stop a log", "بدء السجل أو إيقافه"),
    ("lo.k_reload", "Reload the settings", "إعادة تحميل الإعدادات"),
];
