#!/usr/bin/env bash
# Brave, the profile part (the managed policy in /etc/brave is the root tweak brave-debloat):
#  - Shields "Trackers & ads blocking" = Aggressive; no Rewards/Talk/VPN/News/Together on the new tab
#    page; no push-messaging channel, no WebTorrent (profile settings: no policy exists for them)
#  - Privacy Badger and Consent-O-Matic from the Chrome Web Store (auto-update; removable).
#    uBlock Origin (MV2) is not on the Web Store: enable it by hand at brave://settings/extensions/v2
#  - Brave = default browser
#  - the WhatsApp Brave app (installed by the policy) renamed "WhatsApp", in the menu, started at login
# Brave must be closed. Without a profile yet (Brave never started) only the extensions and the
# default browser are set: start Brave once, close it, and apply again for the rest.
source "$(dirname "$0")/lib/common.sh"
prof="$CFG/BraveSoftware/Brave-Browser"
pref="$prof/Default/Preferences"
EXT=(pkehgijcmpdhfbdbbnkijodmdjhbjlgp mdjildafknihdffpkfmmpnpoiajfjnjd)   # Privacy Badger, Consent-O-Matic
EXT_JSON='{
  "external_update_url": "https://clients2.google.com/service/update2/crx"
}'
MIMES=(x-scheme-handler/http x-scheme-handler/https text/html application/xhtml+xml)
wa="brave-hnpfjngllnobngcgfapefoaidbinmjnm-Default"; waf="$APPS/$wa.desktop"; wa_auto="$CFG/autostart/whatsapp.desktop"

prefs_py() {  # prefs_py check|apply <Preferences>
  python3 -I - "$1" "$2" <<'PY'
import json, sys, time
mode, p = sys.argv[1], sys.argv[2]
d = json.load(open(p))
need = []
ex = d.get("profile", {}).get("content_settings", {}).get("exceptions", {}).get("cosmeticFilteringV2", {})
# ControlType BLOCK(1) for all hosts = "Aggressive" (BLOCK_THIRD_PARTY(2) = Standard)
if ex.get("*,*", {}).get("setting", {}).get("cosmeticFilteringV2") != 1: need.append("Shields Aggressive")
b = d.get("brave", {})
if b.get("gcm", {}).get("channel_status") is not False: need.append("gcm channel off")
# (recent Brave has no WebTorrent and drops the key: only an explicit "on" counts)
if b.get("webtorrent_enabled") is True: need.append("WebTorrent off")
ntp_keys = ["show_rewards", "show_brave_talk", "show_brave_vpn", "show_brave_news", "show_together"]
if any(b.get("new_tab_page", {}).get(k) is not False for k in ntp_keys): need.append("new tab page widgets off")
if mode == "check":
    for n in need: print("  would change: Brave profile:", n, file=sys.stderr)
    sys.exit(1 if need else 0)
if not need:
    sys.exit(0)
now = str(int((time.time() + 11644473600) * 1_000_000))
ex = d.setdefault("profile", {}).setdefault("content_settings", {}).setdefault("exceptions", {})
ex.setdefault("cosmeticFilteringV2", {})["*,*"] = {"last_modified": now, "setting": {"cosmeticFilteringV2": 1}}
b = d.setdefault("brave", {}); b.setdefault("gcm", {})["channel_status"] = False; b["webtorrent_enabled"] = False
ntp = b.setdefault("new_tab_page", {})
for k in ntp_keys: ntp[k] = False
json.dump(d, open(p, "w"), separators=(",", ":"))
print("  Brave profile: " + ", ".join(need))
PY
}

# WhatsApp launcher as it should be (from the one Brave wrote)
wa_fixed() {
  sed -e 's/^Name=WhatsApp Web$/Name=WhatsApp/' -e 's/^Icon=.*/Icon=whatsapp/' "$waf"
  grep -q '^GenericName=' "$waf" || printf 'GenericName=Messenger\nComment=WhatsApp (Brave app window)\nCategories=Network;InstantMessaging;Chat;\nKeywords=chat;messages;whatsapp web;\nStartupNotify=true\n'
}

if [ "$CHECK" = 1 ]; then
  for id in "${EXT[@]}"; do [ "$(cat "$prof/External Extensions/$id.json" 2>/dev/null)" = "$EXT_JSON" ] || differ "Brave extension $id"; done
  if [ -f "$pref" ]; then
    have python3 || cannot "python3 is missing"
    prefs_py check "$pref" || DIFFS=$((DIFFS + 1))
  fi
  for m in "${MIMES[@]}"; do [ "$(mime_query "$m")" = brave-browser.desktop ] || differ "default browser for $m"; done
  if [ -f "$waf" ]; then
    cmp -s <(wa_fixed) "$waf" || differ "WhatsApp launcher name/icon"
    # (the person switched its start off: that stays)
    autostart_off "$wa_auto" || cmp -s <(wa_fixed; echo 'X-KDE-autostart-after=panel') "$wa_auto" || differ "WhatsApp autostart"
  fi
  finish
fi

# 75 (EX_TEMPFAIL): Andalus Center asks the person to close Brave and runs this again
if pgrep -x brave >/dev/null; then echo "Close Brave first." >&2; exit 75; fi
mkdir -p "$prof/External Extensions"
for id in "${EXT[@]}"; do printf '%s\n' "$EXT_JSON" > "$prof/External Extensions/$id.json"; done
if [ -f "$pref" ]; then
  if ! prefs_py check "$pref" 2>/dev/null; then
    backup "$pref"
    prefs_py apply "$pref"
  fi
else
  echo "No Brave profile yet: start Brave once, close it, and apply again for the Aggressive setting."
fi
mime_default brave-browser.desktop "${MIMES[@]}"
if [ -f "$waf" ]; then
  if ! cmp -s <(wa_fixed) "$waf"; then wa_fixed > "$waf.andalus-new" && mv -f "$waf.andalus-new" "$waf"; fi
  if ! autostart_off "$wa_auto"; then
    mkdir -p "$CFG/autostart"
    { cat "$waf"; echo 'X-KDE-autostart-after=panel'; } > "$wa_auto"
  fi
  kbuildsycoca6 >/dev/null 2>&1 || true
else
  echo "WhatsApp app not installed yet: start Brave, wait ~1 min, close it, and apply again."
fi
backup_note
echo "Brave: start it, then brave://settings/extensions/v2 -> enable uBlock Origin; check brave://policy."
