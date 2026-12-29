//! Texts of the page "Safety net" (pages/safety.rs): key, English, Arabic; and its counted texts.
use super::plural::Plural;

pub const STRINGS: &[(&str, &str, &str)] = &[
    ("page.safety", "Backups", "النسخ الاحتياطي"),
    ("net.again", "Read again", "اقرأ من جديد"),
    // the three
    ("net.system", "The system", "النظام"),
    ("net.system_d", "Snapshots, for when an update or a change breaks something", "لقطات، لحين يُفسد تحديث أو تغيير شيئًا"),
    ("net.files", "Your own files", "ملفاتك"),
    ("net.games", "Game saves", "حفظ الألعاب"),
    ("net.games_d", "A copy of them, for games that do not keep them online", "نسخة منها، للألعاب التي لا تحفظها على الإنترنت"),
    // how one stands
    ("net.last", "{}: last one {}", "{}: آخرها {}"),
    ("net.never", "{}: set up, but nothing was ever saved", "{}: مُعدّ، لكن لم يُحفظ شيء قط"),
    ("net.not_set", "{}: installed, not set up", "{}: مثبّت، غير مُعدّ"),
    ("net.off", "{}: switched off", "{}: متوقف"),
    ("net.failed", "{}: the last run failed", "{}: فشل آخر تشغيل"),
    ("net.unknown", "{}: set up; whether it works is not known", "{}: مُعدّ، ولا يُعرف هل يعمل"),
    ("net.good_before", "last good one {}", "آخر نجاح {}"),
    ("net.by_itself", "runs by itself", "يعمل تلقائيًا"),
    ("net.by_hand", "only when you start it", "يعمل فقط حين تشغّله"),
    ("net.old", "that is a while ago", "مضى على ذلك وقت"),
    ("net.same", "on the same disk: lost with it", "على القرص نفسه: تضيع معه"),
    ("net.other", "on another disk", "على قرص آخر"),
    ("net.away", "on a drive that is not connected now", "على قرص غير متصل الآن"),
    ("net.elsewhere", "on another computer or online", "على حاسوب آخر أو على الإنترنت"),
    ("net.where_na", "where to is not known", "المكان غير معروف"),
    ("net.sys_na", "Its list is for the administrator only. The button shows it.", "قائمتها للمدير وحده. الزر يعرضها."),
    ("net.note_na", "Its own notes could not be read. Open it to see.", "تعذّرت قراءة سجلاته. افتحه لترى."),
    // buttons
    ("net.add", "Add {}…", "أضف {}…"),
    ("net.open", "Open {}", "افتح {}"),
    // the steps, with the words the programs themselves show
    ("net.snapper_1", "Open Btrfs Assistant and choose the tab “Snapper Settings”.", "افتح Btrfs Assistant واختر التبويب «Snapper Settings»."),
    ("net.snapper_2", "Press “New”, type root as the “Config name”, choose / as the “Backup path”, press “Save”.", "اضغط «New»، واكتب root في «Config name»، واختر / في «Backup path»، ثم اضغط «Save»."),
    ("net.snapper_3", "Switch on “Snapper cleanup enabled”, so that old ones go, and press “Apply systemd changes”.", "فعّل «Snapper cleanup enabled» لتُحذف القديمة، ثم اضغط «Apply systemd changes»."),
    ("net.snapper_4", "From then on every update makes one before and one after it.", "ومنذ ذلك الحين تُؤخذ لقطة قبل كل تحديث وأخرى بعده."),
    ("net.timeshift_1", "Open Timeshift and choose “RSYNC”, then a disk to keep the snapshots on: another one than the system's, if you have it.", "افتح Timeshift واختر «RSYNC»، ثم قرصًا تُحفظ عليه اللقطات: غير قرص النظام إن وُجد لديك."),
    ("net.timeshift_2", "Choose how often: daily, and keep 5.", "اختر عدد المرات: يوميًا، مع إبقاء 5."),
    ("net.timeshift_3", "Press “Create” for the first one.", "اضغط «Create» لأخذ الأولى."),
    ("net.kup_1", "Connect a drive that is not the one your files are on.", "صِل قرصًا غير الذي عليه ملفاتك."),
    ("net.kup_2", "Open the System Settings, look for “Backups”, switch on “Backups enabled” and press “Add New Plan…”.", "افتح إعدادات النظام وابحث عن «Backups»، وفعّل «Backups enabled»، ثم اضغط «Add New Plan…»."),
    ("net.kup_3", "Choose the folders, the drive as the destination and how often, and press “Apply”.", "اختر المجلدات، والقرص وجهةً، وعدد المرات، ثم اضغط «Apply»."),
    ("net.pika_1", "Connect a drive that is not the one your files are on.", "صِل قرصًا غير الذي عليه ملفاتك."),
    ("net.pika_2", "Open Pika Backup, press “Setup Backup” and create a new repository on that drive. If you give it a password, keep that in a safe place: without it the copy cannot be opened.", "افتح Pika Backup واضغط «Setup Backup» وأنشئ مستودعًا جديدًا على ذلك القرص. إن وضعت له كلمة مرور فاحفظها في مكان آمن: دونها لا تُفتح النسخة."),
    ("net.pika_3", "Press “Back Up Now”, then switch on “Regularly Create Backups” under “Schedule”.", "اضغط «Back Up Now»، ثم فعّل «Regularly Create Backups» تحت «Schedule»."),
    ("net.other_1", "Connect a drive that is not the one your files are on.", "صِل قرصًا غير الذي عليه ملفاتك."),
    ("net.other_2", "Open {}, choose that drive as the place and your home folder as what to keep.", "افتح {}، واختر ذلك القرص مكانًا للنسخ، ومجلدك الشخصي لما يُنسخ."),
    ("net.other_3", "Make the first copy, then switch on its schedule.", "أنشئ النسخة الأولى، ثم فعّل جدولتها."),
    ("net.ludusavi_1", "Open Ludusavi. Under “OTHER” see that your game launchers are listed.", "افتح Ludusavi، وتأكد تحت «OTHER» أن مشغّلات ألعابك مدرجة."),
    ("net.ludusavi_2", "Under “BACKUP MODE” choose where to in “Back up to”: best on another disk.", "تحت «BACKUP MODE» اختر المكان في «Back up to»، والأفضل قرص آخر."),
    ("net.ludusavi_3", "Press “Preview” to see what it finds, then “Back up”. Do it again now and then.", "اضغط «Preview» لترى ما يجده، ثم «Back up». وكرّر ذلك بين حين وآخر."),
    // what helps against what
    // "All checks"
    ("net.s_ok", "Last snapshot {}", "آخر لقطة {}"),
    ("net.s_old", "Older than two weeks.", "أقدم من أسبوعين."),
    ("net.s_unknown", "Snapshots: set up, the newest is not known", "اللقطات: مُعدّة، وأحدثها غير معروفة"),
    ("net.s_none", "No snapshots of the system", "لا لقطات للنظام"),
    ("net.s_none_d", "After a bad update there would be no way back.", "لا طريق للعودة بعد تحديث سيئ."),
];

pub const PLURALS: &[Plural] = &[
    ("net.snaps", ["1 kept", "{n} kept"], ["لا لقطات محفوظة", "لقطة واحدة محفوظة", "لقطتان محفوظتان", "{n} لقطات محفوظة", "{n} لقطةً محفوظة", "{n} لقطة محفوظة"]),
    ("net.saves", ["1 game", "{n} games"], ["لا ألعاب", "لعبة واحدة", "لعبتان", "{n} ألعاب", "{n} لعبةً", "{n} لعبة"]),
];
