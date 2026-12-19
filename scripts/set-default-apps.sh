#!/usr/bin/env bash
# One app per role. Run as the desktop user.
set -euo pipefail
xdg-mime default thunar.desktop inode/directory
for m in image/png image/jpeg image/gif image/webp image/bmp image/tiff image/svg+xml image/avif image/heif image/heic image/jxl image/x-icon image/vnd.microsoft.icon image/x-tga image/x-portable-pixmap image/x-portable-graymap image/x-portable-bitmap image/x-portable-anymap image/x-xbitmap image/x-xpixmap image/x-exr image/x-dds image/qoi image/x-qoi image/vnd-ms.dds image/x-webp image/x-sun-raster; do xdg-mime default org.gnome.Loupe.desktop "$m"; done
for m in application/pdf application/x-pdf application/epub+zip application/x-cbz application/x-cbr application/vnd.comicbook+zip application/vnd.comicbook-rar image/vnd.djvu image/vnd.djvu+multipage application/postscript application/x-ext-pdf application/oxps application/vnd.ms-xpsdocument application/x-bzpdf application/x-gzpdf application/x-xzpdf application/x-cb7 application/x-cbt application/x-ext-cbz application/x-ext-cbr; do xdg-mime default org.gnome.Papers.desktop "$m"; done
for m in video/mp4 video/x-matroska video/webm video/quicktime video/x-msvideo video/mpeg video/ogg video/x-flv video/3gpp video/3gpp2 video/x-ms-wmv video/mp2t video/x-m4v video/vnd.avi video/avi video/x-ogm+ogg video/x-theora+ogg video/dv video/x-mpeg2 video/mpeg-system video/x-ms-asf video/vnd.rn-realvideo video/x-flic video/x-nsv video/x-ogm video/vnd.mpegurl video/h264 video/h265 video/av1 video/vp8 video/vp9 video/x-anim video/mj2 video/x-mjpeg video/x-mng video/x-sgi-movie video/x-ms-wmx video/x-ms-wvx video/x-matroska-3d video/fli video/isivideo video/wavelet; do xdg-mime default org.gnome.Showtime.desktop "$m"; done
for m in audio/mpeg audio/flac audio/ogg audio/x-wav audio/wav audio/mp4 audio/aac audio/x-m4a audio/opus audio/webm audio/x-vorbis+ogg; do xdg-mime default audacious.desktop "$m"; done
xdg-mime default brave-browser.desktop x-scheme-handler/http
xdg-mime default brave-browser.desktop x-scheme-handler/https
xdg-mime default brave-browser.desktop text/html
xdg-mime default org.kde.kate.desktop text/plain
echo "defaults: files=Thunar images=Loupe pdf=Papers video=Showtime audio=Audacious web=Brave text=Kate"
