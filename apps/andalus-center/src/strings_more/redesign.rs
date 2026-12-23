//! Strings of the redesigned window: rail, search, home, parts, settings. Same format as strings.rs
//! (key, English, Arabic).
pub const STRINGS: &[(&str, &str, &str)] = &[
    ("page.home", "Home", "الرئيسية"),
    ("page.perf", "Performance", "الأداء"),
    ("page.games", "Games", "الألعاب"),
    ("page.settings", "Settings", "الإعدادات"),
    ("rail.more", "More", "المزيد"),
    ("rail.badge", "{}, {} waiting", "{}، {} بانتظارك"),
    ("win.minimize", "Minimise", "تصغير"),
    ("win.maximize", "Maximise or restore", "تكبير أو استعادة"),
    // search
    ("find.title", "Find", "البحث"),
    ("find.hint", "Find a setting, an app or a fix", "ابحث عن إعداد أو تطبيق أو إصلاح"),
    ("find.start", "Type a few letters, in Arabic or English", "اكتب بضعة أحرف، بالعربية أو بالإنجليزية"),
    ("find.none", "Nothing found. Try another word", "لا نتيجة. جرّب كلمة أخرى"),
    ("find.page", "Page", "صفحة"),
    ("find.app", "App", "تطبيق"),
    ("find.app_here", "App, installed", "تطبيق مثبّت"),
    ("keys.find", "Find anything", "البحث عن أي شيء"),
    ("keys.up", "Back", "رجوع"),
    // games
    ("games.title", "Games", "الألعاب"),
    ("games.sub", "What helps games start and run well", "ما يساعد الألعاب على العمل والتشغيل بسلاسة"),
    ("games.launch_d", "Build the line that Steam starts a game with", "ركّب السطر الذي يشغّل به Steam اللعبة"),
    ("games.eac_d", "Games with Easy Anti-Cheat, step by step", "الألعاب التي تستخدم Easy Anti-Cheat، خطوة بخطوة"),
    ("games.fix", "A game does not start or stutters", "لعبة لا تعمل أو تتقطع"),
    ("games.fix_d", "Checks for games, Steam and the graphics driver", "فحوص للألعاب وSteam وتعريف كرت الشاشة"),
    ("games.apps", "Game stores and tools", "متاجر الألعاب وأدواتها"),
    ("games.apps_d", "Steam, Heroic, Lutris and others", "Steam وHeroic وLutris وغيرها"),
    // settings
    ("set.colors", "Colours", "الألوان"),
    ("set.shape", "Shape of my PC", "شكل الجهاز"),
    ("set.safety", "Safety and undo", "الأمان والتراجع"),
    ("set.about", "About", "عن البرنامج"),
];
