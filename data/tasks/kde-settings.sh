#!/usr/bin/env bash
# KDE look and input, key by key (hardware-independent): Darkly widget + Plasma style, Klassy icons
# and Win11-style window buttons, Inter / JetBrains Mono fonts, Ghostty as terminal, Plasma OSD off
# (Noctalia draws it), KWin blur/contrast/magic lamp, Win+D minimises all, Bibata cursor, us+ara
# keyboard layouts, the bare Win key left to keyd, and the same theme for GTK apps (gsettings).
# Then Klassy regenerates its icon themes and KWin reloads. Run inside the Plasma session.
# Only the keys listed here are written (kwriteconfig6); nothing else in those files changes.
# Since docs/14 the same look is data: the "andalus" look preset (data/appearance/) plus the
# kde-desktop-basics tweak, which the Andalus desktop and the kde-settings tweak include (journalled,
# undoable). This script stays for running by hand; a test checks that the preset sets every key
# listed here. With KDE Material You Colors installed, the colours come from the wallpaper.
source "$(dirname "$0")/lib/common.sh"
have kreadconfig6 && have kwriteconfig6 || { [ "$CHECK" = 1 ] && cannot "kreadconfig6/kwriteconfig6 missing (package kconfig)"; echo "missing kwriteconfig6 (package kconfig)" >&2; exit 1; }

