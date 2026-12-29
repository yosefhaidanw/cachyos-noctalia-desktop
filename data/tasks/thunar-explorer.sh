#!/usr/bin/env bash
# Thunar like Windows 11 File Explorer (the look and habits only; Thunar stays Thunar):
#  - settings (xfconf channel "thunar"): details view with Name / Date modified / Size / Type (fixed widths; Type takes the rest), the
#    command bar back / forward / up / refresh / address bar / search, the folders pane (Computer =
#    "This PC", Home, Desktop, Trash, bookmarks, devices, Network) with small colour icons, the
#    status bar, the folder name as the window title, sizes in KB/MB like Windows, full dates;
#    speed: no item counts for folders, thumbnails only for local files up to 256 MB
#    (32 px: the Windows 11 icons are colourful from that size on, thin outlines below it)
#  - Quick access: Downloads, Documents, Pictures, Music and Videos as bookmarks (the ones missing)
#  - a "Copy as path" custom action on Ctrl+Shift+C (needs wl-copy); every other Explorer key
#    (F2, Ctrl+L, Alt+D, Alt+Up, Alt+Left, F5, Ctrl+Shift+N, Alt+Enter, Ctrl+T, Delete) is
#    already Thunar's default
#  - the look: ~/.config/gtk-3.0/thunar-explorer.css (flat surfaces, one rounded address bar,
#    Win11-style soft selection with an accent pill in the folders pane, no fade-in animations),
#    imported by gtk.css after thunar-caelestia.css
# The last-* properties (view, columns, panes) are set once: Thunar rewrites them as they are used.
# Settings go through xfconf-query when there is a session bus (xfconfd starts on demand and Thunar
# follows at once), else straight into thunar.xml. --undo puts back every value, bookmark, action,
# key and file from the manifest of the last apply; replaced files also go to ~/Backups.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"

STATE="${XDG_STATE_HOME:-$HOME/.local/state}/andalus/thunar-explorer"
MANIFEST="$STATE/manifest"
XML="$CFG/xfce4/xfconf/xfce-perchannel-xml/thunar.xml"
CSS_SRC="$TASKS_DIR/files/thunar-explorer.css"
CSS="$CFG/gtk-3.0/thunar-explorer.css"
GTKCSS="$CFG/gtk-3.0/gtk.css"
IMPORT='@import url("thunar-explorer.css");'
STANDIN='/* Andalus: empty until the program that themes GTK writes this file */'
BOOKMARKS="$CFG/gtk-3.0/bookmarks"
UCA="$CFG/Thunar/uca.xml"
ACCELS="$CFG/Thunar/accels.scm"
UCA_ID="andalus-copy-path"
ACCEL_LINE='(gtk_accel_path "<Actions>/ThunarActions/uca-action-andalus-copy-path" "<Primary><Shift>c")'

