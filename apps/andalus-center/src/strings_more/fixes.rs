//! Strings of the settings files that could not be read or written, and of History in plain words.
//! Same format as strings.rs (key, English, Arabic).

pub const STRINGS: &[(&str, &str, &str)] = &[
    // the app's own files
    ("fx.broken", "Your choices could not be read", "تعذّرت قراءة اختياراتك"),
    ("fx.broken_d", "The file {} is damaged, so Andalus starts with its usual choices: please set the language and the look again. The damaged file was not deleted, it is kept here: {}", "الملف {} تالف، لذلك يبدأ الأندلس باختياراته المعتادة: اضبط اللغة والمظهر من جديد. لم يُحذف الملف التالف، وهو محفوظ هنا: {}"),
    ("fx.broken_there", "The file {} is damaged and could not be moved aside. Andalus uses its usual choices until it is repaired.", "الملف {} تالف ولم يمكن نقله جانبًا. يستخدم الأندلس اختياراته المعتادة إلى أن يُصلَح."),
    ("fx.setup_broken", "The list of your setup could not be read", "تعذّرت قراءة قائمة إعدادك"),
    ("fx.setup_broken_d", "The file {} is damaged. Nothing on your PC changed because of it; a new list begins with what you just did. The damaged file is kept here: {}", "الملف {} تالف. لم يتغيّر شيء في حاسوبك بسببه، وتبدأ قائمة جديدة بما فعلته الآن. الملف التالف محفوظ هنا: {}"),
    ("fx.not_saved", "This choice could not be saved", "تعذّر حفظ هذا الاختيار"),
    ("fx.not_saved_d", "It works now, but will be gone when you open Andalus again.\n\n{}", "يعمل الآن، لكنه سيزول عندما تفتح الأندلس مرة أخرى.\n\n{}"),
    ("fx.why", "Why?", "لماذا؟"),
    // what a run did
    ("fx.setup_of", "{}: setup", "{}: الإعداد"),
    ("fx.app_in", "{} installed", "تثبيت {}"),
    ("fx.app_out", "{} removed", "إزالة {}"),
    ("fx.app_default", "{} as the default app", "{} تطبيقًا افتراضيًا"),
    ("fx.an_undo", "An undo", "تراجع"),
    ("fx.undo_of", "Undone: {}", "تراجع عن: {}"),
    ("fx.in_detail", "In detail", "بالتفصيل"),
    // one setting out of several
    ("fx.undo_one", "Undo only “{}”?", "التراجع عن «{}» فقط؟"),
    ("fx.undo_one_d", "The other changes made with it stay.", "تبقى التغييرات الأخرى التي تمت معه."),
    ("fx.undo_all", "Undo all of it…", "التراجع عن كل ذلك…"),
    ("fx.no_old", "An older Andalus made these changes and did not note which belongs to which setting, so they can only be undone together.", "أجرى هذه التغييرات إصدار أقدم من الأندلس لم يسجّل أيها يخص أي إعداد، لذلك لا يمكن التراجع عنها إلا معًا."),
    ("fx.no_packages", "Programs were installed or removed for it, so it cannot be undone alone.", "ثُبّتت برامج أو أزيلت من أجله، لذلك لا يمكن التراجع عنه وحده."),
    ("fx.no_steps", "Not every step of it has an old value of its own to go back to.", "ليست لكل خطوة فيه قيمة سابقة خاصة بها يمكن الرجوع إليها."),
    ("fx.no_shared", "It shares something with “{}”, so they can only be undone together.", "يشترك في شيء مع «{}»، لذلك لا يمكن التراجع عنهما إلا معًا."),
    ("fx.no_shared_some", "Something else done with it may have changed the same place, so they can only be undone together.", "ربما غيّر شيء آخر تم معه الموضع نفسه، لذلك لا يمكن التراجع عنهما إلا معًا."),
    ("fx.no_later", "Something you changed later may depend on it. Undo that first.", "ربما يعتمد عليه شيء غيّرته لاحقًا. تراجع عن ذلك أولًا."),
    ("fx.no_changed", "It was changed since, so it stays as it is now.", "تغيّر بعد ذلك، فيبقى كما هو الآن."),
    ("fx.off_mixed_d", "“What changed” under “Updates & undo” shows everything that was done together, and can undo all of it.", "يعرض «ما الذي تغيّر» ضمن «التحديثات والتراجع» كل ما تم معًا، ويمكنه التراجع عنه كله."),
];

pub const PLURALS: &[super::plural::Plural] = &[
    // ({}: the first names)
    ("fx.more", ["{} and 1 more", "{} and {n} more"], ["{}", "{} وشيء آخر", "{} وشيئان آخران", "{} و{n} أشياء أخرى", "{} و{n} شيئًا آخر", "{} و{n} شيء آخر"]),
];
