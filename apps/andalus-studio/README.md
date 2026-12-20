# Andalus Studio

Slanted-card wallpaper carousel with animated transitions, and desktop-layout switcher, for
**KDE Plasma (Wayland) + Noctalia**.
Rust, GTK 4, `gtk4-layer-shell`. Full documentation: [`docs/09-andalus-studio.md`](../../docs/09-andalus-studio.md).

![Layouts](../../docs/images/layouts/overview.jpg)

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
| `src/visual.rs` | the Music layout's "Aura + Silk" visual (album-art glow, silk ridgeline, title) |
| `src/audio.rs` | system-audio spectrum: `pw-record` of the output monitor + FFT (in memory only) |
| `src/mpris.rs` | what is playing (title, artist, local album art) from any MPRIS player |
| `src/auto.rs` | automatic changes: timer, login, after sleep, on lock |
| `src/settings.rs` | settings.json, last-change times, 0.1 slideshow migration |
| `src/preview.rs` | layout cards: overlay composited over the current wallpaper |
| `src/stage.rs` | picker backdrop (blurred focused wallpaper), card-grow on Enter, peek (hold P) |
| `src/paths.rs` | XDG paths |

Design ideas (slanted cards, colour filter bar) come from community wallpaper pickers; no code was
copied. License: MIT.
