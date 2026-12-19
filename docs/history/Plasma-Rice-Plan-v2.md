# Plasma Rice — المرحلة الثانية (تجربة شبيهة بـ Caelestia/Ambxst فوق Plasma)

التاريخ: 2026-12-19 — النظام: CachyOS، Plasma 6.8.4، KWin 6.8.4 (Wayland)

## 1. التشخيص (لماذا يبدو الحالي "basic")
- `AnimationDurationFactor=0.25` في `~/.config/kdeglobals` → الأنيميشن أسرع 4 مرات من الافتراضي. هذا هو سبب الإحساس بالسرعة المبالغ فيها.
- ثيم الأيقونات `klassy-dark` يرث Fluent لكنه يحتوي `places` و`apps` بنمط Breeze تطغى على أيقونات Fluent → المجلدات تبدو قديمة.
- Plasma لوحده لا يقدم ما كان في Caelestia: لوحة تحكم منبثقة (Wi-Fi/Bluetooth/صوت/سطوع)، Dashboard للأداء والميديا والتقويم، OSD حديث للصوت والسطوع، Launcher عائم. هذا الفرق الحقيقي وليس الألوان.

## 2. ما الذي كان في Caelestia/Ambxst (وكلاهما مبني على Quickshell)
Bar بجزر، Control Center، Dashboard (أداء CPU/RAM/GPU، ميديا، تقويم، طقس)، OSD متحرك، Launcher، إشعارات، ألوان من الخلفية، أنيميشن ناعمة (منحنيات Material).

## 3. الخيارات بعد البحث

