//! Texts with a count (`crate::i18n::trn`): the English singular and plural, and the six Arabic
//! forms (CLDR: zero, one, two, few = 3–10, many = 11–99, other = 100, 101, 102, …; the last two
//! digits decide). `{n}` is the count, `{}` the further arguments in order.
pub type Plural = (&'static str, [&'static str; 2], [&'static str; 6]);

pub const PLURALS: &[Plural] = &[
    // Temperatures and fans: a board's connectors
    (
        "sn.zeros",
        ["1 fan connector reads zero", "{n} fan connectors read zero"],
        ["لا وصلات", "وصلة مروحة واحدة قراءتها صفر", "وصلتا مروحة قراءتهما صفر", "{n} وصلات مراوح قراءتها صفر", "{n} وصلة مروحة قراءتها صفر", "{n} وصلة مروحة قراءتها صفر"],
    ),
    // Troubleshoot tiles
    ("ts.n_tools", ["1 tool", "{n} tools"], ["لا أدوات", "أداة واحدة", "أداتان", "{n} أدوات", "{n} أداةً", "{n} أداة"]),
    ("ts.n_attention", ["1 thing to look at", "{n} things to look at"], ["لا شيء يستحق الانتباه", "أمر واحد يستحق الانتباه", "أمران يستحقان الانتباه", "{n} أمور تستحق الانتباه", "{n} أمرًا يستحق الانتباه", "{n} أمر يستحق الانتباه"]),
    // Apply: the page title once a run ended with problems
    ("p6.finished_n", ["Finished with 1 problem", "Finished with {n} problems"], ["انتهى", "انتهى مع مشكلة واحدة", "انتهى مع مشكلتين", "انتهى مع {n} مشكلات", "انتهى مع {n} مشكلةً", "انتهى مع {n} مشكلة"]),
    ("p6.n_packages", ["1 package", "{n} packages"], ["لا حزم", "حزمة واحدة", "حزمتان", "{n} حزم", "{n} حزمةً", "{n} حزمة"]),
    // category tiles (Apps, Tweaks)
    ("tiles.apps", ["1 app", "{n} apps"], ["لا تطبيقات", "تطبيق واحد", "تطبيقان", "{n} تطبيقات", "{n} تطبيقًا", "{n} تطبيق"]),
    ("tiles.changes", ["1 change", "{n} changes"], ["لا تغييرات", "تغيير واحد", "تغييران", "{n} تغييرات", "{n} تغييرًا", "{n} تغيير"]),
    ("tiles.settings", ["1 setting", "{n} settings"], ["لا إعدادات", "إعداد واحد", "إعدادان", "{n} إعدادات", "{n} إعدادًا", "{n} إعداد"]),
    (
        "tiles.rec_left",
        ["1 recommended setting is not applied yet.", "{n} recommended settings are not applied yet."],
        [
            "لا إعدادات موصى بها متبقية.",
            "إعداد واحد موصى به لم يُطبَّق بعد.",
            "إعدادان موصى بهما لم يُطبَّقا بعد.",
            "{n} إعدادات موصى بها لم تُطبَّق بعد.",
            "{n} إعدادًا موصى به لم يُطبَّق بعد.",
            "{n} إعداد موصى به لم يُطبَّق بعد.",
        ],
    ),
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
        ["1 change pending", "{n} changes pending"],
        ["لا تغييرات معلّقة", "تغيير واحد معلّق", "تغييران معلّقان", "{n} تغييرات معلّقة", "{n} تغييرًا معلّقًا", "{n} تغيير معلّق"],
    ),
    (
        "hist.changes",
        ["1 change · run {}", "{n} changes · run {}"],
        ["لا تغييرات · التشغيل {}", "تغيير واحد · التشغيل {}", "تغييران · التشغيل {}", "{n} تغييرات · التشغيل {}", "{n} تغييرًا · التشغيل {}", "{n} تغيير · التشغيل {}"],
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
    PLURALS.iter().chain(super::dash6::PLURALS).chain(super::ttests::PLURALS).chain(super::redesign::PLURALS)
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
