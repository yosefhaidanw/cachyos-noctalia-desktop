//! Strings for the polish pass after the design review: same format as strings.rs
//! (key, English, Arabic).
pub const STRINGS: &[(&str, &str, &str)] = &[
    // Review: one count for settings, the same one Done uses
    ("p6.tech_settings", "Settings, step by step ({})", "الإعدادات خطوة بخطوة ({})"),
    ("p6.tech_settings_d", "What each setting changes: services, files and keys. A lock means it needs your password.", "ما يغيّره كل إعداد: الخدمات والملفات والمفاتيح. القفل يعني أنه يحتاج كلمة مرورك."),
    // the categories' full names (tile tooltips and the opened category's heading)
    ("catf.desktop", "Desktop Defaults", "تطبيقات سطح المكتب الأساسية"),
    // Done with nothing done
    ("p6.done_none_d", "Your PC is as it was. Pick apps or settings, then review them here.", "حاسوبك كما كان. اختر تطبيقات أو إعدادات ثم راجعها هنا."),
    // Tweaks: what "Apply recommended" really does here
    // Desktop look presets: what each feels like (the ingredients are in the card's tooltip)
    ("p6.community_tip", "Made by the community, not by KDE or Andalus.", "من صنع المجتمع، لا من KDE ولا من أندلس."),
    // Apply: the title when it is over
    ("p6.finished", "Finished", "انتهى"),
    // Apply: the steps and the tools' progress lines in words
    ("p6.d_snapshot", "A restore point, to go back if you need to", "نقطة استعادة للرجوع إليها عند الحاجة"),
    ("p6.d_upgrade", "Every installed package to its latest version", "كل الحزم المثبّتة إلى أحدث إصدار"),
    ("p6.d_drivers", "The drivers CachyOS picks for your hardware", "التعريفات التي تختارها CachyOS لعتادك"),
    ("p6.l_sync", "Checking for new versions…", "جارٍ البحث عن إصدارات جديدة…"),
    ("p6.l_upgrade", "Updating the system…", "جارٍ تحديث النظام…"),
    ("p6.l_resolve", "Working out what is needed…", "جارٍ تحديد ما يلزم…"),
    ("p6.l_download", "Downloading…", "جارٍ التنزيل…"),
    ("p6.l_check", "Checking the packages…", "جارٍ فحص الحزم…"),
    ("p6.l_hooks", "Finishing up…", "جارٍ إنهاء العمل…"),
    ("p6.l_installing", "Installing {}…", "جارٍ تثبيت {}…"),
    ("p6.l_removing", "Removing {}…", "جارٍ إزالة {}…"),
    ("p6.l_snapshot", "Making the restore point…", "جارٍ إنشاء نقطة الاستعادة…"),
    // Dashboard
    ("p6.details", "Details", "التفاصيل"),
    ("p6.svc_d", "What the system says about it. Restarting the PC often fixes it; if not, search for the service's name.", "ما يقوله النظام عنها. غالبًا ما تحلّ إعادة تشغيل الحاسوب المشكلة؛ وإلا فابحث عن اسم الخدمة."),
    ("p6.snap_auto", "automatic", "تلقائية"),
    ("p6.last_update", "Last full update: {}", "آخر تحديث كامل: {}"),
    // drivers in words (chwd's profile names and lspci strings stay in tooltips)
    ("p6.microcode_missing", "CPU microcode missing", "تحديثات المعالج غير مثبّتة"),
    ("p6.drv_open", "{} (open source)", "{} (مفتوحة المصدر)"),
    ("p6.drv_nvidia_open", "NVIDIA (open kernel modules)", "NVIDIA (وحدات نواة مفتوحة)"),
    ("p6.drv_nvidia", "NVIDIA", "NVIDIA"),
    ("p6.no_driver_set", "None needed", "لا حاجة لها"),
    ("p6.tool_missing", "{} missing", "{} غير موجود"),
    ("p6.repo_now", "{} can now come from the official repositories.", "يتوفر {} الآن من المستودعات الرسمية."),
    ("p6.with_look", "a desktop look", "مظهر لسطح المكتب"),
    ("p6.welcome_promise", "You see the whole plan before anything changes, and History can undo it.", "ترى الخطة كاملة قبل أي تغيير، ويمكنك التراجع عنها من «السجل»."),
    ("p6.eac_root", "Run this in a terminal yourself; it asks for your password. Andalus never runs it for you.", "شغّل هذا الأمر بنفسك في الطرفية؛ سيطلب كلمة المرور. أندلس لا يشغّله نيابة عنك."),
    // failures in words (the tool's line stays in the tooltip and the log)
    ("p6.r_simulated", "A simulated problem (nothing was changed)", "مشكلة محاكاة (لم يتغير شيء)"),
    ("p6.r_not_found", "Not found in the repositories", "غير موجود في المستودعات"),
    ("p6.r_network", "Could not download: check the internet connection", "تعذّر التنزيل: تحقّق من الاتصال بالإنترنت"),
    ("p6.r_locked", "Another package manager was running", "كان مدير حزم آخر يعمل"),
    ("p6.r_disk", "Not enough free disk space", "لا توجد مساحة كافية على القرص"),
    ("p6.r_conflict", "Conflicts with files already on this PC", "يتعارض مع ملفات موجودة على هذا الحاسوب"),
    ("p6.r_signature", "A package's signature could not be checked", "تعذّر التحقق من توقيع إحدى الحزم"),
    ("p6.r_password", "The password was not given", "لم تُدخل كلمة المرور"),
    ("p6.r_deps", "Its dependencies could not be resolved", "تعذّر حلّ اعتمادياته"),
    ("p6.r_other", "Something went wrong; Details has the log", "حدث خطأ؛ السجل في «التفاصيل»"),
];
