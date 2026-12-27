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
#   NO_COLOR=1           plain text
set -euo pipefail

main() {

REPO="yosefhaidanw/cachyos-noctalia-desktop"

# ---------------------------------------------------------------- how it looks

# Colours only for a person at a terminal that has them; the drawing also needs room and UTF-8.
color=0 wide=0
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-dumb}" != dumb ]; then
  color=1
  case "$(locale charmap 2>/dev/null || true)" in UTF-8 | utf8) [ "${TERM:-}" = linux ] || wide=1 ;; esac
fi
cols=$( (stty size < /dev/tty | cut -d' ' -f2) 2>/dev/null || true)
case "$cols" in '' | 0 | *[!0-9]*) cols=80 ;; esac
[ "$cols" -ge 66 ] || wide=0

if [ "$color" = 1 ]; then
  bold=$'\033[1m' dim=$'\033[2m' off=$'\033[0m' green=$'\033[32m' yellow=$'\033[33m' red=$'\033[31m' cyan=$'\033[36m'
else
  bold='' dim='' off='' green='' yellow='' red='' cyan=''
fi

log()  { printf '%s[%s]%s [%s%s%s] %s\n' "$cyan" "$(date +%H:%M:%S)" "$off" "$2" "$1" "$off" "$3"; }
info() { log INFO "$green" "$*"; }
warn() { log WARNING "$yellow" "$*"; }
die()  { log CRITICAL "$bold$red" "$*" >&2; exit 1; }

