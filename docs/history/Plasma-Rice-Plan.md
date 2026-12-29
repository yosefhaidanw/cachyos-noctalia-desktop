# خطة تخصيص KDE Plasma: مظهر بيئات Wayland مع استقرار Plasma

**الجهاز:** AndalusPC — CachyOS، Plasma 6.8.3 على Wayland، Ryzen 7 9800X3D، RX 9070 XT
**التاريخ:** 2026-12-19
**الحالة:** مقترح، لم يُنفَّذ منه شيء بعد

---

## 1. التشخيص: لماذا يبدو النظام الآن "مركّباً من قطع"

فحصتُ الإعدادات الحالية فوجدتُ أن عدم الاتساق سببه **خليط من خمسة مصادر مظهر لا تعرف بعضها**:

| العنصر | ما هو مضبوط الآن | المشكلة |
|---|---|---|
| Global Theme | `WhiteSur-dark` (من متجر KDE) | ثيم طرف ثالث بأسلوب macOS |
| الأيقونات | `Win11` (حزمة من 2021، غير محدّثة) | لا تتطابق مع الثيم |
| إطار النوافذ | Aurorae (`WhiteSur` / `Win11OS`) | Aurorae مبني على SVG: أبطأ، ويتشوه مع التحجيم، ولا يصل إلى تطبيقات GTK |
| ثيم GTK | `settings.ini` يقول `Breeze`، و`dconf` يقول `adw-gtk3` | **تعارض مباشر** بين إعدادين |
| ألوان GTK | `~/.config/gtk-{3,4}.0/gtk.css` **كتبه Ambxst** بألوانه | تطبيقات GTK تلوّنت بألوان بيئة أخرى |
| المؤشر | `WhiteSur-cursors` | |
| Firefox | `userChrome.css` من Caelestia | ألوان Caelestia داخل Plasma |
| الطرفية (fish) | إعداد Caelestia بدل إعداد CachyOS | |

**النتيجة:** أزرار الإغلاق لها شكل في Dolphin، وآخر في Firefox، وثالث في Mission Center، والألوان لا تتطابق. الحل ليس إضافة ثيم آخر فوقها، بل **إزالة هذه الطبقات** وبناء طبقة واحدة متسقة من مكونات مصممة لتعمل معاً.

---

## 2. المبدأ: مصدر واحد لكل شيء

```
الخلفية ──► Material You ──► مخطط ألوان KDE واحد ──┬──► تطبيقات Qt/KDE   (Darkly)
                                                   ├──► إطار النوافذ      (Klassy)
                                                   ├──► الشريط والقوائم   (Breeze Plasma Style)
                                                   ├──► تطبيقات GTK 3/4   (Breeze GTK عبر kde-gtk-config)
                                                   └──► Konsole
```

**غيّر الخلفية، فيتلون النظام كله تلقائياً** — هذا هو السلوك الذي أعجبك في Caelestia، لكن داخل Plasma.

---

## 3. المكونات المختارة

