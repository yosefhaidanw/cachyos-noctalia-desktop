//! Strings of the category tiles (Apps and Tweaks pages; same format as strings.rs: key, English,
//! Arabic). Counts are in plural.rs (`tiles.*`).
pub const STRINGS: &[(&str, &str, &str)] = &[
    ("tiles.recommended", "Recommended", "موصى به"),
    // the setting groups of the Tweaks page
    ("tgrp.performance", "Performance", "الأداء"),
    ("tgrp.performance.d", "Power profile, process priorities and the CPU scheduler.", "وضع الطاقة وأولويات البرامج ومجدول المعالج."),
    ("tgrp.gaming", "Gaming", "الألعاب"),
    ("tgrp.gaming.d", "Wine and Proton, the game overlay and GPU control.", "Wine وProton وطبقة معلومات اللعبة والتحكم في بطاقة الرسوميات."),
    ("tgrp.security", "Security & network", "الأمان والشبكة"),
    ("tgrp.security.d", "The firewall: what may reach this PC from the network.", "الجدار الناري: ما يُسمح له بالوصول إلى هذا الحاسوب من الشبكة."),
    ("tgrp.hardware", "Hardware & drivers", "العتاد والتعريفات"),
    ("tgrp.hardware.d", "Graphics drivers and Bluetooth.", "تعريفات الرسوميات والبلوتوث."),
    ("tgrp.desktop", "Desktop", "سطح المكتب"),
    ("tgrp.desktop.d", "The Andalus desktop, its themes, fonts and effects.", "سطح مكتب أندلس وسماته وخطوطه وتأثيراته."),
    ("tgrp.input", "Keyboard", "لوحة المفاتيح"),
    ("tgrp.input.d", "Windows-style shortcuts, the language keys and the number pad.", "اختصارات على طريقة ويندوز، ومفاتيح اللغة، ولوحة الأرقام."),
    ("tgrp.browser", "Brave browser", "متصفح Brave"),
    ("tgrp.browser.d", "A quieter, more private Brave.", "متصفح Brave أهدأ وأكثر خصوصية."),
    ("tgrp.maintenance", "Maintenance", "الصيانة"),
    ("tgrp.maintenance.d", "What opens at login, and freeing space.", "ما يُفتح عند الدخول، وتحرير المساحة."),
];
