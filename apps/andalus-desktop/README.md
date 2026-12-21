# Andalus Studio

<img src="data/andalus-desktop.svg" width="96" alt="Andalus Studio icon">

Slanted-card wallpaper carousel with animated transitions, desktop-layout switcher and taskbar
styles, for **KDE Plasma (Wayland) + Noctalia**. Installed by the andalus-studio package; part of the Andalus desktop that Andalus Center sets up (internal id
and binary: andalus-desktop).
Rust, GTK 4, `gtk4-layer-shell`. Full documentation: [`docs/09-andalus-desktop.md`](../../docs/09-andalus-desktop.md).

![Layouts](../../docs/images/layouts/overview.jpg)

## Share it

Andalus Studio is self-contained: give a friend this repository (or just `apps/andalus-desktop`,
`scripts/install-andalus-desktop.sh` and `dotfiles/`).

- **Works on:** Wayland compositors with layer-shell: KDE Plasma 6, Hyprland, Sway, niri…
  (not GNOME).
- **Setting the wallpaper:** through Noctalia if it runs, otherwise KDE Plasma
  (`plasma-apply-wallpaperimage`) or `swww`.
- **Desktop layouts** (the Layouts tab, the clocks, the Music visual) need the
  [Noctalia](https://github.com/noctalia-dev/noctalia-shell) shell. Without it the tab is hidden
  and the app is a wallpaper picker with animated transitions.
- **Wallpapers:** `~/Pictures/Wallpapers` by default (subfolders become categories), or any folder
  set in the settings (**S** → Wallpaper folder).
- **Install on its own:** the `andalus-studio` package (`packaging/arch/PKGBUILD`; Andalus Center is
  not needed). It brings the launchers with default shortcuts (Win+Alt+W / L / B), the resident
  user unit (the app enables it once, at its first start), and the layouts, their preview layers
  and the Smooch font in `/usr/share/andalus-studio` and `/usr/share/fonts`. The app reads those
  unless you have own copies (`~/.config/desktop-layouts/layouts.toml`,
  `~/.local/share/andalus-desktop/{overlays,bar-overlays}/`); copy the layouts file there to edit it.
  On KDE, Win+Alt+L is taken by "Switch to Last-Used Keyboard Layout" until you clear it
  (`scripts/apply-shortcuts.py` does).
- **Install from the repository:** `bash scripts/install-andalus-desktop.sh` (needs `rust gtk4
  gtk4-layer-shell pipewire-audio`; puts everything in your home folder). Add
  `ANDALUS_LOCKSCREEN=0` to skip the restyled KDE lock screen.
- **Taskbars** (Win+Alt+B) restyle Noctalia's bar; they need Noctalia too.
- Then bind keys to `andalus-desktop wallpapers`, `layouts` and `bars` (on KDE:
  `python3 scripts/apply-shortcuts.py`).

Icon: `data/andalus-desktop.svg`: the equatorium, a brass pendant with an eccentric orbit, an epicycle, a
brass planet and the thread (Andalus Center's pendant carries al-Zarqālī's universal plate), with hand-drawn
16/24/32 px versions and a symbolic one in `data/hicolor/` (see `docs/brand/README.md`).

## Build

```bash
sudo pacman -S --needed rust gtk4 gtk4-layer-shell ttf-fira-sans python-numpy python-pillow
cargo build --release --locked -p andalus-desktop      # from the repo root (Cargo workspace)
install -Dm755 target/release/andalus-desktop ~/.local/bin/andalus-desktop
```

Or run `scripts/install-andalus-desktop.sh` from the repo root: it builds, installs launchers,
systemd user unit, layouts and their overlays, fits the layouts to your monitor and indexes the wallpapers.

## Source

| File | What |
|---|---|
| `src/main.rs` | CLI (`layout …`, `wall …`, `index`, overlay) |
| `src/app.rs` | layer-shell overlay window, toolbar, keys, single instance |
| `src/bars.rs` | taskbar presets: rewrite the bar part of Noctalia's config, validate, reload; `bar …` CLI |
| `src/carousel.rs` | custom widget: slanted cards (strip + grid), animation, texture cache |
| `src/library.rs` | wallpaper scan, parallel thumbnails, colour tags (OKLCh hue votes weighted by chroma; grey/dark/light pixels ignored), favourites |
| `src/layouts.rs` | `layouts.toml` → Noctalia `[desktop_widgets]`, on-demand plugins |
| `src/noctalia.rs` | `noctalia msg` / `config validate` wrappers |
| `src/transition.rs` | animated wallpaper transitions (bottom-layer surface, GPU masks) |
| `src/glassclock.rs` | the Music layout's liquid-glass clock (glyph-masked glass, extrusion, bevel, minute animation) |
| `src/visual.rs` | the Music layout's "Aura + Silk" visual (album-art glow, silk ridgeline, title) |
| `src/audio.rs` | system-audio spectrum: `pw-record` of the output monitor + FFT (in memory only) |
| `src/mpris.rs` | what is playing (title, artist, local album art) from any MPRIS player |
| `src/auto.rs` | automatic changes: timer, login, after sleep, on lock |
| `src/settings.rs` | settings.json, last-change times, 0.1 slideshow migration |
| `src/preview.rs` | layout and taskbar cards: overlay composited over the current wallpaper |
| `src/stage.rs` | picker backdrop (the desktop's wallpaper, or the focused layout card, softly blurred and dimmed; `andalus-desktop render-backdrop <img> <out.png>` renders it offscreen), card-grow on Enter, peek (hold P) |
| `src/paths.rs` | XDG paths; the package's defaults in /usr/share/andalus-studio |

Design ideas (slanted cards, colour filter bar) come from community wallpaper pickers; no code was
copied. License: MIT.
