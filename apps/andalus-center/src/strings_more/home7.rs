//! Strings of the home page since the pool (pages/home.rs): key, English, Arabic; and its counted texts.
use super::plural::Plural;

pub const STRINGS: &[(&str, &str, &str)] = &[
    ("h7.repair", "Repair", "أصلحها"),
    ("h7.now", "Now", "الآن"),
    ("h7.minutes", "In use, last two minutes", "المستخدم في آخر دقيقتين"),
    ("h7.hand", "At hand", "في متناولك"),
    ("h7.lately", "Lately", "في الأيام الأخيرة"),
    ("h7.disk", "Disk", "القرص"),
    ("h7.offer", "You may like", "قد يعجبك"),
    ("h7.never", "Not checked for updates here yet", "لم نفحص التحديثات من هنا بعد"),
    ("h7.restart", "Restart to finish the last update", "أعد التشغيل لإكمال آخر تحديث"),
    ("h7.restart_d", "Until then a new device may not work", "قد لا يعمل جهاز جديد قبل ذلك"),
    // a service by what it does: "Bluetooth has stopped"
    ("h7.stopped", "{} has stopped", "توقفت خدمة {}"),
    ("h7.stopped_d", "It can be started again", "يمكن تشغيلها من جديد"),
    // what was changed, where the change has no name of its own
    ("h7.pointer", "Pointer", "المؤشر"),
    ("h7.switcher", "Switching windows (Alt+Tab)", "التنقل بين النوافذ (Alt+Tab)"),
    ("h7.defaults", "Default apps", "التطبيقات الافتراضية"),
    ("h7.bluetooth", "Bluetooth", "البلوتوث"),
    // what is offered: a name and what one gets (suggest::words)
    ("offer.drivers", "Drivers for this PC", "تعريفات هذا الحاسوب"),
    ("offer.drivers.d", "Installs the graphics driver that suits your card", "يثبّت التعريف المناسب لكرت الشاشة عندك"),
    ("offer.keyd-win-search", "The Win key opens search", "مفتاح Win يفتح البحث"),
    ("offer.keyd-win-search.d", "Press Win and type; its other shortcuts stay as they are", "اضغط Win واكتب، وتبقى اختصاراته الأخرى كما هي"),
    ("offer.cachyos-services", "Programs in front go first", "الأولوية لما أمامك"),
    ("offer.cachyos-services.d", "Games and open programs come before work in the background", "تتقدم الألعاب والبرامج المفتوحة على أعمال الخلفية"),
    ("offer.firewall-lan-sharing", "A firewall that lets you share", "جدار ناري لا يمنع المشاركة"),
    ("offer.firewall-lan-sharing.d", "Keeps others out; LocalSend and KDE Connect still work at home", "يمنع الغرباء، ويبقى LocalSend وKDE Connect يعملان في شبكتك"),
    ("offer.bluetooth", "Bluetooth ready from the start", "البلوتوث جاهز منذ الإقلاع"),
    ("offer.bluetooth.d", "Headphones, controllers and mice connect by themselves", "تتصل السماعات وأذرع التحكم والفأرات من تلقاء نفسها"),
    ("offer.brave-debloat", "Brave without the extras", "متصفح Brave بلا إضافات زائدة"),
    ("offer.brave-debloat.d", "No rewards, wallet, VPN, news or AI in the browser", "بلا مكافآت ولا محفظة ولا VPN ولا أخبار ولا ذكاء اصطناعي"),
    ("offer.brave-user", "Stronger protection in Brave", "حماية أقوى في Brave"),
    ("offer.brave-user.d", "Blocks more trackers; Brave becomes the default, with WhatsApp", "يحجب متتبعين أكثر، ويصير المتصفح الافتراضي ومعه WhatsApp"),
    ("offer.ntsync", "Smoother Windows games", "ألعاب ويندوز أكثر سلاسة"),
    ("offer.ntsync.d", "Games that run through Proton get faster and stutter less", "تصبح ألعاب Proton أسرع وأقل تقطعًا"),
    ("offer.mangohud-config", "Frames and heat while you play", "الإطارات والحرارة وأنت تلعب"),
    ("offer.mangohud-config.d", "Ctrl+Shift+F10 shows and hides them in the corner of a game", "يُظهرها الاختصار Ctrl+Shift+F10 في زاوية اللعبة ويخفيها"),
    ("offer.andalus-desktop", "The Andalus desktop", "سطح مكتب أندلس"),
    ("offer.andalus-desktop.d", "Its look, taskbar, search and shortcuts, set up in one go", "مظهره وشريطه وبحثه واختصاراته دفعة واحدة"),
    ("offer.unified-window-buttons", "The same buttons on every window", "أزرار واحدة لكل النوافذ"),
    ("offer.unified-window-buttons.d", "Minimise, maximise and close look alike in every program", "التصغير والتكبير والإغلاق بشكل واحد في كل برنامج"),
    ("offer.andalus-wallpapers", "640 wallpapers", "640 خلفية"),
    ("offer.andalus-wallpapers.d", "Picked by hand, in 13 themes. A large download: 1.4 GB", "منتقاة بعناية في 13 موضوعًا. التنزيل كبير: 1.4 GB"),
    ("offer.hello-autostart-off", "No welcome window at sign-in", "بلا نافذة ترحيب عند الدخول"),
    ("offer.hello-autostart-off.d", "CachyOS Hello stays closed; you still find it in the menu", "يبقى CachyOS Hello مغلقًا، وتجده في القائمة"),
];

pub const PLURALS: &[Plural] = &[
    ("h7.changed", ["1 setting changed", "{n} settings changed"], ["لم يتغير شيء", "تغيّر إعداد واحد", "تغيّر إعدادان", "تغيّرت {n} إعدادات", "تغيّر {n} إعدادًا", "تغيّر {n} إعداد"]),
    ("h7.pk_in", ["1 package installed", "{n} packages installed"], ["لا حزم جديدة", "تثبيت حزمة", "تثبيت حزمتين", "تثبيت {n} حزم", "تثبيت {n} حزمة", "تثبيت {n} حزمة"]),
    ("h7.pk_out", ["1 package removed", "{n} packages removed"], ["لم تُزَل حزم", "إزالة حزمة", "إزالة حزمتين", "إزالة {n} حزم", "إزالة {n} حزمة", "إزالة {n} حزمة"]),
    ("h7.needs", ["One thing needs you", "{n} things need you"], ["لا شيء ينتظرك", "أمر واحد يحتاج إليك", "أمران يحتاجان إليك", "{n} أمور تحتاج إليك", "{n} أمرًا يحتاج إليك", "{n} أمر يحتاج إليك"]),
];