# name|type|value
PROPS=(
  "last-view|string|ThunarDetailsView"
  "last-details-view-zoom-level|string|THUNAR_ZOOM_LEVEL_50_PERCENT"
  "last-details-view-visible-columns|string|THUNAR_COLUMN_DATE_MODIFIED,THUNAR_COLUMN_NAME,THUNAR_COLUMN_SIZE,THUNAR_COLUMN_TYPE"
  "last-details-view-column-order|string|THUNAR_COLUMN_NAME,THUNAR_COLUMN_DATE_MODIFIED,THUNAR_COLUMN_SIZE,THUNAR_COLUMN_TYPE,THUNAR_COLUMN_SIZE_IN_BYTES,THUNAR_COLUMN_DATE_CREATED,THUNAR_COLUMN_DATE_ACCESSED,THUNAR_COLUMN_DATE_DELETED,THUNAR_COLUMN_RECENCY,THUNAR_COLUMN_LOCATION,THUNAR_COLUMN_GROUP,THUNAR_COLUMN_MIME_TYPE,THUNAR_COLUMN_OWNER,THUNAR_COLUMN_PERMISSIONS"
  "last-details-view-fixed-columns|bool|true"
  "last-details-view-column-widths|string|150,150,170,150,150,220,90,160,380,90,110,100,110,180"
  "last-location-bar|string|ThunarLocationButtons"
  "last-menubar-visible|bool|false"
  "last-statusbar-visible|bool|true"
  "last-side-pane|string|ThunarShortcutsPane"
  "last-toolbar-items|string|back:1,forward:1,open-parent:1,reload:1,location-bar:1,search:1,view-switcher:1,menu:1,open-home:0,new-tab:0,new-window:0,toggle-split-view:0,undo:0,redo:0,zoom-out:0,zoom-in:0,zoom-reset:0,view-as-icons:0,view-as-detailed-list:0,view-as-compact-list:0"
  "misc-symbolic-icons-in-toolbar|bool|true"
  "misc-symbolic-icons-in-sidepane|bool|false"
  "shortcuts-icon-size|string|THUNAR_ICON_SIZE_16"
  "misc-single-click|bool|false"
  "misc-folders-first|bool|true"
  "misc-file-size-binary|bool|true"
  "misc-date-style|string|THUNAR_DATE_STYLE_CUSTOM"
  "misc-date-custom-style|string|%x %H:%M"
  "misc-window-title-style|string|THUNAR_WINDOW_TITLE_STYLE_FOLDER_NAME_WITHOUT_THUNAR_SUFFIX"
  "misc-folder-item-count|string|THUNAR_FOLDER_ITEM_COUNT_NEVER"
  "misc-thumbnail-mode|string|THUNAR_THUMBNAIL_MODE_ONLY_LOCAL"
  "misc-thumbnail-max-file-size|uint64|268435456"
)

# --- xfconf: through xfconfd when there is a session bus, else the channel file -------------------
bus() { [ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ] || [ -S "${XDG_RUNTIME_DIR:-/nonexistent}/bus" ]; }
USE_Q=0
if have xfconf-query && bus && xfconf-query -c thunar -l >/dev/null 2>&1; then USE_Q=1; fi

xml() {  # xml get|set|reset <name> [type value]: the channel file (xfconfd not reachable)
  python3 -I - "$XML" "$@" <<'PY'
import os, sys, xml.etree.ElementTree as ET
path, op, name = sys.argv[1], sys.argv[2], sys.argv[3]
if os.path.exists(path):
    tree = ET.parse(path); root = tree.getroot()
else:
    root = ET.Element("channel", {"name": "thunar", "version": "1.0"}); tree = ET.ElementTree(root)
found = [p for p in root.findall("property") if p.get("name") == name]
if op == "get":
    if not found: sys.exit(1)
    print(found[0].get("value", "")); sys.exit(0)
if op == "set" and found:
    # in place: the file keeps its order
    found[0].set("type", sys.argv[4]); found[0].set("value", sys.argv[5]); found = found[1:]
elif op == "set":
    ET.SubElement(root, "property", {"name": name, "type": sys.argv[4], "value": sys.argv[5]})
for p in found: root.remove(p)
os.makedirs(os.path.dirname(path), exist_ok=True)
ET.indent(tree, "  ")
tmp = path + ".andalus-new"
with open(tmp, "w", encoding="utf-8") as f:
    f.write('<?xml version="1.0" encoding="UTF-8"?>\n\n')
    tree.write(f, encoding="unicode")
    f.write("\n")
os.replace(tmp, path)
PY
}
# the check only reads: every value at once ("/name   value"), not one program for each
declare -A NOW=(); NOW_READ=0
if [ "$CHECK" = 1 ] && [ $USE_Q = 1 ]; then
  while IFS= read -r line; do
    [[ "$line" =~ ^/([^[:space:]]+)[[:space:]]*(.*)$ ]] && NOW["${BASH_REMATCH[1]}"]="${BASH_REMATCH[2]}"
  done < <(xfconf-query -c thunar -lv 2>/dev/null)
  NOW_READ=1
