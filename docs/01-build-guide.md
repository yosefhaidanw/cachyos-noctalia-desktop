# 01 — Build guide (ordered, reproducible)

Goal: from a working CachyOS + KDE Plasma 6 (Wayland) install, reach exactly the reference desktop.
Every step is idempotent. Do them **in order**. Take a snapper snapshot before each phase that
touches packages or `/etc`.

Conventions
- `$REPO` = path of this repository on the target machine.
- Commands are bash. The user's interactive shell is fish: when giving the *user* a command to paste,
  use fish syntax (`; and`, no heredocs, no `$(...)` inside quotes issues).
- Run desktop commands as the normal user **inside the Plasma session** (D-Bus needed). Use `sudo`
  only where shown.
- AUR: never use `--skipreview`. Download with `paru -G <pkg>`, read the PKGBUILD, then `makepkg -si`.

---

## Phase A — Safety first
```bash
sudo snapper -c root create -d "before desktop rebuild" --print-number
mkdir -p ~/Backups/before-rebuild && cp -a ~/.config ~/Backups/before-rebuild/config
```
Never write to the Windows ESP or NTFS system partition. Snapshots are not backups.

## Phase B — Packages

### B1. Install (official repos: CachyOS + Arch)
```bash
sudo pacman -S --needed \
  noctalia ghostty starship keyd \
  thunar thunar-archive-plugin thunar-volman tumbler gvfs ffmpegthumbnailer \
  loupe papers showtime mission-center shelly audacious kate brave-bin spectacle ark filelight \
  onlyoffice-bin \
  adw-gtk-theme bibata-cursor-theme inter-font ttf-jetbrains-mono-nerd noto-fonts noto-fonts-emoji \
  python-dbus python-pillow git \
  snapper snap-pac grub-btrfs btrfs-assistant
```
(`onlyoffice-bin` is the only office suite. Do not install any other office suite.)

### B2. AUR (review every PKGBUILD)
```bash
for p in darkly-bin klassy kde-material-you-colors; do
  cd /tmp && rm -rf "$p" && paru -G "$p" && cd "$p" && less PKGBUILD && makepkg -si
done
```
- `darkly-bin` → Qt widget style **and** Plasma style "darkly" (tray icons render correctly).
- `klassy` → window decoration + icon generator (`klassy-settings -g`).
- `kde-material-you-colors` → KDE color scheme from the wallpaper.

### B3. Remove duplicates (one app per role) — only those present
```bash
for p in dolphin baloo-widgets gwenview kimageannotator kcolorpicker haruna mpvqt konsole \
         alacritty cosmic-files cosmic-icon-theme pop-icon-theme plasma-systemmonitor \
         cachyos-packageinstaller firefox; do
  pacman -Q "$p" >/dev/null 2>&1 && sudo pacman -Rns --noconfirm "$p"
done
```
Remove them one by one if pacman refuses because of a dependency; **never** force (`-dd`).
Keep: System Settings (`systemsettings`, required by plasma-desktop), Kate, Ark, Spectacle, KRunner.
Keep `mpv` only if another installed package depends on it.
Firefox is removed on purpose: Brave is the only browser (Phase E, `apply-brave.sh`).

### B4. WhatsApp
No package: `apply-brave.sh` (Phase E) installs WhatsApp Web as a Brave app (PWA) through policy.

## Phase C — Icons and wallpapers

### C1. Win11 icon theme (yeyushengfan258/Win11-icon-theme, GPL-3.0)
```bash
cd /tmp && rm -rf Win11-icon-theme && git clone --depth 1 https://github.com/yeyushengfan258/Win11-icon-theme
cd Win11-icon-theme && ./install.sh -t default -d ~/.local/share/icons   # installs Win11, Win11-light, Win11-dark
```
Klassy then generates `klassy` / `klassy-dark` that inherit Win11 (done in Phase E).

### C2. Wallpaper library (~1.2 GB)
```bash
bash "$REPO/scripts/download-wallpapers.sh"
```
Result: `~/Pictures/Wallpapers/{Abstract,Aerial,Aesthetic,Calm,Cold,Digital,Fog,Mountains,Nature,Outrun,Paintings,Poly,Stalenhag}` (≈620 images, landscape, ≥1920 px, deduplicated).
Do **not** copy distro default wallpapers into this folder.