| الطبقة | الاختيار | المصدر | سبب الاختيار | البديل المرفوض ولماذا |
|---|---|---|---|---|
| إطار النوافذ والأزرار | **Klassy** 6.7.4 | AUR (حُدّث 16 ديسمبر 2026)، مصدره GitHub الرسمي | يرسم أزرار KWin لكل النوافذ، فيه نمط أزرار **Redmond** (أسلوب Windows)، ويولّد ثيم أيقونات يجعل أزرار تطبيقات GTK مطابقة | Aurorae: بطيء ولا يصل إلى GTK |
| أسلوب التطبيقات | **Darkly** 0.5.49 (مثبّت) | AUR | حديث، يدعم الشفافية مع تمويه KWin الأصلي | **Kvantum**: سبب شائع لعدم الاتساق، ومن المتوقع أن يتوقف دعمه في Plasma 7 |
| ثيم الشريط والقوائم | **Breeze** (الافتراضي) | رسمي | يتبع مخطط الألوان تلقائياً ولا ينكسر مع التحديثات | ثيمات المتجر (WhiteSur, Win11OS): السبب الحالي للفوضى |
| الألوان | **KDE Material You Colors** 2.3.0 | AUR، مطوّر Panel Colorizer نفسه | ألوان مستخرجة من الخلفية لكل النظام وKonsole | |
| شكل الشريط | **Panel Colorizer** 8.3.0 | AUR (حُدّث 11 ديسمبر 2026) | يحوّل الشريط إلى "جزر" منفصلة كأشرطة Hyprland | |
| الأيقونات | **Fluent** (Dark) | AUR، vinceliuice، حُدّثت يونيو 2026 | أسلوب Windows 11 الحديث، ومحدّثة | Win11: آخر تحديث 2021 |
| المؤشر | **Bibata Modern Classic** | مستودع CachyOS | الأكثر شيوعاً في التخصيصات الاحترافية، ومحدّث | |
| الخطوط | **Inter** للواجهة، JetBrains Mono Nerd للطرفية، Noto Naskh Arabic للعربية | المستودع الرسمي | Inter قريب من خط Windows 11، والعربي يبقى كما اخترته | |
| ثيم GTK | **Breeze GTK** | رسمي | يتبع ألوان KDE، وتحسّن تنسيقه لـ GTK 4 في Plasma 6.8 | adw-gtk3 بألوان Ambxst: السبب الحالي لعدم التطابق |
| تطبيقات ترسم إطارها (CSD) | **قواعد نوافذ Plasma 6.8** | مدمج | Plasma 6.8 أضاف قواعد تمنح هذه التطبيقات ظلاً وحدوداً وزوايا دائرية | |
| تأثيرات | المدمجة فقط: Blur، Glide، Magic Lamp، Overview، Sliding popups | مدمج | لا تنكسر مع التحديثات | **Better Blur DX**: يجب إعادة بنائه مع كل تحديث لـ KWin |

### الشكل النهائي المقترح

- **الشريط:** شريط سفلي عائم بأسلوب Windows، مقسّم إلى ثلاث جزر:
  `[ القائمة ]   [ التطبيقات المثبتة والمفتوحة، في المنتصف ]   [ الشبكة • الصوت • البلوتوث • الساعة ]`
  يختفي عند تكبير نافذة ويظهر عند تمرير الماوس على الحافة (**Dodge Windows**).
- **أزرار النوافذ:** تصغير، تكبير، إغلاق على اليمين بأسلوب Windows، **متطابقة في كل التطبيقات قدر الإمكان** (انظر القسم 6).
- **النوافذ:** زوايا دائرية، ظل ناعم، دون التصاق تلقائي.
- **القوائم والإعدادات والنوافذ المنبثقة:** شبه شفافة مع تمويه، بلون واحد.
- **شاشة القفل وشاشة الدخول:** نفس الخلفية ونفس الألوان.
- **تغيير الثيم:** من الخلفية (ألوان تلقائية)، أو من أداة Material You في الشريط (درجات Vibrant / Expressive / Monochrome…، فاتح وداكن).

---

## 4. مراحل التنفيذ

### المرحلة 0: الأمان (قبل أي تغيير)
1. لقطة Snapper: `before-plasma-rice`
2. **نسخة احتياطية لإعدادات المستخدم** (اللقطة لا تشمل `/home`): `~/.config` و`~/.local/share/{plasma,color-schemes,aurorae,icons,konsole,kxmlgui5}` إلى `~/Backups/before-plasma-rice`

### المرحلة 1: تحديث النظام
- يوجد **511 تحديثاً معلقاً**، منها Plasma 6.8.4 والكيرنل 7.3.9 وMesa.
- التحديث **قبل** بناء Klassy وPanel Colorizer ضروري حتى تُبنى على الإصدار النهائي.
- إعادة تشغيل بعده (أنت تعيد التشغيل، ثم أكمل).

