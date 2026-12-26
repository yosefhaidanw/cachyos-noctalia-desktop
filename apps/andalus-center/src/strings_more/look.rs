//! Strings of the Look step and the Desktop look page (docs/14 §5, §8), and of the look part of
//! the Review page (same format as strings.rs: key, English, Arabic). The names of sections,
//! groups, presets and options come from data/appearance and data/i18n/ar/appearance.toml.
pub const STRINGS: &[(&str, &str, &str)] = &[
    ("page.look", "Look", "المظهر"),
    // the page
    ("look.reading", "Reading the current look…", "جارٍ قراءة المظهر الحالي…"),
    ("look.error", "The look could not be read: {}", "تعذّرت قراءة المظهر: {}"),
    ("look.unsupported", "Not supported on this system yet", "غير مدعوم على هذا النظام بعد"),
    ("look.unsupported_d", "Andalus Center sets the desktop look on Arch-based systems: CachyOS, Arch and their derivatives.", "يضبط مركز أندلس مظهر سطح المكتب على الأنظمة المبنية على Arch: ‏CachyOS وArch والتوزيعات المشتقة منهما."),
    ("look.kde_hidden_d", "Window decorations, application style, colours and effects are hidden on this desktop ({} groups). Fonts, icons, the pointer and GTK apps work here.", "زخرفة النوافذ ونمط التطبيقات والألوان والمؤثرات مخفية على سطح المكتب هذا ({} مجموعات). أما الخطوط والأيقونات والمؤشر وتطبيقات GTK فتعمل هنا."),
    // presets
    ("look.bundle_d", "It is chosen on the Desktop step. What you pick here replaces its parts.", "إنه مختار في خطوة سطح المكتب، وما تختاره هنا يحلّ محلّ أجزائه."),
    // groups and options
    ("look.set_by_hand", "Custom: {}", "مخصّص: {}"),
    ("look.undo_tip", "Put back what this part was before the change of {}", "أعِد هذا الجزء إلى ما كان عليه قبل تغيير {}"),
    ("look.preview_later", "Preview after installing", "تظهر المعاينة بعد التثبيت"),
    ("look.unavailable", "Not available on this desktop", "غير متاح على سطح المكتب هذا"),
    // Review
    ("rev.look_pkgs", "needs {}", "يتطلّب {}"),
    ("rev.look_now", "Now: {}", "الآن: {}"),
    ("look.b_system", "Needs your password", "يتطلّب كلمة المرور"),
    ("look.b_slow", "Takes about a minute", "يستغرق نحو دقيقة"),
    ("look.apply_again", "Apply again", "تطبيق مجددًا"),
    ("look.save", "Save my look…", "حفظ مظهري…"),
    ("look.save_d", "Writes the option in effect in every part to a file, to keep or to use on another PC.", "يكتب الخيار المعمول به في كل جزء إلى ملف، لتحتفظ به أو تستخدمه على حاسوب آخر."),
    ("look.load", "Load a look…", "تحميل مظهر…"),
    ("look.load_d", "Reads a saved look and shows what would change before anything is applied.", "يقرأ مظهرًا محفوظًا ويعرض ما سيتغيّر قبل تطبيق أي شيء."),
    ("look.filter", "Andalus look (*.toml)", "مظهر أندلس (*.toml)"),
    ("look.saved", "Look saved", "حُفظ المظهر"),
    ("look.same", "Your desktop already looks like this", "سطح مكتبك على هذا المظهر أصلًا"),
    ("look.newer", "This look file is from a newer version of Andalus", "ملف المظهر هذا من إصدار أحدث من أندلس"),
    ("look.empty", "This look file picks nothing", "ملف المظهر هذا لا يختار شيئًا"),
    ("look.bad_file", "Not an Andalus look file: {}", "ليس ملف مظهر من أندلس: {}"),
    ("look.skipped", "Skipped unknown options: {}", "تُخطّيت خيارات غير معروفة: {}"),
    ("rev.look_partly", "Partly set already", "مضبوط جزئيًّا من قبل"),
    ("look.not_here", "Not available here yet", "غير متاح هنا بعد"),
    ("look.bar_later", "The Andalus desktop you chose brings its floating taskbar. Once it is set up, the other styles can be chosen here.", "سطح مكتب أندلس الذي اخترته يأتي بشريطه العائم. بعد إعداده يمكنك اختيار الأنماط الأخرى من هنا."),
    ("look.unmet", "Parts of your last look that did not take effect", "أجزاء من مظهرك الأخير لم تأخذ مفعولها"),
    ("lk.t_taskbar", "Taskbar", "شريط المهام"),
    ("lk.t_files", "Files", "الملفات"),
];
