# 09 — Andalus Studio: wallpapers + desktop layouts (Win+Alt+W / Win+Alt+L)

**Andalus Studio** is this repo's own app (Rust, GTK 4, `apps/andalus-studio/`). It is a
full-screen overlay with slanted image cards, in the style of the
"wallpaper carousel" pickers in other Wayland setups. It does two jobs:

- **Wallpapers.** You browse `~/Pictures/Wallpapers` as a carousel or a grid. Filters: colour,
  favourites, folder and search. Applying a wallpaper goes through Noctalia, so the whole colour
  theme follows it.
- **Desktop layouts.** You pick one of nine ready-made Noctalia desktop-widget layouts from its
  screenshot.

It replaces Noctalia's own wallpaper panel on Win+Alt+W. It also replaces the earlier Python
`desktop-layout` script, which cycled layouts blindly. The app runs resident in the background,
autostarted with `--daemon`, so it opens instantly. Pressing the same shortcut again closes it.

![All nine layouts](images/layouts/overview.jpg)

## Keys

| Key / entry | Action |
|---|---|
| **Win+Alt+W** | open on the wallpapers (again = close) |
| **Win+Alt+L** | open on the desktop layouts (again = close) |
| Launcher → **Andalus Studio** | same; right-click: Wallpapers / Desktop layouts / Random wallpaper |
| ← → (h l), wheel, hover | move between cards |
| ↑ ↓ (j k) | rows, in grid view |
| PgUp / PgDn, Home / End | jump 5 cards / first / last |
| **Enter** / click on the centred card | apply and close |
| **Space** | apply and stay open |
| Tab / Shift+Tab | next / previous filter (All → Favourites → 8 colours) |
| **g** | slanted strip ⇄ slanted grid |
| **f** / right-click | favourite on/off |
| **r** | jump to a random card |
| **/** | search (file name, folder) |
| 1 / 2 | Wallpapers / Layouts tab |
| Esc, q, click on the dark background | close |
| **Win+Alt+E** | fine-tune the current layout in Noctalia's own widget editor |

Toolbar, left to right:

- Wallpapers | Layouts tab.
- All.
- Favourites.
- 8 colour swatches: red, orange, yellow, green, blue, purple, pink, mono.
- Folder menu.
- Grid toggle.
- **Slideshow** toggle: a random wallpaper every 20 min, picked from the current filter.
- Search.
- Position counter.

The caption under the cards shows:

- the name;
- the folder, resolution and colour tags (wallpapers) or the description (layouts);
- the key hints.

Win+Alt+L used to be KDE's "Switch to Last-Used Keyboard Layout". With exactly two keyboard
layouts (us, ara) that is the same as **Win+Space**, so `apply-shortcuts.py` clears it.

## CLI

```text
andalus-studio [wallpapers|layouts]      open the overlay (same command again closes it)
andalus-studio layout next|prev|set <id>|list|current
andalus-studio wall set <path> | random [--slideshow] | current
andalus-studio index                     build thumbnails + colour index now
andalus-studio --daemon                  start resident without showing (autostart)
andalus-studio --quit                    stop the resident instance
```

## The layouts

All positions are for 2560x1440 and scaled to the real output.

| id | Name | Widgets |
|---|---|---|
| `lockscreen` | Lock Screen (default) | Date (accent) over a big Inter Display clock. Pill gauges: CPU %, CPU °C, GPU %, RAM %, plus a Mission Center button. Glass calendar bottom-right. Media player bottom-left, hidden when nothing plays. |
| `clearclock` | ClearClock | Plugin `nirusaki/clearclock`: a huge Outfit clock with a hand-written weekday (Smooch) across it in teal `#7FD0E0`, and a spaced date. Media player bottom-centre. |
| `mond` | Mond | Plugin `styrish/modernclock`: a wide Octahedron weekday, a spaced date and `- HH:MM -` (Poppins). Media player. |
| `stretched` | Stretched | A giant clock in **Fira Sans Compressed** filling the width (accent colour), and a compressed date under it. No plugins. |
| `nowplaying` | Now Playing | A vertical media card centred (album art, blurred art background), 3 plain synced lyric lines under it, a 96-band spectrum along the bottom edge, and a small clock top-left. |
| `music` | Music | A **large audio-reactive ring** in the middle of the screen (`fancy_audio_visualizer`, bars + rings, 1240 px box, inner diameter 0.9), with the clock and date inside it. Synced lyrics, media player. |
| `quran` | Quran | Small clock and date. Plugin `mezoahmedii/quranwidget`: a random ayah (Uthmani script) with At-Tafsir Al-Muyassar (`ar.muyassar`), refreshed every 30 min. |
| `dashboard` | Dashboard | Clock and full date. Glass calendar. 6 vertical gauges (CPU %, CPU °C, RAM %, GPU %, GPU °C, VRAM). CPU/GPU and network graphs. Plugin `yahya637/process-monitor` (top apps by CPU/RAM/GPU). Mission Center button. |
| `clean` | Clean | No widgets. |

Per-layout screenshots are in `docs/images/layouts/<id>.jpg`; media titles are blurred on purpose.
The same images are the cards in the Layouts tab: `~/.local/share/andalus-studio/previews/<id>.jpg`.

Removed after review, as weak designs: **Cookie** (`imkruma/cookie-clock`) and **Focus**
(`noctalia/timer`). Both plugins are disabled.

## Files

| Repo path | Installed to | What |
|---|---|---|
| `apps/andalus-studio/` | `~/.local/bin/andalus-studio` | the app: Rust source, `Cargo.toml`, `Cargo.lock` |
| `dotfiles/.config/desktop-layouts/layouts.toml` | `~/.config/desktop-layouts/layouts.toml` | every layout: widgets, boxes, settings, plugin settings |
| `dotfiles/.local/share/applications/andalus-studio.desktop` | `~/.local/share/applications/` | visible launcher entry |
| `dotfiles/.local/share/applications/andalus-studio-{wallpapers,layouts}.desktop` | same | hidden launchers that carry the global shortcuts |
| `dotfiles/.config/autostart/andalus-studio.desktop` | `~/.config/autostart/` | resident instance at login (`--daemon`, no window) |
| `docs/images/layouts/*.jpg` | `~/.local/share/andalus-studio/previews/` | layout cards |
| `scripts/install-andalus-studio.sh` | — | builds and installs everything above, fits the layouts to the primary output, enables every plugin once, indexes wallpapers, applies `lockscreen` |
| `scripts/apply-shortcuts.py` | — | binds Win+Alt+W / Win+Alt+L, unbinds Noctalia's wallpaper launcher, clears the conflicting KDE action |

The app's own data:

| Path | What |
|---|---|
| `~/.cache/andalus-studio/thumbs/*.jpg`, `index.json` | 960x540 thumbnails and colour tags (≈ 50 MB for 600 images; safe to delete, it is rebuilt) |
| `~/.local/state/andalus-studio/favorites.json` | favourites |
| `~/.local/state/andalus-studio/ui.json` | last view, filter, folder, wallpaper |
| `~/.local/state/desktop-layouts/current` | current layout id |
| `~/.config/systemd/user/andalus-slideshow.{service,timer}` | written when the slideshow toggle is turned on |

Environment overrides:

- `ANDALUS_WALLPAPERS` sets the library root. The default is `~/Pictures/Wallpapers`: files at
  the root plus one level of folders, and each folder becomes a filter.
- `DESKTOP_LAYOUTS` sets the layouts file.

## How it works

**Window.** A `gtk4-layer-shell` surface:

- on the overlay layer, anchored to all edges;
- exclusive keyboard focus;
- namespace `andalus-studio`.

KWin supports `zwlr_layer_shell_v1`. The cards are drawn by one custom widget (`carousel.rs`):

- Each card is a parallelogram path, filled with the texture scaled to cover.
- Card width eases toward the focused card: about 960 px for the focused card and 150 px for a
  strip, scaled to the screen height.
- A frame-clock animation uses exponential easing.
- Textures load on a background thread. Only about 64 are kept in memory.

**Library** (`library.rs`):

- Scans the library and decodes each new or changed image once, in parallel with rayon over all
  cores.
- Stores a thumbnail and colour tags, keyed by path and mtime. 621 images take about 15 s the
  first time; after that only new files are processed. New files show up while the window is
  open.
- **Colour tags:** the image is reduced to 64x36 and converted to HSV. Grey and dark pixels are
  skipped. Hue buckets are weighted by saturation² × √value. A wallpaper gets up to 3 colours,
  each at ≥ 30 % of the strongest. "Mono" is assigned when under 8 % of pixels are vivid, or added
  when under 20 % are.

**Applying a wallpaper.** The app runs `noctalia msg wallpaper-set <file>`. Noctalia (with
`[wallpaper] enabled = false`) has Plasma draw the image and regenerates the Material colour
theme. The `wallpaper_changed` hook fires as usual.

**Applying a layout** (`layouts.rs`):

- Noctalia keeps desktop widgets in the GUI state file `~/.local/state/noctalia/settings.toml`,
  table `[desktop_widgets]`, and reloads it live.
- Applying rewrites **only** `[desktop_widgets]` and the `[plugin_settings."<plugin>"]` tables
  the layout names. Mond keeps its look in plugin settings. Everything else (wallpaper, theme,
  pinned apps) is untouched.
- Each write is staged next to the file, checked with `noctalia config validate`, then renamed
  over it atomically. If validation fails, nothing changes.
- Coordinates in `layouts.toml` are centres (`cx`, `cy`) and boxes (`w`, `h`) on a 2560x1440
  canvas, scaled to `width`/`height` at the top of the file.
- Widget ids are reused across layouts (`time`, `date`, `media`), so Noctalia keeps widget
  instances where it can.

**Single instance.** GApplication `org.andalus.Studio` over D-Bus. A second invocation is
forwarded to the resident process and toggles it.

## Adding or changing a layout

1. Arrange widgets with **Win+Alt+E**, or copy a `[[layout]]` block in
   `~/.config/desktop-layouts/layouts.toml` and edit it. Give it a unique `id`.
2. To read exact positions made in the editor, run
   `awk '/^\[desktop_widgets/,0' ~/.local/state/noctalia/settings.toml`. The fields are `cx`, `cy`,
   `box_width`, `box_height`, `type` and `settings`.
3. Run `andalus-studio layout set <id>`. The new layout appears in the Layouts tab in file order.
4. Take a screenshot (no windows, 1600x900 JPEG). Save it as
   `~/.local/share/andalus-studio/previews/<id>.jpg` and `docs/images/layouts/<id>.jpg`.
   Without one, the card is blank.
5. Copy the layouts file back to `dotfiles/.config/desktop-layouts/layouts.toml` in this repo.

Widget-editor changes are **not** saved into `layouts.toml`: the next switch replaces them.

Widget types are Noctalia built-ins (`clock`, `calendar`, `sysmon`, `button`, `media_player`,
`audio_visualizer`, `fancy_audio_visualizer`, …) or plugin entries `"<author>/<plugin>:<entry>"`.

## Plugins (third-party code: reviewed, and running only when needed)

Noctalia plugins are Luau scripts running in isolated VMs. Through the plugin API they can still
run processes, read and write files, and make HTTP requests, so each one was read before enabling.
Revisions reviewed: community-plugins `2aa247e`, official-plugins `21e572e` (2026-12-20).

**On demand.** A layout's `plugins = [...]` are enabled only while that layout is shown, and
disabled when you switch away (≈ 1.5 s per switch). So on the default Lock Screen no third-party
plugin code runs at all.

| Plugin | Version | Layout | Uses | Review result |
|---|---|---|---|---|
| `nirusaki/clearclock` | 1.2.2 | ClearClock | runs its own `render.py` (Pillow) + `fc-match` | renders the clock image into its own cache; no network |
| `styrish/modernclock` | 1.0.2 | Mond | bundled fonts | pure UI |
| `mezoahmedii/quranwidget` | 1.0.1 | Quran | HTTP GET `api.alquran.cloud` (ayah + tafsir); `xdg-open quran.com` on click | nothing personal is sent |
| `yahya637/process-monitor` | 1.0.4 | Dashboard | runs its own `sampler.py` reading `/proc` and amdgpu sysfs | read-only sampling; kill/stop buttons need a second click |
| `noctalia/lyrics` | 1.3.0 (official) | Now Playing, Music | sends the **title/artist/album of what is playing** (any MPRIS player, including a YouTube tab in Brave) to lrclib.net, Deezer, MusicBrainz, lrcmux.dev, lyricsplus.binimum.org, Kugou and NetEase | works as described; privacy trade-off, hence on demand. Remove `plugins` and the `lyrics` widget from those layouts to never send anything |

`[plugins].auto_update = "official"` is set in `~/.config/noctalia/config.toml`:

- Official plugins update by themselves.
- Community plugins, which run Python helpers, do not. To update them after reading the new code,
  run `noctalia msg plugins update community`.

`noctalia config validate` warns `plugin_settings.<id>: no loaded plugin` for a layout that is not
shown. This is expected: its settings stay stored for next time.

## Rebuild on a fresh install

After Phase E of `docs/01-build-guide.md` (Noctalia running in the Plasma session):

```bash
sudo pacman -S --needed rust gtk4 gtk4-layer-shell ttf-fira-sans
bash    "$REPO/scripts/install-andalus-studio.sh"   # build (~1 min), install, layouts, plugins, index
python3 "$REPO/scripts/apply-shortcuts.py"          # Win+Alt+W / Win+Alt+L
```

Built and tested with:

- rust 1.100.1;
- gtk4 4.24.2;
- gtk4-layer-shell 1.3.0;
- crates pinned by `Cargo.lock` (gtk4-rs 0.10, gtk4-layer-shell 0.6, image 0.25).

Other requirements:

- ClearClock needs `python-pillow` (already pulled in by `kde-material-you-colors`).
- Fonts: Inter Display (`inter-font`) and Fira Sans Compressed (`ttf-fira-sans`), plus the fonts
  bundled with the plugins.
- Wallpapers: put your images in `~/Pictures/Wallpapers/<Folder>/` before running the installer,
  or run `andalus-studio index` later.

Verify:

1. Win+Alt+W opens the dark overlay with slanted cards. Enter on a card changes the wallpaper and
   the theme colours.
2. Win+Alt+L shows nine layout cards. Enter switches the desktop.
3. `andalus-studio layout current` names the active layout.
4. On Lock Screen, `noctalia msg plugins list | grep ' enabled$'` shows no layout plugin.
