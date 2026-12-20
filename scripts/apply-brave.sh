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
# The profile part (2-5) is data/tasks/brave-user.sh, which Andalus Studio also runs (its root tweak
# brave-debloat installs the policy file).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
if pgrep -x brave >/dev/null; then echo "Close Brave first."; exit 1; fi
sudo install -Dm644 "$here/brave/policies/andalus-brave.json" /etc/brave/policies/managed/andalus-brave.json
ANDALUS_FILES="$here" ANDALUS_DATA="$here/data" exec bash "$here/data/tasks/brave-user.sh"
