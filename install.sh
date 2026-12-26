#!/usr/bin/env bash
# Install (or update) Andalus Center and Andalus Studio from the latest GitHub release.
#
#   curl -fsSL https://raw.githubusercontent.com/yosefhaidanw/cachyos-noctalia-desktop/main/install.sh | bash
#
# Run it as your normal user (not with sudo): pacman asks for your password once.
# It downloads the two packages and SHA256SUMS into a temporary folder, checks them, installs
# them with pacman, then opens Andalus Center, which guides you through the rest.
#   ANDALUS_TAG=v0.7.10  a specific release instead of the latest
#   ANDALUS_FROM=<dir>   install the files already in <dir> (no download)
set -euo pipefail

main() {

REPO="yosefhaidanw/cachyos-noctalia-desktop"
say() { printf '\033[1m%s\033[0m\n' "$*"; }
die() { printf '\033[1;31m%s\033[0m\n' "$*" >&2; exit 1; }

[ "$(id -u)" -ne 0 ] || die "Run this as your normal user, not with sudo. / شغّله كمستخدم عادي، بدون sudo."
command -v pacman >/dev/null || die "Andalus needs an Arch-based system with pacman (CachyOS). / يحتاج أندلس نظامًا مبنيًا على Arch مثل CachyOS."
[ "$(uname -m)" = x86_64 ] || die "Andalus packages are for x86_64 PCs. / الحزم لأجهزة x86_64 فقط."
for c in curl sha256sum; do command -v "$c" >/dev/null || die "Missing: $c"; done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"

if [ -n "${ANDALUS_FROM:-}" ]; then
  say "Using the files in $ANDALUS_FROM"
  cp "$ANDALUS_FROM"/andalus-center-*.pkg.tar.zst "$ANDALUS_FROM"/andalus-studio-*.pkg.tar.zst "$ANDALUS_FROM"/SHA256SUMS . \
    || die "$ANDALUS_FROM needs andalus-center-*.pkg.tar.zst, andalus-studio-*.pkg.tar.zst and SHA256SUMS"
else
  api="https://api.github.com/repos/$REPO/releases/${ANDALUS_TAG:+tags/}${ANDALUS_TAG:-latest}"
  say "Finding the release… / البحث عن الإصدار…"
  json=$(curl -fsSL -H "Accept: application/vnd.github+json" "$api") \
    || die "Could not reach GitHub ($api). / تعذّر الوصول إلى GitHub."
  tag=$(printf '%s' "$json" | grep -o '"tag_name": *"[^"]*"' | head -1 | sed 's/.*"\([^"]*\)"$/\1/')
  urls=$(printf '%s' "$json" | grep -o '"browser_download_url": *"[^"]*"' | sed 's/.*"\(https[^"]*\)"$/\1/' \
    | grep -E '/(andalus-(center|studio)-[^/]*\.pkg\.tar\.zst|SHA256SUMS)$' || true)
  [ "$(printf '%s\n' "$urls" | grep -c .)" -eq 3 ] || die "Release ${tag:-?} does not have the two packages and SHA256SUMS."
  say "Downloading Andalus ${tag#v}… / تنزيل أندلس ${tag#v}…"
  while read -r u; do curl -fL --progress-bar -o "${u##*/}" "$u" || die "Download failed: $u"; done <<< "$urls"
fi

say "Checking the files… / التحقق من الملفات…"
sha256sum -c SHA256SUMS || die "The files do not match SHA256SUMS: nothing was installed. / الملفات لا تطابق: لم يُثبَّت شيء."

say "Installing (pacman asks for your password)… / التثبيت (سيطلب pacman كلمة المرور)…"
sudo pacman -U --needed andalus-center-*.pkg.tar.zst andalus-studio-*.pkg.tar.zst < /dev/tty   # stdin is this script under curl | bash

# An update: restart the Studio if it already runs (a new install starts it from Andalus Center).
if systemctl --user is-active -q andalus-desktop.service 2>/dev/null; then
  systemctl --user restart andalus-desktop.service || true
fi

say "Done. Opening Andalus Center… / تم. فتح مركز أندلس…"
if [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] && command -v andalus-center >/dev/null; then
  # not from the download folder: it is deleted when this script ends, and a program without a
  # folder cannot open some terminals (Ghostty: "error.FileNotFound", "PostForkError")
  (cd "$HOME" && setsid -f andalus-center >/dev/null 2>&1 < /dev/null) || true
else
  echo "Open Andalus Center from the app menu. / افتح مركز أندلس من قائمة التطبيقات."
fi
}

# The whole script is read before anything runs (a cut download does nothing).
main "$@"
