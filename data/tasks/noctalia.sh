#!/usr/bin/env bash
# Noctalia shell on KDE Plasma: the Andalus config (~/.config/noctalia/config.toml: wallpaper colours,
# glass panels, desktop widgets, the floating Glass Pill taskbar, ...), the systemd user unit
# (started with the Plasma session, restarted if it crashes), the hidden launchers the Windows-style
# shortcuts call (search, launcher, control center, clipboard, power menu, ...), and no old-style
# autostart running a second copy.
# The config is compared without the choices made later in Andalus Studio or Noctalia's settings
# (wallpaper, colour scheme variant, taskbar preset): those are never reset when the rest matches.
# Replaced files go to ~/Backups/andalus-noctalia-<time>/.
# On a PC where this is the first Andalus desktop the taskbar is always there ("Always there" in
# Look > Taskbar): one that comes only when the pointer touches the edge looks like no taskbar at
# all. Whoever had a taskbar of ours before keeps it as it is (the config is there then).
# --undo stops Noctalia, takes its start with the session away and puts every file back.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
S="$F/dotfiles"
have noctalia || [ "$CHECK" = 1 ] || echo "  note: Noctalia is not installed yet (package noctalia)"

conf_src="$S/.config/noctalia/config.toml"; conf="$CFG/noctalia/config.toml"
nst="${XDG_STATE_HOME:-$HOME/.local/state}/noctalia"
unit="$CFG/systemd/user/noctalia.service"
studio_set="$CFG/andalus-desktop/settings.json"
ITEMS=("dir|$nst" "file|$nst/.setup-complete" "live|$conf")
[ ! -d "$nst" ] || ITEMS+=("live|$nst/settings.toml")
for l in "$S"/.local/share/applications/noctalia-*.desktop; do ITEMS+=("file|$APPS/$(basename "$l")"); done
ITEMS+=("file|$unit" "file|$CFG/autostart/noctalia.desktop" "live|$studio_set")
if [ "$UNDO" = 1 ]; then
  echo "Noctalia: back to before"
  disable_unit "$unit"
  records "${ITEMS[@]}"
  if [ "$RECORDED" = legacy ]; then
    # (the unit and the launchers are recognised by their content; the settings stay: they do
    # nothing while Noctalia does not run)
    for f in "$unit:$S/.config/systemd/user/noctalia.service" "$S"/.local/share/applications/noctalia-*.desktop; do
      case "$f" in *:*) dst="${f%%:*}"; src="${f#*:}" ;; *) dst="$APPS/$(basename "$f")"; src="$f" ;; esac
      ! cmp -s <(render "$src") "$dst" || rm -f "$dst"
    done
    tell undo_no_record noctalia
  fi
  ! user_bus || systemctl --user daemon-reload
  # Noctalia was here before Andalus, with a unit of its own
  if [ -f "$unit" ]; then enable_unit "$unit"; ! user_bus || systemctl --user start noctalia.service >/dev/null 2>&1 || true; fi
  refresh_menus
  undone
fi
NEW=0
# (a config that never heard of Andalus is somebody's own Noctalia: the Andalus desktop is new there too)
if [ ! -e "$studio_set" ] && ! grep -qi andalus "$conf" 2>/dev/null; then NEW=1; fi
records "${ITEMS[@]}"