| الخيار | ماذا يعطي | الاستقرار | المصدر |
|---|---|---|---|
| **A. Noctalia فوق KWin (موصى به)** | Bar + Control Center + Dashboard + Launcher + OSD + إشعارات + Dock + ألوان Material من الخلفية — أقرب تجربة لـ Caelestia | جيد: في المستودع الرسمي `extra/noctalia 5.8.0`، توثيق رسمي لـ Plasma، تحديثات أسبوعية | [Noctalia على KDE](https://docs.noctalia.dev/noctalia/compositor-settings/kde/) |
| B. Plasma أصلي + Widgets | KDE Control Station + Widgets ميديا/أداء/تقويم داخل اللوحة | الأعلى استقرارا لكن أقل إبهارا | [KDE Control Station](https://store.kde.org/p/2196105) |
| C. NextKde (KOS Shell) | Shell كامل بأسلوب Liquid Glass | تجريبي: الإصدار v0.1.1، يبني KWin effects وزخرفة نوافذ خاصة | [NextKde](https://github.com/NextKde/NextKde) |
| D. quickshell-kde | Bar/Dock/Launcher | Pre-release تجريبي | GitHub |

### حدود Noctalia على KWin (من توثيقهم الرسمي، بصراحة)
- ✅ يعمل: Bar، اللوحات، Dock، Launcher، Control Center، الإعدادات، OSD، System Tray، Virtual Desktops، الإشعارات (عبر Plasma).
- ⚠️ قائمة النوافذ في الـ Dock/Taskbar عبر KWin script (أضعف من Hyprland).
- ❌ لا يعمل: Clipboard history، Screenshot widget (نستعمل Spectacle)، Night light (نستعمل Night Color من Plasma)، Keyboard layout widget (يبقى مؤشر Plasma)، Screen Time.
- Plasma يبقى كما هو تحته: KWin، System Settings، Dolphin، Klassy، Material You → لا نخسر الاستقرار. Noctalia مجرد طبقة فوقه، وإيقافها = إلغاء autostart وإرجاع لوحة Plasma.
- ملاحظة: `noctalia-qs` يتعارض مع `quickshell` — لا يوجد أي منهما مثبتا حاليا، فلا تعارض.

## 4. خطة التنفيذ للخيار A
1. Snapshot (snapper) + نسخة من `~/.config` إلى `~/Backups/before-noctalia`.
2. إصلاحات سريعة: `AnimationDurationFactor=1.0`، تصحيح أيقونات Fluent، تفعيل Glide/Scale/Overview مع blur.
3. تثبيت `noctalia` من `extra` (يسحب `noctalia-qs`).
4. ضبط Noctalia: Bar علوي أو سفلي بجزر، Control Center، Dashboard (أداء + ميديا + تقويم + طقس)، OSD، ألوان من الخلفية، تعطيل wallpaper الخاص به كي تبقى خلفية Plasma.
5. إخفاء/حذف لوحة Plasma الحالية (110) مع الاحتفاظ بتصديرها للرجوع.
6. ربط اختصارات KWin بـ `noctalia msg ...` (Meta للـ Launcher، Meta+A للـ Control Center، Meta+D للـ Dashboard).
7. Autostart عبر Plasma، إعادة دخول، تحقق، Snapshot نهائي، سحب صلاحية root والتحقق من `sudo -n true`.

## 5. الرجوع (Rollback)
حذف autostart لـ Noctalia → `pacman -Rs noctalia` → استيراد لوحة Plasma المحفوظة. أو الإقلاع من snapshot عبر grub-btrfs (لا يشمل `/home`، لذلك النسخة في `~/Backups`).

## 6. ما طُبّق فعليا (2026-12-19) — نهج "مشكلة تلو الأخرى" بدل Shell كامل
- Snapshots: قبل = 150، بعد = 167. نسخ: `~/Backups/before-step-fixes`، `~/Backups/step-fixes-done-config`.
- مدير الملفات: Thunar (الذي كان في Caelestia) + `thunar-volman` + `tumbler` + `gvfs` + `thunar-archive-plugin`. ستايل Caelestia في `~/.config/gtk-3.0/thunar.css` مع ألوان ديناميكية من Material You، ومستورد في `gtk.css`. أصبح الافتراضي لـ `inode/directory`. Dolphin باق مثبتا.
- Plasma style: `darkly` بدل Breeze → أيقونات التراي من Fluent بدل أيقونات Breeze المدمجة.
- `AnimationDurationFactor=1.0` (كان 0.25).
- Widgets (AUR، بعد مراجعة PKGBUILD): AppGrid (قائمة Super)، Resources Monitor، Plasmusic Toolbar، KDE Control Station، Event Calendar.
- اختصارات: Meta = AppGrid، Meta+Alt+A = Control Station، Meta+Alt+C = Calendar.
- الرجوع: `pacman -Rs` للحزم + استعادة `plasma-org.kde.plasma.desktop-appletsrc` و `plasmarc` من `~/Backups/before-step-fixes/config`.

## 7. Noctalia فوق KWin (2026-12-19)
- Snapshots: قبل = 168، بعد التثبيت = 170، النهائي = 171 ("after-noctalia"). نسخ: `~/Backups/before-noctalia`، `~/Backups/noctalia-done-config`.
- الحزمة: `noctalia 5.8.0` من المستودع الرسمي. الإعداد: `~/.config/noctalia/config.toml`. الحالة: `~/.local/state/noctalia/`.
- الاختيارات: ألوان من الخلفية (m3-content)، شريط سفلي عائم بكبسولات، لوحات Glass، Desktop widgets، Alt+Tab carousel، OSD عمودي يمين، زوايا شاشة دائرية.
- Plasma: حُذفت لوحة 110 (نسخة كاملة في `~/Backups/before-noctalia/plasma-appletsrc-with-panel`)، و OSD الخاص بـ Plasma معطل (`plasmarc [OSD] Enabled=false`). شاشة القفل وخلفية سطح المكتب من Plasma. ألوان التطبيقات ما زالت من kde-material-you-colors (نفس الخلفية).
- الاختصارات: Meta = Launcher (عبر `~/.local/bin/noctalia-dbus-bridge`)، Meta+A = Control Center، Alt+Tab / Alt+Shift+Tab = محوّل Noctalia، Meta+Tab = محوّل KWin الاحتياطي.
- التشغيل التلقائي: `~/.config/autostart/noctalia.desktop`.

### الرجوع الكامل
1. `rm ~/.config/autostart/noctalia.desktop` ثم `pkill noctalia`.
2. استعادة `plasma-org.kde.plasma.desktop-appletsrc` و `plasmashellrc` من `~/Backups/before-noctalia/` مع إيقاف plasmashell أولا.
3. `kwriteconfig6 --file plasmarc --group OSD --key Enabled true`، وحذف `Meta` من `[ModifierOnlyShortcuts]` في `kwinrc`، وإرجاع Alt+Tab لـ KWin من System Settings → Shortcuts.
4. `sudo pacman -Rs noctalia`.

## 8. التطبيقات الافتراضية (2026-12-19)
- Snapshots: قبل = 173، النهائي ("after-default-apps") بعدها مباشرة. نسخ: `~/Backups/before-default-apps` (فيه `mimeapps.list` الأصلي)، `~/Backups/default-apps-done-config`.
- ثُبّت من المستودع الرسمي: `cosmic-files`، `loupe`، `papers`، `showtime`، `ghostty`.
- الافتراضي: المجلدات = COSMIC Files، الصور = Loupe، PDF = Papers، الفيديو = Showtime، الصوت = Audacious (بدون تغيير)، الطرفية = Ghostty (`kdeglobals` و `Ctrl+Alt+T` وزر Thunar).
- Ghostty: `~/.config/ghostty/config`، ألوانه من قالب Noctalia (`theme = noctalia`).
- حُذف `plasma-systemmonitor` فقط. Mission Center: `Ctrl+Shift+Esc`، والضغط على widget الأداء في شريط Noctalia.
- Darkly: `~/.config/darklyrc` (CornerRadius 10، شفافية 85–90% للأشرطة والقوائم).
- الألوان: Noctalia يأخذ ألوانه الآن من خلفية Plasma نفسها (WhiteSur dark).
- الرجوع: نسخ `mimeapps.list` من النسخة الاحتياطية، `sudo pacman -S plasma-systemmonitor`، وحذف الحزم الخمس بـ `pacman -Rs`.

## 9. تنظيف المكررات وثيم GTK الحديث (2026-12-19)
- Snapshots: قبل = 179، بعد الحذف = 181، النهائي = بعد 183 ("after-dedupe-gtk"). نسخ: `~/Backups/before-dedupe-gtk`، `~/Backups/dedupe-gtk-done-config`.
- حُذف: cosmic-files، dolphin، gwenview، haruna (+mpv، mpvqt)، konsole، alacritty. أُخفي KWrite (`~/.local/share/applications/org.kde.kwrite.desktop`).
- تطبيق واحد لكل دور: Thunar، Loupe، Papers (Firefox يبقى متصفحا)، Showtime، Ghostty، Kate، Audacious، Mission Center.
- ثُبّت: `adw-gtk-theme`، `starship`. GTK = adw-gtk3-dark بألوان Noctalia (قوالب gtk3/gtk4). Thunar = ستايل Caelestia على ألوان Noctalia (`~/.config/gtk-3.0/thunar-caelestia.css`).
- Ghostty: `~/.config/ghostty/config` (Quick terminal على Ctrl+`). Starship: preset catppuccin-powerline + لوحة Noctalia، مفعّل في `~/.config/fish/config.fish`.
- الشريط: thickness 52، scale 1.25، أيقونات المهام ملونة بحجم 1.7.
- الخلفيات: `~/Pictures/Wallpapers` (43)، منتقي Noctalia على Meta+Alt+W وزر في الشريط. تغيير الخلفية يغيّر Plasma وألوان KDE تلقائيا.
- الاختصارات: Meta+Tab = Overview، Alt+Tab = مبدّل KWin، مبدّل Noctalia معطّل.

## 10. أيقونات واختصارات ويندوز (2026-12-19)
- الأيقونات: Win11 و Win11-dark من `~/Backups/before-plasma-rice/old-store-themes/icons` إلى `~/.local/share/icons`. klassy-dark يرث الآن Win11-dark (`klassyrc [SystemIconGeneration]`) فتبقى الأيقونات ثابتة مع أي تغيير للخلفية والألوان. GTK أيضا على klassy-dark.
- الاختصارات (عبر kglobalaccel D-Bus): Meta+E Thunar، Meta+D و Meta+M تصغير كل النوافذ (سكربت minimizeall، يبقي شريط Noctalia والـ widgets ظاهرة)، Meta+Up تكبير، Meta+Down تصغير، Meta+Shift+S لقطة منطقة، Print = Spectacle، Meta+V الحافظة، Meta+S البحث، Meta+R تشغيل (KRunner)، Meta+N الإشعارات، Meta+X قائمة الطاقة، Meta+Space تبديل اللغة. أُلغي Peek at Desktop و Quick Tile أعلى/أسفل و Klipper على Meta+V.
- نسخة: `~/Backups/windows-keys-done-config`.

## 11. Fixes round 2 (2026-12-19)
- Root cause of Super key not opening launcher: `plasmashell / activate application launcher` held `Meta` (no Kickoff exists anymore). Cleared it; bound `noctalia-launcher.desktop/_launch` to `Meta` and `Alt+F1` via kglobalaccel. Removed kwinrc `[ModifierOnlyShortcuts] Meta` (bridge no longer used; files kept).
- Verified software side: `Window Close=Alt+F4` registered; Spectacle RectangularRegion invoked via kglobalaccel opens the overlay. If keys still fail → keyboard side (Fn-lock / Win-lock on UGREEN combo).
- Bar: `[bar.main] auto_hide = true`, `smart_auto_hide = true`, `auto_hide_reserve_space = false` → maximized windows use full 1440px; bar reveals at bottom edge.
- Launcher cleanup (local NoDisplay copies in ~/.local/share/applications, list in ~/Backups/before-keys-fix2/hidden-apps.txt). Thunar renamed "File Explorer"; Filelight renamed "Disk Usage (Filelight)".
- Backup before: ~/Backups/before-keys-fix2. Rollback: copy files back, delete the local .desktop overrides, `kbuildsycoca6`.
- Desktop widgets: removed my 5 config-defined widgets from config.toml and settings.toml (backup ~/Backups/before-widgets-reset) so the user re-adds them via the Noctalia editor.
- Darkly fix: CornerRadius and MenuItemHeight belong to `[Common]`, not `[Style]` (the old CornerRadius was ignored). Now `[Common] CornerRadius=12, MenuItemHeight=8`, `[Style] MenuOpacity=78`. plasmashell restarted.

## 12. Polishing (2026-12-19)
- Desktop right-click (containment 76 `[ActionPlugins][0][RightButton;NoModifier]`): hidden add widgets, edit mode, add panel, manage activities, run command, lock, logout, configure shortcuts, remove, Plasma wallpaper (bypasses Noctalia). Kept: open terminal, display settings, configure desktop.
- Corners unified: Klassy WindowCornerRadius 8→12 (matches Darkly 12).
- Fonts already unified (Inter 10, JetBrainsMono NF 10; Arabic fallback Noto Naskh kept as chosen earlier).
- Thunar: menubar hidden (⋯ menu), breadcrumb location bar, Delete action shown, recursive search, short dates.
- Animations unchanged (factor 1.0, blur, magic lamp).
- Notifications: `[notification] position=bottom_right, max_visible=3, group_by_app, show_app_name` (section is `[notification]`, not `[notifications]`).
- Noctalia crashed 08:00:41 (xdg_popup protocol error, upstream bug). Now runs as systemd user unit `~/.config/systemd/user/noctalia.service` (shipped unit, Restart=on-failure, RestartSec=1, WantedBy=plasma-workspace-wayland.target). Old autostart .desktop moved to ~/Backups/before-widgets-reset/.
- Removed cachyos-packageinstaller (pacman -Rns), Shelly kept as the only package manager GUI, Cachy-Update kept (updater). Snapshots 190 (pre) / 192 (post). Root revoked.

## 13. Pre-seed fixes (2026-12-19)
- Bottom gap: correct Noctalia key is `[bar.main] reserve_space = false` (not `auto_hide_reserve_space`). With `auto_hide = true`, `smart_auto_hide = true` (visible on empty desktop, hidden over windows, reveal at bottom edge). KWin MaximizeArea now 2560x1440.
- Win key alone: kglobalaccel binding (noctalia-launcher `_launch=Meta`) is correct and fires via invokeShortcut, but a bare Win tap from the UGREEN keyboard never reaches kglobalaccel. Fix = keyd (extra repo): `leftmeta = overload(meta, macro(leftmeta+s))` (plain `M-s` emitted a bare "s") → tap = Win+S (Noctalia search), hold = Meta. Config draft: ~/Backups/keyd/default.conf → /etc/keyd/default.conf, `systemctl enable --now keyd` (needs root).
- Window buttons unified: Klassy `ButtonIconStyle=SystemIconTheme`, `SystemIconSize=SystemIcon16`, title margins 7; GTK3/GTK4 CSD buttons styled by `~/.config/gtk-{3,4}.0/window-controls.css` (imported from gtk.css): square, 46px wide, full-height, Win11 red close hover. Same Win11-dark window-* icons on both. Limits: Electron apps that draw their own frame (Discord, Claude desktop, Steam) keep their own buttons.
- Wallpapers: old 42 images moved to ~/Backups/old-wallpapers (current Cachy_Topography6.jpg kept). New: ~/Pictures/Wallpapers/<category> — dharmx/walls (aerial, abstract, calm, cold, fogsmoke→Fog, mountain, nature, painting, digital, poly, outrun, stalenhag) + D3Ext/aesthetic-wallpapers (MIT) → 623 images ≥1920px landscape, deduplicated, 1.2 GB.
- keyd installed and verified with `keyd monitor` (each Win tap → Noctalia Search). Snapshots 193/195. Meta removed from noctalia-launcher (Alt+F1 kept) to avoid double toggles. Root revoked.

## 14. Golden seed
- Post-reboot check passed. Snapshot #196 (important=yes). Root revoked.
