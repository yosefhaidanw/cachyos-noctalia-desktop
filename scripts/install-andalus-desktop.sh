#!/usr/bin/env bash
# Andalus Desktop: build the Rust app (apps/andalus-desktop), install it with its launchers, systemd user unit,
# layouts and their widget overlays, the taskbar previews, fit the layouts to this monitor, enable the reviewed Noctalia
# plugins once, index the wallpaper library and apply the default layout (Canvas).
# Needs: sudo pacman -S --needed base-devel rust gtk4 gtk4-layer-shell pipewire-audio inter-font noto-fonts
# Optional: Noctalia (desktop layouts and widgets), libnotify. Works on layer-shell compositors (KDE, Hyprland, Sway, niri).
# Run as the desktop user, NOT root. Then: python3 scripts/apply-shortcuts.py (Win+Alt+W / Win+Alt+L / Win+Alt+B).
# See docs/09-andalus-desktop.md.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
bk="$HOME/Backups/andalus-desktop-$(date +%Y%m%d-%H%M%S)"; mkdir -p "$bk"

command -v cargo >/dev/null || { echo "missing: cargo (sudo pacman -S rust)"; exit 1; }
command -v pkg-config >/dev/null && command -v cc >/dev/null || { echo "missing: base-devel (sudo pacman -S --needed base-devel)"; exit 1; }
command -v python3 >/dev/null || { echo "missing: python (sudo pacman -S python)"; exit 1; }
for f in "Inter" "Noto Serif Display"; do
  fc-list : family | grep -F "$f" >/dev/null ||  # (not -q: with pipefail, an early exit reads as a failure)
  echo "  note: font '$f' not found (sudo pacman -S inter-font noto-fonts); text falls back to another font"
done
case "${XDG_CURRENT_DESKTOP:-}" in *GNOME*) echo "GNOME has no layer-shell: Andalus Desktop cannot run there"; exit 1;; esac
pkg-config --exists gtk4-layer-shell-0 || { echo "missing: gtk4-layer-shell (sudo pacman -S gtk4-layer-shell)"; exit 1; }
# Noctalia is optional: without it you get the wallpaper picker and transitions (set through KDE
# Plasma or swww); the desktop layouts need Noctalia's desktop widgets.
noc=0
if command -v noctalia >/dev/null && noctalia msg plugins list >/dev/null 2>&1; then noc=1
else echo "  Noctalia not running: installing the wallpaper part only (layouts need Noctalia)"; fi

# 1. Build (release, ~1 min the first time) and install the binary
(cd "$here" && cargo build --release --locked -p andalus-desktop)
"$HOME/.local/bin/andalus-desktop" --quit >/dev/null 2>&1 || true
# Up to 0.3 this app was "andalus-studio" (that name now belongs to the setup app): retire the old
# binary, unit and launchers, move its data, point Noctalia's bar buttons at the new command.
old=andalus-studio
if [ -e "$HOME/.local/bin/$old" ] || [ -e "$HOME/.config/systemd/user/$old.service" ]; then
  systemctl --user disable --now "$old.service" >/dev/null 2>&1 || true
  "$HOME/.local/bin/$old" --quit >/dev/null 2>&1 || true
  rm -f "$HOME/.local/bin/$old" "$HOME/.config/systemd/user/$old.service" "$HOME/.config/autostart/$old.desktop" \
        "$HOME/.local/share/applications/$old.desktop" "$HOME/.local/share/applications/$old-wallpapers.desktop" \
        "$HOME/.local/share/applications/$old-layouts.desktop" "$HOME/.local/share/icons/hicolor/scalable/apps/$old.svg"
  for d in "${XDG_CACHE_HOME:-$HOME/.cache}" "${XDG_STATE_HOME:-$HOME/.local/state}" \
           "${XDG_DATA_HOME:-$HOME/.local/share}" "${XDG_CONFIG_HOME:-$HOME/.config}"; do
    if [ -d "$d/$old" ] && [ ! -e "$d/andalus-desktop" ]; then mv "$d/$old" "$d/andalus-desktop"; fi
  done
  nc="$HOME/.config/noctalia/config.toml"
  if [ -f "$nc" ] && grep -F "exec $old " "$nc" >/dev/null; then
    cp "$nc" "$bk/"; sed -i "s/exec $old /exec andalus-desktop /g" "$nc"
  fi
  # the old launchers' saved keys would claim Win+Alt+W/L again at the next login
  for n in wallpapers layouts; do
    kwriteconfig6 --file kglobalshortcutsrc --group services --group "$old-$n.desktop" --key _launch --delete 2>/dev/null || true
  done
  echo "  migrated from Andalus Studio 0.3 (re-run scripts/apply-shortcuts.py for Win+Alt+W/L/B)"
fi
install -Dm755 "$here/target/release/andalus-desktop" "$HOME/.local/bin/andalus-desktop"

# 2. Launchers, autostart (resident instance = instant open, auto changes, transitions), layouts,
#    layout overlays (transparent widget layers drawn over the current wallpaper in the Layouts tab)
install -Dm644 "$here/apps/andalus-desktop/data/andalus-desktop.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/andalus-desktop.svg"
gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
for f in andalus-desktop andalus-desktop-wallpapers andalus-desktop-layouts andalus-desktop-bars; do
  install -Dm644 "$here/dotfiles/.local/share/applications/$f.desktop" "$HOME/.local/share/applications/$f.desktop"
