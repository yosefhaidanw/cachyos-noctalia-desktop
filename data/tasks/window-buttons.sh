#!/usr/bin/env bash
# Unified window buttons: every window's minimise / maximise / close the same 46 px wide box, as tall
# as Klassy's title bar, at the top-right corner, with the same hover and red close. The tweak
# (data/tweaks/desktop.toml "unified-window-buttons") sets Klassy's keys itself (journalled); this
# task does the rest:
#  - GTK 3 and 4 / libadwaita: ~/.config/gtk-{3,4}.0/window-controls.css sized to Klassy's title bar
#    (lib/window-buttons.sh; gtk-theme.sh writes the same file the same way)
#  - Chromium family (Brave, Chrome, Chromium, Edge; native and Flatpak): "Use system title bar and
#    borders" (Preferences browser.custom_chrome_frame = false) in every profile, so KWin draws the
#    buttons. Only while the browser is closed (it rewrites Preferences when it quits): a running
#    one is left waiting ("close Brave and apply again"), not failed.
#  - Firefox, LibreWolf, Floorp, Zen, Waterfox profiles: user.js user_pref("browser.tabs.inTitlebar", 0)
#    (system title bar; marked line, undo removes only it). Takes effect at the next start.
#  - Electron apps that have the option: VS Code / VSCodium / Code - OSS ("window.titleBarStyle":
#    "native"), Vesktop ("nativeTitleBar": true). Discord, Claude, Steam, Obsidian and other apps that
#    draw their own buttons without such an option are left alone.
#  - KWin reloads its decoration settings (org.kde.KWin /KWin reconfigure).
# --undo puts every change back (from the manifest of the last apply) and keeps the backups.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
source "$(dirname "$0")/lib/window-buttons.sh"

STATE="${XDG_STATE_HOME:-$HOME/.local/state}/andalus/window-buttons"
MANIFEST="$STATE/manifest"
MARK="// Andalus: unified window buttons (system title bar)"
FF_LINE='user_pref("browser.tabs.inTitlebar", 0);'

# --- where things are -------------------------------------------------------------------------------
# <config dir under ~/.config>|<process name>|<name shown>
CHROMIUMS=(
  "BraveSoftware/Brave-Browser|brave|Brave" "BraveSoftware/Brave-Browser-Beta|brave|Brave Beta" "BraveSoftware/Brave-Browser-Nightly|brave|Brave Nightly"
  "google-chrome|chrome|Chrome" "google-chrome-beta|chrome|Chrome Beta" "google-chrome-unstable|chrome|Chrome Dev"
  "chromium|chromium|Chromium" "microsoft-edge|msedge|Edge" "microsoft-edge-beta|msedge|Edge Beta" "microsoft-edge-dev|msedge|Edge Dev"
)
# Flatpak ids whose ~/.var/app/<id>/config holds one of the dirs above
FLATPAKS=(com.brave.Browser com.google.Chrome com.google.ChromeDev org.chromium.Chromium io.github.ungoogled_software.ungoogled_chromium com.microsoft.Edge)

chromium_profiles() {  # lines: <Preferences>|<process>|<name>
  local e dir proc name base p fp
  for e in "${CHROMIUMS[@]}"; do
    IFS='|' read -r dir proc name <<< "$e"
    for base in "$CFG/$dir" ; do
      for p in "$base"/Default/Preferences "$base"/Profile\ */Preferences; do echo "$p|$proc|$name"; done
    done
    for fp in "${FLATPAKS[@]}"; do
      base="$HOME/.var/app/$fp/config/$dir"
      for p in "$base"/Default/Preferences "$base"/Profile\ */Preferences; do echo "$p|$proc|$name (Flatpak)"; done
    done
  done
}

firefox_profiles() {  # profile dirs of every Firefox-family profiles.ini
  python3 -I - "$HOME" "$CFG" <<'PY'
import configparser, os, sys
home, cfg = sys.argv[1], sys.argv[2]
roots = [".mozilla/firefox", ".librewolf", ".floorp", ".zen", ".waterfox", ".config/mozilla/firefox",
         ".var/app/org.mozilla.firefox/.mozilla/firefox", ".var/app/org.mozilla.firefox/config/mozilla/firefox",
         ".var/app/io.gitlab.librewolf-community/.librewolf", ".var/app/one.ablaze.floorp/.floorp",
         ".var/app/app.zen_browser.zen/.zen", ".var/app/net.waterfox.waterfox/.waterfox"]
seen = set()
for r in roots:
    root = os.path.join(home, r)
    ini = os.path.join(root, "profiles.ini")
    if not os.path.isfile(ini):
        continue
    c = configparser.ConfigParser(interpolation=None)
    try:
        c.read(ini, encoding="utf-8")
    except Exception:
        continue
    for s in c.sections():
        if not s.startswith("Profile") or "Path" not in c[s]:
            continue
        rel = c[s].get("IsRelative", "1") == "1"
        p = os.path.join(root, c[s]["Path"]) if rel else c[s]["Path"]
        p = os.path.realpath(p)
        if os.path.isdir(p) and p not in seen:
            seen.add(p)
            print(p)
PY
}

