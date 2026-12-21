//! Strings of the Dashboard (pages/dashboard.rs): key, English, Arabic; and its counted texts.
use super::plural::Plural;

pub const STRINGS: &[(&str, &str, &str)] = &[
    ("dash6.sub", "How this PC is doing, and what needs you.", "حال هذا الحاسوب، وما يحتاج منك إلى انتباه."),
    // the headline
    ("dash6.checking", "Checking this PC…", "جارٍ فحص هذا الحاسوب…"),
    ("dash6.all_good", "Everything looks good", "كل شيء على ما يرام"),
    ("dash6.checked_at", "Checked at {}", "فُحص الساعة {}"),
    ("dash6.check_again", "Check again", "إعادة الفحص"),
    // updates
    ("dash6.upd_checking", "Looking for updates…", "جارٍ البحث عن تحديثات…"),
    ("dash6.upd_none", "Up to date", "النظام محدَّث"),
    ("dash6.upd_none_d", "No updates in the repositories or the AUR.", "لا تحديثات في المستودعات ولا في AUR."),
    ("dash6.upd_src", "{} from the repositories · {} from the AUR", "{} من المستودعات · {} من AUR"),
    ("dash6.upd_repo", "From the repositories", "من المستودعات"),
    ("dash6.upd_aur", "From the AUR", "من AUR"),
    ("dash6.upd_fail", "Could not check for updates", "تعذّر البحث عن تحديثات"),
    ("dash6.upd_fail_d", "No connection to the mirrors, or checkupdates (pacman-contrib) is missing.", "لا اتصال بالمرايا، أو أن checkupdates (من pacman-contrib) غير مثبّت."),
    ("dash6.update", "Update…", "تحديث…"),
    ("dash6.update_opened", "The update runs in the terminal. Check again when it is done.", "يجري التحديث في الطرفية. أعد الفحص عند انتهائه."),
    // restart
    ("dash6.restart", "Restart to finish updating", "أعد التشغيل لإكمال التحديث"),
    ("dash6.restart_d", "A new kernel is installed; this session still runs {}.", "ثُبّتت نواة جديدة، وما زالت هذه الجلسة تعمل بالنواة {}."),
    // snapshots
    ("dash6.snap_last", "Last snapshot {}", "آخر لقطة {}"),
    ("dash6.snap_old_d", "Older than two weeks. {}", "أقدم من أسبوعين. {}"),
    ("dash6.snap_on", "Snapshots are on", "اللقطات مفعّلة"),
    ("dash6.snap_on_d", "snapper keeps snapshots of the system; one is taken before every change Andalus Center makes.", "يحتفظ snapper بلقطات للنظام، وتُؤخذ لقطة قبل كل تغيير يجريه مركز أندلس."),
    ("dash6.snap_off", "No snapshots", "لا لقطات"),
    ("dash6.snaps", "Snapshots", "اللقطات"),
    // disk
    ("dash6.disk_low", "Disk almost full", "القرص ممتلئ تقريبًا"),
    ("dash6.disk_low_d", "{} free on {}.", "المساحة الحرة {} على {}."),
    // services
    ("dash6.svc_ok", "All services running", "كل الخدمات تعمل"),
    ("dash6.svc_ok_d", "No system or user service has failed.", "لم تتعطل أي خدمة للنظام أو للمستخدم."),
    // drivers
    ("dash6.drv_ok", "Graphics drivers installed", "تعريفات الرسوميات مثبّتة"),
    ("dash6.drv_ok_d", "Driver profile: {}", "ملف التعريفات: {}"),
    ("dash6.drv_none", "No driver profile installed", "لا ملف تعريفات مثبّت"),
    ("dash6.drv_none_d", "The setup's Drivers step installs the one for this graphics card.", "تثبّت خطوة «التعريفات» في الإعداد الملف المناسب لبطاقة الرسوميات هذه."),
    ("dash6.drv_na", "Driver check unavailable", "فحص التعريفات غير متاح"),
    ("dash6.drv_na_d", "chwd, CachyOS's driver tool, is not installed.", "أداة التعريفات chwd من CachyOS غير مثبّتة."),
    ("dash6.ucode", "Processor microcode missing", "التحديث الدقيق للمعالج مفقود"),
    ("dash6.ucode_d", "{} carries the processor's bug and security fixes.", "تحمل الحزمة {} إصلاحات الأخطاء والأمان للمعالج."),
    // quick actions
    ("dash6.actions", "Quick actions", "إجراءات سريعة"),
    ("dash6.a_update", "Update system", "تحديث النظام"),
    ("dash6.a_snapshots", "Snapshots", "اللقطات"),
    ("dash6.a_apps", "Install apps", "تثبيت تطبيقات"),
    ("dash6.a_look", "Desktop look", "مظهر سطح المكتب"),
    ("dash6.a_export", "Export profile", "تصدير الملف الشخصي"),
    // this PC
    ("dash6.cpu", "Processor", "المعالج"),
    ("dash6.gpu", "Graphics", "الرسوميات"),
    ("dash6.memory", "Memory", "الذاكرة"),
    ("dash6.kernel", "Kernel", "النواة"),
    ("dash6.uptime", "Running for", "يعمل منذ"),
    ("dash6.drivers", "Driver profile", "ملف التعريفات"),
    ("dash6.storage", "Storage", "التخزين"),
    ("dash6.used_of", "{} used of {}", "المستخدم {} من {}"),
    ("dash6.free", "{} free", "{} متاحة"),
    ("dash6.gib", "{} GB", "{} غ.ب"),
    ("dash6.tib", "{} TB", "{} ت.ب"),
    ("dash6.up_dh", "{} d {} h", "{} ي {} س"),
    ("dash6.up_hm", "{} h {} min", "{} س {} د"),
    ("dash6.up_m", "{} min", "{} د"),
    ("dash6.foot", "Packages: {} · Flatpak apps: {} · Apps from the catalog: {}", "الحزم: {} · تطبيقات \u{2066}Flatpak\u{2069}: {} · تطبيقات من الكتالوج: {}"),
    ("dash6.just_now", "just now", "الآن"),
];

