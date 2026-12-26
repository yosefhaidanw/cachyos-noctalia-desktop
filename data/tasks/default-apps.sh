#!/usr/bin/env bash
# One app per role (xdg-mime's generic way into the user's ~/.config/mimeapps.list: mime_default in
# lib/common.sh): files = Thunar, images = Loupe, documents/PDF = Papers, video = Showtime, audio = Audacious, web = Brave, text = Kate.
# Only roles whose app is installed are set (a missing app is reported and skipped).
# --undo gives each type back the app it had, where nobody chose another one since.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
records "ini|$CFG/mimeapps.list"
if [ "$UNDO" = 1 ]; then
  echo "Default apps: back to before"
  [ "$RECORDED" != legacy ] || tell undo_no_record default-apps
  kbuildsycoca6 >/dev/null 2>&1 || true
  undone
fi
have xdg-mime || { [ "$CHECK" = 1 ] && cannot "xdg-mime missing (xdg-utils)"; echo "xdg-mime missing (xdg-utils)" >&2; exit 1; }

declare -A ROLE=(
  [thunar.desktop]="inode/directory"
  [org.gnome.Loupe.desktop]="image/png image/jpeg image/gif image/webp image/bmp image/tiff image/svg+xml image/avif image/heif image/heic image/jxl image/x-icon image/vnd.microsoft.icon image/x-tga image/x-portable-pixmap image/x-portable-graymap image/x-portable-bitmap image/x-portable-anymap image/x-xbitmap image/x-xpixmap image/x-exr image/x-dds image/qoi image/x-qoi image/vnd-ms.dds image/x-webp image/x-sun-raster"
  [org.gnome.Papers.desktop]="application/pdf application/x-pdf application/epub+zip application/x-cbz application/x-cbr application/vnd.comicbook+zip application/vnd.comicbook-rar image/vnd.djvu image/vnd.djvu+multipage application/postscript application/x-ext-pdf application/oxps application/vnd.ms-xpsdocument application/x-bzpdf application/x-gzpdf application/x-xzpdf application/x-cb7 application/x-cbt application/x-ext-cbz application/x-ext-cbr"
  [org.gnome.Showtime.desktop]="video/mp4 video/x-matroska video/webm video/quicktime video/x-msvideo video/mpeg video/ogg video/x-flv video/3gpp video/3gpp2 video/x-ms-wmv video/mp2t video/x-m4v video/vnd.avi video/avi video/x-ogm+ogg video/x-theora+ogg video/dv video/x-mpeg2 video/mpeg-system video/x-ms-asf video/vnd.rn-realvideo video/x-flic video/x-nsv video/x-ogm video/vnd.mpegurl video/h264 video/h265 video/av1 video/vp8 video/vp9 video/x-anim video/mj2 video/x-mjpeg video/x-mng video/x-sgi-movie video/x-ms-wmx video/x-ms-wvx video/x-matroska-3d video/fli video/isivideo video/wavelet"
  [audacious.desktop]="audio/mpeg audio/flac audio/ogg audio/x-wav audio/wav audio/mp4 audio/aac audio/x-m4a audio/opus audio/webm audio/x-vorbis+ogg"
  [brave-browser.desktop]="x-scheme-handler/http x-scheme-handler/https text/html"
  [org.kde.kate.desktop]="text/plain"
)
ORDER=(thunar.desktop org.gnome.Loupe.desktop org.gnome.Papers.desktop org.gnome.Showtime.desktop audacious.desktop brave-browser.desktop org.kde.kate.desktop)

# check: an alias counts through its canonical type; types shared-mime-info does not know are never
# detected for a file, so they are written but not compared
declare -A ALIAS=() KNOWN=()
if [ "$CHECK" = 1 ]; then
  [ -f /usr/share/mime/aliases ] && while read -r a c; do ALIAS[$a]=$c; done < /usr/share/mime/aliases
  [ -f /usr/share/mime/types ] && while read -r t; do KNOWN[$t]=1; done < /usr/share/mime/types
fi
installed() { [ -f "$APPS/$1" ] || [ -f "/usr/share/applications/$1" ] || [ -f "/var/lib/flatpak/exports/share/applications/$1" ]; }