electron_settings() {  # lines: <settings file>|<kind>|<name>
  local d
  for d in "Code|VS Code" "VSCodium|VSCodium" "Code - OSS|Code - OSS" "Code - Insiders|VS Code Insiders"; do
    echo "$CFG/${d%%|*}/User/settings.json|vscode|${d#*|}"
  done
  for d in com.visualstudio.code:Code com.vscodium.codium:VSCodium; do
    echo "$HOME/.var/app/${d%%:*}/config/${d#*:}/User/settings.json|vscode|${d#*:} (Flatpak)"
  done
  echo "$CFG/vesktop/settings.json|vesktop|Vesktop"
  echo "$HOME/.var/app/dev.vencord.Vesktop/config/vesktop/settings.json|vesktop|Vesktop (Flatpak)"
}

running() { pgrep -x "$1" >/dev/null 2>&1; }

# --- JSON / JSONC edits (python -I; everything else in the file is kept) ------------------------------
# json_tool <get|set|unset> <kind> <file> [value]: kind chromium = Preferences browser.custom_chrome_frame,
# vscode = settings.json "window.titleBarStyle" (JSONC: comments and trailing commas kept),
# vesktop = settings.json nativeTitleBar. get prints the current value as JSON ("ABSENT" if none);
# set writes the value (JSON text); unset removes the key.
json_tool() {
  python3 -I - "$@" <<'PY'
import json, re, sys
op, kind, path = sys.argv[1], sys.argv[2], sys.argv[3]
val = sys.argv[4] if len(sys.argv) > 4 else None
text = open(path, encoding="utf-8").read()
if kind in ("chromium", "vesktop"):
    d = json.loads(text) if text.strip() else {}
    if kind == "chromium":
        parent, key = d.setdefault("browser", {}) if op == "set" else d.get("browser", {}), "custom_chrome_frame"
    else:
        parent, key = d, "nativeTitleBar"
    if op == "get":
        print(json.dumps(parent[key]) if key in parent else "ABSENT"); sys.exit(0)
    if op == "set":
        parent[key] = json.loads(val)
    elif key in parent:
        del parent[key]
    else:
        sys.exit(0)
    # Chromium writes compact JSON; Vesktop pretty-prints with 4 spaces
    out = json.dumps(d, separators=(",", ":"), ensure_ascii=False) if kind == "chromium" else json.dumps(d, indent=4, ensure_ascii=False) + "\n"
    tmp = path + ".andalus-new"
    open(tmp, "w", encoding="utf-8").write(out)
    import os; os.replace(tmp, path)
    sys.exit(0)
# vscode: JSONC. The key's line is found outside comments and strings by a small scanner.
KEY = "window.titleBarStyle"
def find_key(s):
    i, n = 0, len(s)
    depth = 0
    while i < n:
        c = s[i]
        if s.startswith("//", i):
            j = s.find("\n", i); i = n if j < 0 else j; continue
        if s.startswith("/*", i):
            j = s.find("*/", i + 2); i = n if j < 0 else j + 2; continue
        if c == '"':
            j = i + 1
            while j < n and s[j] != '"':
                j += 2 if s[j] == "\\" else 1
            lit = s[i + 1:j]
            if depth == 1 and lit == KEY:
                m = re.compile(r'\s*:\s*("(?:[^"\\]|\\.)*")').match(s, j + 1)
                if m:
                    return i, m.start(1), m.end(1)
            i = j + 1; continue
        if c in "{[": depth += 1
        elif c in "}]": depth -= 1
        i += 1
    return None
k = find_key(text)
if op == "get":
    print(text[k[1]:k[2]] if k else "ABSENT"); sys.exit(0)
if op == "set":
    if k:
        text = text[:k[1]] + val + text[k[2]:]
    else:
        b = text.find("{")
        if b < 0:
            text = "{\n    \"%s\": %s\n}\n" % (KEY, val)
        else:
            rest = text[b + 1:]
            empty = re.fullmatch(r"\s*}\s*", rest) is not None
            text = text[:b + 1] + "\n    \"%s\": %s%s" % (KEY, val, "" if empty else ",") + ("\n" if empty else "") + rest
else:
    if not k:
        sys.exit(0)
    # the whole line we added: the key, its value, an optional comma
    m = re.compile(r'[ \t]*"%s"\s*:\s*"(?:[^"\\]|\\.)*"\s*,?[ \t]*\n?' % re.escape(KEY)).match(text, text.rfind("\n", 0, k[0]) + 1)
    if m:
        text = text[:m.start()] + text[m.end():]
        text = re.sub(r",(\s*})", r"\1", text)
import os
tmp = path + ".andalus-new"
open(tmp, "w", encoding="utf-8").write(text)
os.replace(tmp, path)
PY
}