done
# resident instance as a systemd user unit (restarted if it ever crashes)
install -Dm644 "$here/dotfiles/.config/systemd/user/andalus-desktop.service" "$HOME/.config/systemd/user/andalus-desktop.service"
lay="$HOME/.config/desktop-layouts/layouts.toml"
[ -e "$lay" ] && cp "$lay" "$bk/"
install -Dm644 "$here/dotfiles/.config/desktop-layouts/layouts.toml" "$lay"
mkdir -p "$HOME/.local/share/andalus-desktop/overlays"
install -m644 "$here"/dotfiles/.local/share/andalus-desktop/overlays/*.png "$HOME/.local/share/andalus-desktop/overlays/"
# taskbar cards (Win+Alt+B): each preset's bar layer, drawn over the current wallpaper
mkdir -p "$HOME/.local/share/andalus-desktop/bar-overlays"
install -m644 "$here"/dotfiles/.local/share/andalus-desktop/bar-overlays/*.png "$HOME/.local/share/andalus-desktop/bar-overlays/"
# (other monitor size or widget look? re-capture them: python3 scripts/capture-layout-previews.py)

# 3. The layouts fit themselves to the first monitor (`output = "auto"`, width/height 0 in
#    layouts.toml): nothing to do here. Set a connector there by hand for another monitor.

# 4. Plugins the layouts use (code-reviewed, docs/09). Enable each once so Noctalia downloads and
#    exports it; applying a layout then turns the on-demand ones off again.
#    They were reviewed at community-plugins 2aa247e. Noctalia downloads the newest revision, so a
#    plugin whose folder changed since then is not enabled (read the diff first, docs/09).
reviewed=2aa247e
repo="$HOME/.local/state/noctalia/plugins/sources/community/repo"
unchanged() {  # 0 = same as reviewed, 1 = changed, 2 = cannot tell yet (source not downloaded)
  [ -d "$repo/.git" ] || return 2
  git -C "$repo" cat-file -e "$reviewed^{commit}" 2>/dev/null || return 1
  git -C "$repo" diff --quiet "$reviewed" HEAD -- "$1"
}
[ $noc = 1 ] || echo "  (no Noctalia: skipping the layout plugins)"
[ $noc = 0 ] || for p in nirusaki/clearclock styrish/modernclock mezoahmedii/quranwidget yahya637/process-monitor; do
  d=${p#*/}
  st=0; unchanged "$d" || st=$?   # (set -e: a bare non-zero status would end the script)
  if [ $st = 1 ]; then
    echo "  SKIPPED $p: changed since review. Read: git -C $repo diff $reviewed HEAD -- $d"
    continue
  fi
  for try in 1 2 3; do noctalia msg plugins enable "$p" >/dev/null 2>&1 && { echo "  enabled $p"; break; }; sleep 3; done
  if [ $st = 2 ] && ! unchanged "$d"; then
    noctalia msg plugins disable "$p" >/dev/null 2>&1
    echo "  DISABLED $p: changed since review. Read: git -C $repo diff $reviewed HEAD -- $d"
  fi
  sleep 5
done

# 5. Display fonts of the layouts (Smooch, SIL OFL; Signature) + a fontconfig rule so the clock
#    widget's bold request does not thicken thin/script faces (docs/09)
mkdir -p "$HOME/.local/share/fonts/andalus" "$HOME/.config/fontconfig/conf.d"
install -m644 "$here"/dotfiles/.local/share/fonts/andalus/* "$HOME/.local/share/fonts/andalus/"
install -m644 "$here/dotfiles/.config/fontconfig/conf.d/61-andalus-display-fonts.conf" "$HOME/.config/fontconfig/conf.d/"
fc-cache -f "$HOME/.local/share/fonts" >/dev/null 2>&1 || true

# 6. Andalus lock screen (Mond clock, glass password field): a lock-screen-only copy of KDE's
#    lock screen QML, chosen through KWin's environment; active from the next login (docs/09).
#    The QML was copied from Plasma 6.8.4: on another Plasma version it is not installed.
shell="$HOME/.local/share/plasma/shells/org.kde.plasma.desktop.andalus"
kv=$(pacman -Q kscreenlocker 2>/dev/null | awk '{print $2}' | cut -d. -f1,2)
if [ "$kv" = "6.8" ] && [ "${ANDALUS_LOCKSCREEN:-1}" = 1 ]; then
  rm -rf "$shell"; mkdir -p "$(dirname "$shell")"
  cp -r "$here/dotfiles/.local/share/plasma/shells/org.kde.plasma.desktop.andalus" "$shell"
  install -Dm644 "$here/dotfiles/.config/systemd/user/plasma-kwin_wayland.service.d/andalus-lock.conf" \
    "$HOME/.config/systemd/user/plasma-kwin_wayland.service.d/andalus-lock.conf"
  echo "  lock screen installed (log out and in once); test: /usr/lib/kscreenlocker_greet --testing --shell org.kde.plasma.desktop.andalus"
else
  echo "  SKIPPED lock screen: kscreenlocker '$kv' (the QML is for KDE Plasma 6.8) or ANDALUS_LOCKSCREEN=0"
fi

# 7. Wallpaper index (thumbnails + colour tags, ~15 s for 600 images on 16 threads), default layout
cp "$HOME/.local/state/noctalia/settings.toml" "$bk/" 2>/dev/null || true
"$HOME/.local/bin/andalus-desktop" index
sleep 2
if [ $noc = 1 ]; then "$HOME/.local/bin/andalus-desktop" layout set clean || echo "  warning: could not apply the Canvas layout"; fi
systemctl --user daemon-reload
systemctl --user enable andalus-desktop.service >/dev/null 2>&1
systemctl --user restart andalus-desktop.service
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
kbuildsycoca6 >/dev/null 2>&1 || true
echo "Done (backup in $bk). Next: python3 scripts/apply-shortcuts.py  -> Win+Alt+W wallpapers, Win+Alt+L layouts, Win+Alt+B taskbars."
