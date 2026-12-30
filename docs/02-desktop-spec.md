# 02 — Desktop specification (the finished state, in detail)

Use this to judge "same quality". Every item is set by the files/scripts in this repo.

## 1. Architecture
| Layer | Component | Notes |
|---|---|---|
| Compositor | KWin 6.8 (Wayland) | stable base; Plasma lock screen, KRunner, System Settings stay |
| Desktop surface | plasmashell folder view | desktop icons + right-click menu only; **no Plasma panel** |
| Shell | **Noctalia** (systemd user unit, `Restart=on-failure`, `RestartSec=1`) | bar, launcher, control center, OSD, notifications, wallpaper picker, clipboard, power menu |
| Widget style | Darkly (+ Plasma style "darkly") | |
| Decoration | Klassy | Win11-like square buttons |
| Icons | `klassy-dark` → inherits **Win11-dark** | yellow Win11 folders everywhere (Qt + GTK); overrides in `icons/overrides` (Explorer for Thunar, Fluent Discord/btop) |
| Cursor | Bibata-Modern-Classic 24 | |
| Colors | wallpaper → Noctalia (shell, GTK, Ghostty, Starship) + kde-material-you-colors (KDE apps) | scheme `m3-monochrome`, dark |

## 2. Noctalia (`~/.config/noctalia/config.toml`)
- Theme: `source = "wallpaper"`, dark, `terminal_colors = "standard"`, `sync_color_scheme = true`.
- Shell: font Inter, `corner_radius_scale = 1.3`, no button borders, animation speed 0.85,
  **screen corners** on (size 18), panels **glass**, control center floating, launcher full/all,
  window switcher carousel (MRU) — Alt+Tab itself is KWin's.
- **Taskbar style**: six presets on **Win+Alt+B** (Andalus Studio → Taskbars; docs/09): Glass Pill
  (default, below), Islands, Centered, Cupertino, Minimal, Side Rail.
- **Bar `main`**: a floating glass pill at the bottom (margin edge 10, ends 14 %), thickness 50,
  content scale 1.25, radius 25, opacity 0.72 + compositor blur, a 1 px `outline_variant` border,
  shadow + contact shadow, font weight 600. Capsules are `surface_container_high` at 0.55 and
  **grouped by role** (`[[bar.main.capsule_group]]`): `apps` = launcher + wallpaper + CPU gauge,
  `status` = keyboard layout + network + bluetooth + volume.
  - start: group `apps`, media (round album art, title scrolls on hover) — center: **taskbar**
    (icon scale 1.7, colored icons, spacing 6, active indicator, inactive 0.88, pinned 0.6)
  - end: tray (drawer; pinned discord, steam — right-click an icon → Pin/Unpin), group `status`
    (network and volume icon only), clock (`Mon 21  01:30`, full date in the tooltip),
    control-center. No notifications icon:
    right-click the clock = Control Center → Notifications (history)
  - **auto-hide**: `auto_hide = true`, `smart_auto_hide = true` (visible on an empty desktop, hidden
    over windows, reveals at the bottom edge; `auto_hide_delay_ms = 350` before it hides), `reserve_space = false` → maximized windows use the
    full 1440 px. (`auto_hide_reserve_space` is a *different* key and does not remove the gap.)
  - Click actions: keyboard layout → `qdbus6 org.kde.keyboard /Layouts …switchToNextLayout`;
    clock → control center calendar (right-click: notifications); sysmon → `missioncenter`.
- OSD: vertical, center-right (Plasma OSD disabled in plasmarc).
- Notifications: `[notification]` (singular!) `position = "bottom_right"`, `max_visible = 3`,
  `group_by_app = true`, `show_app_name = true`.
