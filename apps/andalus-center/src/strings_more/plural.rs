//! Texts with a count (`crate::i18n::trn`): the English singular and plural, and the six Arabic
//! forms (CLDR: zero, one, two, few = 3–10, many = 11–99, other = 100, 101, 102, …; the last two
//! digits decide). `{n}` is the count, `{}` the further arguments in order.
pub type Plural = (&'static str, [&'static str; 2], [&'static str; 6]);

pub const PLURALS: &[Plural] = &[
    // what was put away on the home page
    ("fs.away_n", ["1 card on the home page", "{n} cards on the home page"], ["لا شيء", "بطاقة واحدة في الصفحة الرئيسية", "بطاقتان في الصفحة الرئيسية", "{n} بطاقات في الصفحة الرئيسية", "{n} بطاقة في الصفحة الرئيسية", "{n} بطاقة في الصفحة الرئيسية"]),
    // several settings at once, and the update that comes with an installation
    ("ut.s_packs_n", ["1 pack: some apps or a look", "{n} packs: some apps or a look"], ["لا حزم", "حزمة واحدة: تطبيقات أو مظهر", "حزمتان: تطبيقات أو مظهر", "{n} حزم: تطبيقات أو مظهر", "{n} حزمة: تطبيقات أو مظهر", "{n} حزمة: تطبيقات أو مظهر"]),
    ("ut.u_were", ["1 update was ready {}", "{n} updates were ready {}"], ["لم يكن شيء جاهزًا {}", "كان تحديث واحد جاهزًا {}", "كان تحديثان جاهزين {}", "كانت {n} تحديثات جاهزة {}", "كان {n} تحديثًا جاهزًا {}", "كان {n} تحديث جاهزًا {}"]),
    ("ut.u_done", ["1 package was updated {}", "{n} packages were updated {}"], ["لم تُحدّث حزم {}", "حُدّثت حزمة واحدة {}", "حُدّثت حزمتان {}", "حُدّثت {n} حزم {}", "حُدّثت {n} حزمة {}", "حُدّثت {n} حزمة {}"]),
    ("ut.u_min", ["Installing took about a minute the last times, after the download.", "Installing took about {n} minutes the last times, after the download."], ["استغرق التثبيت أقل من دقيقة في المرات الأخيرة، بعد التنزيل.", "استغرق التثبيت نحو دقيقة في المرات الأخيرة، بعد التنزيل.", "استغرق التثبيت نحو دقيقتين في المرات الأخيرة، بعد التنزيل.", "استغرق التثبيت نحو {n} دقائق في المرات الأخيرة، بعد التنزيل.", "استغرق التثبيت نحو {n} دقيقة في المرات الأخيرة، بعد التنزيل.", "استغرق التثبيت نحو {n} دقيقة في المرات الأخيرة، بعد التنزيل."]),
    ("ut.h_system", ["System update: 1 package", "System update: {n} packages"], ["تحديث النظام", "تحديث النظام: حزمة واحدة", "تحديث النظام: حزمتان", "تحديث النظام: {n} حزم", "تحديث النظام: {n} حزمة", "تحديث النظام: {n} حزمة"]),
    ("ut.h_with", ["The system was updated with it: 1 package", "The system was updated with it: {n} packages"], ["حُدّث النظام معه", "حُدّث النظام معه: حزمة واحدة", "حُدّث النظام معه: حزمتان", "حُدّث النظام معه: {n} حزم", "حُدّث النظام معه: {n} حزمة", "حُدّث النظام معه: {n} حزمة"]),
    ("ut.h_tried", ["after trying 1 other", "after trying {n} others"], ["بعد تجربة غيره", "بعد تجربة خيار آخر", "بعد تجربة خيارين آخرين", "بعد تجربة {n} خيارات أخرى", "بعد تجربة {n} خيارًا آخر", "بعد تجربة {n} خيار آخر"]),
    ("ut.h_undo_all", ["Undo it…", "Undo all {n}…"], ["تراجع…", "تراجع عنه…", "تراجع عن الاثنين…", "تراجع عن الـ{n} كلها…", "تراجع عن الـ{n} كلها…", "تراجع عن الـ{n} كلها…"]),
    ("ut.ask_gone", ["Remove 1 app?", "Remove {n} apps?"], ["لا إزالة", "هل تزيل تطبيقًا واحدًا؟", "هل تزيل تطبيقين؟", "هل تزيل {n} تطبيقات؟", "هل تزيل {n} تطبيقًا؟", "هل تزيل {n} تطبيق؟"]),
    ("ut.go_gone", ["Remove 1 app and apply", "Remove {n} apps and apply"], ["تطبيق", "أزِل تطبيقًا وطبّق", "أزِل تطبيقين وطبّق", "أزِل {n} تطبيقات وطبّق", "أزِل {n} تطبيقًا وطبّق", "أزِل {n} تطبيق وطبّق"]),
    ("un.several", ["1 setting changed", "{n} settings changed"], ["لم يتغيّر شيء", "تغيّر إعداد واحد", "تغيّر إعدادان", "تغيّرت {n} إعدادات", "تغيّر {n} إعدادًا", "تغيّر {n} إعداد"]),
    ("un.up_n", ["1 update was waiting at the last check{}. New programs only fit an up-to-date system.", "{n} updates were waiting at the last check{}. New programs only fit an up-to-date system."], ["لا تحديثات تنتظر{}. البرامج الجديدة لا تناسب إلا نظامًا محدّثًا.", "كان تحديث واحد ينتظر عند آخر فحص{}. البرامج الجديدة لا تناسب إلا نظامًا محدّثًا.", "كان تحديثان ينتظران عند آخر فحص{}. البرامج الجديدة لا تناسب إلا نظامًا محدّثًا.", "كانت {n} تحديثات تنتظر عند آخر فحص{}. البرامج الجديدة لا تناسب إلا نظامًا محدّثًا.", "كان {n} تحديثًا ينتظر عند آخر فحص{}. البرامج الجديدة لا تناسب إلا نظامًا محدّثًا.", "كان {n} تحديث ينتظر عند آخر فحص{}. البرامج الجديدة لا تناسب إلا نظامًا محدّثًا."]),
    // Games
    ("g7.games", ["1 game", "{n} games"], ["لا ألعاب", "لعبة واحدة", "لعبتان", "{n} ألعاب", "{n} لعبة", "{n} لعبة"]),
    ("g7.head_step", ["{}, 1 needs a step", "{}, {n} need a step"], ["{}", "{}، منها واحدة تحتاج خطوة", "{}، منها اثنتان تحتاجان خطوة", "{}، منها {n} تحتاج خطوة", "{}، منها {n} تحتاج خطوة", "{}، منها {n} تحتاج خطوة"]),
    ("g7.ready_no", ["Not right on this PC: {}", "{n} things are not right on this PC: {} and more"], ["{}", "مشكلة في هذا الحاسوب: {}", "مشكلتان في هذا الحاسوب: {} وغيرها", "{n} مشكلات في هذا الحاسوب: {} وغيرها", "{n} مشكلة في هذا الحاسوب: {} وغيرها", "{n} مشكلة في هذا الحاسوب: {} وغيرها"]),
    ("g7.ready_better", ["Ready for games, one thing could be better", "Ready for games, {n} things could be better"], ["جاهز للألعاب", "جاهز للألعاب، ويمكن تحسين شيء واحد", "جاهز للألعاب، ويمكن تحسين شيئين", "جاهز للألعاب، ويمكن تحسين {n} أشياء", "جاهز للألعاب، ويمكن تحسين {n} شيئًا", "جاهز للألعاب، ويمكن تحسين {n} شيء"]),
    ("g7.chosen", ["1 chosen", "{n} chosen"], ["لم يُختر شيء", "اختير واحد", "اختير اثنان", "اختيرت {n}", "اختير {n}", "اختير {n}"]),
    // Appearance: what a ready look changes
    ("lk7.n_changes", ["Changes 1 thing.", "Changes {n} things."], ["لا يغيّر شيئًا.", "يغيّر شيئًا واحدًا.", "يغيّر شيئين.", "يغيّر {n} أشياء.", "يغيّر {n} شيئًا.", "يغيّر {n} شيء."]),
    ("gl.hits", ["Steam found 1 game", "Steam found {n} games, the nearest first"], ["لم يجد Steam لعبة", "وجد Steam لعبة واحدة", "وجد Steam لعبتين", "وجد Steam {n} ألعاب، الأقرب أولًا", "وجد Steam {n} لعبةً، الأقرب أولًا", "وجد Steam {n} لعبة، الأقرب أولًا"]),
    ("gl.reports", ["1 report", "{n} reports"], ["لا تقارير", "تقرير واحد", "تقريران", "{n} تقارير", "{n} تقريرًا", "{n} تقرير"]),
    ("gl.broken", ["1 file of Steam could not be read", "{n} files of Steam could not be read"], ["قُرئت كل ملفات Steam", "تعذّرت قراءة ملف واحد من Steam", "تعذّرت قراءة ملفين من Steam", "تعذّرت قراءة {n} ملفات من Steam", "تعذّرت قراءة {n} ملفًا من Steam", "تعذّرت قراءة {n} ملف من Steam"]),
    ("gl.away", ["1 library folder is not connected now", "{n} library folders are not connected now"], ["كل مجلدات المكتبة متصلة", "مجلد مكتبة واحد غير متصل الآن", "مجلدا مكتبة غير متصلين الآن", "{n} مجلدات مكتبة غير متصلة الآن", "{n} مجلد مكتبة غير متصل الآن", "{n} مجلد مكتبة غير متصل الآن"]),
    ("gl.in_table", ["1 game in the table", "{n} games in the table"], ["لا ألعاب في الجدول", "لعبة واحدة في الجدول", "لعبتان في الجدول", "{n} ألعاب في الجدول", "{n} لعبةً في الجدول", "{n} لعبة في الجدول"]),
    // Temperatures and fans: a board's connectors
    (
        "sn.zeros",
        ["1 fan connector reads zero", "{n} fan connectors read zero"],
        ["لا وصلات", "وصلة مروحة واحدة قراءتها صفر", "وصلتا مروحة قراءتهما صفر", "{n} وصلات مراوح قراءتها صفر", "{n} وصلة مروحة قراءتها صفر", "{n} وصلة مروحة قراءتها صفر"],
    ),
    // Troubleshoot tiles
    ("ts.n_attention", ["1 thing to look at", "{n} things to look at"], ["لا شيء يستحق الانتباه", "أمر واحد يستحق الانتباه", "أمران يستحقان الانتباه", "{n} أمور تستحق الانتباه", "{n} أمرًا يستحق الانتباه", "{n} أمر يستحق الانتباه"]),
    // Apply: the page title once a run ended with problems
    ("p6.finished_n", ["Finished with 1 problem", "Finished with {n} problems"], ["انتهى", "انتهى مع مشكلة واحدة", "انتهى مع مشكلتين", "انتهى مع {n} مشكلات", "انتهى مع {n} مشكلةً", "انتهى مع {n} مشكلة"]),
    ("p6.n_packages", ["1 package", "{n} packages"], ["لا حزم", "حزمة واحدة", "حزمتان", "{n} حزم", "{n} حزمةً", "{n} حزمة"]),
    // category tiles (Apps, Tweaks)
    ("tiles.apps", ["1 app", "{n} apps"], ["لا تطبيقات", "تطبيق واحد", "تطبيقان", "{n} تطبيقات", "{n} تطبيقًا", "{n} تطبيق"]),
    ("pk.new", ["1 new pack", "{n} new packs"], ["لا جديد", "حزمة جديدة واحدة", "حزمتان جديدتان", "{n} حزم جديدة", "{n} حزمة جديدة", "{n} حزمة جديدة"]),
    ("pk.skipped", ["1 thing in it is not known here and was left out", "{n} things in it are not known here and were left out"], ["لم يُترك شيء", "شيء واحد فيها غير معروف هنا فتُرك", "شيئان فيها غير معروفين هنا فتُركا", "{n} أشياء فيها غير معروفة هنا فتُركت", "{n} شيئًا فيها غير معروف هنا فتُرك", "{n} شيء فيها غير معروف هنا فتُرك"]),
    ("tiles.settings", ["1 setting", "{n} settings"], ["لا إعدادات", "إعداد واحد", "إعدادان", "{n} إعدادات", "{n} إعدادًا", "{n} إعداد"]),
    (
        "pre.some_warn",
        ["1 thing to look at", "{n} things to look at"],
        ["لا شيء يستحق الانتباه", "أمر واحد يستحق الانتباه", "أمران يستحقان الانتباه", "{n} أمور تستحق الانتباه", "{n} أمرًا يستحق الانتباه", "{n} أمر يستحق الانتباه"],
    ),
    (
        "pre.some_fail",
        ["1 problem to fix first", "{n} problems to fix first"],
        ["لا مشكلات يجب حلها", "مشكلة واحدة يجب حلها أولًا", "مشكلتان يجب حلهما أولًا", "{n} مشكلات يجب حلها أولًا", "{n} مشكلةً يجب حلها أولًا", "{n} مشكلة يجب حلها أولًا"],
    ),
    (
        "apply.finished_fail",
        ["Finished — 1 step needs attention", "Finished — {n} steps need attention"],
        [
            "انتهى — لا خطوات تحتاج إلى انتباه",
            "انتهى — خطوة واحدة تحتاج إلى انتباه",
            "انتهى — خطوتان تحتاجان إلى انتباه",
            "انتهى — {n} خطوات تحتاج إلى انتباه",
            "انتهى — {n} خطوةً تحتاج إلى انتباه",
            "انتهى — {n} خطوة تحتاج إلى انتباه",
        ],
    ),
    (
        "done.fail",
        ["Finished with 1 problem", "Finished with {n} problems"],
        ["انتهى دون مشكلات", "انتهى مع مشكلة واحدة", "انتهى مع مشكلتين", "انتهى مع {n} مشكلات", "انتهى مع {n} مشكلةً", "انتهى مع {n} مشكلة"],
    ),
    (
        "dash.pending",
        ["1 difference from your setup", "{n} differences from your setup"],
        ["مطابق لإعدادك", "اختلاف واحد عن إعدادك", "اختلافان عن إعدادك", "{n} اختلافات عن إعدادك", "{n} اختلافًا عن إعدادك", "{n} اختلاف عن إعدادك"],
    ),
    (
        "ask.here",
        ["One part is here already.", "{n} parts are here already."],
        ["لا شيء موجود مسبقًا.", "جزء واحد موجود مسبقًا.", "جزآن موجودان مسبقًا.", "{n} أجزاء موجودة مسبقًا.", "{n} جزءًا موجودًا مسبقًا.", "{n} جزء موجود مسبقًا."],
    ),
    (
        "tr.apps",
        ["1 app is installed", "{n} apps are installed"],
        ["لا يُثبَّت أي تطبيق", "يُثبَّت تطبيق واحد", "يُثبَّت تطبيقان", "تُثبَّت {n} تطبيقات", "يُثبَّت {n} تطبيقًا", "يُثبَّت {n} تطبيق"],
    ),
    (
        "tr.jobs",
        ["1 everyday job goes to another app", "{n} everyday jobs go to another app"],
        ["لا يتغير تطبيق أي مهمة", "تنتقل مهمة واحدة إلى تطبيق آخر", "تنتقل مهمتان إلى تطبيق آخر", "تنتقل {n} مهام إلى تطبيقات أخرى", "تنتقل {n} مهمةً إلى تطبيقات أخرى", "تنتقل {n} مهمة إلى تطبيقات أخرى"],
    ),
    (
        "tr.sets",
        ["1 setting changes", "{n} settings change"],
        ["لا يتغير أي إعداد", "يتغير إعداد واحد", "يتغير إعدادان", "تتغير {n} إعدادات", "يتغير {n} إعدادًا", "يتغير {n} إعداد"],
    ),
    (
        "tr.gone",
        ["1 app is removed", "{n} apps are removed"],
        ["لا يُزال أي تطبيق", "يُزال تطبيق واحد", "يُزال تطبيقان", "تُزال {n} تطبيقات", "يُزال {n} تطبيقًا", "يُزال {n} تطبيق"],
    ),
    (
        "tour.chosen",
        ["1 choice so far", "{n} choices so far"],
        ["لا اختيارات حتى الآن", "اختيار واحد حتى الآن", "اختياران حتى الآن", "{n} اختيارات حتى الآن", "{n} اختيارًا حتى الآن", "{n} اختيار حتى الآن"],
    ),
    (
        "hist.n",
        ["1 change", "{n} changes"],
        ["لا تغييرات", "تغيير واحد", "تغييران", "{n} تغييرات", "{n} تغييرًا", "{n} تغيير"],
    ),
    (
        "ap.t_install",
        ["Install 1 package", "Install {n} packages"],
        ["تثبيت الحزم", "تثبيت حزمة واحدة", "تثبيت حزمتين", "تثبيت {n} حزم", "تثبيت {n} حزمةً", "تثبيت {n} حزمة"],
    ),
    (
        "ap.t_remove",
        ["Remove 1 package", "Remove {n} packages"],
        ["إزالة الحزم", "إزالة حزمة واحدة", "إزالة حزمتين", "إزالة {n} حزم", "إزالة {n} حزمةً", "إزالة {n} حزمة"],
    ),
    (
        "ap.t_flatpak_out",
        ["Remove 1 Flatpak app", "Remove {n} Flatpak apps"],
        [
            "إزالة تطبيقات Flatpak",
            "إزالة تطبيق واحد من Flatpak",
            "إزالة تطبيقين من Flatpak",
            "إزالة {n} تطبيقات من Flatpak",
            "إزالة {n} تطبيقًا من Flatpak",
            "إزالة {n} تطبيق من Flatpak",
        ],
    ),
    (
        "ap.t_flatpak",
        ["Install 1 Flatpak app", "Install {n} Flatpak apps"],
        [
            "تثبيت تطبيقات Flatpak",
            "تثبيت تطبيق واحد من Flatpak",
            "تثبيت تطبيقين من Flatpak",
            "تثبيت {n} تطبيقات من Flatpak",
            "تثبيت {n} تطبيقًا من Flatpak",
            "تثبيت {n} تطبيق من Flatpak",
        ],
    ),
    (
        "ap.t_aur",
        ["Build and install 1 AUR package", "Build and install {n} AUR packages"],
        [
            "بناء حزم AUR وتثبيتها",
            "بناء حزمة واحدة من AUR وتثبيتها",
            "بناء حزمتين من AUR وتثبيتهما",
            "بناء {n} حزم من AUR وتثبيتها",
            "بناء {n} حزمةً من AUR وتثبيتها",
            "بناء {n} حزمة من AUR وتثبيتها",
        ],
    ),
];

/// Every counted text: this table and the ones kept with their pages.
pub fn all() -> impl Iterator<Item = &'static Plural> {
    PLURALS
        .iter()
        .chain(super::dash6::PLURALS)
        .chain(super::ttests::PLURALS)
        .chain(super::redesign::PLURALS)
        .chain(super::devices::PLURALS)
        .chain(super::updates::PLURALS)
        .chain(super::safety::PLURALS)
        .chain(super::everyday::PLURALS)
        .chain(super::fixes::PLURALS)
        .chain(super::input7::PLURALS)
        .chain(super::sound7::PLURALS)
        .chain(super::computer7::PLURALS)
        .chain(super::home7::PLURALS)
        .chain(super::network7::PLURALS)
        .chain(super::apps7::PLURALS)
}

/// Which of the six Arabic forms `n` takes (CLDR plural rules for Arabic).
pub fn arabic_form(n: u64) -> usize {
    match (n, n % 100) {
        (0, _) => 0,
        (1, _) => 1,
        (2, _) => 2,
        (_, 3..=10) => 3,
        (_, 11..=99) => 4,
        _ => 5,
    }
}