note() { [ "$CHECK" = 1 ] || echo "  $*"; }
record() { mkdir -p "$STATE"; printf '%s\n' "$*" >> "$MANIFEST.new"; }

proc_of() {  # the process name of the browser a Preferences file belongs to
  local e dir proc name
  for e in "${CHROMIUMS[@]}"; do
    IFS='|' read -r dir proc name <<< "$e"
    case "$1" in */"$dir"/*) echo "$proc"; return ;; esac
  done
}

# --- undo ----------------------------------------------------------------------------------------------
# Manifest lines (tab separated), written by the last apply:
#   file <path> <backup | NONE>        a file we replaced (NONE: we created it)
#   json <path> <kind> <before>        a JSON key we set (<before>: its JSON value, or ABSENT)
#   line <path> <created 1|0>          the marked user.js line we added
if [ "$UNDO" = 1 ]; then
  echo "The same buttons on every window: undo"
  [ -f "$MANIFEST" ] || { rm -f "$STATE/waiting"; echo "  nothing to undo"; exit 0; }
  have python3 || { echo "python3 is missing" >&2; exit 1; }
  keep=()
  mapfile -t lines < <(tac "$MANIFEST")
  for l in "${lines[@]}"; do
    IFS=$'\t' read -r kind path a b <<< "$l"
    case "$kind" in
      file)
        if [ "$a" = NONE ]; then rm -f "$path"; elif [ -f "$a" ]; then cp -a "$a" "$path"; else keep+=("$l"); continue; fi
        echo "  ${path/#$HOME/\~}" ;;
      json)
        [ -f "$path" ] || continue
        if [ "$a" = chromium ] && running "$(proc_of "$path")"; then
          echo "  waiting: close $(proc_of "$path") and undo again (${path/#$HOME/\~})"; keep+=("$l"); continue
        fi
        if [ "$b" = ABSENT ]; then json_tool unset "$a" "$path"; else json_tool set "$a" "$path" "$b"; fi
        echo "  ${path/#$HOME/\~}" ;;
      line)
        [ -f "$path" ] || continue
        grep -vxF -e "$MARK" -e "$FF_LINE" "$path" > "$path.andalus-new" || true
        if [ "$a" = 1 ] && ! grep -q '[^[:space:]]' "$path.andalus-new"; then rm -f "$path" "$path.andalus-new"
        else cat "$path.andalus-new" > "$path"; rm -f "$path.andalus-new"; fi
        echo "  ${path/#$HOME/\~}" ;;
    esac
  done
  if [ ${#keep[@]} -gt 0 ]; then printf '%s\n' "${keep[@]}" | tac > "$MANIFEST"; else rm -f "$MANIFEST"; fi
  rm -f "$STATE/waiting"
  if have qdbus6; then qdbus6 org.kde.KWin /KWin reconfigure >/dev/null 2>&1 || true; fi
  exit 0
fi

[ "$CHECK" = 1 ] || echo "The same buttons on every window:"
[ "$CHECK" = 1 ] || rm -f "$MANIFEST.new"
have python3 || { [ "$CHECK" = 1 ] && cannot "python3 is missing"; echo "python3 is missing" >&2; exit 1; }

# --- GTK 3 and 4 ---------------------------------------------------------------------------------------
H="$(wb_height)"
for v in gtk-3.0 gtk-4.0; do
  t="$CFG/$v/window-controls.css"
  if cmp -s <(wb_css "$v" "$H") "$t"; then continue; fi
  if [ "$CHECK" = 1 ]; then differ "${t/#$HOME/\~} (window buttons 46 x $H px)"; continue; fi
  if [ -e "$t" ]; then backup "$t"; record "file	$t	$_BK/${t#"$HOME"/}"; else record "file	$t	NONE"; fi
  mkdir -p "$CFG/$v"
  wb_css "$v" "$H" > "$t.andalus-new" && mv -f "$t.andalus-new" "$t"
  note "${t/#$HOME/\~} (46 x $H px)"
done
# gtk.css must import it (gtk-theme.sh ships one that does; a gtk.css of the user's own gets the line)
for v in gtk-3.0 gtk-4.0; do
  g="$CFG/$v/gtk.css"
  grep -qs 'window-controls\.css' "$g" && continue
  if [ "$CHECK" = 1 ]; then differ "${g/#$HOME/\~} imports window-controls.css"; continue; fi
  if [ -e "$g" ]; then backup "$g"; record "file	$g	$_BK/${g#"$HOME"/}"; else record "file	$g	NONE"; fi
  mkdir -p "$CFG/$v"; printf '\n@import url("window-controls.css");\n' >> "$g"
  note "${g/#$HOME/\~}: imports window-controls.css"
done

# --- Chromium family -------------------------------------------------------------------------------------
WAITING=()
while IFS='|' read -r pref proc name; do
  [ -f "$pref" ] || continue
  cur="$(json_tool get chromium "$pref" 2>/dev/null || echo ERROR)"
  [ "$cur" = false ] && continue
  [ "$cur" = ERROR ] && { [ "$CHECK" = 1 ] && cannot "$name: cannot read ${pref/#$HOME/\~}"; echo "  $name: cannot read ${pref/#$HOME/\~}" >&2; continue; }
  if [ "$CHECK" = 1 ]; then
    # (applied while it was open: the user was told to close it. It is open most of the day, and a
    # setting that says "not applied" whatever one does is no use; it counts again once it is closed)
    if running "$proc" && grep -qsxF "$pref" "$STATE/waiting"; then continue; fi
    if running "$proc"; then differ "$name: system title bar, $(basename "$(dirname "$pref")") (waiting: close $name, then apply again)"
    else differ "$name: system title bar (${pref/#$HOME/\~})"; fi
    continue
  fi
  if running "$proc"; then
    mkdir -p "$STATE"; grep -qsxF "$pref" "$STATE/waiting" || printf '%s\n' "$pref" >> "$STATE/waiting"
    w="|$(IFS="|"; echo "${WAITING[*]}")|"; [[ "$w" == *"|$name|"* ]] || WAITING+=("$name"); continue
  fi
  backup "$pref"
  record "json	$pref	chromium	$cur"
  json_tool set chromium "$pref" false
  note "$name: system title bar and borders ($(basename "$(dirname "$pref")"))"
done < <(chromium_profiles)

# --- Firefox family --------------------------------------------------------------------------------------
while IFS= read -r prof; do
  [ -n "$prof" ] || continue
  u="$prof/user.js"
  if grep -qsxF "$FF_LINE" "$u"; then continue; fi
  if [ "$CHECK" = 1 ]; then differ "${u/#$HOME/\~}: browser.tabs.inTitlebar = 0"; continue; fi
  created=0; [ -e "$u" ] || created=1
  [ "$created" = 1 ] || backup "$u"
  # a value of our pref set by the user earlier in user.js would win otherwise (later lines win)
  printf '%s\n%s\n' "$MARK" "$FF_LINE" >> "$u"
  record "line	$u	$created"
  note "${u/#$HOME/\~}: system title bar (next start)"
done < <(firefox_profiles)

# --- Electron apps with a native title bar option ---------------------------------------------------------
while IFS='|' read -r f kind name; do
  [ -f "$f" ] || continue
  want='"native"'; [ "$kind" = vesktop ] && want=true
  cur="$(json_tool get "$kind" "$f" 2>/dev/null || echo ERROR)"
  [ "$cur" = "$want" ] && continue
  [ "$cur" = ERROR ] && { [ "$CHECK" = 1 ] && cannot "$name: cannot read ${f/#$HOME/\~}"; echo "  $name: cannot read ${f/#$HOME/\~}" >&2; continue; }
  if [ "$CHECK" = 1 ]; then differ "$name: native title bar (${f/#$HOME/\~})"; continue; fi
  backup "$f"
  record "json	$f	$kind	$cur"
  json_tool set "$kind" "$f" "$want"
  note "$name: native title bar (restart $name)"
done < <(electron_settings)

[ "$CHECK" = 1 ] && finish

# --- KWin, manifest ----------------------------------------------------------------------------------------
if have qdbus6; then qdbus6 org.kde.KWin /KWin reconfigure >/dev/null 2>&1 && echo "  KWin: title bars reloaded" || true; fi
if [ -f "$MANIFEST.new" ]; then cat "$MANIFEST.new" >> "$MANIFEST"; rm -f "$MANIFEST.new"; fi
for w in "${WAITING[@]}"; do echo "  waiting: close $w and apply again (it rewrites its settings when it quits)"; done
backup_note
finish
