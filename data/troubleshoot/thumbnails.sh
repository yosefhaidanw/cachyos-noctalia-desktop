#!/bin/bash
# File previews in Dolphin (pictures, videos, PDFs): the preview plug-ins and the thumbnail
# cache; install the missing plug-ins or clear the cache.
. "$(dirname "$0")/lib.sh"

# "<package> <what it previews>" for KDE's preview plug-ins
wanted() {
    echo "kdegraphics-thumbnailers pdf"
    echo "ffmpegthumbs video"
    echo "kimageformats image"
    echo "qt6-imageformats image"
}

case "${1:-check}" in
    detect)
        have dolphin || [ -d "$(uhome)/.cache/thumbnails" ] || exit 3
        ;;
    check)
        miss=
        have dolphin && while read -r p what; do
            if pkg "$p"; then :; else miss="$miss $p"; item install "$p" "$what"; fi
        done < <(wanted)
        if [ -n "$miss" ]; then say warn thumbs_missing "${miss# }"; offer install; elif have dolphin; then say ok thumbs_plugins_ok; fi
        t=$(uhome)/.cache/thumbnails
        if [ -d "$t" ]; then
            s=$(dsize "$t")
            fact ts_thumbs "$(human "${s:-0}")"
            item clear "$t" "$(human "${s:-0}")"
            offer clear
        fi
        ;;
    clear)
        t=$(uhome)/.cache/thumbnails
        [ -d "$t" ] || exit 3
        s=$(empty_dir "$t") || { say fail disk_not_all "$(human "${s:-0}")"; exit 1; }
        say done disk_freed "$(human "${s:-0}")"
        ;;
    *) exit 2 ;;
esac
