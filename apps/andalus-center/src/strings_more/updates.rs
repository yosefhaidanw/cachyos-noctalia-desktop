//! Texts of the page "Updates" (pages/updates.rs): key, English, Arabic; and its counted texts.
use super::plural::Plural;

pub const STRINGS: &[(&str, &str, &str)] = &[
    ("page.updates", "Updates", "التحديثات"),
    // the answer
    ("upd.reading", "Reading what is known…", "جارٍ قراءة المعروف…"),
    ("upd.never", "Not checked yet", "لم يُفحص بعد"),
    ("upd.never_d", "The network is asked only when you press Check. Nothing is installed by checking.", "لا تُسأل الشبكة إلا حين تضغط «فحص». والفحص لا يثبّت شيئًا."),
    ("upd.asking", "Checking…", "جارٍ الفحص…"),
    ("upd.asking_d", "The repositories, the AUR, Flatpak and the news are asked, each for at most a minute and a half.", "تُسأل المستودعات وAUR وFlatpak والأخبار، كلٌّ منها دقيقة ونصفًا على الأكثر."),
    ("upd.none", "Everything is up to date", "كل شيء محدّث"),
    ("upd.unknown_d", "The repositories could not be read.", "تعذّرت قراءة المستودعات."),
    ("upd.size", "{} to download", "{} للتنزيل"),
    ("upd.size_na", "the size is not known", "الحجم غير معروف"),
    ("upd.at_alone", "Checked {}", "فُحص {}"),
    ("upd.mb", "{} MB", "{} ميغابايت"),
    // buttons
    ("upd.stop", "Stop", "إيقاف"),
    ("upd.go_d", "Opens your terminal: you see everything there, answer its questions and type your password yourself.", "يفتح الطرفية لديك: ترى فيها كل شيء وتجيب عن أسئلتها وتكتب كلمة مرورك بنفسك."),
    ("upd.opened", "The update runs in the terminal.", "يجري التحديث في الطرفية."),
    // groups
    ("upd.graphics", "Graphics driver", "تعريف الرسوميات"),
    ("upd.kernel", "Kernel and firmware", "النواة والبرامج الثابتة"),
    ("upd.desktop", "Desktop", "سطح المكتب"),
    ("upd.apps", "Apps", "التطبيقات"),
    ("upd.rest", "The rest of the system", "بقية النظام"),
    ("upd.new", "new", "جديد"),
    ("upd.flat_new", "a newer build", "إصدار أحدث"),
    ("upd.held_d", "Your own pacman settings hold them back (IgnorePkg): {}", "إعدادات pacman لديك تمنع تحديثها (IgnorePkg): {}"),
    // what could not be asked
    ("upd.repos", "The repositories", "المستودعات"),
    ("upd.news_of", "News of {}", "أخبار {}"),
    ("upd.no_answer", "{}: no answer", "{}: لا جواب"),
    ("upd.no_answer_d", "There is no connection, or the server refused.", "لا يوجد اتصال، أو رفض الخادم."),
    ("upd.slow", "{}: took too long", "{}: استغرق وقتًا طويلًا"),
    ("upd.slow_d", "The check of it was ended. Try again later.", "أُنهي فحصه. حاول لاحقًا."),
    ("upd.stopped", "{}: you stopped the check", "{}: أوقفتَ الفحص"),
    ("upd.tool", "{}: a program is missing", "{}: برنامج ناقص"),
    ("upd.tool_d", "Checking without root needs the package fakeroot. Install it, then check again. Update… works without it.", "الفحص دون صلاحيات الجذر يحتاج إلى الحزمة fakeroot. ثبّتها ثم أعد الفحص. أما «تحديث…» فيعمل بدونها."),
    ("upd.lists_of", "What you see is from the last answer, {}.", "ما تراه من آخر جواب، {}."),
    // news
    ("upd.news", "News since your last update", "الأخبار منذ آخر تحديث لديك"),
    ("upd.names", "names {}, which is on this PC", "يذكر {}، وهو على هذا الحاسوب"),
    ("upd.names_n", "names {} and others on this PC", "يذكر {} وغيرها مما على هذا الحاسوب"),
    ("upd.act", "asks for something to be done", "يطلب القيام بشيء"),
    ("upd.read", "Read it in the browser", "اقرأه في المتصفح"),
    // after an update
    ("upd.after", "After the last update", "بعد آخر تحديث"),
    ("upd.a_gone", "The kernel that is running ({}) was replaced. Until you restart, a device you plug in may not be recognised.", "استُبدلت النواة العاملة ({}). وإلى أن تعيد التشغيل قد لا يُتعرَّف على جهاز توصله."),
    ("upd.a_parts", "Updated since the PC was started: {}", "حُدّث منذ تشغيل الحاسوب: {}"),
    ("upd.a_out", "Sign out and in again", "سجّل الخروج ثم الدخول"),
    ("upd.a_out_d", "Still running on replaced files: {}", "ما زال يعمل بملفات استُبدلت: {}"),
    ("upd.a_apps", "Close and open again", "أغلقها وافتحها من جديد"),
    ("upd.last", "Last full update", "آخر تحديث كامل"),
    ("upd.last_na", "Not in pacman's log", "ليس في سجل pacman"),
    // the settings files
    (
        "upd.files_d",
        "You (or a program) changed these files, and an update brought a newer version of them. pacman never overwrites your version; it puts the other one beside it.\n\n.pacnew: the new version. Yours is in use; now and then something new is missing in it.\n.pacsave: your old version, kept when its package was removed.\n\nAndalus merges and deletes none of them.",
        "غيّرتَ هذه الملفات (أنت أو برنامج)، ثم جاء تحديث بنسخة أحدث منها. لا يكتب pacman فوق نسختك أبدًا، بل يضع الأخرى بجانبها.\n\n\u{2066}\u{200e}.pacnew\u{2069}: النسخة الجديدة. نسختك هي المستخدمة، وقد ينقصها أحيانًا شيء جديد.\n\u{2066}\u{200e}.pacsave\u{2069}: نسختك القديمة، حُفظت عند إزالة حزمتها.\n\nلا يدمج أندلس أيًّا منها ولا يحذفه.",
    ),
    ("upd.files_tool", "Compare in the terminal", "قارنها في الطرفية"),
    ("upd.files_tool_d", "The button opens pacdiff in the terminal with {}. It asks about each file; your password and every choice are yours.", "يفتح الزر أداة pacdiff في الطرفية مع {}. تسألك عن كل ملف، وكلمة المرور وكل خيار بيدك."),
    ("upd.files_missing", "To compare them you need pacdiff (package pacman-contrib) and Meld (in Apps).", "لمقارنتها تحتاج إلى pacdiff (الحزمة pacman-contrib) وMeld (في التطبيقات)."),
    // home and "All checks"
    ("upd.s_never", "Updates: not checked yet", "التحديثات: لم تُفحص بعد"),
    ("upd.s_none", "Nothing was waiting {}", "لم يكن شيء بانتظارك {}"),
    ("upd.s_unknown", "Updates: not known", "التحديثات: غير معروفة"),
];

pub const PLURALS: &[Plural] = &[
    ("upd.n", ["1 update is ready", "{n} updates are ready"], ["لا تحديثات", "تحديث واحد جاهز", "تحديثان جاهزان", "{n} تحديثات جاهزة", "{n} تحديثًا جاهزًا", "{n} تحديث جاهز"]),
    ("upd.held", ["1 package is held back", "{n} packages are held back"], ["لا حزم موقوفة", "حزمة واحدة موقوفة", "حزمتان موقوفتان", "{n} حزم موقوفة", "{n} حزمةً موقوفة", "{n} حزمة موقوفة"]),
    (
        "upd.files",
        ["1 settings file to look at", "{n} settings files to look at"],
        ["لا ملف إعدادات يحتاج إلى نظر", "ملف إعدادات واحد يحتاج إلى نظر", "ملفا إعدادات يحتاجان إلى نظر", "{n} ملفات إعدادات تحتاج إلى نظر", "{n} ملف إعدادات يحتاج إلى نظر", "{n} ملف إعدادات يحتاج إلى نظر"],
    ),
];