fi
prop_get() {  # prop_get <name>: prints the value; status 1 when unset
  if [ $NOW_READ = 1 ]; then [ -n "${NOW[$1]+x}" ] && printf '%s\n' "${NOW[$1]}"; return; fi
  if [ $USE_Q = 1 ]; then xfconf-query -c thunar -p "/$1" 2>/dev/null
  else [ -f "$XML" ] && xml get "$1"; fi
}
prop_set() {  # prop_set <name> <type> <value>
  if [ $USE_Q = 1 ]; then xfconf-query -c thunar -p "/$1" -n -t "$2" -s "$3"
  else xml set "$1" "$2" "$3"; fi
}
prop_reset() {
  if [ $USE_Q = 1 ]; then xfconf-query -c thunar -p "/$1" -r 2>/dev/null || true
  else [ ! -f "$XML" ] || xml reset "$1"; fi
}
# xfconf-query prints booleans as true/false, the file as "true"/"false" too: compared as text
same_value() { [ "$1" = "$2" ]; }

# --- Quick access: the user folders that are not bookmarks yet -------------------------------------
user_dir() {  # user_dir <XDG name>: the folder (xdg-user-dir, else ~/<Name>)
  local d=""
  have xdg-user-dir && d="$(xdg-user-dir "$1" 2>/dev/null || true)"
  [ -n "$d" ] && [ "$d" != "$HOME" ] || d="$HOME/$2"
  echo "$d"
}
file_uri() {
  # (nothing in it that an address writes differently: most folders)
  case "$1" in *[!A-Za-z0-9/._~-]*) ;; *) echo "file://$1"; return ;; esac
  python3 -I -c 'import sys, urllib.parse; print("file://" + urllib.parse.quote(sys.argv[1]))' "$1"
}
quick_access() {  # lines: <uri> of existing user folders, in Explorer's order
  local e d
  for e in DOWNLOAD:Downloads DOCUMENTS:Documents PICTURES:Pictures MUSIC:Music VIDEOS:Videos; do
    d="$(user_dir "${e%%:*}" "${e#*:}")"
    [ -d "$d" ] && file_uri "$d"
  done
}
has_bookmark() { [ -f "$BOOKMARKS" ] && awk '{print $1}' "$BOOKMARKS" | grep -qxF "$1"; }

# --- the custom action -------------------------------------------------------------------------
uca_has() { [ -f "$UCA" ] && grep -qF "<unique-id>$UCA_ID</unique-id>" "$UCA"; }
uca_edit() {  # uca_edit add|remove
  python3 -I - "$UCA" "$1" "$UCA_ID" <<'PY'
import os, sys, xml.etree.ElementTree as ET
path, op, uid = sys.argv[1:4]
if os.path.exists(path):
    tree = ET.parse(path); root = tree.getroot()
else:
    root = ET.Element("actions"); tree = ET.ElementTree(root)
for a in root.findall("action"):
    if (a.findtext("unique-id") or "") == uid: root.remove(a)
if op == "add":
    a = ET.SubElement(root, "action")
    for tag, text in (("icon", "edit-copy"), ("name", "Copy as path"), ("submenu", ""), ("unique-id", uid),
                      ("command", "sh -c 'for p; do echo \"$p\"; done | wl-copy -n' sh %F"),
                      ("description", "Copy the full path of the selected items"), ("range", ""), ("patterns", "*")):
        ET.SubElement(a, tag).text = text
    ET.SubElement(a, "directories"); ET.SubElement(a, "audio-files"); ET.SubElement(a, "image-files")
    ET.SubElement(a, "other-files"); ET.SubElement(a, "text-files"); ET.SubElement(a, "video-files")
os.makedirs(os.path.dirname(path), exist_ok=True)
ET.indent(tree, "\t")
tmp = path + ".andalus-new"
with open(tmp, "w", encoding="utf-8") as f:
    f.write('<?xml version="1.0" encoding="UTF-8"?>\n')
    tree.write(f, encoding="unicode")
    f.write("\n")
os.replace(tmp, path)
PY
}
accel_has() { [ -f "$ACCELS" ] && grep -qxF "$ACCEL_LINE" "$ACCELS"; }
import_has() { [ -f "$GTKCSS" ] && grep -qxF "$IMPORT" "$GTKCSS"; }

note() { [ "$CHECK" = 1 ] || echo "$@"; }
reopen_note() { echo "  Close every Thunar window (or run: thunar -q) and open it again for the new look."; }

# --- undo --------------------------------------------------------------------------------------
if [ "$UNDO" = 1 ]; then
  [ -f "$MANIFEST" ] || { echo "Thunar like File Explorer: nothing to undo"; exit 0; }
  echo "Thunar like File Explorer: putting back the earlier settings"
  while IFS='|' read -r kind a b c d; do
    case "$kind" in
      prop)   # prop|<name>|<had 0/1>|<type>|<value>
        if [ "$b" = 1 ]; then prop_set "$a" "$c" "$d"; else prop_reset "$a"; fi ;;
      bookmark)
        [ -f "$BOOKMARKS" ] || continue
        awk -v u="$a" '$1 != u' "$BOOKMARKS" > "$BOOKMARKS.andalus-new" && mv -f "$BOOKMARKS.andalus-new" "$BOOKMARKS" ;;
      uca) uca_has && uca_edit remove ;;
      accel) [ -f "$ACCELS" ] && { grep -vxF "$ACCEL_LINE" "$ACCELS" > "$ACCELS.andalus-new" || true; mv -f "$ACCELS.andalus-new" "$ACCELS"; } ;;
      import) [ -f "$GTKCSS" ] && { grep -vxF "$IMPORT" "$GTKCSS" > "$GTKCSS.andalus-new" || true; mv -f "$GTKCSS.andalus-new" "$GTKCSS"; } ;;
      css)    # css|<had 0/1>: the earlier file is in the state folder
        if [ "$a" = 1 ] && [ -f "$STATE/thunar-explorer.css.before" ]; then cp -f "$STATE/thunar-explorer.css.before" "$CSS"
        elif import_has || grep -qF 'thunar-explorer.css' "$GTKCSS" 2>/dev/null; then printf '%s\n' "$STANDIN" > "$CSS"
        else rm -f "$CSS"; fi ;;
    esac
  done < <(tac "$MANIFEST")
  # files the first apply created: gone again when nothing but this task's part was in them
  while IFS='|' read -r kind f; do
    [ "$kind" = new ] && [ -f "$f" ] || continue
    case "$f" in
      *.xml) grep -qE '<(property|action)[ >]' "$f" && continue ;;
      *) grep -q '[^[:space:]]' "$f" && continue ;;
    esac
    rm -f "$f"
    d="$(dirname "$f")"
    while [ "${d#"$CFG"/}" != "$d" ] && rmdir "$d" 2>/dev/null; do d="$(dirname "$d")"; done
  done < "$MANIFEST"
  rm -f "$MANIFEST" "$STATE/thunar-explorer.css.before"
  echo "  done"; reopen_note
  exit 0
