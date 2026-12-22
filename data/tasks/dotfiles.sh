#!/usr/bin/env bash
# Andalus app configs: Ghostty, fish + starship, Thunar (custom actions, shortcuts, settings), the
# maintenance scripts in ~/Scripts with their launchers, and a few launcher overrides.
# The look moved out (docs/14): GTK themes and window controls are gtk-theme.sh and the look options
# of data/appearance (gtk-theme group), the Arabic font rule and KDE Material You Colors are look
# options too (arabic-font, colors groups).
# Replaced files go to ~/Backups/andalus-dotfiles-<time>/. Window/view state that the apps rewrite
# themselves (Thunar's last-* properties, commented default accelerators, starship's generated
# Noctalia palette) is not compared.
# Noctalia, Andalus Studio and MangoHud files have their own tasks (noctalia.sh, andalus-desktop.sh,
# mangohud-config.sh). Hardware-specific files (monitor layout, panels) are never copied.
source "$(dirname "$0")/lib/common.sh"
S="$F/dotfiles"

dest() { case "$1" in .config/*) echo "$CFG/${1#.config/}" ;; .local/share/*) echo "$DATA_HOME/${1#.local/share/}" ;; *) echo "$HOME/$1" ;; esac; }

plain=(
  .config/ghostty/config .config/fish/config.fish
)
launchers=(thunar org.kde.filelight org.kde.kwrite)
for s in "$S"/Scripts/*.sh; do launchers+=("$(basename "$s" .sh)"); done

[ "$CHECK" = 1 ] || echo "Andalus app configs:"
for rel in "${plain[@]}"; do sync_file "$S/$rel" "$(dest "$rel")" 644 render; done
# Ghostty's config names the Noctalia theme, which Noctalia writes on its first colour change:
# until then this neutral copy keeps Ghostty from opening its "configuration errors" window
gt="$CFG/ghostty/themes/noctalia"
if [ ! -e "$gt" ]; then
  if [ "$CHECK" = 1 ]; then differ "Ghostty theme (until Noctalia writes its own)"
  else mkdir -p "${gt%/*}" && cp "$S/.config/ghostty/themes/noctalia" "$gt"; fi
fi
# Thunar custom actions: Andalus' actions are in the file; actions added later (by the user, or the
# "Copy as path" of thunar-explorer.sh) stay
uca_src="$S/.config/Thunar/uca.xml"; uca="$CFG/Thunar/uca.xml"
uca_merge() {  # uca_merge check|write
  python3 -I - "$uca_src" "$uca" "$1" <<'PY'
import os, sys, xml.etree.ElementTree as ET
src, dst, op = sys.argv[1:4]
ship = ET.parse(src).getroot()
cur = ET.parse(dst).getroot() if os.path.exists(dst) else ET.Element("actions")
key = lambda a: ET.tostring(a, encoding="unicode").split()
have = [key(a) for a in cur.findall("action")]
if op == "check":
    sys.exit(0 if all(key(a) in have for a in ship.findall("action")) else 1)
ids = {a.findtext("unique-id") for a in ship.findall("action")}
out = ET.Element("actions")
for a in ship.findall("action"): out.append(a)
for a in cur.findall("action"):
    if a.findtext("unique-id") not in ids: out.append(a)
ET.indent(out, "\t")
os.makedirs(os.path.dirname(dst), exist_ok=True)
with open(dst + ".andalus-new", "w", encoding="utf-8") as f:
    f.write('<?xml version="1.0" encoding="UTF-8"?>\n' + ET.tostring(out, encoding="unicode") + "\n")
os.replace(dst + ".andalus-new", dst)
PY
}
if ! uca_merge check; then
  if [ "$CHECK" = 1 ]; then differ "~/.config/Thunar/uca.xml (Andalus actions)"
  else backup "$uca"; uca_merge write; echo "  ~/.config/Thunar/uca.xml"; CHANGED=1; fi
fi
for s in "$S"/Scripts/*.sh; do sync_file "$s" "$HOME/Scripts/$(basename "$s")" 755 render; done
for l in "${launchers[@]}"; do
  [ -f "$S/.local/share/applications/$l.desktop" ] && sync_file "$S/.local/share/applications/$l.desktop" "$APPS/$l.desktop" 644 render
done


# starship: the [palettes.noctalia] block and below is written by Noctalia's starship template
st_src="$S/.config/starship.toml"; st="$CFG/starship.toml"
head_of() { sed '/^\[palettes\.noctalia\]/,$d' "$1"; }
if ! { [ -f "$st" ] && cmp -s <(head_of "$st_src") <(head_of "$st"); }; then
  if [ "$CHECK" = 1 ]; then differ "~/.config/starship.toml"; else sync_file "$st_src" "$st"; fi
fi

# Thunar accelerators: Thunar rewrites the file with every default as a ";" comment
acc_src="$S/.config/Thunar/accels.scm"; acc="$CFG/Thunar/accels.scm"
custom() { grep -v '^;' "$1" | grep -v -F 'uca-action-andalus-' | sed '/^[[:space:]]*$/d' | sort; }  # the andalus- actions are thunar-explorer.sh's
thunar_xml_src="$S/.config/xfce4/xfconf/xfce-perchannel-xml/thunar.xml"
thunar_xml="$CFG/xfce4/xfconf/xfce-perchannel-xml/thunar.xml"
# Thunar settings (xfconf): compare the settings, not the window geometry and view state
# and not the ones the "Thunar like File Explorer" tweak changed (thunar-explorer.sh keeps them in its manifest)
explorer_manifest="${XDG_STATE_HOME:-$HOME/.local/state}/andalus/thunar-explorer/manifest"
settings() {
  grep -o '<property name="[^"]*" type="[^"]*" value="[^"]*"' "$1" \
    | grep -v -E 'name="last-(view|[a-z-]*zoom-level|window-[a-z]*|separator-position|renamer-dialog-[a-z]*|details-view-column-widths)"' \
    | grep -v -F -f <(sed -n 's/^prop|\([^|]*\)|.*/name="\1"/p' "$explorer_manifest" 2>/dev/null) | sort
}
acc_ok=1; xml_ok=1
{ [ -f "$acc" ] && cmp -s <(custom "$acc_src") <(custom "$acc"); } || acc_ok=0
{ [ -f "$thunar_xml" ] && [ -z "$(comm -23 <(settings "$thunar_xml_src") <(settings "$thunar_xml"))" ]; } || xml_ok=0
if [ "$CHECK" = 1 ]; then
  [ $acc_ok = 1 ] || differ "~/.config/Thunar/accels.scm (custom shortcuts)"
  [ $xml_ok = 1 ] || differ "Thunar settings (xfconf thunar.xml)"
elif [ $acc_ok = 0 ] || [ $xml_ok = 0 ]; then
  # xfconfd keeps the channel in memory and would write the old one back
  pkill -x thunar 2>/dev/null || true; pkill -x xfconfd 2>/dev/null || true; sleep 1
  [ $acc_ok = 1 ] || sync_file "$acc_src" "$acc"
  [ $xml_ok = 1 ] || sync_file "$thunar_xml_src" "$thunar_xml"
fi

if [ "$CHECK" = 0 ]; then
  fc-cache -f >/dev/null 2>&1 || true
  refresh_menus
  backup_note
fi
finish