FONT="Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
# file | group | key | value
KEYS="kdeglobals|KDE|widgetStyle|Darkly
kdeglobals|KDE|AnimationDurationFactor|1.0
kdeglobals|Icons|Theme|klassy-dark
kdeglobals|General|TerminalApplication|ghostty
kdeglobals|General|TerminalService|com.mitchellh.ghostty.desktop
kdeglobals|General|font|$FONT
kdeglobals|General|menuFont|$FONT
kdeglobals|General|toolBarFont|$FONT
kdeglobals|General|smallestReadableFont|Inter,8,-1,5,400,0,0,0,0,0,0,0,0,0,0,1
kdeglobals|General|fixed|JetBrainsMono Nerd Font,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1
kdeglobals|WM|activeFont|Inter,10,-1,5,600,0,0,0,0,0,0,0,0,0,0,1
plasmarc|Theme|name|darkly
plasmarc|OSD|Enabled|false
darklyrc|Common|CornerRadius|12
darklyrc|Common|MenuItemHeight|8
darklyrc|Style|MenuOpacity|78
darklyrc|Style|MenuBarOpacity|85
darklyrc|Style|ToolBarOpacity|85
darklyrc|Style|TabBarOpacity|90
kwinrc|Plugins|blurEnabled|true
kwinrc|Plugins|contrastEnabled|true
kwinrc|Plugins|magiclampEnabled|true
kwinrc|Plugins|squashEnabled|false
kwinrc|Plugins|minimizeallEnabled|true
kwinrc|Effect-blur|BlurStrength|8
kwinrc|Effect-blur|NoiseStrength|2
kwinrc|org.kde.kdecoration2|library|org.kde.klassy
kwinrc|org.kde.kdecoration2|theme|Klassy
kwinrc|org.kde.kdecoration2|BorderSize|None
kwinrc|org.kde.kdecoration2|BorderSizeAuto|false
kwinrc|org.kde.kdecoration2|ButtonsOnLeft|M
kwinrc|org.kde.kdecoration2|ButtonsOnRight|IAX
klassy/klassyrc|Windeco|ButtonShape|FullHeightRectangle
klassy/klassyrc|Windeco|ButtonIconStyle|SystemIconTheme
klassy/klassyrc|Windeco|SystemIconSize|SystemIcon16
klassy/klassyrc|Windeco|IconSize|Medium
klassy/klassyrc|Windeco|BoldButtonIcons|Fine
klassy/klassyrc|Windeco|BoldTitle|false
klassy/klassyrc|Windeco|DrawTitleBarSeparator|false
klassy/klassyrc|Windeco|MatchTitleBarToApplicationColor|true
klassy/klassyrc|Windeco|WindowCornerRadius|12
klassy/klassyrc|ButtonSizing|ButtonCornerRadius|Custom
klassy/klassyrc|ButtonSizing|ButtonCustomCornerRadius|0
klassy/klassyrc|ButtonSizing|FullHeightButtonWidthMarginLeft|15
klassy/klassyrc|ButtonSizing|FullHeightButtonWidthMarginRight|15
klassy/klassyrc|ButtonColors|ButtonBackgroundColorsActive|TitleBarTextNegativeClose
klassy/klassyrc|ButtonColors|ButtonBackgroundColorsInactive|TitleBarTextNegativeClose
klassy/klassyrc|ButtonColors|ButtonBackgroundOpacityActive|10
klassy/klassyrc|ButtonColors|ButtonBackgroundOpacityInactive|10
klassy/klassyrc|TitleBarOpacity|OverrideTitleBarOpacityActive|true
klassy/klassyrc|TitleBarOpacity|OverrideTitleBarOpacityInactive|true
klassy/klassyrc|TitleBarOpacity|TitleBarOpacityActive|75
klassy/klassyrc|TitleBarOpacity|OpaqueMaximizedTitleBars|false
klassy/klassyrc|TitleBarSpacing|TitleAlignment|AlignLeft
klassy/klassyrc|TitleBarSpacing|TitleBarTopMargin|7
klassy/klassyrc|TitleBarSpacing|TitleBarBottomMargin|7
klassy/klassyrc|TitleBarSpacing|TitleBarLeftMargin|4
klassy/klassyrc|ButtonSizing|FullHeightButtonSpacingLeft|0
klassy/klassyrc|ButtonSizing|FullHeightButtonSpacingRight|0
klassy/klassyrc|ButtonSizing|LockFullHeightButtonSpacingLeftRight|true
klassy/klassyrc|ButtonSizing|IntegratedRoundedRectangleBottomPadding|1
klassy/klassyrc|ButtonColors|ButtonOverrideColorsActiveClose|{\"BackgroundHover\":[196,43,28],\"BackgroundPress\":[178,42,27],\"IconHover\":[255,255,255],\"IconPress\":[255,255,255]}
klassy/klassyrc|ButtonColors|ButtonOverrideColorsInactiveClose|{\"BackgroundHover\":[196,43,28],\"BackgroundPress\":[178,42,27],\"IconHover\":[255,255,255],\"IconPress\":[255,255,255]}
klassy/klassyrc|ButtonColors|OnPoorIconContrastActive|Nothing
klassy/klassyrc|ButtonColors|OnPoorIconContrastInactive|Nothing
klassy/klassyrc|ButtonBehaviour|ShowOutlineOnHoverActive|false
klassy/klassyrc|ButtonBehaviour|ShowOutlineOnHoverInactive|false
klassy/klassyrc|ButtonBehaviour|ShowOutlineOnPressActive|false
klassy/klassyrc|ButtonBehaviour|ShowOutlineOnPressInactive|false
klassy/klassyrc|ButtonBehaviour|ShowCloseOutlineOnHoverActive|false
klassy/klassyrc|ButtonBehaviour|ShowCloseOutlineOnHoverInactive|false
klassy/klassyrc|ButtonBehaviour|ShowCloseOutlineOnPressActive|false
klassy/klassyrc|ButtonBehaviour|ShowCloseOutlineOnPressInactive|false
klassy/klassyrc|TitleBarSpacing|LockTitleBarLeftRightMargins|false
klassy/klassyrc|TitleBarSpacing|PercentMaximizedTopBottomMargins|100
klassy/klassyrc|WindowOutlineStyle|ColorizeWindowOutlineWithButton|false
klassy/klassyrc|WindowOutlineStyle|LockWindowOutlineStyleActiveInactive|true
klassy/klassyrc|WindowOutlineStyle|WindowOutlineStyleActive|WindowOutlineCustomColor
klassy/klassyrc|WindowOutlineStyle|WindowOutlineStyleInactive|WindowOutlineCustomColor
klassy/klassyrc|WindowOutlineStyle|WindowOutlineCustomColorOpacityActive|100
klassy/klassyrc|WindowOutlineStyle|WindowOutlineCustomColorOpacityInactive|100
klassy/klassyrc|WindowOutlineStyle|WindowOutlineContrastFromColorSchemeActive|false
klassy/klassyrc|WindowOutlineStyle|WindowOutlineContrastFromColorSchemeInactive|false
klassy/klassyrc|WindowOutlineStyle|WindowOutlineContrastOpacityActive|25
klassy/klassyrc|WindowOutlineStyle|WindowOutlineContrastOpacityInactive|25
klassy/klassyrc|SystemIconGeneration|KlassyDarkIconThemeInherits|Win11-dark
klassy/klassyrc|SystemIconGeneration|KlassyIconThemeInherits|Win11
kcminputrc|Mouse|cursorTheme|Bibata-Modern-Classic
kcminputrc|Mouse|cursorSize|24
kxkbrc|Layout|Use|true
kxkbrc|Layout|LayoutList|us,ara"

# GTK apps (GNOME settings, read by GTK/libadwaita): schema | key | value
GSET="org.gnome.desktop.interface|gtk-theme|'adw-gtk3-dark'
org.gnome.desktop.interface|icon-theme|'klassy-dark'
org.gnome.desktop.interface|font-name|'Inter 10'
org.gnome.desktop.interface|monospace-font-name|'JetBrainsMono Nerd Font 10'
org.gnome.desktop.wm.preferences|button-layout|'icon:minimize,maximize,close'"

[ "$CHECK" = 1 ] || echo "KDE settings:"
changed=0
while IFS='|' read -r file group key value; do
  [ -n "$file" ] || continue
  [ "$(kreadconfig6 --file "$file" --group "$group" --key "$key")" = "$value" ] && continue
  if [ "$CHECK" = 1 ]; then differ "$file [$group] $key=$value"
  else kwriteconfig6 --file "$file" --group "$group" --key "$key" "$value"; echo "  $file [$group] $key=$value"; changed=1; fi
done <<< "$KEYS"

# the bare Win tap is keyd's (Win key opens search): no KWin modifier-only shortcut on Meta
if [ -n "$(kreadconfig6 --file kwinrc --group ModifierOnlyShortcuts --key Meta)" ]; then
  if [ "$CHECK" = 1 ]; then differ "kwinrc [ModifierOnlyShortcuts] Meta (removed)"
  else kwriteconfig6 --file kwinrc --group ModifierOnlyShortcuts --key Meta --delete; changed=1; fi
fi

# gsettings only reach dconf through the session bus (no bus: not checked, not written)
if have gsettings && user_bus; then
  while IFS='|' read -r schema key value; do
    gsettings list-keys "$schema" 2>/dev/null | grep -qx -- "$key" || continue
    now="$(gsettings get "$schema" "$key" | tr -s ' ')"
    [ "$now" = "$value" ] && continue
    if [ "$CHECK" = 1 ]; then differ "gsettings $schema $key $value"
    else gsettings set "$schema" "$key" "$value"; echo "  gsettings $key $value"; fi
  done <<< "$GSET"
elif [ "$CHECK" = 0 ]; then
  echo "  (no session bus: GTK gsettings skipped)"
fi

# colours from the wallpaper: KDE Material You Colors makes the MaterialYouDark scheme once it has run
scheme="$DATA_HOME/color-schemes/MaterialYouDark.colors"
if have kde-material-you-colors && [ "$(kreadconfig6 --file kdeglobals --group General --key ColorScheme)" != MaterialYouDark ]; then
  if [ "$CHECK" = 1 ]; then differ "kdeglobals [General] ColorScheme=MaterialYouDark (colours from the wallpaper)"
  else
    if [ ! -f "$scheme" ] && user_bus; then
      pgrep -f kde-material-you-colors >/dev/null 2>&1 || setsid -f kde-material-you-colors >/dev/null 2>&1 < /dev/null
      for _ in $(seq 40); do [ -f "$scheme" ] && break; sleep 0.5; done
    fi
    if [ -f "$scheme" ] && have plasma-apply-colorscheme; then plasma-apply-colorscheme MaterialYouDark >/dev/null 2>&1 || kwriteconfig6 --file kdeglobals --group General --key ColorScheme MaterialYouDark
    elif [ -f "$scheme" ]; then kwriteconfig6 --file kdeglobals --group General --key ColorScheme MaterialYouDark
    else echo "  Material You colours follow at the next login (kde-material-you-colors autostart)"; fi
    echo "  kdeglobals [General] ColorScheme=MaterialYouDark"
  fi
fi

# Klassy generates klassy / klassy-dark (inheriting Win11) from klassyrc
icons="$DATA_HOME/icons/klassy-dark/index.theme"
if have klassy-settings; then
  if [ "$CHECK" = 1 ]; then [ -f "$icons" ] || differ "generate the klassy-dark icon theme (klassy-settings -g)"
  elif [ $changed = 1 ] || [ ! -f "$icons" ]; then
    klassy-settings -g >/dev/null 2>&1 || echo "  warning: klassy-settings -g failed (run it once inside the Plasma session)"
  fi
elif [ "$CHECK" = 0 ]; then
  echo "  klassy-settings missing: install klassy (AUR) for the window buttons and icons"
fi

if [ "$CHECK" = 0 ] && [ $changed = 1 ]; then
  have qdbus6 && qdbus6 org.kde.KWin /KWin reconfigure >/dev/null 2>&1 || true
  echo "KDE settings applied. Log out/in (or restart plasmashell) for Darkly/Plasma style changes."
fi
finish
