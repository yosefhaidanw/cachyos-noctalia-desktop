//! Strings of the System page, its sections, tweak conditions and the driver checks (same format as
//! strings.rs: key, English, Arabic).
pub const STRINGS: &[(&str, &str, &str)] = &[
    // the System page
    ("sys.sub2", "Speed, safety and start-up. What is already in place is marked.", "السرعة والأمان والإقلاع. ما هو مطبَّق مسبقًا مُعلَّم."),
    ("sys.summary", "{} of {} in place on this PC", "{} من {} مطبَّقة على هذا الحاسوب"),
    // sections (tweak categories by id): a title and a one-line subtitle
    ("tsec.performance", "Power & Performance", "الطاقة والأداء"),
    ("tsec.performance.d", "How hard the processor and graphics card work, and which programs come first.", "مدى جهد المعالج وبطاقة الرسوميات، وأيّ البرامج تحظى بالأولوية."),
    ("tsec.security", "Security & Network", "الأمان والشبكة"),
    ("tsec.security.d", "What may reach this PC from the network, and what may not.", "ما يُسمح له بالوصول إلى هذا الحاسوب من الشبكة، وما لا يُسمح له."),
    ("tsec.devices", "Devices", "الأجهزة"),
    ("tsec.devices.d", "Wireless accessories such as headphones, controllers and mice.", "الملحقات اللاسلكية مثل السماعات ويدَي التحكم والفأرات."),
    ("tsec.maintenance", "Startup & Maintenance", "بدء التشغيل والصيانة"),
    ("tsec.maintenance.d", "What opens at login, and housekeeping that frees space.", "ما يُفتح عند تسجيل الدخول، وأعمال تنظيف تحرّر المساحة."),
    ("tsec.drivers", "Drivers", "التعريفات"),
    ("tsec.drivers.d", "The driver profile CachyOS's chwd picks for your graphics card.", "ملف التعريف الذي تختاره أداة chwd من CachyOS لبطاقة الرسوميات."),
    ("tsec.gaming", "Gaming", "الألعاب"),
    ("tsec.gaming.d", "Wine and Proton, the in-game overlay and GPU control.", "Wine وProton، وطبقة المعلومات داخل اللعبة، والتحكم في بطاقة الرسوميات."),
    ("tsec.browser", "Brave browser", "متصفح Brave"),
    ("tsec.browser.d", "A quieter, more private Brave: a browser policy and profile settings.", "متصفح Brave أهدأ وأكثر خصوصية: سياسة للمتصفح وإعدادات للملف الشخصي."),
    ("tsec.desktop", "Desktop", "سطح المكتب"),
    ("tsec.desktop.d", "The Andalus desktop and its single parts.", "سطح مكتب أندلس وأجزاؤه منفردة."),
    ("tcat.devices", "Devices", "الأجهزة"),
    ("tcat.browser", "Brave browser", "متصفح Brave"),
    ("tcat.drivers", "Drivers", "التعريفات"),
    // the CPU scheduler row (read-only: the choice is CachyOS Kernel Manager's)
    ("sys.sched", "CPU scheduler", "مُجدوِل المعالج"),
    ("sys.sched_on", "{} is running. Change it in Kernel Manager.", "يعمل {} الآن. يمكن تغييره من «مدير النواة»."),
    ("sys.sched_off", "The standard scheduler is in use. Advanced: pick another one in Kernel Manager.", "يُستخدم المُجدوِل القياسي. متقدّم: اختر مُجدولًا آخر من «مدير النواة»."),
    ("sys.sched_open", "Kernel Manager", "مدير النواة"),
    // why a setting is not available here (tweak conditions, data/tweaks only_if)
    ("cond.not-laptop", "Desktop PCs only: a laptop keeps its balanced profile", "لأجهزة سطح المكتب فقط: يحتفظ الحاسوب المحمول بوضعه المتوازن"),
    ("cond.bluetooth-adapter", "No Bluetooth adapter found", "لم يُعثر على محوّل Bluetooth"),
    ("cond.no-other-power-tool", "Off when TLP, tuned or auto-cpufreq already manages power", "غير متاح حين يدير TLP أو tuned أو auto-cpufreq الطاقة أصلًا"),
    ("cond.no-other-firewall", "Off when another firewall is in use", "غير متاح حين يعمل جدار ناري آخر"),
    ("cond.no-remote-access", "Off while this PC accepts SSH, so nobody is cut off", "غير متاح ما دام الجهاز يستقبل SSH، حتى لا ينقطع أحد"),
    ("cond.no-ananicy", "Off while ananicy-cpp is on: CachyOS advises against combining them", "غير متاح ما دام ananicy-cpp يعمل: لا تنصح CachyOS بالجمع بينهما"),
    ("cond.ntsync-module", "The ntsync module is not loaded at boot", "وحدة ntsync لا تُحمَّل عند الإقلاع"),
    ("tw.unavailable_here", "Not available here", "غير متاح هنا"),
    ("tw.irreversible", "Cannot be undone", "لا يمكن التراجع عنه"),
    // drivers
    ("drv.cachyos_only", "Drivers: CachyOS only", "التعريفات: على CachyOS فقط"),
    ("drv.cachyos_only_d", "Driver profiles come from chwd, CachyOS's hardware tool. This system does not have it, so Andalus leaves the drivers as they are.", "تأتي ملفات التعريف من chwd، أداة العتاد في CachyOS. هذا النظام لا يتضمنها، لذا يترك أندلس التعريفات كما هي."),
    ("drv.update_first", "The system is updated first (pacman -Syu), then chwd installs the profile. Undo keeps driver profiles installed.", "يُحدَّث النظام أولًا (pacman -Syu)، ثم يثبّت chwd ملف التعريف. التراجع يُبقي ملفات التعريف مثبّتة."),
    // history kinds
    ("hist.k_removed", "Removed packages", "حزم أُزيلت"),
    ("hist.k_drivers", "Driver profiles", "ملفات التعريف"),
    // the Apps page: Brave's settings
    ("apps.browser", "Brave settings", "إعدادات Brave"),
    ("apps.browser_d", "Applied with Brave when it is installed or chosen above.", "تُطبَّق مع Brave عند تثبيته أو اختياره أعلاه."),
];
