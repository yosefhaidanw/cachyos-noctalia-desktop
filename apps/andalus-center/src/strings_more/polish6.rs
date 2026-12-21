//! Strings for the polish pass after the design review: same format as strings.rs
//! (key, English, Arabic).
pub const STRINGS: &[(&str, &str, &str)] = &[
    // Review: one count for settings, the same one Done uses
    ("p6.incl_defaults", "incl. default apps", "مع التطبيقات الافتراضية"),
    ("p6.tech_settings", "Settings, step by step ({})", "الإعدادات خطوة بخطوة ({})"),
    ("p6.tech_settings_d", "What each setting changes: services, files and keys. A lock means it needs your password.", "ما يغيّره كل إعداد: الخدمات والملفات والمفاتيح. القفل يعني أنه يحتاج كلمة مرورك."),
    // the categories' full names (tile tooltips and the opened category's heading)
    ("catf.browsers", "Browsers", "المتصفحات"),
    ("catf.communication", "Communication", "التواصل"),
    ("catf.office", "Office & Productivity", "المكتب والإنتاجية"),
    ("catf.notes", "Notes, Tasks & Knowledge", "الملاحظات والمهام والمعرفة"),
    ("catf.desktop", "Desktop Defaults", "تطبيقات سطح المكتب الأساسية"),
    ("catf.archive", "Archive Tools", "أدوات الأرشفة"),
    ("catf.media", "Media Playback & Music", "تشغيل الوسائط والموسيقى"),
    ("catf.production", "Video & Audio Production", "إنتاج الفيديو والصوت"),
    ("catf.graphics", "Graphics & Photo", "الرسوميات والصور"),
    ("catf.cad", "CAD, 3D Printing & Electronics", "التصميم الهندسي والطباعة ثلاثية الأبعاد والإلكترونيات"),
    ("catf.gaming", "Gaming - Launchers & Compatibility", "الألعاب - المشغّلات والتوافق"),
    ("catf.gaming-tools", "Gaming - Performance & Overlays", "الألعاب - الأداء وواجهات المراقبة"),
    ("catf.emulators", "Emulators", "المحاكيات"),
    ("catf.hardware", "Hardware, GPU & Peripherals", "العتاد وبطاقات الرسوميات والملحقات"),
    ("catf.development", "Development", "التطوير"),
    ("catf.terminal", "Terminal & CLI", "الطرفية وسطر الأوامر"),
    ("catf.system", "System Utilities", "أدوات النظام"),
    ("catf.security", "Security & Privacy", "الأمان والخصوصية"),
    ("catf.sync", "Downloads, Sharing & Sync", "التنزيل والمشاركة والمزامنة"),
    ("catf.fonts", "Fonts", "الخطوط"),
    ("catf.theming", "Theming", "السمات والمظهر"),
    ("catf.virtualization", "Virtualization & Remote", "المحاكاة الافتراضية والوصول البعيد"),
    ("catf.education", "Education & Science", "التعليم والعلوم"),
    ("catf.ai", "AI Tools", "أدوات الذكاء الاصطناعي"),
    // Done with nothing done
    ("p6.done_none_d", "Your PC is as it was. Pick apps or settings, then review them here.", "حاسوبك كما كان. اختر تطبيقات أو إعدادات ثم راجعها هنا."),
    ("p6.done_to_review", "Back to Review", "العودة إلى المراجعة"),
    // Tweaks: what "Apply recommended" really does here
    ("p6.rec_checking", "Checking what is left to do…", "جارٍ التحقق مما بقي…"),
    ("p6.rec_not_here", "Not possible on this PC: {}", "غير ممكن على هذا الحاسوب: {}"),
    ("p6.n_of_applied", "{} of {} applied", "{} من {} مطبّقة"),
    ("p6.all_applied_here", "Everything here is applied.", "كل ما هنا مطبّق."),
    ("p6.applied_tip", "Already applied on this PC", "مطبّق على هذا الحاسوب"),
    // Desktop look presets: what each feels like (the ingredients are in the card's tooltip)
    ("pdesc.andalus", "The reference look: calm dark, Windows-style buttons.", "المظهر المرجعي: داكن هادئ وأزرار على طريقة ويندوز."),
    ("pdesc.windows", "Familiar if you come from Windows.", "مألوف لمن يأتي من ويندوز."),
    ("pdesc.macos", "Coloured round buttons, translucent panels.", "أزرار دائرية ملوّنة ولوحات شفافة."),
    ("pdesc.kde", "Plain Plasma, the way back.", "Plasma كما هو، طريق العودة."),
    ("pdesc.keep", "Leave the look as it is now.", "اترك المظهر كما هو الآن."),
    ("p6.community_tip", "Made by the community, not by KDE or Andalus.", "من صنع المجتمع، لا من KDE ولا من أندلس."),
];
