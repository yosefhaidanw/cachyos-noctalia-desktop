#!/bin/bash
# Flatpak apps that do not start or update: Flathub, the installed apps, and Flatpak's own repair;
# remove runtimes no app uses.
. "$(dirname "$0")/lib.sh"

case "${1:-check}" in
    detect)
        have flatpak || exit 3
        ;;
    check)
        sa=$(flatpak list --system --app --columns=application 2>/dev/null | grep -c .)
        ua=$(flatpak list --user --app --columns=application 2>/dev/null | grep -c .)
        fact ts_flatpak_apps "$((sa + ua))"
        if flatpak remotes --columns=name 2>/dev/null | grep -qx flathub; then say ok flatpak_flathub; else say warn flatpak_no_flathub; fi
        echo "\$ flatpak remotes"; flatpak remotes 2>&1
        echo "\$ flatpak list"; flatpak list --columns=application,version,installation 2>&1 | head -40
        [ "$sa" -gt 0 ] && offer repair
        [ "$ua" -gt 0 ] && offer repair-user
        offer remove-unused
        ;;
    repair)
        need_root
        run flatpak repair --system || { say fail flatpak_failed; exit 1; }
        say done flatpak_repaired
        ;;
    repair-user)
        run flatpak repair --user || { say fail flatpak_failed; exit 1; }
        say done flatpak_repaired
        ;;
    remove-unused)
        need_root
        run flatpak uninstall --system --unused -y --noninteractive || { say fail flatpak_failed; exit 1; }
        say done flatpak_unused_removed
        ;;
    *) exit 2 ;;
esac