pub const PLURALS: &[Plural] = &[
    (
        "dash6.attention",
        ["1 thing needs your attention", "{n} things need your attention"],
        ["لا شيء يحتاج إلى انتباهك", "أمر واحد يحتاج إلى انتباهك", "أمران يحتاجان إلى انتباهك", "{n} أمور تحتاج إلى انتباهك", "{n} أمرًا يحتاج إلى انتباهك", "{n} أمر يحتاج إلى انتباهك"],
    ),
    (
        "dash6.updates",
        ["1 update available", "{n} updates available"],
        ["لا تحديثات", "تحديث واحد متوفر", "تحديثان متوفران", "{n} تحديثات متوفرة", "{n} تحديثًا متوفرًا", "{n} تحديث متوفر"],
    ),
    (
        "dash6.failed",
        ["1 service failed", "{n} services failed"],
        ["لا خدمات متعطلة", "خدمة واحدة متعطلة", "خدمتان متعطلتان", "{n} خدمات متعطلة", "{n} خدمةً متعطلة", "{n} خدمة متعطلة"],
    ),
    ("dash6.more", ["and 1 more", "and {n} more"], ["لا شيء آخر", "وواحد آخر", "واثنان آخران", "و{n} أخرى", "و{n} أخرى", "و{n} أخرى"]),
    ("dash6.ago_min", ["1 minute ago", "{n} minutes ago"], ["الآن", "قبل دقيقة", "قبل دقيقتين", "قبل {n} دقائق", "قبل {n} دقيقة", "قبل {n} دقيقة"]),
    ("dash6.ago_h", ["1 hour ago", "{n} hours ago"], ["الآن", "قبل ساعة", "قبل ساعتين", "قبل {n} ساعات", "قبل {n} ساعة", "قبل {n} ساعة"]),
    ("dash6.ago_d", ["1 day ago", "{n} days ago"], ["اليوم", "قبل يوم", "قبل يومين", "قبل {n} أيام", "قبل {n} يومًا", "قبل {n} يوم"]),
];
