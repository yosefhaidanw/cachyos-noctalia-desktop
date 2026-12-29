#!/usr/bin/env bash
# Klassy's generated icon themes (klassy, klassy-dark): klassy-settings -g builds them from
# ~/.config/klassy/klassyrc [SystemIconGeneration] (the Andalus look: they inherit Win11). Needs
# klassy. --check: the theme exists and inherits what klassyrc names (klassy-dark, or the one
# ANDALUS_ICON_THEME names: klassy-icons-light.sh).
# --undo removes the themes that were not there before and puts the earlier index.theme back.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
T="${ANDALUS_ICON_THEME:-klassy-dark}"; key=KlassyDarkIconThemeInherits; [ "$T" = klassy-dark ] || key=KlassyIconThemeInherits
inherits() { kreadconfig6 --file klassy/klassyrc --group SystemIconGeneration --key "$1" 2>/dev/null || true; }
inh="$(inherits $key)"
idx=""
for d in "$DATA_HOME/icons/$T" "/usr/share/icons/$T"; do [ -f "$d/index.theme" ] && { idx="$d/index.theme"; break; }; done
# $STATE/made/<theme>: checksums of the files Klassy made in it
# $STATE/absent/<theme>: made here; $STATE/before/<theme>: the index.theme from before the first apply
STATES="${XDG_STATE_HOME:-$HOME/.local/state}/andalus/klassy-icons"
STATE="$STATES/$T"
sums() { (cd "$1" && find . -type f ! -path ./index.theme -exec sha256sum {} + | sort); }
# not_made <folder> <theme>: the files in it that are not as Klassy made them
not_made() { comm -23 <(sums "$1") <(cat "$STATE/made/$2") | cut -c67-; }
if [ "$UNDO" = 1 ]; then
  echo "Klassy icon themes: putting back the earlier ones"
  [ -d "$STATE" ] || { echo "  nothing to undo (a run of an older version: the files it replaced are in ~/Backups)"; exit 0; }
  [ "$T" = klassy ] && other="$STATES/klassy-dark" || other="$STATES/klassy"
  for m in "$STATE"/before/*; do
    t="${m##*/}"
    if [ -d "$DATA_HOME/icons/$t" ]; then cp -a "$m" "$DATA_HOME/icons/$t/index.theme"; fi
  done
  for m in "$STATE"/absent/*; do
    t="${m##*/}"; u="$DATA_HOME/icons/$t"
    # the other side (light / dark) is still in effect and uses both: it removes them when it is undone
    if [ -d "$other" ]; then mkdir -p "$other/absent"; : > "$other/absent/$t"; mkdir -p "$other/made"; [ ! -f "$STATE/made/$t" ] || cp "$STATE/made/$t" "$other/made/$t"; rm -f "$other/before/$t"; continue; fi
    [ -d "$u" ] && [ ! -L "$u" ] || continue
    # what Klassy did not make in there is someone's own: a copy of exactly that is kept
    if [ ! -f "$STATE/made/$t" ]; then [ -z "$(sums "$u")" ] || backup "$u"; fi   # (from an older version: all of it)
    [ ! -f "$STATE/made/$t" ] || while IFS= read -r f; do backup "$u/${f#./}"; done < <(not_made "$u" "$t")
    rm -rf "${u:?}"; echo "  ${u/#$HOME/\~}"
  done
  rm -rf "$STATE"; backup_note
  exit 0
fi
ok=0
# (no name in klassyrc yet: the option that sets it is still to run, so there is something to do)
[ -n "$idx" ] && [ -n "$inh" ] && grep -q "^Inherits=.*$inh" "$idx" && ok=1
if [ $ok = 1 ]; then [ "$CHECK" = 1 ] || echo "Klassy icon themes: up to date"; finish; fi
if [ "$CHECK" = 1 ]; then differ "generate the $T icon theme (klassy-settings -g)"; finish; fi
have klassy-settings || { echo "klassy-settings missing: install Klassy (AUR)" >&2; exit 1; }
if [ ! -d "$STATE" ]; then
  mkdir -p "$STATE/absent" "$STATE/before"
  for t in klassy klassy-dark; do
    if [ ! -e "$DATA_HOME/icons/$t" ]; then : > "$STATE/absent/$t"
    elif [ -f "$DATA_HOME/icons/$t/index.theme" ]; then cp -a "$DATA_HOME/icons/$t/index.theme" "$STATE/before/$t"; fi
  done
fi
klassy-settings -g >/dev/null 2>&1 || { echo "klassy-settings -g failed (run it once inside the Plasma session)" >&2; exit 1; }
# Klassy packages that ship klassy/klassy-dark in /usr/share/icons may report "generated" and write
# nothing; a user copy of the index (icon-overrides.sh makes one for klassy-dark) then keeps the
# package's Inherits=breeze-dark and this check never passes. Each theme's user index then names
# what klassyrc asks for itself (the icon folders stay the system theme's).
for pair in "klassy-dark:$(inherits KlassyDarkIconThemeInherits)" "klassy:$(inherits KlassyIconThemeInherits)"; do
  theme=${pair%%:*}; want=${pair#*:}
  [ -n "$want" ] || continue
  u="$DATA_HOME/icons/$theme/index.theme"; sys="/usr/share/icons/$theme/index.theme"
  [ -f "$u" ] || [ -f "$sys" ] || continue
  if [ -f "$u" ] && grep -q "^Inherits=.*$want" "$u"; then continue; fi
  if [ -f "$u" ]; then backup "$u"; else mkdir -p "$(dirname "$u")"; cp "$sys" "$u"; fi
  python3 -I - "$u" "$want" <<'PY'
import re, sys
p, want = sys.argv[1], sys.argv[2]
s = open(p, encoding="utf-8").read()
def put(m):
    old = [x for x in m.group(1).split(",") if x and x != want]
    return "Inherits=" + ",".join([want] + old)
s2 = re.sub(r"^Inherits=(.*)$", put, s, count=1, flags=re.M)
if s2 == s and "Inherits=" not in s:
    s2 = s.replace("[Icon Theme]\n", "[Icon Theme]\nInherits=" + want + "\n", 1)
open(p, "w", encoding="utf-8").write(s2)
PY
done
# (both sides: Klassy makes the two themes anew each time)
for m in "$STATES"/*/absent/*; do
  t="${m##*/}"; [ -d "$DATA_HOME/icons/$t" ] || continue
  mkdir -p "${m%/absent/*}/made"; sums "$DATA_HOME/icons/$t" > "${m%/absent/*}/made/$t"
done
echo "Klassy icon themes: generated"
backup_note
