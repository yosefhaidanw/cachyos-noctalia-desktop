//! Strings of the report for help (key, English, Arabic). The report's own words are in
//! `andalus_core::report`.
pub const STRINGS: &[(&str, &str, &str)] = &[
    // (the search's results that open KDE's own settings)
    ("page.kde", "KDE System Settings", "إعدادات نظام KDE"),
    ("page.report", "Report for help", "تقرير لطلب المساعدة"),
    ("rep.make_one", "Report for help", "تقرير لطلب المساعدة"),
    ("rep.in", "What is in it", "ما فيه"),
    ("rep.out", "What is left out", "ما حُذف منه"),
    ("rep.out_d", "Your name, this PC's name, network names and addresses, serial numbers, passwords and keys, and the names of your files. […] marks a gap.", "اسمك واسم هذا الحاسوب، وأسماء الشبكات وعناوينها، والأرقام التسلسلية، وكلمات المرور والمفاتيح، وأسماء ملفاتك. والعلامة […] تعني أن شيئًا حُذف."),
    ("rep.make", "Make the report", "إعداد التقرير"),
    ("rep.making", "Making the report…", "جارٍ إعداد التقرير…"),
    ("rep.failed", "The report could not be made", "تعذّر إعداد التقرير"),
    ("rep.failed_d", "Nothing was changed. Try again.", "لم يتغير شيء. حاول مرة أخرى."),
    ("rep.text", "The report's text", "نص التقرير"),
    ("rep.save", "Save as a file…", "حفظ في ملف…"),
    ("rep.copy", "Copy the text", "نسخ النص"),
    ("rep.copied", "Copied", "نُسخ النص"),
    ("rep.saved", "Report saved", "حُفظ التقرير"),
    ("rep.save_title", "Save the report", "حفظ التقرير"),
];
