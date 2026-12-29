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
# WhatsApp is not installed here: it is an app of its own in Andalus Center (Get apps).
# The profile part (2-3) is data/tasks/brave-user.sh, which Andalus Center also runs (its root tweak
# brave-debloat installs the policy file).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
if pgrep -x brave >/dev/null; then echo "Close Brave first."; exit 1; fi
policy=/etc/brave/policies/managed/andalus-brave.json
# (one from before made Brave install WhatsApp; replacing it would take WhatsApp away again)
if grep -qs WebAppInstallForceList "$policy"; then echo "The policy file is there already: left as it is."
else sudo install -Dm644 "$here/brave/policies/andalus-brave.json" "$policy"; fi
ANDALUS_FILES="$here" ANDALUS_DATA="$here/data" exec bash "$here/data/tasks/brave-user.sh"
