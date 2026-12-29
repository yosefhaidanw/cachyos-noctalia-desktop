//! What works at once, the small question before a program goes, and what the review says about the
//! system update (key, English, Arabic).
pub const STRINGS: &[(&str, &str, &str)] = &[
    // a setting that works at once: what the message says
    ("un.on", "{}: on", "{}: يعمل"),
    ("un.off", "{}: off", "{}: متوقف"),
    ("un.reopen", "{} · in apps you open from now on", "{} · في التطبيقات التي تفتحها من الآن"),
    ("un.login", "{} · after you sign in again", "{} · بعد أن تسجّل الدخول من جديد"),
    ("un.why", "Why?", "لماذا؟"),
    ("un.failed", "{}: that did not work", "{}: لم ينجح ذلك"),
    ("un.failed_back", "Everything is as it was before.", "كل شيء كما كان من قبل."),
    ("un.failed_open", "Not everything could be put back. “What changed” shows what is left.", "تعذّرت إعادة كل شيء كما كان. تجد ما بقي في «ما الذي تغيّر»."),
    ("un.stays", "{} stays as it is", "{}: يبقى كما هو"),
    ("un.waits", "{} waits for your review", "{}: ينتظر مراجعتك"),
    ("un.not_here", "{}: not on this PC", "{}: ليس على هذا الجهاز"),
    ("un.turned_off", "{}: turned off", "{}: أوقفته"),
    // why a setting waits for the review
    ("un.w_root", "It changes the system itself, so it asks for your password.", "يغيّر النظام نفسه، فيطلب كلمة المرور."),
    ("un.w_missing", "It needs {}, which has to be installed first.", "يحتاج إلى {}، ويجب تثبيته أولًا."),
    ("un.w_removes", "Something is removed with it.", "يُحذف شيء معه."),
    ("un.w_bundle", "It sets several things together.", "يضبط عدة أشياء معًا."),
    ("un.w_script", "It takes several steps.", "يحتاج إلى عدة خطوات."),
    ("un.w_service", "It starts something that keeps running in the background.", "يشغّل شيئًا يبقى يعمل في الخلفية."),
    ("un.w_slow", "It takes a while.", "يستغرق بعض الوقت."),
    ("un.w_look", "It is worth a look before it is done.", "يستحق نظرة قبل تنفيذه."),
    // one program goes
    ("un.gone_t", "Remove {}?", "إزالة {}؟"),
    ("un.gone_size", "This frees {}.", "يوفّر هذا {}."),
    ("un.gone_along", "Goes with it, because nothing else needs it: {}", "يذهب معه لأن لا شيء آخر يحتاجه: {}"),
    ("un.gone_yours", "Your files and its settings in your home folder stay. You can install it again at any time.", "تبقى ملفاتك وإعداداته في مجلدك الشخصي، ويمكنك تثبيته من جديد متى شئت."),
    ("un.gone_cannot", "{} cannot be removed", "لا يمكن إزالة {}"),
    ("un.gone_needed", "Other programs need it: {}", "تحتاجه برامج أخرى: {}"),
    ("un.gone_system", "The system needs {}, which would go with it.", "يحتاج النظام إلى {}، وكان سيذهب معه."),
    ("un.gone_nothere", "It is not on this PC any more.", "لم يعد على هذا الجهاز."),
    ("un.gone_title", "Remove {}", "إزالة {}"),
    // the review: the system update that comes with every installation
    ("un.up_t", "First your whole system is updated", "يُحدَّث نظامك كله أولًا"),
    ("un.up_d", "New programs only fit an up-to-date system. This part can take longer than the rest.", "البرامج الجديدة لا تناسب إلا نظامًا محدّثًا، وقد يستغرق هذا أكثر من البقية."),
    ("un.up_none", "New programs only fit an up-to-date system. At the last check there was nothing to update, so this is quick.", "البرامج الجديدة لا تناسب إلا نظامًا محدّثًا. لم يكن هناك ما يُحدَّث عند آخر فحص، فلن يطول هذا."),
    ("un.up_restart", "Restart when it is done.", "أعد التشغيل عند الانتهاء."),
    ("un.up_out", "Sign out and in again when it is done.", "سجّل الخروج ثم الدخول عند الانتهاء."),
    ("un.up_c", "The whole system is updated first.", "يُحدَّث النظام كله أولًا."),
    // what changed
    ("ut.later", "“{}” came later and may depend on it. Undo that first.", "«{}» جاء بعده وربما يعتمد عليه. تراجع عن ذلك أولًا."),
    // take my setup along
    ("ut.mine", "My setup", "إعدادي"),
];
