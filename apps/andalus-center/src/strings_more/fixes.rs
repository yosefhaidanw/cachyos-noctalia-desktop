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
];