- Dock: off. Noctalia lock screen: off (Plasma's is used). Telemetry: off.
- Desktop widgets (Noctalia, stored in `~/.local/state/noctalia/settings.toml` so the GUI editor can
  move/resize/edit them; widgets written in config.toml are NOT editable). Default: **Canvas** (`clean`, no
  widgets). Eight **desktop layouts** are picked in **Andalus Studio** with **Win+Alt+L** (cards
  show each layout over the current wallpaper): Canvas (nothing), Horizon (Mond-style spaced weekday,
  sound bars between corner cards), Vantage (date over a big Inter Display clock, labelled
  CPU/GPU/RAM/VRAM pills, media and calendar in the corners), Script, Signature (hand-signed
  Smooch clock with depth), Resonance (liquid-glass clock, album-art glow, silk lines that ripple
  with the sound, drawn by Andalus Studio), Quran, Dashboard — full
  definition, plugins and review in `docs/09-andalus-desktop.md`.
- Wallpaper changes are animated by Andalus Studio (random effect each time; Enter in the picker
  makes the card grow into the wallpaper; hold P to peek) and can happen automatically (timer /
  login / after sleep / after locking) — settings: `s` in the picker.
- Lock screen: KDE's, restyled ("Andalus": Mond clock, glass password field, desktop wallpaper)
  via a lock-screen-only shell package selected in KWin's environment — `docs/09-andalus-desktop.md`.
  Widgets are edited in Andalus's own screen: **Win+Alt+E**, or right click on the desktop → Edit widgets.
  Positions are for 2560x1440 output DP-3 — adapt `output`/`cx`/`cy` on another monitor.
- Templates: builtin ghostty, gtk3, gtk4; community starship.
- Wallpaper library: `~/Pictures/Wallpapers/<Category>`; picker shows folders, "Flatten" shows all.

## 3. Windows and decorations
- Klassy: `ButtonShape=FullHeightRectangle`, square (radius 0), `ButtonIconStyle=SystemIconTheme`,
  `SystemIconSize=SystemIcon16`, buttons right = minimize, maximize, close (`IAX`), left = window menu,
  close hover red, other hovers 10 % tint, title bar 75 % opacity with blur, title left-aligned,
  margins 7/7/4, **window corner radius 12**, no borders.
- GTK3/GTK4 client-side decorations (Loupe, Papers, Showtime, Mission Center, …) are styled by
  `~/.config/gtk-{3,4}.0/window-controls.css`, generated by `data/tasks/lib/window-buttons.sh`:
  46 px wide and exactly as tall as Klassy's title bar (caption ≥ 18 px + top + bottom margin; 32 px
  with the 7/7 margins), pinned to the header bar's top-right corner, same Win11 icons, hover 8 % /
  press 12 % (Klassy's "Opaque" variation of 10 %), close `#c42b1c` / `#b22a1b` with a white icon
  (also Klassy's close override), 12 px corner except when maximised, right-to-left aware. Klassy
  keeps the title bar height when maximised (`PercentMaximizedTopBottomMargins=100`: Klassy 6.7.4
  only applies the percentage when its settings load, so 50 gave 26 px or 32 px depending on when a
  window was maximised). Measured in a nested KWin: Qt, GTK 3, GTK 4 and libadwaita buttons are all
  46 × 32 at the same pixels, normal and maximised.
- The tweak `unified-window-buttons` (task `window-buttons.sh`) also moves Brave/Chrome/Chromium/Edge
  (`browser.custom_chrome_frame=false`), Firefox-family (`browser.tabs.inTitlebar=0`), VS Code
  (`window.titleBarStyle=native`) and Vesktop (`nativeTitleBar`) to KWin's title bar.
- Not controllable: Electron apps that draw their own frame with no native option (Discord, Claude
  desktop, Steam; Obsidian's native frame crashes on Wayland).
- Darkly: `[Common] CornerRadius=12, MenuItemHeight=8`; `[Style] MenuOpacity=78, MenuBarOpacity=85,
  ToolBarOpacity=85, TabBarOpacity=90` → rounded, roomy, translucent+blurred menus.
- KWin effects: blur (strength 8, noise 2), background contrast, **magic lamp** minimize, squash off,
  `minimizeall` script on (Win+D keeps Noctalia visible), animation factor 1.0.
- Fonts: Inter 10 (UI, menus, toolbars), Inter 8 (smallest), Inter 10 SemiBold (titles),
  JetBrainsMono Nerd Font 10 (fixed); Arabic fallback **Noto Naskh Arabic**
  (`~/.config/fontconfig/conf.d/60-arabic-naskh.conf`, hinting slight, antialias on).

## 4. Desktop right-click menu (folder view)
Shown: New ▸, Paste, sort/icon options, Open Terminal (Ghostty), Display Settings, Configure Desktop.
Hidden: Add Widgets, Enter Edit Mode, Add Panel, Activities, Run Command, Lock, Log Out,
Configure Shortcuts, Remove, **Change Wallpaper** (Plasma's dialog bypasses Noctalia's color chain —
change wallpapers only with Win+Alt+W = Andalus Studio).

## 5. File explorer — Thunar (shown as "File Explorer")
- Local override `~/.local/share/applications/thunar.desktop`: `Name=File Explorer`, extra keywords
  (explorer, files, folder) → typing "file" in search returns it first.
- xfconf: menubar hidden (⋯ menu), **breadcrumb** location bar, icon view 100 %, details view 38 %,
  thumbnails always, Delete action shown, recursive search always, short dates, middle-click opens
  tab, last window maximized, sidebar width ~230–290.
- Look: `~/.config/gtk-3.0/thunar-caelestia.css` (Caelestia layout mapped to adw/Noctalia colors).
- Custom action "Open Terminal Here" → `ghostty --working-directory=%f`.
- Plugins: archive, volman, tumbler/ffmpegthumbnailer thumbnails, gvfs (trash, network).

## 6. Terminal — Ghostty (`~/.config/ghostty/config`)
Noctalia colors, JetBrainsMono Nerd Font 12 with ligatures, cell height +8 %, opacity 0.90 + blur,
padding 14/10 balanced, server-side decorations (Klassy), bar cursor blinking, hide mouse while typing,
copy-on-select, no close confirmation, fish shell integration.
Quick terminal: **Ctrl+`** drops down from the top (45 %, autohide).
Splits: Ctrl+Shift+D (right), Ctrl+Shift+S (down), Ctrl+Shift+W close, Ctrl+Shift+Arrows move,
Ctrl+Shift+Z zoom, Ctrl+Shift+R reload. Prompt: starship `catppuccin-powerline` with Noctalia palette.

## 7. Default apps (one per role)
| Role | App | | Role | App |
|---|---|---|---|---|
| Files | Thunar | | Terminal | Ghostty |
| Images | Loupe | | Text | Kate |
| PDF / ebooks | Papers | | Web | Brave (hardened, see §7a) |
| Video | Showtime | | Office | ONLYOFFICE |
| Audio | Audacious | | Archives | Ark |
| System monitor | Mission Center | | Screenshots | Spectacle |
| Packages | Shelly | | Updates | Cachy-Update (tray) |
| Disk usage | Filelight ("Disk Usage (Filelight)") | | Settings | System Settings (kept, styled) |
| Messaging | WhatsApp (Brave app / PWA) | | | |

Removed duplicates: Dolphin, Gwenview, Haruna/mpvqt, Konsole, Alacritty, COSMIC Files,
Plasma System Monitor, CachyOS Package Installer.
WhatsApp: Meta ships no Linux client, and every "desktop" wrapper (ZapZap, WasIstLos, Whatsie…) is
third-party code that can read decrypted messages. So WhatsApp Web is a Brave app (PWA): official code only,
Chromium sandbox, Brave's fast security updates. Installed by policy `WebAppInstallForceList`
(`brave-hnpfjngllnobngcgfapefoaidbinmjnm-Default.desktop`, renamed "WhatsApp"), own window and taskbar icon,
notifications pre-allowed (`NotificationsAllowedForUrls`), autostart (`~/.config/autostart/whatsapp.desktop`),
pinned in Noctalia. Closing the window stops notifications (background mode is off). Dark theme: WhatsApp
Settings → Chats → Theme. (Since 0.20 the policy no longer brings it: it is the app "WhatsApp" in Get
apps, a launcher of its own. A policy file that has it stays.) Log in: phone → Linked devices → Link a device.
Firefox is not installed (Brave is the only browser).

Hidden from the launcher (still installed): see `packages/hidden-launcher-entries.txt`
(Qt dev tools, Vulkan cubes, V4L2 test tools, lstopo, CMake GUI, About Xfce, duplicate
"KDE System Settings", KDE Connect extras, Thunar prefs/volman, btop, nvtop, vim, micro).

## 7a. Brave (the only browser)
`scripts/apply-brave.sh` with Brave closed. Policy file: `brave/policies/andalus-brave.json` →
`/etc/brave/policies/managed/` (check at brave://policy; Brave shows "managed by your organization").

| Area | Setting |
|---|---|
| Removed (policy) | Rewards + Brave Ads, Wallet, VPN, Leo AI + Local AI, News, Talk, Playlist, Wayback Machine, Email Aliases, IPFS |
| Telemetry off (policy) | Web Discovery, P3A analytics, daily usage ping, crash/metrics reports |
| Shields | Trackers & ads: **Aggressive** (profile setting); fingerprinting protection on; HTTPS upgrade **Strict**; referrers capped to strict |
| Cookies | Third-party cookies **blocked** (policy). "Forget me when I close this site" left per-site (global = logged out everywhere) |
| Privacy | Global Privacy Control **on** (the "do not sell/share my data" signal); De-AMP; bounce-tracking (debouncing); tracking-query-parameter stripping; language-fingerprint protection |
| WhatsApp | Installed as an app window (PWA) by policy; notifications allowed for web.whatsapp.com |
| Network | WebRTC = default public interface only (hides local IP, calls still work); no background mode |
| Extensions | uBlock Origin (MV2, Brave-hosted: enable at brave://settings/extensions/v2), Privacy Badger (EFF), Consent-O-Matic (Aarhus University, EU-stars icon: answers cookie pop-ups with "necessary only") |

Not applied on purpose (would hurt everyday use): JavaScript JIT off, "Block scripts", global "Forget me",
non-proxied-UDP WebRTC (breaks calls), Tor windows changes. Do not add extra filter lists or more
privacy extensions: each one adds fingerprint surface and breakage; uBO + Privacy Badger already overlap Shields.

## 8. Shortcuts (Windows-style)
| Keys | Action | Keys | Action |
|---|---|---|---|
| **Win (tap)** | Noctalia search/launcher (keyd → Win+S) | Win+E | File Explorer |
| Win+S | Noctalia search | Alt+F1 | Noctalia launcher |
| Win+D / Win+M | Minimize all (Noctalia stays) | Win+Tab | Overview |
| Alt+Tab / Alt+Shift+Tab | KWin window switcher | Alt+F4 | Close window |
| Win+↑ / Win+↓ | Maximize / minimize | Win+← / Win+→ | Tile half screen |
| Win+A | Control center | Win+N | Notifications |
| Win+V | Clipboard history | Win+X | Power menu |
| Win+R / Alt+Space | KRunner | Win+I | System Settings |
| Win+L | Lock | Win+. | Emoji |
| Win+Space | Next keyboard layout (us/ara) | Win+Shift+S | Region screenshot |
| Print | Spectacle | Ctrl+Shift+Esc | Mission Center |
| Ctrl+Alt+T | Ghostty | Ctrl+` | Ghostty quick terminal |
| Win+Alt+W | Andalus Studio wallpapers (changes the whole theme) | Win+Alt+E | Edit desktop widgets |
| Win+Alt+L | Andalus Studio desktop layouts | | |
Disabled on purpose: KWin "Peek at Desktop" (hid Noctalia), Quick Tile Top/Bottom, Plasma launcher on Meta,
Klipper on Meta+V.

## 9. Helper tools in the launcher
`~/Scripts/*.sh` + launchers: Audio Fix, Bluetooth Fix, WiFi Fix, Display Refresh, Network Full Reset,
System Cleanup, Steam Shader Cache Clear — open in Ghostty (the old launchers pointed to Konsole,
which is removed).
