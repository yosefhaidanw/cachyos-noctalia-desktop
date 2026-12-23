#!/bin/bash
# Temporary files that fill the memory: /tmp is a tmpfs on most systems, so what apps leave there
# is held in RAM (and in zram, which is RAM too), and no process list shows it. Finds and deletes
# only what is certainly useless; what is in use or new is never offered:
#   - leftovers: a whole entry of /tmp that is this user's, that no process has open, runs in or
#     was given by name, that nothing touched for a day, and that holds no socket, lock or git
#     folder (systemd does the same after 10 days);
#   - caches, also inside folders that are in use: folders whose maker marked them with a valid
#     CACHEDIR.TAG ("made again when needed", https://bford.info/cachedir: cargo, pytest, uv,
#     ccache ...), that no process uses and nothing changed for an hour.
# Shader caches lie in the home folder and in Steam's libraries, not here. /var/tmp (kept over a
# restart on purpose) and /dev/shm (shared memory of running apps) are left alone.
. "$(dirname "$0")/lib.sh"

T=$ROOT/tmp
DAY=86400
[ -n "$ROOT" ] && DAY=${ANDALUS_TEST_DAY:-$DAY}
HOUR=$((DAY / 24))
GIB=1073741824
exec 9< "$0"
# (where this was started from is not a use of it)
cd /

in_ram() { awk '$2 == "/tmp" {t = $3} END {exit t != "tmpfs"}' "$ROOT/proc/self/mounts" 2>/dev/null; }

