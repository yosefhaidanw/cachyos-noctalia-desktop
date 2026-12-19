#!/usr/bin/env bash
# Brave: debloat + hardened defaults + extensions. Run as the desktop user with Brave CLOSED.
#  1. /etc/brave/policies/managed/andalus-brave.json (needs sudo): removes Rewards/ads, Wallet, VPN,
#     Leo/AI, News, Talk, Playlist, Wayback, Email Aliases, IPFS, Web Discovery, P3A, usage ping,
#     crash reports; forces GPC, De-AMP, debouncing, language-fingerprint protection, query-param
#     stripping, fingerprinting protection, HTTPS strict, strict referrers, 3rd-party cookie block,
#     WebRTC public-interface-only, no background mode.
#  2. Shields "Trackers & ads blocking" = Aggressive (no policy exists; profile content setting).
#  3. Extensions via "External Extensions" (Chrome Web Store, auto-update, user can remove):
#     Privacy Badger, Consent-O-Matic. uBlock Origin is MV2 and is NOT on the Web Store anymore:
#     enable it by hand at brave://settings/extensions/v2 (Brave hosts it).
#  4. Brave = default browser.
#  5. WhatsApp as a Brave app (PWA, policy WebAppInstallForceList; app-id is derived from the URL so it
#     is the same on every machine): renamed "WhatsApp", menu metadata, autostart at login.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
prof="$HOME/.config/BraveSoftware/Brave-Browser"
if pgrep -x brave >/dev/null; then echo "Close Brave first."; exit 1; fi
sudo install -Dm644 "$here/brave/policies/andalus-brave.json" /etc/brave/policies/managed/andalus-brave.json
mkdir -p "$prof/External Extensions"
for id in pkehgijcmpdhfbdbbnkijodmdjhbjlgp mdjildafknihdffpkfmmpnpoiajfjnjd; do
  printf '{\n  "external_update_url": "https://clients2.google.com/service/update2/crx"\n}\n' > "$prof/External Extensions/$id.json"
done
if [ -f "$prof/Default/Preferences" ]; then
  cp -a "$prof/Default/Preferences" "$prof/Default/Preferences.bak-$(date +%s)"
  python3 -I - "$prof/Default/Preferences" <<'PY'
import json,sys,time
p=sys.argv[1]; d=json.load(open(p))
now=str(int((time.time()+11644473600)*1_000_000))
ex=d.setdefault("profile",{}).setdefault("content_settings",{}).setdefault("exceptions",{})
# ControlType BLOCK(1) for all hosts = "Aggressive" (BLOCK_THIRD_PARTY(2) = Standard)
ex.setdefault("cosmeticFilteringV2",{})["*,*"]={"last_modified":now,"setting":{"cosmeticFilteringV2":1}}
b=d.setdefault("brave",{}); b.setdefault("gcm",{})["channel_status"]=False; b["webtorrent_enabled"]=False
ntp=b.setdefault("new_tab_page",{})
for k in ["show_rewards","show_brave_talk","show_brave_vpn","show_brave_news","show_together"]: ntp[k]=False
json.dump(d,open(p,"w"),separators=(",",":"))
PY
else
  echo "No Brave profile yet: start Brave once, close it, and re-run for the Aggressive setting."
fi
for m in x-scheme-handler/http x-scheme-handler/https text/html application/xhtml+xml; do xdg-mime default brave-browser.desktop "$m"; done
wa="brave-hnpfjngllnobngcgfapefoaidbinmjnm-Default"; waf="$HOME/.local/share/applications/$wa.desktop"
if [ -f "$waf" ]; then
  sed -i -e 's/^Name=WhatsApp Web$/Name=WhatsApp/' -e 's/^Icon=.*/Icon=whatsapp/' "$waf"
  grep -q '^GenericName=' "$waf" || printf 'GenericName=Messenger\nComment=WhatsApp (Brave app window)\nCategories=Network;InstantMessaging;Chat;\nKeywords=chat;messages;whatsapp web;\nStartupNotify=true\n' >> "$waf"
  mkdir -p "$HOME/.config/autostart"; cp "$waf" "$HOME/.config/autostart/whatsapp.desktop"
  echo 'X-KDE-autostart-after=panel' >> "$HOME/.config/autostart/whatsapp.desktop"
  kbuildsycoca6 >/dev/null 2>&1 || true
else
  echo "WhatsApp app not installed yet: start Brave, wait ~1 min, close it, re-run this script."
fi
echo "Done. Start Brave, then: brave://settings/extensions/v2 -> enable uBlock Origin; check brave://policy."