# Fast answer for "who is the default for <type>?" without one `xdg-mime query` per type (each
# forks ~30 helpers: 146 types took ~1 s). Outside KDE 4/5 and LXQt, xdg-mime 1.2 answers from the
# mimeapps.list files (config dirs, then data dirs/applications; "<desktop>-mimeapps.list" before
# "mimeapps.list"): every list naming the type under [Default Applications], in turn, gives its
# first entry whose desktop file and program are found; if none, the first "<type>=" line of
# defaults.list / mimeinfo.cache. This reads all of them once (two awk runs) and follows the same
# rules; whatever it cannot tell for sure is asked from xdg-mime as before.
declare -A LISTED=() CACHED=() FOUND=()
FAST=1
case ":${XDG_CURRENT_DESKTOP:-}:${DESKTOP_SESSION:-}" in *[Ll][Xx][Qq][Tt]*) FAST=0 ;; esac
[ -n "${LXQT_SESSION_CONFIG:-}" ] && FAST=0
[ -n "${KDE_SESSION_VERSION:-}" ] && [ "${KDE_SESSION_VERSION:-0}" -lt 6 ] 2>/dev/null && FAST=0
IFS=: read -ra ddirs <<< "${XDG_DATA_HOME:-$HOME/.local/share}:${XDG_DATA_DIRS:-/usr/local/share/:/usr/share/}"
if [ "$FAST" = 1 ]; then
  lists=() desktops=()
  IFS=: read -ra desktops <<< "${XDG_CURRENT_DESKTOP:-}"
  IFS=: read -ra cdirs <<< "${XDG_CONFIG_HOME:-$HOME/.config}:${XDG_CONFIG_DIRS:-/etc/xdg}"
  for d in "${cdirs[@]}" "${ddirs[@]/%//applications}"; do
    for de in "${desktops[@]}" ""; do
      p=""; [ -n "$de" ] && p="${de,,}-"
      [ -f "$d/${p}mimeapps.list" ] && lists+=("$d/${p}mimeapps.list")
    done
  done
  # LISTED[type] = the value from each list that names it, in order, one per line
  if [ "${#lists[@]}" -gt 0 ]; then
    while IFS=$'\x1f' read -r t v; do LISTED[$t]+="$v"$'\n'; done < <(awk '
      FNR == 1 { indef = 0; delete here }
      index($0, "[Default Applications]") == 1 { indef = 1; next }
      index($0, "[") == 1 { indef = 0; next }
      indef && (eq = index($0, "=")) > 1 {
        t = substr($0, 1, eq - 1)
        if (!(t in here)) { here[t] = 1; print t "\037" substr($0, eq + 1) }
      }' "${lists[@]}" 2>/dev/null)
  fi
  # CACHED[type] = the defaults.list / mimeinfo.cache answer: `grep "<type>="` (a BRE, unanchored;
  # as an ERE only "+" differs in type names) per data dir and menu prefix, the first matching
  # line's first entry (not checked for being installed)
  want=""
  for a in "${ORDER[@]}"; do for m in ${ROLE[$a]}; do want+="$m ${ALIAS[$m]:-} "; done; done
  args=() g=0
  for x in "${ddirs[@]}"; do
    for p in "${XDG_MENU_PREFIX:-}" ""; do
      g=$((g + 1)); args+=("g=$g")
      for f in "$x/applications/${p}defaults.list" "$x/applications/${p}mimeinfo.cache"; do [ -f "$f" ] && args+=("$f"); done
    done
  done
  while IFS=$'\t' read -r t v; do CACHED[$t]=$v; done < <(awk -v want="$want" '
    BEGIN { n = split(want, w, " "); for (i = 1; i <= n; i++) { re[w[i]] = w[i]; gsub(/\+/, "\\+", re[w[i]]) } }
    {
      for (t in re) {
        if ((t in done) || hit[t] == g) continue
        if ($0 ~ (re[t] "=")) {
          hit[t] = g
          split($0, f, "="); split(f[2], d, ";")
          if (d[1] != "") { done[t] = 1; print t "\t" d[1] }
        }
      }
    }' "${args[@]}" 2>/dev/null < /dev/null)
fi
# found <desktop-id>: xdg-mime's desktop_file_to_binary into FOUND[id]: "yes" when the desktop file is
# in a data dir and its Exec program on PATH
found() {
  local desktop=$1 dir fp="" indir first rest r=no
  [ -n "${FOUND[$desktop]:-}" ] && return
  for dir in "${ddirs[@]}"; do
    { [ "$dir" ] && [ -d "$dir/applications" ]; } || [ -d "$dir/applnk" ] || continue
    if [ "${desktop#*-}" != "$desktop" ]; then
      if [ -r "$dir/applications/${desktop%-*}/${desktop#*-}" ]; then fp="$dir/applications/${desktop%-*}/${desktop#*-}"
      elif [ -r "$dir/applnk/${desktop%-*}/${desktop#*-}" ]; then fp="$dir/applnk/${desktop%-*}/${desktop#*-}"; fi
    fi
    if [ -z "$fp" ]; then
      for indir in "$dir"/applications/ "$dir"/applications/*/ "$dir"/applnk/ "$dir"/applnk/*/; do
        [ -r "$indir/$desktop" ] && { fp=$indir/$desktop; break; }
      done
    fi
    if [ -r "$fp" ]; then
      # shellcheck disable=SC2162 # like xdg-mime: no -r
      read first rest < <(grep -E "^Exec(\[[^]=]*])?=" "$fp" 2>/dev/null | cut -d= -f 2-)
      [ -n "$first" ] && command -v "$first" >/dev/null && r=yes
      break
    fi
  done
  FOUND[$desktop]=$r
}
# default_of <type>: xdg-mime's answer into DEFAULT; without a query when the files tell for sure
default_of() {
  local m=$1
  DEFAULT=""
  if [ "$FAST" = 1 ] && fast_default "$m"; then return; fi
  DEFAULT=$(mime_query "$m")
}
fast_default() {
  local m=$1 v e es
  if [ -n "${LISTED[$m]+x}" ]; then
    while IFS= read -r v; do
      # xdg-mime splits the value unquoted: leave odd entries to it
      case "$v" in *[[:space:]*?\[/\\]* | \;* | *\;\;*) return 1 ;; esac
      IFS=';' read -ra es <<< "$v"
      for e in "${es[@]}"; do
        found "$e"
        [ "${FOUND[$e]}" = yes ] && { DEFAULT=$e; return 0; }
      done
    done <<< "${LISTED[$m]%$'\n'}"
  fi
  [ -n "${CACHED[$m]+x}" ] || return 1
  DEFAULT=${CACHED[$m]}
}
is_default() { default_of "$2"; [ "$DEFAULT" = "$1" ]; }
# --check from Andalus Center (ANDALUS_CHECK_QUICK=1): only the answer counts, so the first
# difference ends it (exit 1); a check run by hand lists every difference as before
quick_differ() { differ "$@"; [ -n "${ANDALUS_CHECK_QUICK:-}" ] && finish; return 0; }

set_n=0
for app in "${ORDER[@]}"; do
  if ! installed "$app"; then [ "$CHECK" = 1 ] || echo "  skipped (not installed): $app"; continue; fi
  for m in ${ROLE[$app]}; do
    if [ "$CHECK" = 1 ]; then
      c="${ALIAS[$m]:-$m}"
      # a type shared-mime-info does not know is never compared (asking would change nothing)
      [ -n "${KNOWN[$c]:-}" ] || continue
      is_default "$app" "$m" && continue
      [ "$c" != "$m" ] && is_default "$app" "$c" && continue
      default_of "$c"; quick_differ "$m -> $app (now: $DEFAULT)"
    else is_default "$app" "$m" || { mime_default "$app" "$m"; set_n=$((set_n + 1)); }; fi
  done
done
# KDE caches the associations: rebuild once (xdg-mime's generic branch does not)
[ "$CHECK" = 1 ] || [ "$set_n" = 0 ] || kbuildsycoca6 >/dev/null 2>&1 || true
[ "$CHECK" = 1 ] || echo "Default apps: $(plural "$set_n" type types) set (files=Thunar images=Loupe pdf=Papers video=Showtime audio=Audacious web=Brave text=Kate)"
finish
