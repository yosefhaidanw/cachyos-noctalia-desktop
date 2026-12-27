//! Strings of the Dashboard (pages/dashboard.rs): key, English, Arabic; and its counted texts.
use super::plural::Plural;

pub const STRINGS: &[(&str, &str, &str)] = &[
    // the headline
    ("dash6.checking", "Checking this PC…", "جارٍ فحص هذا الحاسوب…"),
    ("dash6.all_good", "Everything looks good", "كل شيء على ما يرام"),
    ("dash6.checked_at", "Checked at {}", "فُحص الساعة {}"),
    ("dash6.check_again", "Check again", "إعادة الفحص"),
    // restart
    ("dash6.restart", "Restart to finish updating", "أعد التشغيل لإكمال التحديث"),
    ("dash6.restart_go", "Restart…", "إعادة التشغيل…"),
    ("dash6.restart_d", "A new kernel is installed; this session still runs {}.", "ثُبّتت نواة جديدة، وما زالت هذه الجلسة تعمل بالنواة {}."),
    // snapshots
    ("dash6.snaps", "Snapshots", "اللقطات"),
    // disk
    ("dash6.temp", "Temporary files fill the memory", "ملفات مؤقتة تملأ الذاكرة"),
    ("dash6.temp_d", "{} of them is useless and can go.", "‏{} منها غير مفيد ويمكن حذفه."),
    ("dash6.temp_go", "Have a look", "افحصها"),
    ("dash6.disk_low", "Disk almost full", "القرص ممتلئ تقريبًا"),
    ("dash6.disk_low_d", "{} free on {}.", "المساحة الحرة {} على {}."),
    // services
    ("dash6.svc_ok", "All services running", "كل الخدمات تعمل"),
    ("dash6.svc_ok_d", "No system or user service has failed.", "لم تتعطل أي خدمة للنظام أو للمستخدم."),
    // drivers
    ("dash6.drv_ok", "Graphics drivers installed", "تعريفات الرسوميات مثبّتة"),
    ("dash6.drv_ok_d", "Driver set: {}", "مجموعة التعريفات: {}"),
    ("dash6.drv_none", "No driver profile installed", "لا ملف تعريفات مثبّت"),
    ("dash6.drv_none_d", "The setup's Drivers step installs the one for this graphics card.", "تثبّت خطوة «التعريفات» في الإعداد الملف المناسب لبطاقة الرسوميات هذه."),
    ("dash6.drv_na", "Driver check unavailable", "فحص التعريفات غير متاح"),
    ("dash6.drv_na_d", "chwd, CachyOS's driver tool, is not installed.", "أداة التعريفات chwd من CachyOS غير مثبّتة."),
    ("dash6.ucode", "Processor microcode missing", "التحديث الدقيق للمعالج مفقود"),
    ("dash6.ucode_d", "{} carries the processor's bug and security fixes.", "تحمل الحزمة {} إصلاحات الأخطاء والأمان للمعالج."),
    // quick actions
    // this PC
    ("dash6.cpu", "Processor", "المعالج"),
    ("dash6.gpu", "Graphics", "الرسوميات"),
    ("dash6.memory", "Memory", "الذاكرة"),
    ("dash6.kernel", "Kernel", "النواة"),
    ("dash6.uptime", "Running for", "يعمل منذ"),
    ("dash6.drivers", "Driver set", "مجموعة التعريفات"),
    ("dash6.storage", "Storage", "التخزين"),
    ("dash6.used_of", "{} used of {}", "المستخدم {} من {}"),
    ("dash6.free", "{} free", "{} متاحة"),
    ("dash6.gib", "{} GB", "{} غيغابايت"),
    ("dash6.tib", "{} TB", "{} تيرابايت"),
    ("dash6.up_dh", "{} d {} h", "{} يوم و{} ساعة"),
    ("dash6.up_hm", "{} h {} min", "{} ساعة و{} دقيقة"),
    ("dash6.up_m", "{} min", "{} دقيقة"),
    ("dash6.just_now", "just now", "الآن"),
    // a list in a sentence
    ("dash7.sep", ", ", "، "),
];

pub const PLURALS: &[Plural] = &[
    (
        "dash6.attention",
        ["1 thing needs your attention", "{n} things need your attention"],
        ["لا شيء يحتاج إلى انتباهك", "أمر واحد يحتاج إلى انتباهك", "أمران يحتاجان إلى انتباهك", "{n} أمور تحتاج إلى انتباهك", "{n} أمرًا يحتاج إلى انتباهك", "{n} أمر يحتاج إلى انتباهك"],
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
