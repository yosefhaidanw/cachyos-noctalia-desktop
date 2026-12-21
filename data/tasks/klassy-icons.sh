#!/usr/bin/env bash
# Klassy's generated icon themes (klassy, klassy-dark): klassy-settings -g builds them from
# ~/.config/klassy/klassyrc [SystemIconGeneration] (the Andalus look: they inherit Win11). Needs
# klassy. --check: the dark theme exists and inherits what klassyrc names.
source "$(dirname "$0")/lib/common.sh"
inh="$(kreadconfig6 --file klassy/klassyrc --group SystemIconGeneration --key KlassyDarkIconThemeInherits 2>/dev/null || true)"
idx=""
for d in "$DATA_HOME/icons/klassy-dark" /usr/share/icons/klassy-dark; do [ -f "$d/index.theme" ] && { idx="$d/index.theme"; break; }; done
ok=0
[ -n "$idx" ] && { [ -z "$inh" ] || grep -q "^Inherits=.*$inh" "$idx"; } && ok=1
if [ $ok = 1 ]; then [ "$CHECK" = 1 ] || echo "Klassy icon themes: up to date"; finish; fi
if [ "$CHECK" = 1 ]; then differ "generate the klassy-dark icon theme (klassy-settings -g)"; finish; fi
have klassy-settings || { echo "klassy-settings missing: install Klassy (AUR)" >&2; exit 1; }
klassy-settings -g >/dev/null 2>&1 || { echo "klassy-settings -g failed (run it once inside the Plasma session)" >&2; exit 1; }
echo "Klassy icon themes: generated"