# The arches of Córdoba, one for each letter. A letter of `arch` is one point: r red stone, c cream
# stone, s sand, w water, a dot nothing. Two rows of points make one line of text.
banner() {
  local arch=(
    sssssssss
    ssccrccss
    srrcrcrrs
    ccr...rcc
    rr.....rr
    cc.....cc
    rr.....rr
    ccc...ccc
    ss.....ss
    s.......s
    s.......s
    s.......s
    s.......s
    ss.....ss
    wwwwwwwww
    .........
  )
  local -A paint=([r]=131 [c]=223 [s]=180 [w]=30)
  case "${COLORTERM:-}" in truecolor | 24bit) paint=([r]='178;58;42' [c]='243;226;196' [s]='214;178;134' [w]='21;94;104') ;; esac
  local kind=5 name=ANDALUS y x n up low line
  [ "${#paint[r]}" -le 3 ] || kind=2
  echo
  if [ "$wide" = 1 ]; then
    for ((y = 0; y < ${#arch[@]}; y += 2)); do
      line='  '
      for ((n = 0; n < ${#name}; n++)); do
        for ((x = 0; x < 9; x++)); do
          up=${arch[y]:x:1} low=${arch[y + 1]:x:1}
          if [ "$y$x" = 44 ]; then
            line+="$bold${name:n:1}$off"
          elif [ "$up$low" = .. ]; then
            line+=' '
          elif [ "$up" = . ]; then
            line+=$'\033['"38;$kind;${paint[$low]}m▄$off"
          elif [ "$low" = . ]; then
            line+=$'\033['"38;$kind;${paint[$up]}m▀$off"
          else
            line+=$'\033['"38;$kind;${paint[$up]};48;$kind;${paint[$low]}m▀$off"
          fi
        done
      done
      printf '%s\n' "$line"
    done
  else
    cat <<'ART'
       _   _  _ ___   _   _   _   _ ___
      /_\ | \| |   \ /_\ | | | | | / __|
     / _ \| .` | |) / _ \| |_| |_| \__ \
    /_/ \_\_|\_|___/_/ \_\____\___/|___/
ART
  fi
  printf '\n  %sAndalus Center%s and %sAndalus Studio%s for CachyOS\n  %shttps://github.com/%s%s\n\n' "$bold" "$off" "$bold" "$off" "$dim" "$REPO" "$off"
}

size() { awk -v b="$1" 'BEGIN { if (b < 100000) printf "%4d B ", b; else printf "%4.1f MB", b / 1000000 }'; }

# get <address> <bytes, or 0 when not known>: download a file here, with a bar.
job=''
get() {
  local file=${1##*/} all=$2 now=0 part bar i
  if [ ! -t 1 ]; then
    curl -fsSL -o "$file" "$1"
    return
  fi
  curl -fsSL -o "$file" "$1" & job=$!
  while :; do
    i=0
    kill -0 "$job" 2>/dev/null || i=1
    now=$(stat -c %s "$file" 2>/dev/null || echo 0)
    bar=''
    if [ "$all" -gt 0 ]; then
      part=$((now * 24 / all)) && [ "$part" -le 24 ] || part=24
      bar=$(printf '%*s' "$part" '' | tr ' ' '#')$(printf '%*s' $((24 - part)) '' | tr ' ' '.')
    fi
    printf '\r\033[K           %s[%s]%s %s  %s' "$cyan" "$bar" "$off" "$(size "$now")" "${file%%-[0-9]*}"
    [ "$i" = 0 ] || break
    sleep 0.1
  done
  printf '\n'
  i=0
  wait "$job" || i=$?
  job=''
  return "$i"
}

# ---------------------------------------------------------------- what it does

banner

[ "$(id -u)" -ne 0 ] || die "run this as your normal user, not with sudo"
command -v pacman >/dev/null || die "Andalus needs an Arch-based system with pacman, such as CachyOS"
[ "$(uname -m)" = x86_64 ] || die "the packages are for x86_64 PCs, this one is $(uname -m)"
for c in curl sha256sum awk; do command -v "$c" >/dev/null || die "missing program: $c"; done

system=$(. /etc/os-release 2>/dev/null && printf '%s' "${PRETTY_NAME:-${NAME:-}}" || true)
info "system: ${system:-Linux}, kernel $(uname -r)"
old=$(pacman -Q andalus-center 2>/dev/null | cut -d' ' -f2 || true)
if [ -n "$old" ]; then info "installed now: Andalus ${old%-*}"; else info "Andalus is not installed yet"; fi

work=$(mktemp -d)
trap '[ -z "$job" ] || kill "$job" 2>/dev/null || true; rm -rf "$work"' EXIT
trap 'printf "\n"; warn "stopped by you: nothing was installed"; exit 130' INT
cd "$work"

if [ -n "${ANDALUS_FROM:-}" ]; then
  info "using the files in $ANDALUS_FROM"
  cp "$ANDALUS_FROM"/andalus-center-*.pkg.tar.zst "$ANDALUS_FROM"/andalus-studio-*.pkg.tar.zst "$ANDALUS_FROM"/SHA256SUMS . \
    || die "$ANDALUS_FROM needs andalus-center-*.pkg.tar.zst, andalus-studio-*.pkg.tar.zst and SHA256SUMS"
else
  api="https://api.github.com/repos/$REPO/releases/${ANDALUS_TAG:+tags/}${ANDALUS_TAG:-latest}"
  info "looking for the ${ANDALUS_TAG:-latest} release"
  json=$(curl -fsSL -H "Accept: application/vnd.github+json" "$api") || die "could not reach GitHub ($api)"
  tag=$(printf '%s' "$json" | grep -o '"tag_name": *"[^"]*"' | head -1 | sed 's/.*"\([^"]*\)"$/\1/')
  urls=$(printf '%s' "$json" | grep -o '"browser_download_url": *"[^"]*"' | sed 's/.*"\(https[^"]*\)"$/\1/' \
    | grep -E '/(andalus-(center|studio)-[^/]*\.pkg\.tar\.zst|SHA256SUMS)$' || true)
  [ "$(printf '%s\n' "$urls" | grep -c .)" -eq 3 ] || die "release ${tag:-?} does not have the two packages and SHA256SUMS"
  # (each file's size stands before its address; without it the bar only counts)
  sizes=$(printf '%s' "$json" | tr ',' '\n' | awk -F'"' '/"size":/ { s = $3; gsub(/[^0-9]/, "", s) } /"browser_download_url":/ { print $4, s }' || true)
  info "downloading Andalus ${tag#v}"
  while read -r u; do
    n=$(printf '%s\n' "$sizes" | awk -v u="$u" '$1 == u { print $2; exit }')
    get "$u" "${n:-0}" || die "download failed: $u"
  done <<< "$urls"
fi

info "checking the files against SHA256SUMS"
sha256sum --quiet -c SHA256SUMS || die "the files do not match SHA256SUMS: nothing was installed"
info "the files are complete and unchanged"

info "installing with pacman, which asks for your password"
echo
trap - INT
sudo pacman -U --needed andalus-center-*.pkg.tar.zst andalus-studio-*.pkg.tar.zst < /dev/tty \
  || die "pacman did not finish: see its message above"   # stdin is this script under curl | bash
echo

# An update: restart the Studio if it already runs (a new install starts it from Andalus Center).
if systemctl --user is-active -q andalus-desktop.service 2>/dev/null; then
  systemctl --user restart andalus-desktop.service || true
fi

new=$(pacman -Q andalus-center 2>/dev/null | cut -d' ' -f2 || true)
info "${bold}Andalus ${new%-*} is ready${off}"
if [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] && command -v andalus-center >/dev/null; then
  info "opening Andalus Center (if it was open before, close it and open it again)"
  # not from the download folder: it is deleted when this script ends, and a program without a
  # folder cannot open some terminals (Ghostty: "error.FileNotFound", "PostForkError")
  (cd "$HOME" && setsid -f andalus-center >/dev/null 2>&1 < /dev/null) || true
else
  info "open Andalus Center from the app menu"
fi
echo
}

# The whole script is read before anything runs (a cut download does nothing).
main "$@"