### المرحلة 2: إزالة بقايا Hyprland (يحتاج موافقتك — السؤال 1)
- الحزم: `hyprland` و`hyprland-plugin-hyprbars` و`xdg-desktop-portal-hyprland` و`caelestia-shell` و`caelestia-cli` و`caelestia-firefox-theme` و`quickshell-git` و`qtengine`، والحزم التي أضافها Ambxst فقط لأجله.
- `/usr/local/bin/ambxst` و`/usr/local/bin/axctl`، ومدخلات شاشة الدخول الثلاثة.
- **نقل** (لا حذف) مجلدات إعدادهما إلى النسخة الاحتياطية.
- إرجاع إعداد `fish` الأصلي من النسخة الاحتياطية.
- حذف `gtk.css` الذي كتبه Ambxst، وثيم Caelestia من Firefox.
- **لماذا:** إن بقيا وتم تشغيلهما مرة، يعيدان كتابة ملفات GTK وألوانها ويفسدان اتساق Plasma.

### المرحلة 3: تثبيت المكونات
- من المستودع: `bibata-cursor-theme` و`inter-font`
- من AUR (راجعتُ ملفات البناء، ومصادرها GitHub الرسمي بتحقق sha256): `klassy` و`plasma6-applets-panel-colorizer` و`kde-material-you-colors` و`fluent-icon-theme-git`

### المرحلة 4: إزالة الطبقات القديمة
- ثيمات المتجر المحلية: WhiteSur وWin11OS (Global، Plasma Style، Aurorae، الألوان) — **نقلها** للنسخة الاحتياطية.

### المرحلة 5: التطبيق
(كل ما يلي إعدادات مستخدم تُطبق بأدوات KDE الرسمية: `plasma-apply-*` و`kwriteconfig6` وسكربتات Plasma)
1. Darkly كأسلوب تطبيقات، مع شفافية الأشرطة الجانبية والقوائم.
2. Klassy كإطار نوافذ: أزرار Redmond، الترتيب Windows، زوايا دائرية، دون شريط عنوان مزدوج.
3. توليد ثيم أيقونات Klassy فوق Fluent (للأزرار المتطابقة في GTK).
4. Breeze كثيم Plasma، و Breeze GTK، وحذف تعارض `dconf`.
5. Material You: مصدر الألوان من الخلفية، يشمل Konsole.
6. الخطوط والمؤشر.
7. إعادة بناء الشريط: عائم، ثلاث جزر بـ Panel Colorizer، Dodge Windows.
8. التأثيرات المدمجة وسرعة الحركة.
9. قواعد النوافذ لتطبيقات CSD (Firefox، Mission Center، Bottles، Steam).
10. Firefox: استخدام شريط عنوان النظام (Klassy) بدل شريطه.
11. شاشة القفل وشاشة الدخول وشاشة البداية بنفس الخلفية.
12. Konsole: خط، شفافية، ألوان.

### المرحلة 6: الاختبار
- لقطة شاشة لكل تطبيق رئيسي (Dolphin، Konsole، الإعدادات، Firefox، Mission Center، Steam، Bottles) والتحقق من الأزرار والألوان.
- إعادة تشغيل `plasmashell` ثم الجهاز، والتأكد من أن كل شيء ثابت.
- تغيير الخلفية والتأكد من تغيّر الألوان في كل مكان.

### المرحلة 7: الإنهاء
1. لقطة Snapper: `plasma-rice-done`
2. **سحب صلاحية root** والتأكد أنها لم تعد تعمل.
3. تقرير نهائي بما تغيّر وكيف تعكسه.

---

## 5. صلاحية root المؤقتة

**الطريقة:** ملف `sudoers` مؤقت تنشئه **أنت** (يتطلب كلمة سرك)، يسمح لي بتنفيذ `sudo` دون كلمة سر:

```bash
echo '<user> ALL=(ALL) NOPASSWD: ALL' | sudo tee /etc/sudoers.d/99-claude-temp
```
```bash
sudo chmod 440 /etc/sudoers.d/99-claude-temp; and sudo visudo -cf /etc/sudoers.d/99-claude-temp
```