[ "$CHECK" = 1 ] || echo "Noctalia:"
# 1. config.toml
if ! have python3; then [ "$CHECK" = 1 ] && cannot "python3 is missing"; fi
# 0 = the Andalus settings are in place (user choices ignored), 1 = not
conf_matches() {
  [ -f "$conf" ] || return 1
  python3 -I - "$conf_src" "$conf" "$HOME" <<'PY'
import sys, tomllib
src, cur, home = sys.argv[1:4]
ADDED_IN_PLACE = ("launch_apps_as_systemd_services",)
want = tomllib.loads(open(src).read().replace("/home/akrab", home))
try:
    have = tomllib.loads(open(cur).read())
except Exception:
    sys.exit(1)
# chosen later by the user: taskbar preset (Andalus Studio, Win+Alt+B), wallpaper, scheme variant
for t in (want, have):
    for k in [k for k in t if k == "bar" or k == "dock"]:
        del t[k]
    t.get("wallpaper", {}).pop("default", None)
    t.get("theme", {}).pop("wallpaper_scheme", None)
    # (Look > Fonts sets it: comparing it here put Inter back, and Look then the chosen font, for ever)
    t.get("shell", {}).pop("font_family", None)
# Noctalia's defaults written out in the Andalus config: a config without them means the same
for key, default in (("telemetry_enabled", False),):
    if key not in have.get("shell", {}) and want.get("shell", {}).get(key) == default:
        want["shell"].pop(key)
# keys added to an existing config in place (step 1b), so they never cause a whole-file replace
for key in ADDED_IN_PLACE:
    want.get("shell", {}).pop(key, None)
def missing(w, h, path=""):
    out = []
    for k, v in w.items():
        if k not in h:
            out.append(path + k)
        elif isinstance(v, dict) and isinstance(h[k], dict):
            out += missing(v, h[k], path + k + ".")
        elif v != h[k]:
            out.append(path + k)
    return out
m = missing(want, have)
for k in m[:10]:
    print("    noctalia config:", k, file=sys.stderr)
sys.exit(1 if m else 0)
PY
}
# 1b. when step 1 keeps the user's file, settings added after a release go into it in place, so the
#     rest of it (taskbar preset, wallpaper, own edits) stays: 0.7.9 launch_apps_as_systemd_services
#     (apps get their own systemd unit and survive a Noctalia restart). Noctalia reloads config.toml by
#     itself; no restart here, so an app started from Noctalia before this (Andalus Center) keeps running.
add_in_place() {  # add_in_place 1|0: prints the keys missing (1) or adds them and prints them (0)
  [ -f "$conf" ] || return 0
  python3 -I - "$conf" "$1" <<'PY'
import sys, tomllib, os, re
path, check = sys.argv[1], sys.argv[2] == "1"
want = {"launch_apps_as_systemd_services": "true"}
text = open(path).read()
try:
    have = tomllib.loads(text).get("shell", {})
except Exception:
    sys.exit(0)  # unreadable: step 1 replaces the file
todo = [k for k in want if k not in have]
if not todo:
    sys.exit(0)
if not check:
    lines = text.split("\n")
    add = [f"{k} = {want[k]}" for k in todo]
    at = next((i for i, l in enumerate(lines) if re.fullmatch(r"\s*\[shell\]\s*(#.*)?", l)), None)
    if at is None:
        lines += ["", "[shell]"] + add
    else:
        lines[at + 1:at + 1] = add
    new = "\n".join(lines)
    tomllib.loads(new)  # never write a file Noctalia cannot read
    tmp = path + ".andalus-new"
    with open(tmp, "w") as f:
        f.write(new)
    os.chmod(tmp, os.stat(path).st_mode & 0o777)
    os.replace(tmp, path)
print(" ".join(todo))
PY
}
# the interface font chosen in Look stays when the file is replaced
font_line() { [ ! -f "$1" ] || sed -n '/^\[shell\]/,/^\[/{/^font_family *= *"[^"\\]*" *$/p}' "$1" | head -n1; }
keep_font() {
  FONT_LINE="$2" awk '/^\[/{s=($0=="[shell]")} s&&/^font_family *=/{print ENVIRON["FONT_LINE"];next} {print}' "$1" > "$1.andalus-new" \
    && chmod --reference="$1" "$1.andalus-new" && mv -f "$1.andalus-new" "$1"
}
if ! conf_matches; then
  if [ "$CHECK" = 1 ]; then differ "~/.config/noctalia/config.toml (Andalus settings)"
  else
    if [ $NEW = 1 ] && [ "$DRY" = 0 ]; then
      # the same as `andalus-desktop bar tune visibility=always`, which Studio keeps from here on
      backup "$conf"
      mkdir -p "$(dirname "$conf")" "$(dirname "$studio_set")"
      render "$conf_src" | sed '/^\[bar\.main\]/,/^\[/{s/^auto_hide = true/auto_hide = false/;s/^smart_auto_hide = true/smart_auto_hide = false/;s/^reserve_space = false/reserve_space = true/}' > "$conf.andalus-new"
      printf '{\n  "taskbar": {\n    "visibility": "always"\n  }\n}\n' > "$studio_set"
      mv -f "$conf.andalus-new" "$conf"; CHANGED=1
      echo "  ${conf/#$HOME/\~} (the taskbar is always there)"
    else
      font="$(font_line "$conf")"
      sync_file "$conf_src" "$conf" 644 render
      [ "$DRY" = 1 ] || [ -z "$font" ] || keep_font "$conf" "$font"
    fi
  fi
