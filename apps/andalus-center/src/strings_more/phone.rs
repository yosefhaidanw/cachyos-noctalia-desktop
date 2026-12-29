//! "Phone and sharing" (pages/phone.rs). What it says of the two programs is from their own pages:
//! the read-me's of LocalSend and of KDE Connect for iOS, userbase.kde.org/KDEConnect and the App
//! Store's entry (read on 27 December 2026).
pub const STRINGS: &[(&str, &str, &str)] = &[
    ("page.phone", "Phone and sharing", "الهاتف والمشاركة"),
    ("ph.link", "Connect your phone", "اربط هاتفك"),
    ("ph.kind", "Phone and sharing", "الهاتف والمشاركة"),
    // the question
    // the room beside the steps
    // the steps
    ("ph.no_open", "{} could not be opened from here. Open it from the menu.", "تعذّر فتح {} من هنا. افتحه من القائمة."),
    ("ph.no_name", "A device without a readable name", "جهاز بلا اسم مقروء"),
    // it is not found
    ("ph.l_net", "The same network", "الشبكة نفسها"),
    ("ph.l_wifi", "This PC is on Wi-Fi: {}.", "هذا الحاسوب على Wi-Fi: ‏{}."),
    ("ph.l_wifi_no", "This PC is on Wi-Fi.", "هذا الحاسوب على Wi-Fi."),
    ("ph.l_cable", "This PC is connected by cable.", "هذا الحاسوب موصول بسلك."),
    ("ph.l_no_net", "This PC is on no home network now.", "هذا الحاسوب ليس على شبكة منزلية الآن."),
    ("ph.l_net_you", "On the phone: Wi-Fi is on, from the same router, not mobile data.", "على الهاتف: Wi-Fi يعمل ومن جهاز التوجيه (الراوتر) نفسه، لا بيانات الجوال."),
    ("ph.l_guest", "No guest Wi-Fi", "ليست شبكة ضيوف"),
    ("ph.l_guest_you", "Guest and public Wi-Fi often keep devices apart. Use the main Wi-Fi at home; in the router's settings this is called “AP\u{a0}isolation”.", "شبكات الضيوف والأماكن العامة تعزل الأجهزة عن بعضها غالبًا. استخدم الشبكة الرئيسية في المنزل؛ ويسمى ذلك في إعدادات الراوتر «AP\u{a0}isolation»."),
    ("ph.l_vpn", "No VPN in between", "لا VPN بينهما"),
    ("ph.l_vpn_yes", "A VPN is on here ({}). Some cut this PC off from your home: allow the local network in its settings, or switch it off while you share.", "يعمل VPN هنا ({}). بعضها يعزل الحاسوب عن شبكة المنزل: اسمح بالشبكة المحلية في إعداداته، أو أوقفه أثناء المشاركة."),
    ("ph.l_vpn_you", "On the phone: the same, if it has a VPN.", "على الهاتف: الأمر نفسه إن كان عليه VPN."),
    ("ph.l_ip", "Still nothing: by address", "لا شيء بعد: بالعنوان"),
    ("ph.l_ip_you", "On the phone, both apps can be given this address: in LocalSend when choosing the device, in KDE Connect for Android under “Add devices by IP”.", "على الهاتف يمكن إعطاء هذا العنوان للتطبيقين: في LocalSend عند اختيار الجهاز، وفي KDE Connect على Android ضمن «Add devices by IP»."),
];
