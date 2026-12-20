# Andalus Studio

<img src="data/andalus-studio.svg" width="96" alt="Andalus Studio icon">

Slanted-card wallpaper carousel with animated transitions, and desktop-layout switcher, for
**KDE Plasma (Wayland) + Noctalia**.
Rust, GTK 4, `gtk4-layer-shell`. Full documentation: [`docs/09-andalus-studio.md`](../../docs/09-andalus-studio.md).

![Layouts](../../docs/images/layouts/overview.jpg)

## Share it

Andalus Studio is self-contained: give a friend this repository (or just `apps/andalus-studio`,
`scripts/install-andalus-studio.sh` and `dotfiles/`).

- **Works on:** Wayland compositors with layer-shell: KDE Plasma 6, Hyprland, Sway, niri…
  (not GNOME).
- **Setting the wallpaper:** through Noctalia if it runs, otherwise KDE Plasma
  (`plasma-apply-wallpaperimage`) or `swww`.
- **Desktop layouts** (the Layouts tab, the clocks, the Music visual) need the
  [Noctalia](https://github.com/noctalia-dev/noctalia-shell) shell. Without it the tab is hidden
  and the app is a wallpaper picker with animated transitions.
- **Wallpapers:** `~/Pictures/Wallpapers` by default (subfolders become categories), or any folder
  set in the settings (**S** → Wallpaper folder).
- **Install:** `bash scripts/install-andalus-studio.sh` (needs `rust gtk4 gtk4-layer-shell
  pipewire-audio`). Add `ANDALUS_LOCKSCREEN=0` to skip the restyled KDE lock screen.
- Then bind keys to `andalus-studio wallpapers` and `andalus-studio layouts` (on KDE:
  `python3 scripts/apply-shortcuts.py`).

Icon: `data/andalus-studio.svg`, a horseshoe arch framing an evening wallpaper between two
slanted cards (CC0).

## Build

```bash
sudo pacman -S --needed rust gtk4 gtk4-layer-shell ttf-fira-sans python-numpy python-pillow
cargo build --release --locked
install -Dm755 target/release/andalus-studio ~/.local/bin/andalus-studio
```

Or run `scripts/install-andalus-studio.sh` from the repo root: it builds, installs launchers,
systemd user unit, layouts and their overlays, fits the layouts to your monitor and indexes the wallpapers.

## Source

| File | What |
|---|---|
| `src/main.rs` | CLI (`layout …`, `wall …`, `index`, overlay) |
| `src/app.rs` | layer-shell overlay window, toolbar, keys, single instance |
| `src/carousel.rs` | custom widget: slanted cards (strip + grid), animation, texture cache |
| `src/library.rs` | wallpaper scan, parallel thumbnails, colour tags, favourites |
| `src/layouts.rs` | `layouts.toml` → Noctalia `[desktop_widgets]`, on-demand plugins |
| `src/noctalia.rs` | `noctalia msg` / `config validate` wrappers |
| `src/transition.rs` | animated wallpaper transitions (bottom-layer surface, GPU masks) |
| `src/glassclock.rs` | the Music layout's liquid-glass clock (glyph-masked glass, extrusion, bevel, minute animation) |
| `src/visual.rs` | the Music layout's "Aura + Silk" visual (album-art glow, silk ridgeline, title) |
| `src/audio.rs` | system-audio spectrum: `pw-record` of the output monitor + FFT (in memory only) |
| `src/mpris.rs` | what is playing (title, artist, local album art) from any MPRIS player |
| `src/auto.rs` | automatic changes: timer, login, after sleep, on lock |
| `src/settings.rs` | settings.json, last-change times, 0.1 slideshow migration |
| `src/preview.rs` | layout cards: overlay composited over the current wallpaper |
| `src/stage.rs` | picker backdrop (black stage lit by the focused wallpaper, grain, vignette), card-grow on Enter, peek (hold P) |
| `src/paths.rs` | XDG paths |

Design ideas (slanted cards, colour filter bar) come from community wallpaper pickers; no code was
copied. License: MIT.
