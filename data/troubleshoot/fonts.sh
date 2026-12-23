#!/bin/bash
# Fonts: how many are installed and the font cache; rebuild the cache (a new font does not show,
# or letters turn into boxes).
. "$(dirname "$0")/lib.sh"

case "${1:-check}" in
    detect)
        have fc-cache || exit 3
        ;;
    check)
        fact ts_fonts "$(fc-list 2>/dev/null | wc -l)"
        fc-list :lang=ar family 2>/dev/null | grep -q . && say ok fonts_arabic || say warn fonts_no_arabic
        fc-match emoji 2>/dev/null | grep -qi emoji && say ok fonts_emoji || say info fonts_no_emoji
        echo "\$ fc-match sans-serif / serif / monospace / emoji"
        for f in sans-serif serif monospace emoji; do fc-match "$f" 2>&1; done
        offer rebuild
        ;;
    rebuild)
        run fc-cache -f || { say fail fonts_failed; exit 1; }
        say done fonts_rebuilt
        ;;
    *) exit 2 ;;
esac
