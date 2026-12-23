#!/bin/bash
# Disk space: how full / and /home are and what takes room that can go (old packages, the
# system log, thumbnails, the bin, unneeded packages); each clean-up asks first.
. "$(dirname "$0")/lib.sh"

orphans() { pacman -Qtdq 2>/dev/null; }

case "${1:-check}" in
    detect)
        have df || exit 3
        ;;
    check)
        echo "\$ df -h / /home"; df -h / /home 2>&1 | awk '!seen[$0]++'
        for m in / /home; do
            # /home on the same file system shares its free space: once is enough
            [ "$m" = /home ] && [ "$(df --output=source / | tail -1)" = "$(df --output=source /home | tail -1)" ] && continue
            pct=$(df --output=pcent "$m" 2>/dev/null | tail -1 | tr -dc 0-9)
            avail=$(df -B1 --output=avail "$m" 2>/dev/null | tail -1 | tr -d ' ')
            [ -n "$pct" ] || continue
            # in words: the system disk (/) or the disk with your files (/home)
            a=$(human "$avail")
            case $m:$((pct >= 97 ? 2 : pct >= 90 ? 1 : 0)) in
                /:2) say fail disk_full_root "$pct%" "$a" ;;
                /:1) say warn disk_nearly_full_root "$pct%" "$a" ;;
                /:0) say ok disk_ok_root "$a" ;;
                *:2) say fail disk_full_home "$pct%" "$a" ;;
                *:1) say warn disk_nearly_full_home "$pct%" "$a" ;;
                *) say ok disk_ok_home "$a" ;;
            esac
        done
        # old package files: everything but the newest two of each, and all of removed packages
        if [ -d /var/cache/pacman/pkg ]; then
            s=$(dsize /var/cache/pacman/pkg)
            fact ts_pkg_cache "$(human "${s:-0}")"
            if have paccache; then
                dry=$( (paccache -dk2; paccache -duk0) 2>/dev/null | grep -oE '[0-9]+ candidates \(disk space saved: [0-9.]+ [KMGT]?i?B\)')
                echo "paccache dry run:"; echo "$dry"
                files=$(echo "$dry" | awk '{n+=$1} END {print n+0}')
                bytes=$(echo "$dry" | sed -E 's/.*saved: ([0-9.]+) ([KMGT]?)i?B\)/\1\2/' | numfmt --from=iec 2>/dev/null | awk '{n+=$1} END {printf "%d", n}')
                if [ "${files:-0}" -gt 0 ]; then
                    item clean-packages /var/cache/pacman/pkg "$(human "${bytes:-0}")"
                    say info disk_old_packages "$files" "$(human "${bytes:-0}")"
                    offer clean-packages
                fi
            elif [ "${s:-0}" -gt 1073741824 ]; then
                # pacman alone cannot keep the newest two
                say info disk_no_paccache
            fi
        fi
        # "Archived and active journals take up 44.8M in the file system."
        jb=$(journalctl --disk-usage 2>/dev/null | grep -oE '[0-9.]+[KMGT]?B?' | head -1 | sed 's/B$//' | numfmt --from=iec 2>/dev/null | cut -d. -f1)
        if [ -n "$jb" ]; then
            fact ts_journal "$(human "$jb")"
            if [ "$jb" -gt 314572800 ]; then item vacuum-journal "/var/log/journal" "$(human "$jb")"; offer vacuum-journal; fi
        fi
        h=$(uhome)
        t=$h/.cache/thumbnails
        if [ -d "$t" ]; then
            s=$(dsize "$t")
            if [ "${s:-0}" -gt 52428800 ]; then item clear-thumbnails "$t" "$(human "$s")"; offer clear-thumbnails; fi
        fi
        tr_=$h/.local/share/Trash
        if [ -d "$tr_/files" ] && [ -n "$(ls -A "$tr_/files" 2>/dev/null)" ]; then
            s=$(dsize "$tr_")
            item empty-trash "$tr_" "$(human "${s:-0}")"
            offer empty-trash
        fi
        [ -d "$h/.cache" ] && fact ts_user_cache "$(human "$(dsize "$h/.cache")")"
        o=$(orphans)
        if [ -n "$o" ]; then
            while read -r p; do item remove-orphans "$p" "$(pacman -Qi "$p" 2>/dev/null | sed -n 's/^Description *: //p')"; done <<< "$o"
            say info disk_orphans "$(echo "$o" | wc -l)"
            offer remove-orphans
        fi
        if have snapper && [ -e /etc/snapper/configs/root ]; then
            n=$(timeout 10 snapper -c root list --columns number 2>/dev/null | grep -cE '^ *[0-9]+ *$')
            [ "${n:-0}" -gt 0 ] && fact ts_snapshots "$n"
        fi
        ;;
    clean-packages)
        need_root
        have paccache || { say fail disk_no_paccache; exit 1; }
        run paccache -rk2 || { say fail disk_clean_failed; exit 1; }
        run paccache -ruk0 || { say fail disk_clean_failed; exit 1; }
        say done disk_packages_cleaned
        ;;
    vacuum-journal)
        need_root
        run journalctl --vacuum-size=200M --vacuum-time=4weeks || { say fail disk_clean_failed; exit 1; }
        say done disk_journal_cleaned
        ;;
    clear-thumbnails)
        t=$(uhome)/.cache/thumbnails
        [ -d "$t" ] || exit 3
        s=$(empty_dir "$t") || { say fail disk_not_all "$(human "${s:-0}")"; exit 1; }
        say done disk_freed "$(human "${s:-0}")"
        ;;
    empty-trash)
        tr_=$(uhome)/.local/share/Trash
        [ -d "$tr_" ] || exit 3
        freed=0
        bad=0
        # the files first: what cannot be deleted keeps the note of where it came from
        for d in files expunged info; do
            [ -d "$tr_/$d" ] || continue
            [ $d = info ] && [ $bad = 1 ] && continue
            s=$(empty_dir "$tr_/$d") || bad=1
            freed=$((freed + ${s:-0}))
        done
        rm -f "$tr_/directorysizes"
        [ $bad = 0 ] || { say fail disk_not_all "$(human $freed)"; exit 1; }
        say done disk_freed "$(human $freed)"
        ;;
    *) exit 2 ;;
esac
