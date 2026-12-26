#!/usr/bin/env bash
# Klassy's generated icon themes (klassy, klassy-dark): klassy-settings -g builds them from
# ~/.config/klassy/klassyrc [SystemIconGeneration] (the Andalus look: they inherit Win11). Needs
# klassy. --check: the theme exists and inherits what klassyrc names (klassy-dark, or the one
# ANDALUS_ICON_THEME names: klassy-icons-light.sh).
source "$(dirname "$0")/lib/common.sh"
T="${ANDALUS_ICON_THEME:-klassy-dark}"; key=KlassyDarkIconThemeInherits; [ "$T" = klassy-dark ] || key=KlassyIconThemeInherits
inherits() { kreadconfig6 --file klassy/klassyrc --group SystemIconGeneration --key "$1" 2>/dev/null || true; }
inh="$(inherits $key)"
idx=""
for d in "$DATA_HOME/icons/$T" "/usr/share/icons/$T"; do [ -f "$d/index.theme" ] && { idx="$d/index.theme"; break; }; done
ok=0
# (no name in klassyrc yet: the option that sets it is still to run, so there is something to do)
[ -n "$idx" ] && [ -n "$inh" ] && grep -q "^Inherits=.*$inh" "$idx" && ok=1
if [ $ok = 1 ]; then [ "$CHECK" = 1 ] || echo "Klassy icon themes: up to date"; finish; fi
if [ "$CHECK" = 1 ]; then differ "generate the $T icon theme (klassy-settings -g)"; finish; fi
have klassy-settings || { echo "klassy-settings missing: install Klassy (AUR)" >&2; exit 1; }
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
echo "Klassy icon themes: generated"
backup_note