elif added="$(add_in_place 1)" && [ -n "$added" ]; then
  if [ "$CHECK" = 1 ]; then differ "~/.config/noctalia/config.toml: add $added"
  elif [ "$DRY" = 1 ]; then echo "  would add to ~/.config/noctalia/config.toml: $added"
  else
    backup "$conf"
    added="$(add_in_place 0)" && echo "  ~/.config/noctalia/config.toml: added $added (Noctalia reloads it by itself)"
  fi
fi

# 2. hidden launchers for the shortcuts
for l in "$S"/.local/share/applications/noctalia-*.desktop; do
  sync_file "$l" "$APPS/$(basename "$l")" 644 render
done

# 3. no first-run wizard: Noctalia 5.8 shows "Welcome to Noctalia" (wallpaper, scheme, anonymous ping)
# until its state dir has .setup-complete (what the wizard writes when it is done). The Andalus config
# already chose those (and keeps the ping off), so mark it done for a new account. Never touched again
# once it exists; nothing else in the state dir is written.
if [ ! -e "$nst/.setup-complete" ]; then
  if [ "$CHECK" = 1 ]; then differ "Noctalia first-run wizard: mark it done (${nst/#$HOME/\~}/.setup-complete)"
  else
    mkdir -p "$nst" && chmod 700 "$nst" && : > "$nst/.setup-complete"
    echo "  ${nst/#$HOME/\~}/.setup-complete (no first-run wizard)"
    CHANGED=1
  fi
fi

# 4. user unit, enabled for the Plasma Wayland session; no old autostart in parallel
restart=$CHANGED   # the config, launchers or wizard changed: restart as before
sync_file "$S/.config/systemd/user/noctalia.service" "$unit"
if [ "$CHECK" = 1 ]; then
  [ ! -f "$unit" ] || unit_enabled "$unit" || differ "enable noctalia.service (user)"
  [ ! -e "$CFG/autostart/noctalia.desktop" ] || differ "remove the old ~/.config/autostart/noctalia.desktop"
else
  if [ -e "$CFG/autostart/noctalia.desktop" ]; then backup "$CFG/autostart/noctalia.desktop"; rm -f "$CFG/autostart/noctalia.desktop"; fi
  unit_enabled "$unit" && [ "$CHANGED" = 0 ] || enable_unit "$unit"
  refresh_menus
  backup_note
  # Only the unit changed (0.7.9: Slice=session.slice): enable_unit reloaded systemd and the shell
  # moves at the next login. Restarting now would stop every app still running inside the old
  # noctalia.service, the Andalus Center doing this apply among them.
  if [ "$restart" = 1 ] && user_bus && have noctalia; then
    systemctl --user restart noctalia.service 2>/dev/null || true
  elif [ "$CHANGED" = 1 ] && [ -n "$(sed -n 's/^Slice=//p' "$unit")" ] && user_bus && have noctalia; then
    echo "  noctalia.service moves to $(sed -n 's/^Slice=//p' "$unit") at the next login"
  fi
fi
finish