- أتحقق منه بـ `sudo -n true`.
- **في نهاية العمل أحذفه بنفسي** ثم أتحقق أن `sudo -n true` يرفض. إن انقطع العمل لأي سبب، احذفه يدوياً بـ `sudo rm /etc/sudoers.d/99-claude-temp`.
- لا أحتاج كلمة سرك ولن أطلبها.
- **تنبيه:** طوال مدة وجود الملف، أي برنامج يعمل باسمك يستطيع استخدام root. لا تفتح برامج غير موثوقة أثناء العمل.

---

## 6. حدود يجب أن تعرفها (بصراحة)

1. **تطبيقات libadwaita** (Mission Center، Bottles، pwvucontrol) ترسم أزرارها بنفسها. بثيم أيقونات Klassy ستحمل **نفس الرموز**، لكن شكل الزر يبقى أقرب لأسلوب GNOME. الحل الكامل (`gtk-nocsd`) يحقن مكتبة في كل تطبيقات GTK، وهو خيار اختياري لا أوصي به كبداية.
2. **Klassy وPanel Colorizer مبنيان على إصدار Plasma**: بعد تحديث Plasma كبير (مثل 6.9) قد يحتاجان تحديثاً من AUR. إن تأخر:
   - Klassy: يعود KWin تلقائياً إلى إطار Breeze، دون كسر.
   - Panel Colorizer: يظهر الشريط بشكله العادي حتى التحديث.
3. **Firefox وSteam وDiscord** لها واجهاتها الخاصة. ألوانها لن تتغير تلقائياً مع الخلفية، لكن إطارها وأزرارها ستكون من Klassy.
4. لا يوجد في Plasma "عزل" للنوافذ مثل Hyprland، لكن الشكل والانسيابية سيقتربان جداً.

---

## 7. المصادر

- [Klassy — GitHub (paulmcauley)](https://github.com/paulmcauley/klassy) · [إصدارات Klassy](https://github.com/paulmcauley/klassy/releases) · [Klassy 6.7.1 على KDE Discuss](https://discuss.kde.org/t/klassy-theming-utility-v-6-7-1-released/49532)
- [Plasma Panel Colorizer — GitHub](https://github.com/luisbocanegra/plasma-panel-colorizer) · [النقاش على KDE Discuss](https://discuss.kde.org/t/panel-colorizer-for-plasma-6/10675)
- [KDE Material You Colors — PyPI](https://pypi.org/project/kde-material-you-colors/) · [LinuxLinks](https://www.linuxlinks.com/kde-material-you-colors-wallpaper-driven-theming-tool/)
- [Plasma 6.8: ما الجديد (Linuxiac)](https://linuxiac.com/kde-plasma-6-8-heres-whats-coming/) · [Phoronix](https://www.phoronix.com/news/KDE-Plasma-6.8-Autoscroll)
- [Better Blur DX — سجل التغييرات](https://github.com/xarblu/kwin-effects-better-blur-dx/blob/main/CHANGELOG.md) (سبب عدم اختياره: مرتبط بإصدار KWin بالضبط)
- [KDE Rounded Corners](https://github.com/matinlotfali/KDE-Rounded-Corners)
- [kde-gtk-config وأزرار GTK](https://invent.kde.org/zamundaaa/kde-gtk-config/-/blob/master/README.md) · [نقاش plasma-devel مايو 2026](https://mail.kde.org/pipermail/plasma-devel/2026-May/124003.html)
- [GTK-NoCSD (Codeberg)](https://codeberg.org/MorsMortium/gtk-nocsd) · [نقاش KDE حول تطبيقات GTK](https://discuss.kde.org/t/gtk-apps-window-decorations/38520)
- [Fluent Icon Theme (vinceliuice)](https://github.com/vinceliuice/Fluent-icon-theme)
- [ملاحظة حول مستقبل Kvantum في Plasma 7](https://phabricator.kde.org/p/sammonius/)
- أمثلة مرجعية: [plasma-catppuccin-rice](https://github.com/exophs/plasma-catppuccin-rice) · [minimal-rice-kde](https://github.com/NEDRI/minimal-rice-kde)
