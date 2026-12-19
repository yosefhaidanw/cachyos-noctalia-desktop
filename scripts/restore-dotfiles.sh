#!/usr/bin/env bash
# Copy the portable dotfiles into $HOME (with a timestamped backup of anything replaced),
# rewrite /home/akrab -> $HOME, then enable the Noctalia user service.
# Hardware-specific reference files (kwinoutputconfig.json, plasma-org.kde.plasma.desktop-appletsrc,
# kglobalshortcutsrc, kdeglobals, kwinrc, noctalia settings.toml) are NOT copied: the apply-*.sh/py
# scripts set those key by key.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"; src="$here/dotfiles"
bk="$HOME/Backups/before-restore-$(date +%Y%m%d-%H%M%S)"; mkdir -p "$bk"
files=(
  .config/noctalia/config.toml
  .config/gtk-3.0/gtk.css .config/gtk-3.0/window-controls.css .config/gtk-3.0/thunar-caelestia.css .config/gtk-3.0/settings.ini
  .config/gtk-4.0/gtk.css .config/gtk-4.0/window-controls.css .config/gtk-4.0/settings.ini
  .config/ghostty/config .config/MangoHud/MangoHud.conf .config/starship.toml .config/fish/config.fish
  .config/fontconfig/conf.d/60-arabic-naskh.conf
  .config/Thunar/uca.xml .config/Thunar/accels.scm
  .config/kde-material-you-colors/config.conf .config/autostart/kde-material-you-colors.desktop
  .config/systemd/user/noctalia.service
)
copy() { local rel="$1"; [ -e "$HOME/$rel" ] && install -Dm644 "$HOME/$rel" "$bk/$rel"; install -Dm644 "$src/$rel" "$HOME/$rel"; sed -i "s|/home/akrab|$HOME|g" "$HOME/$rel"; echo "  $rel"; }
echo "Restoring (backup in $bk):"
for f in "${files[@]}"; do copy "$f"; done
mkdir -p "$HOME/MangoHud"   # MangoHud log output_folder
(cd "$src" && for f in .local/share/applications/*.desktop; do copy "$f"; done)
(cd "$src" && for f in Scripts/*.sh; do copy "$f"; chmod +x "$HOME/$f"; done)
# WhatsApp: official WhatsApp Web in an isolated Firefox profile "whatsapp" (no third-party client;
# launcher = whatsapp-web.desktop). Only user.js is shipped; the logged-in profile is never in the repo.
if command -v firefox >/dev/null 2>&1; then
  ffdir="$HOME/.config/mozilla/firefox"; [ -d "$ffdir" ] || { [ -d "$HOME/.mozilla/firefox" ] && ffdir="$HOME/.mozilla/firefox"; }
  grep -qx 'Name=whatsapp' "$ffdir/profiles.ini" 2>/dev/null || firefox -CreateProfile "whatsapp $ffdir/whatsapp" >/dev/null 2>&1 || true
  install -Dm644 "$src/firefox-whatsapp/user.js" "$ffdir/whatsapp/user.js"; echo "  firefox profile: whatsapp"
fi
# Thunar settings live in xfconf: stop Thunar + xfconfd, then copy the channel file
pkill -x thunar 2>/dev/null || true; pkill -x xfconfd 2>/dev/null || true; sleep 1
copy .config/xfce4/xfconf/xfce-perchannel-xml/thunar.xml
# Old-style Noctalia autostart must not run in parallel with the systemd unit
rm -f "$HOME/.config/autostart/noctalia.desktop"
systemctl --user daemon-reload
systemctl --user enable noctalia.service
fc-cache -f >/dev/null 2>&1 || true
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
kbuildsycoca6 >/dev/null 2>&1 || true
echo "Done. Start Noctalia now with: systemctl --user restart noctalia"
