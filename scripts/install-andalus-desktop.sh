#!/usr/bin/env bash
# Andalus Studio: build the Rust app (apps/andalus-studio), install it with its launchers, systemd user unit,
# layouts and their widget overlays, fit the layouts to this monitor, enable the reviewed Noctalia
# plugins once, index the wallpaper library and apply the default layout (Canvas).
# Needs: sudo pacman -S --needed base-devel rust gtk4 gtk4-layer-shell pipewire-audio inter-font noto-fonts
# Optional: Noctalia (desktop layouts and widgets), libnotify. Works on layer-shell compositors (KDE, Hyprland, Sway, niri).
# Run as the desktop user, NOT root. Then: python3 scripts/apply-shortcuts.py (Win+Alt+W / Win+Alt+L).
# See docs/09-andalus-studio.md.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
bk="$HOME/Backups/andalus-studio-$(date +%Y%m%d-%H%M%S)"; mkdir -p "$bk"

command -v cargo >/dev/null || { echo "missing: cargo (sudo pacman -S rust)"; exit 1; }
command -v pkg-config >/dev/null && command -v cc >/dev/null || { echo "missing: base-devel (sudo pacman -S --needed base-devel)"; exit 1; }
command -v python3 >/dev/null || { echo "missing: python (sudo pacman -S python)"; exit 1; }
for f in "Inter" "Noto Serif Display"; do
  fc-list : family | grep -F "$f" >/dev/null ||  # (not -q: with pipefail, an early exit reads as a failure)
  echo "  note: font '$f' not found (sudo pacman -S inter-font noto-fonts); text falls back to another font"
done
case "${XDG_CURRENT_DESKTOP:-}" in *GNOME*) echo "GNOME has no layer-shell: Andalus Studio cannot run there"; exit 1;; esac
pkg-config --exists gtk4-layer-shell-0 || { echo "missing: gtk4-layer-shell (sudo pacman -S gtk4-layer-shell)"; exit 1; }
# Noctalia is optional: without it you get the wallpaper picker and transitions (set through KDE
# Plasma or swww); the desktop layouts need Noctalia's desktop widgets.
noc=0
if command -v noctalia >/dev/null && noctalia msg plugins list >/dev/null 2>&1; then noc=1
else echo "  Noctalia not running: installing the wallpaper part only (layouts need Noctalia)"; fi

# 1. Build (release, ~1 min the first time) and install the binary
(cd "$here/apps/andalus-studio" && cargo build --release --locked)
"$HOME/.local/bin/andalus-studio" --quit >/dev/null 2>&1 || true
install -Dm755 "$here/apps/andalus-studio/target/release/andalus-studio" "$HOME/.local/bin/andalus-studio"

# 2. Launchers, autostart (resident instance = instant open, auto changes, transitions), layouts,
#    layout overlays (transparent widget layers drawn over the current wallpaper in the Layouts tab)
install -Dm644 "$here/apps/andalus-studio/data/andalus-studio.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/andalus-studio.svg"
gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
for f in andalus-studio andalus-studio-wallpapers andalus-studio-layouts; do
  install -Dm644 "$here/dotfiles/.local/share/applications/$f.desktop" "$HOME/.local/share/applications/$f.desktop"
done
# resident instance as a systemd user unit (restarted if it ever crashes); 0.1/0.2 used autostart
rm -f "$HOME/.config/autostart/andalus-studio.desktop"
install -Dm644 "$here/dotfiles/.config/systemd/user/andalus-studio.service" "$HOME/.config/systemd/user/andalus-studio.service"
lay="$HOME/.config/desktop-layouts/layouts.toml"
[ -e "$lay" ] && cp "$lay" "$bk/"
install -Dm644 "$here/dotfiles/.config/desktop-layouts/layouts.toml" "$lay"
mkdir -p "$HOME/.local/share/andalus-studio/overlays"
install -m644 "$here"/dotfiles/.local/share/andalus-studio/overlays/*.png "$HOME/.local/share/andalus-studio/overlays/"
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
"$HOME/.local/bin/andalus-studio" index
sleep 2
if [ $noc = 1 ]; then "$HOME/.local/bin/andalus-studio" layout set clean || echo "  warning: could not apply the Canvas layout"; fi
systemctl --user daemon-reload
systemctl --user enable andalus-studio.service >/dev/null 2>&1
systemctl --user restart andalus-studio.service
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
kbuildsycoca6 >/dev/null 2>&1 || true
echo "Done (backup in $bk). Next: python3 scripts/apply-shortcuts.py  -> Win+Alt+W wallpapers, Win+Alt+L layouts."