# every entry of /tmp: bytes, last touched (epoch), marks, name. Marks: o = holds someone else's
# files, s = a socket or pipe, g = a git folder, n = a name this script does not handle
entries() {
    find "$T" -xdev -mindepth 1 -printf '%U\t%y\t%b\t%T@\t%C@\t%A@\t%P\0' 2>/dev/null | awk -v RS='\0' -v FS='\t' -v me=$EUID '
        {
            path = $0; for (i = 0; i < 6; i++) sub(/^[^\t]*\t/, "", path)
            n = split(path, p, "/"); top = p[1]
            if (top ~ /[[:cntrl:]\\]/) next
            # (used() cuts paths at these)
            if (top ~ /[:;,"\x27]/) m[top] = m[top] "n"
            size[top] += $3 * 512
            t = $4 > $5 ? $4 : $5
            # (looking into a folder is not using it)
            if ($2 != "d" && $6 > t) t = $6
            if (t > last[top]) last[top] = t
            if ($1 != me) m[top] = m[top] "o"
            if ($2 == "s" || $2 == "p") m[top] = m[top] "s"
            if (p[n] == ".git") m[top] = m[top] "g"
        }
        END { for (x in size) printf "%d\t%d\t%s\t%s\n", size[x], last[x], (m[x] == "" ? "-" : m[x]), x }'
}

# the paths below /tmp that running programs have open, run in, or were given in their arguments
# or environment (cut at a space there): "<path><tab><program>"
used() {
    {
        find /proc/[0-9]*/fd /proc/[0-9]*/cwd /proc/[0-9]*/root /proc/[0-9]*/exe -maxdepth 1 -type l -lname "$T/*" -printf '%p\t%l\n' 2>/dev/null
        grep -F -- " $T/" /proc/[0-9]*/maps 2>/dev/null | sed 's|/maps:|/\t|'
        grep -azHF -- "$T/" /proc/[0-9]*/cmdline /proc/[0-9]*/environ 2>/dev/null | tr '\0\n' '\n ' | sed 's|:|\t|'
        # something mounted in there
        awk -v t="$T/" 'index($2, t) == 1 {print "/proc/self/\t" $2}' "$ROOT/proc/self/mounts" 2>/dev/null
    } | awk -F'\t' -v t="$T/" -v me=$$ '
        # this script and what it runs
        function mine(p,   q, l, f, n) {
            if (p in own) return own[p]
            for (q = p; q > 1 && q != me && n++ < 40; ) {
                f = "/proc/" q "/status"; q = 0
                while ((getline l < f) > 0) if (l ~ /^PPid:/) { q = l; gsub(/[^0-9]/, "", q); q += 0; break }
                close(f)
            }
            return own[p] = (q == me)
        }
        {
            split($1, a, "/"); pid = a[3]
            s = $0
            while ((i = index(s, t)) > 0) {
                s = substr(s, i + length(t))
                name = s; sub(/[:;,"\x27].*/, "", name); sub(/ \(deleted\)$/, "", name); sub(/\/+$/, "", name)
                if (name != "" && !((name, pid) in seen)) {
                    seen[name, pid] = 1
                    if (pid == "self") { print name "\tmount"; continue }
                    if (mine(pid)) continue
                    if (!(pid in comm)) { comm[pid] = ""; if ((getline c < ("/proc/" pid "/comm")) > 0) comm[pid] = c; close("/proc/" pid "/comm") }
                    # (over by now: it was one of the short ones that ran here)
                    if (comm[pid] != "") print name "\t" comm[pid]
                }
            }
        }' | sort -u
}

# one line per entry: verdict, bytes, name, who. Verdicts: old (can go), busy, recent, git, keep
verdicts() {
    awk -F'\t' -v now="$(date +%s)" -v day=$DAY '
        # (either list may be empty)
        list == 1 { sub(/\/.*/, "", $1); if (!(($1, $2) in twice)) { twice[$1, $2] = 1; n = ++c; name[n] = $1; who[n] = $2 }; next }
        {
            by = ""; k = shown = 0; split("", had)
            # "my" out of an argument also stands for "my folder"
            for (i = 1; i <= c; i++) if (name[i] == $4 || index($4, name[i] " ") == 1 || index(name[i], $4 " ") == 1) {
                k++
                if (who[i] ~ /[A-Za-z]/ && who[i] != "mount" && !(who[i] in had) && ++shown <= 3) { had[who[i]] = 1; by = by (by == "" ? "" : ", ") who[i] }
            }
            if (k && by == "") by = "mount"
            if ($3 ~ /[osn]/ || $4 ~ /^\.X|-unix$|^systemd-private-|^(ssh|gpg|tmux|dbus|krb5cc|snap)|[Ll]ock|\.pid$/) v = "keep"
            else if (k) v = "busy"
            else if ($3 ~ /g/) v = "git"
            else if (now - $2 < day) v = "recent"
            else v = "old"
            if (v == "keep" && k) v = "busy"
            printf "%s\t%d\t%s\t%s\n", v, $1, $4, by
        }' list=1 <(printf '%s\n' "$inuse" | sed '/^$/d') list=2 <(printf '%s\n' "$list" | sed '/^$/d') | sort -t$'\t' -k2,2nr
}

# the marked caches that can go: "cache<tab>bytes<tab>path". $1: what sorted() said (what is
# in an entry that goes as a whole is not named again)
caches() {
    local d last= since
    since=$(($(date +%s) - HOUR))
    find "$T" -xdev -type f -user $EUID -name CACHEDIR.TAG -printf '%P\0' 2>/dev/null | sort -z | while IFS= read -r -d '' d; do
        d=${d%/CACHEDIR.TAG}
        case $d in CACHEDIR.TAG|*[[:cntrl:]\\:\;,\"\']*) continue ;; esac
        # the outermost one speaks for those in it
        case $d/ in "${last:-/}"/*) continue ;; esac
        [ "$(head -c 43 "$T/$d/CACHEDIR.TAG" 2>/dev/null)" = "Signature: 8a477f597d28d172789f06886806bc55" ] || continue
        last=$d
        printf '%s\n' "$1" | awk -F'\t' -v top="${d%%/*}" '$1 == "old" && $3 == top {f = 1} END {exit !f}' && continue
        printf '%s\n' "$inuse" | D=$d awk -F'\t' '{u = $1; d = ENVIRON["D"]} u != "" && (u == d || index(u, d "/") == 1 || index(d, u " ") == 1) {f = 1; exit} END {exit !f}' && continue
        # changed lately, or something in it that no cache has
        [ -z "$(find "$T/$d" -xdev \( -newermt "@$since" -o -newerct "@$since" -o ! -user $EUID -o -type s -o -type p -o -name .git \) -print -quit 2>&1)" ] || continue
        printf 'cache\t%s\t%s\n' "$(du -xsB1 -- "$T/$d" 2>/dev/null | cut -f1)" "$d"
    done
}

# look at all of it: $all (every entry with its verdict) and $useless (what can go, largest first:
# "<old or cache><tab>bytes<tab>path")
look() {
    # one at a time (Home looks too): what another one is just measuring would count as in use
    have flock && flock -w 20 9
    # (the entries first: what a program opens meanwhile still counts)
    list=$(entries)
    inuse=$(used)
    all=$(verdicts)
    useless=$({ printf '%s\n' "$all" | awk -F'\t' '$1 == "old" {print $1 "\t" $2 "\t" $3}'; caches "$all"; } | sort -t$'\t' -k2,2nr)
}
bytes() { awk -F'\t' '{n += $2} END {printf "%.0f", n}'; }

case "${1:-check}" in
    detect)
        [ -d "$T" ] || exit 3
        ;;
    check)
        echo "\$ df -h /tmp"; df -h "$T" 2>&1
        read -r total taken <<< "$(df -B1 --output=size,used "$T" 2>/dev/null | tail -1)"
        total=${total:-0}; taken=${taken:-0}
        look
        echo "all of it:"; echo "$all" | awk -F'\t' 'NF {printf "%-7s %12d  /tmp/%s%s\n", $1, $2, $3, ($4 == "" ? "" : "  (" $4 ")")}' | head -40
        echo "can go:"; echo "$useless" | awk -F'\t' 'NF {printf "%-7s %12d  /tmp/%s\n", $1, $2, $3}'
        heavy=
        if in_ram; then
            mem=$(awk '$1 == "MemTotal:" {printf "%.0f", $2 * 1024}' "$ROOT/proc/meminfo" 2>/dev/null)
            fact ts_temp_ram "$(human "$taken")"
            if [ "$total" -gt 0 ] && [ $((taken * 100 / total)) -ge 90 ]; then heavy=1; say fail temp_full "$((taken * 100 / total))%"
            elif [ "$taken" -ge $((4 * GIB)) ] && [ $((taken * 10)) -ge "${mem:-0}" ]; then heavy=1; say warn temp_heavy "$(human "$taken")"
            else say ok temp_fine "$(human "$taken")"
            fi
        else
            taken=$(echo "$all" | bytes)
            fact ts_temp_disk "$(human "$taken")"
            say ok temp_on_disk "$(human "$taken")"
        fi
        if [ -n "$useless" ]; then
            say info temp_useless "$(human "$(echo "$useless" | bytes)")"
            # what differs in numbers or a random end only is one line; long paths are shortened
            # (whole in the details)
            while IFS=$'\t' read -r size n name; do
                [ "$n" -gt 1 ] && item clean "/tmp/$name" "×$n · $(human "$size")" || item clean "/tmp/$name" "$(human "$size")"
            done < <(echo "$useless" | awk -F'\t' '
                {
                    k = $3; c = split(k, p, "/")
                    if (c > 3) k = p[1] "/…/" p[c - 1] "/" p[c]
                    one[k] = k
                    if (c == 1) { g = k; sub(/(-[0-9]+)+$/, "-*", g); if (g == k) sub(/[.][A-Za-z0-9]{6,}$/, ".*", g); one[g] = k; k = g }
                    size[k] += $2; n[k]++
                }
                END { for (k in n) printf "%d\t%d\t%s\n", size[k], n[k], (n[k] > 1 ? k : one[k]) }' | sort -t$'\t' -k1,1nr)
            offer clean
        else
            say ok temp_nothing
        fi
        # (only when it is a lot: what is left then belongs to running apps)
        if [ -n "$heavy" ] && [ -z "$useless" ]; then say info temp_restart; fi
        ;;
    clean)
        look
        freed=0
        bad=0
        while IFS=$'\t' read -r _ size name; do
            [ -n "$name" ] || continue
            echo "rm -rf /tmp/$name"
            if rm -rf --one-file-system -- "${T:?}/$name" 2>&1; then freed=$((freed + size)); else bad=1; fi
        done <<< "$useless"
        [ $bad = 0 ] || { say fail disk_not_all "$(human $freed)"; exit 1; }
        say done disk_freed "$(human $freed)"
        ;;
    *) exit 2 ;;
esac
