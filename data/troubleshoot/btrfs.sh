#!/bin/bash
# Btrfs (the CachyOS default): space as Btrfs counts it, read/write errors the file system
# recorded, the last scrub; start a scrub (checks every block) or free half-empty chunks.
. "$(dirname "$0")/lib.sh"

uuid() { findmnt -n -o UUID / 2>/dev/null; }

case "${1:-check}" in
    detect)
        [ "$(findmnt -n -o FSTYPE / 2>/dev/null)" = btrfs ] || exit 3
        ;;
    check)
        u=$(uuid)
        sys=/sys/fs/btrfs/$u
        if [ -d "$sys" ]; then
            total=$(cat "$sys"/allocation/data/total_bytes 2>/dev/null)
            used=$(cat "$sys"/allocation/data/bytes_used 2>/dev/null)
            mt=$(cat "$sys"/allocation/metadata/total_bytes 2>/dev/null)
            mu=$(cat "$sys"/allocation/metadata/bytes_used 2>/dev/null)
            [ -n "$used" ] && fact ts_btrfs_data "$(human "$used") / $(human "$total")"
            [ -n "$mu" ] && fact ts_btrfs_meta "$(human "$mu") / $(human "$mt")"
            errs=0
            for f in "$sys"/devinfo/*/error_stats; do
                [ -r "$f" ] || continue
                echo "$f:"; cat "$f"
                e=$(awk '{n+=$2} END {print n+0}' "$f")
                errs=$((errs + e))
            done
            if [ $errs -gt 0 ]; then say fail btrfs_errors "$errs"; else say ok btrfs_no_errors; fi
            # little unallocated room and half-empty data chunks: a filtered balance helps
            devsize=0
            for d in "$sys"/devices/*; do
                n=$(cat "$d/size" 2>/dev/null) && devsize=$((devsize + n * 512))
            done
            alloc=0
            for k in data metadata system; do
                n=$(cat "$sys/allocation/$k/disk_total" 2>/dev/null) && alloc=$((alloc + n))
            done
            if [ "$devsize" -gt 0 ] && [ "$alloc" -gt 0 ] && [ -n "$total" ]; then
                free=$((devsize - alloc))
                fact ts_btrfs_unallocated "$(human $free)"
                # never on a file system with errors: that is a case for a backup
                if [ $errs = 0 ] && [ $free -lt $((devsize / 20)) ] && [ $((total - used)) -gt $((devsize / 20)) ]; then
                    say warn btrfs_unallocated "$(human $free)"
                    offer balance
                fi
            fi
        fi
        echo "\$ btrfs filesystem df /"; btrfs filesystem df / 2>&1
        s=$(btrfs scrub status / 2>&1)
        echo "\$ btrfs scrub status /"; echo "$s"
        # reading the scrub record may need root: then nothing is said about it
        echo "$s" | grep -qiE 'not permitted|permission denied|^ERROR' && s=
        if echo "$s" | grep -q 'no stats available'; then say info btrfs_never_scrubbed
        elif echo "$s" | grep -qiE 'Status:\s+running'; then say info btrfs_scrub_running
        elif [ -n "$s" ]; then
            when=$(echo "$s" | sed -n 's/^Scrub started:[[:space:]]*//p')
            [ -n "$when" ] && fact ts_last_scrub "$when"
            echo "$s" | grep -qE 'Error summary:[[:space:]]+no errors found' && say ok btrfs_scrub_clean
            echo "$s" | grep -qE 'Error summary:.*(csum|read|verify|super)=' && say fail btrfs_scrub_errors
        fi
        echo "$s" | grep -qiE 'Status:\s+running' || offer scrub
        ;;
    scrub)
        need_root
        if btrfs scrub status / 2>/dev/null | grep -qiE 'Status:\s+running'; then say info btrfs_scrub_running; exit 3; fi
        run btrfs scrub start / || { say fail btrfs_scrub_failed; exit 1; }
        say done btrfs_scrub_started
        ;;
    balance)
        need_root
        need_power || exit 1
        run btrfs balance start -dusage=50 / || { say fail btrfs_balance_failed; exit 1; }
        say done btrfs_balanced
        ;;
    *) exit 2 ;;
esac
