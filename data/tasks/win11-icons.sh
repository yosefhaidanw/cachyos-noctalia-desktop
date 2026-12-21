#!/usr/bin/env bash
# Win11 icon theme (Win11, Win11-dark). Klassy's generated klassy / klassy-dark themes inherit it.
# Nothing is downloaded or run here: the theme comes from the catalog app "Win11 Icon Theme"
# (AUR win11-icon-theme-git, installed by paru with its PKGBUILD shown first). This task only
# checks that it is there (system-wide or in ~/.local/share/icons) and refreshes the icon cache.
source "$(dirname "$0")/lib/common.sh"
present() { local t; for t in Win11 Win11-dark; do [ -f "$DATA_HOME/icons/$t/index.theme" ] || [ -f "/usr/share/icons/$t/index.theme" ] || return 1; done; }
if present; then
  [ "$CHECK" = 1 ] || echo "Win11 icons: installed"
  finish
fi
if [ "$CHECK" = 1 ]; then differ "the Win11 icon theme is missing (catalog app: Win11 Icon Theme)"; finish; fi
if [ "$DRY" = 1 ]; then echo "would ask for the catalog app Win11 Icon Theme (AUR win11-icon-theme-git)"; exit 0; fi
echo "Win11 icons: not installed. Add the app \"Win11 Icon Theme\" (AUR) in Andalus Center, then run this again." >&2
exit 1
