#!/usr/bin/env bash
# Andalus Desktop: build the Rust app (apps/andalus-desktop), install it with its launchers, systemd user unit,
# layouts and their widget overlays, the taskbar previews, fit the layouts to this monitor, enable the reviewed Noctalia
# plugins once, index the wallpaper library and apply the default layout (Canvas).
# Needs: sudo pacman -S --needed base-devel rust gtk4 gtk4-layer-shell pipewire-audio inter-font noto-fonts
# Optional: Noctalia (desktop layouts and widgets), libnotify. Works on layer-shell compositors (KDE, Hyprland, Sway, niri).
# Run as the desktop user, NOT root. Then: python3 scripts/apply-shortcuts.py (Win+Alt+W / Win+Alt+L / Win+Alt+B).
# See docs/09-andalus-desktop.md. Everything after the build is data/tasks/andalus-desktop.sh, which
# Andalus Studio runs too (with /usr/bin/andalus-desktop from the package); it has --check (read-only).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"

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

# 1. Build (release, ~1 min the first time) and install the binary
(cd "$here" && cargo build --release --locked -p andalus-desktop)
"$HOME/.local/bin/andalus-desktop" --quit >/dev/null 2>&1 || true
install -Dm755 "$here/target/release/andalus-desktop" "$HOME/.local/bin/andalus-desktop"

# 2. The rest for this user: Andalus Studio 0.3 retired, icon, launchers, user unit, layouts and
#    overlays, taskbar previews, display fonts, lock screen, reviewed plugins, wallpaper index,
#    first layout (data/tasks/andalus-desktop.sh)
ANDALUS_DESKTOP_BIN="$HOME/.local/bin/andalus-desktop" ANDALUS_REINDEX=1 ANDALUS_FILES="$here" ANDALUS_DATA="$here/data" \
  bash "$here/data/tasks/andalus-desktop.sh"