fi

# --- check / apply -----------------------------------------------------------------------------
have thunar || { [ "$CHECK" = 1 ] && cannot "Thunar is not installed"; echo "Thunar is not installed" >&2; exit 1; }
if [ "$CHECK" = 0 ]; then
  mkdir -p "$STATE"
  # a manifest from an earlier apply stays: undo goes back to what was there before the first one
  [ -f "$MANIFEST" ] || : > "$MANIFEST"
  echo "Thunar like File Explorer:"
fi
recorded() { [ -f "$MANIFEST" ] && grep -q "^$1|$2|" "$MANIFEST" 2>/dev/null; }
recorded1() { [ -f "$MANIFEST" ] && grep -qxF "$1|$2" "$MANIFEST" 2>/dev/null; }
if [ "$CHECK" = 0 ]; then
  # files that are not there yet (undo takes them away again when they hold nothing else)
  for f in "$XML" "$BOOKMARKS" "$UCA" "$ACCELS" "$GTKCSS"; do
    [ -e "$f" ] || recorded1 new "$f" || echo "new|$f" >> "$MANIFEST"
  done
fi

n_props=0
for e in "${PROPS[@]}"; do
  IFS='|' read -r name type want <<< "$e"
  # last-*: the window and view state Thunar keeps rewriting as it is used (columns, view, panes):
  # set once, then the user's
  case "$name" in last-*) recorded prop "$name" && continue ;; esac
  if cur="$(prop_get "$name")"; then had=1; else had=0; cur=""; fi
  [ $had = 1 ] && same_value "$cur" "$want" && continue
  if [ "$CHECK" = 1 ]; then differ "Thunar setting $name"; continue; fi
  if ! recorded prop "$name"; then
    # Thunar's own type for the property (the same before and after)
    printf 'prop|%s|%s|%s|%s\n' "$name" "$had" "$type" "$cur" >> "$MANIFEST"
  fi
  prop_set "$name" "$type" "$want"
  n_props=$((n_props + 1))