## Phase D — keyd (Win tap → search)
Why: on this keyboard (and often others) a bare Win tap never reaches KDE's modifier-only shortcut
logic, while Win+key combos do. keyd turns a *tap* into Win+S at the evdev level; holding Win
still works as Meta for every other shortcut.
```bash
sudo install -Dm644 "$REPO/system/etc/keyd/default.conf" /etc/keyd/default.conf
sudo keyd check /etc/keyd/default.conf
sudo systemctl enable --now keyd
```
Rule: `leftmeta = overload(meta, macro(leftmeta+s))`.
**Do not** use `overload(meta, M-s)` — it emits a bare "s" (types the letter s).
Verify: `sudo timeout 20 keyd monitor > /tmp/k.log; grep -E "leftmeta|	s " /tmp/k.log` while tapping Win
→ `leftmeta down, s down, leftmeta up, s up` and `journalctl --user -f` shows "Started Noctalia Search".

## Phase E — Dotfiles and KDE settings
```bash
bash   "$REPO/scripts/restore-dotfiles.sh"     # gtk, ghostty, starship, fish, Thunar, noctalia config, launchers, Scripts, noctalia.service
bash   "$REPO/scripts/apply-kde-settings.sh"   # kdeglobals, plasmarc, darklyrc, kwinrc, klassyrc, input (+ klassy-settings -g)
bash   "$REPO/scripts/apply-icon-overrides.sh" # Explorer/Discord/btop icons on top of klassy-dark (icons/overrides)
bash   "$REPO/scripts/hide-launcher-entries.sh"
bash   "$REPO/scripts/set-default-apps.sh"
bash   "$REPO/scripts/apply-brave.sh"          # Brave CLOSED; policies (sudo), Aggressive, extensions, default browser
bash   "$REPO/scripts/install-andalus-desktop.sh" # Noctalia running, needs rust gtk4-layer-shell: Andalus Desktop app, 8 layouts, reviewed plugins (docs/09)
python3 "$REPO/scripts/apply-shortcuts.py"       # includes Win+Alt+W wallpapers / Win+Alt+L layouts (Andalus Desktop)
bash   "$REPO/scripts/apply-desktop-menu.sh"   # restarts plasmashell
gsettings set org.gnome.desktop.interface gtk-theme adw-gtk3-dark
gsettings set org.gnome.desktop.interface icon-theme klassy-dark
gsettings set org.gnome.desktop.interface font-name 'Inter 10'
gsettings set org.gnome.desktop.interface monospace-font-name 'JetBrainsMono Nerd Font 10'
gsettings set org.gnome.desktop.wm.preferences button-layout 'icon:minimize,maximize,close'
```

### E1. Remove the Plasma panel (Noctalia replaces it)
Back up first, then remove every Plasma **panel** containment (not the desktop/folder containment):
```bash
cp ~/.config/plasma-org.kde.plasma.desktop-appletsrc ~/Backups/before-rebuild/
qdbus6 org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript \
  'panels().forEach(function(p){ p.remove(); })'
```

### E2. Start Noctalia
```bash
systemctl --user daemon-reload
systemctl --user enable --now noctalia.service
noctalia msg config-reload
journalctl --user -b | grep noctalia | grep -E "WRN|ERR"     # must not show "unknown setting/section"
```
Then set the wallpaper **through Noctalia** (Win+Alt+W = Andalus Desktop, or `noctalia msg wallpaper-set <file>`):
Noctalia → Plasma wallpaper → kde-material-you-colors → KDE colors; Noctalia templates → GTK, Ghostty, Starship.

### E3. Monitor (hardware-specific — do it in System Settings → Display, not by copying files)
Reference: native resolution, **highest refresh rate**, scale 100 %, HDR on if the monitor supports
it (SDR brightness ≈ 1200 nits-equivalent on the reference), VRR "Automatic".
`dotfiles/.config/kwinoutputconfig.json` is reference only — never copy it to another machine.

## Phase F — Verify and seal
```bash
bash "$REPO/scripts/verify.sh"            # every line must be OK
```
Then log out/in once, re-run `verify.sh`, reboot, re-run, and only then create the golden seed
(see `05-golden-seed.md`).
