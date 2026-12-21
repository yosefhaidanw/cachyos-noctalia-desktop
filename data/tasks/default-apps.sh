#!/usr/bin/env bash
# One app per role (xdg-mime's generic way into the user's ~/.config/mimeapps.list: mime_default in
# lib/common.sh): files = Thunar, images = Loupe, documents/PDF = Papers, video = Showtime, audio = Audacious, web = Brave, text = Kate.
# Only roles whose app is installed are set (a missing app is reported and skipped).
source "$(dirname "$0")/lib/common.sh"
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
set_n=0
for app in "${ORDER[@]}"; do
  if ! installed "$app"; then [ "$CHECK" = 1 ] || echo "  skipped (not installed): $app"; continue; fi
  for m in ${ROLE[$app]}; do
    [ "$(mime_query "$m")" = "$app" ] && continue
    if [ "$CHECK" = 1 ]; then
      c="${ALIAS[$m]:-$m}"
      [ -n "${KNOWN[$c]:-}" ] || continue
      [ "$c" != "$m" ] && [ "$(mime_query "$c")" = "$app" ] && continue
      differ "$m -> $app (now: $(mime_query "$c"))"
    else mime_default "$app" "$m"; set_n=$((set_n + 1)); fi
  done
done
# KDE caches the associations: rebuild once (xdg-mime's generic branch does not)
[ "$CHECK" = 1 ] || [ "$set_n" = 0 ] || kbuildsycoca6 >/dev/null 2>&1 || true
[ "$CHECK" = 1 ] || echo "Default apps: $(plural "$set_n" type types) set (files=Thunar images=Loupe pdf=Papers video=Showtime audio=Audacious web=Brave text=Kate)"
finish