done
[ $n_props = 0 ] || note "  $(plural $n_props setting settings) (xfconf$([ $USE_Q = 1 ] || echo ", file"))"

while IFS= read -r uri; do
  [ -n "$uri" ] || continue
  has_bookmark "$uri" && continue
  if [ "$CHECK" = 1 ]; then differ "Quick access bookmark ${uri#file://}"; continue; fi
  backup "$BOOKMARKS"; mkdir -p "$(dirname "$BOOKMARKS")"
  # the file may end without a newline
  [ -s "$BOOKMARKS" ] && [ -n "$(tail -c1 "$BOOKMARKS")" ] && echo >> "$BOOKMARKS"
  echo "$uri" >> "$BOOKMARKS"
  recorded1 bookmark "$uri" || echo "bookmark|$uri" >> "$MANIFEST"
  note "  Quick access: $(basename "$(python3 -I -c 'import sys, urllib.parse; print(urllib.parse.unquote(sys.argv[1]))' "$uri")")"
done < <(quick_access)

if have wl-copy; then
  if ! uca_has; then
    if [ "$CHECK" = 1 ]; then differ "Thunar action \"Copy as path\""
    else backup "$UCA"; uca_edit add; recorded1 uca "$UCA_ID" || echo "uca|$UCA_ID" >> "$MANIFEST"; note "  action: Copy as path"; fi
  fi
  if ! accel_has; then
    if [ "$CHECK" = 1 ]; then differ "Ctrl+Shift+C = Copy as path"
    else
      backup "$ACCELS"; mkdir -p "$(dirname "$ACCELS")"
      [ -s "$ACCELS" ] && [ -n "$(tail -c1 "$ACCELS")" ] && echo >> "$ACCELS"
      echo "$ACCEL_LINE" >> "$ACCELS"
      recorded1 accel x || echo "accel|x" >> "$MANIFEST"; note "  key: Ctrl+Shift+C"
    fi
  fi
else
  note "  (wl-copy not found: no \"Copy as path\" action; install wl-clipboard and apply again)"
fi

# the look: the file, and the import in gtk.css right after thunar-caelestia.css
if ! cmp -s "$CSS_SRC" "$CSS"; then
  if [ "$CHECK" = 1 ]; then differ "${CSS/#$HOME/\~}"
  else
    if ! recorded1 css 1 && ! recorded1 css 0; then
      if [ -f "$CSS" ] && ! grep -qxF "$STANDIN" "$CSS"; then cp -f "$CSS" "$STATE/thunar-explorer.css.before"; echo "css|1" >> "$MANIFEST"
      else echo "css|0" >> "$MANIFEST"; fi
    fi
    backup "$CSS"; mkdir -p "$(dirname "$CSS")"; install -m644 "$CSS_SRC" "$CSS"; note "  ${CSS/#$HOME/\~}"
  fi
fi
if ! import_has; then
  if [ "$CHECK" = 1 ]; then differ "${GTKCSS/#$HOME/\~}: import thunar-explorer.css"
  else
    backup "$GTKCSS"; mkdir -p "$(dirname "$GTKCSS")"; touch "$GTKCSS"
    python3 -I - "$GTKCSS" "$IMPORT" <<'PY'
import sys
p, line = sys.argv[1], sys.argv[2]
rows = open(p, encoding="utf-8").read().splitlines()
at = next((i + 1 for i, r in enumerate(rows) if "thunar-caelestia.css" in r and r.lstrip().startswith("@import")), len(rows))
rows.insert(at, line)
open(p, "w", encoding="utf-8").write("\n".join(rows) + "\n")
PY
    recorded1 import x || echo "import|x" >> "$MANIFEST"; note "  ${GTKCSS/#$HOME/\~}: imports thunar-explorer.css"
  fi
fi

if [ "$CHECK" = 0 ]; then
  [ "$(wc -l < "$MANIFEST")" -gt 0 ] || rm -f "$MANIFEST"
  reopen_note
  backup_note
fi
finish
