# 09 — Andalus Studio: wallpapers + desktop layouts (Win+Alt+W / Win+Alt+L)

**Andalus Studio** is this repo's own app (Rust, GTK 4, `apps/andalus-studio/`). It is a
full-screen overlay with slanted image cards, in the style of the
"wallpaper carousel" pickers in other Wayland setups. It does two jobs:

- **Wallpapers.** You browse `~/Pictures/Wallpapers` as a carousel or a grid. Filters: colour,
  favourites, folder and search. Applying a wallpaper goes through Noctalia, so the whole colour
  theme follows it.
- **Desktop layouts.** You pick one of eight ready-made Noctalia desktop-widget layouts. Each
  card shows the layout drawn over *your current wallpaper*, so you see the real result.
- **Transitions and automatic changes.** Every wallpaper change is animated: a different effect
  each time (slanted wipe, growing circle, slanted blinds, split, wave, tiles, zoom dissolve).
  Wallpaper and/or layout can change by themselves: on a timer, at login, after sleep, or after
  the screen was locked (made at unlock, so you see the transition).

It replaces Noctalia's own wallpaper panel on Win+Alt+W. It also replaces the earlier Python
`desktop-layout` script, which cycled layouts blindly. The app runs resident in the background,
started at login as a systemd user unit (`andalus-studio.service`, `--daemon`, restarted if it
ever crashes), so it opens instantly. The bar's wallpaper button opens it too (left click:
wallpapers, right click: layouts) instead of Noctalia's own picker. Pressing the same shortcut again closes it.

![All eight layouts](images/layouts/overview.jpg)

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
| **s** | settings: transition effect and speed, automatic changes |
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
- Search.
- Position counter.
- **Settings** (gear, or `s`):
  - **Wallpaper transition:** Random (a different effect each time, never the same twice in a
    row) or one fixed effect, or Off (Plasma's plain fade).
  - **Speed:** Quick, Normal, Slow or Very slow (0.8 to 2.6 s).
  - **Change the wallpaper automatically:** never / every 15, 20 or 30 min / every 1, 3 or 6 h /
    every day, plus at login, after sleep and after the screen was locked. The new wallpaper is picked
    at random from the filter and folder last used in the picker.
  - **Change the desktop layout automatically:** the same options; a random other layout.
  - **Use the same wallpaper on the lock screen** (on by default): every change also writes
    `~/.config/kscreenlockerrc` `[Greeter][Wallpaper][org.kde.image][General] Image`, so KDE's
    lock screen shows the desktop wallpaper (blurred by Breeze when the password box appears).
    The login screen (Plasma Login Manager) is system-wide: System Settings → Login Screen →
    *Apply Plasma Settings* copies the current wallpaper there (asks for the password).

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
andalus-studio wall set <path> | random [--filtered] | current   (with the transition)
andalus-studio index                     build thumbnails + colour index now
andalus-studio wallpapers --settings     open with the settings popover
andalus-studio --daemon                  start resident without showing (systemd unit; runs the
                                         automatic changes)
andalus-studio --quit                    stop the resident instance
```

## The layouts

All positions are for 2560x1440 and scaled to the real output. Order = order in the Layouts tab.

| id | Name | Widgets |
|---|---|---|
| `clean` | Clean (default) | No widgets: just the wallpaper. |
| `lockscreen` | Lock Screen | Date (accent) over a big Inter Display clock. Four pills with labels: **CPU, GPU, RAM, VRAM** usage. Glass calendar bottom-right. Media player bottom-left, hidden when nothing plays. |
| `clearclock` | ClearClock | Plugin `nirusaki/clearclock`: a huge Outfit clock with a hand-written weekday (Smooch) across it in teal `#7FD0E0`, and a spaced date. Media player bottom-centre. |
| `mond` | Mond | Plugin `styrish/modernclock`: a wide Octahedron weekday, a spaced date and `- HH:MM -` (Poppins). Media player. |
| `stretched` | Stretched | A giant, thin clock in **Fira Sans Compressed ExtraLight** across the screen (accent colour), date in Fira Sans Compressed Light under it. No plugins. |
| `music` | Music | A **huge audio-reactive ring rising from the bottom edge**: `fancy_audio_visualizer` (bars + rings) in a 3600 px box centred on the bottom edge, so only the upper half shows. Clock and date inside it; media card top-left. No plugins. |
| `quran` | Quran | A fine clock (Inter Display ExtraLight) and date (Light, accent). Plugin `mezoahmedii/quranwidget`: a random ayah (Uthmani script) with At-Tafsir Al-Muyassar (`ar.muyassar`), refreshed every 30 min. |
| `dashboard` | Dashboard | Clock and full date. Glass calendar. Six labelled gauges: top row **CPU, GPU, RAM** usage, bottom row **CPU °C, GPU °C, VRAM**. CPU/GPU and network graphs. Plugin `yahya637/process-monitor` (top apps by CPU/RAM/GPU). |

Per-layout screenshots: `docs/images/layouts/<id>.jpg`.

Removed after review: **Cookie** (`imkruma/cookie-clock`), **Focus** (`noctalia/timer`) and
**Now Playing** (`noctalia/lyrics`). Temperatures and the Mission Center button were taken out of
Lock Screen (Mission Center stays on Ctrl+Shift+Esc and the bar's sysmon widget).

### Layout cards: the layout over your wallpaper

The Layouts tab does not show fixed screenshots. For each layout the repo has a **transparent
widget layer**, `dotfiles/.local/share/andalus-studio/overlays/<id>.png` (960x540 RGBA, ≈ 90 KB),
installed to `~/.local/share/andalus-studio/overlays/`. When the tab opens, each overlay is
composited over the current wallpaper's thumbnail (≈ 10 ms per card, cached in
`~/.cache/andalus-studio/layout-cards/`, old cards deleted when the wallpaper changes).

The overlays are made by `scripts/capture-layout-previews.py`:

1. Open windows are minimized by a KWin script (and restored afterwards).
2. Each layout is applied and the screen is shot twice: over a pure black wallpaper and over a
   pure white one. Plasma draws these directly, so Noctalia's colours do not change.
3. From the two shots: `alpha = 1 − (white − black)` and `colour = black / alpha`. This
   recovers the widgets with their real transparency, glass and shadows.

Re-run it after changing a layout or on a different monitor size, with nothing playing:

```bash
python3 "$REPO/scripts/capture-layout-previews.py" --repo        # all layouts
python3 "$REPO/scripts/capture-layout-previews.py" --repo music  # one layout
```

`--repo` also refreshes the repo copies and `docs/images/layouts/*.jpg` (over the current
wallpaper).

## Files

| Repo path | Installed to | What |
|---|---|---|
| `apps/andalus-studio/` | `~/.local/bin/andalus-studio` | the app: Rust source, `Cargo.toml`, `Cargo.lock` |
| `dotfiles/.config/desktop-layouts/layouts.toml` | `~/.config/desktop-layouts/layouts.toml` | every layout: widgets, boxes, settings, plugin settings |
| `dotfiles/.local/share/applications/andalus-studio.desktop` | `~/.local/share/applications/` | visible launcher entry |
| `dotfiles/.local/share/applications/andalus-studio-{wallpapers,layouts}.desktop` | same | hidden launchers that carry the global shortcuts |
| `dotfiles/.config/systemd/user/andalus-studio.service` | `~/.config/systemd/user/` | resident instance at login (`--daemon`, no window, `Restart=on-failure`); enabled for `graphical-session.target` |
| `dotfiles/.local/share/andalus-studio/overlays/*.png` | `~/.local/share/andalus-studio/overlays/` | transparent widget layer of each layout (Layouts tab) |
| `scripts/capture-layout-previews.py` | — | re-creates the overlays and the docs images |
| `scripts/install-andalus-studio.sh` | — | builds and installs everything above, fits the layouts to the primary output, enables every plugin once, indexes wallpapers, applies `clean` |
| `scripts/apply-shortcuts.py` | — | binds Win+Alt+W / Win+Alt+L, unbinds Noctalia's wallpaper launcher, clears the conflicting KDE action |

The app's own data:

| Path | What |
|---|---|
| `~/.cache/andalus-studio/thumbs/*.jpg`, `index.json` | 960x540 thumbnails and colour tags (≈ 50 MB for 600 images; safe to delete, it is rebuilt) |
| `~/.local/state/andalus-studio/favorites.json` | favourites |
| `~/.local/state/andalus-studio/ui.json` | last view, filter, folder, wallpaper |
| `~/.local/state/desktop-layouts/current` | current layout id |
| `~/.config/andalus-studio/settings.json` | transition and automatic-change settings |
| `~/.local/state/andalus-studio/auto.json` | time of the last wallpaper / layout change (the timer counts from it) |
| `~/.cache/andalus-studio/layout-cards/` | layout cards for the current wallpaper |

Version 0.1 had a slideshow systemd timer (`andalus-slideshow.timer`). It is removed
automatically on first start; if it was on, the setting becomes "every 20 minutes".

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

**Transitions** (`transition.rs`). Plasma can only cross-fade, so:

1. Both images are decoded and cover-cropped to the screen size on a worker thread. This is the
   same crop as Plasma's default "Scaled and Cropped".
2. A full-screen layer-shell surface is put on the **bottom** layer: above the desktop, under
   all windows and the bar. On KDE the *background* layer is under Plasma's desktop, which is
   why Noctalia also uses bottom.
3. Clicks pass through the surface (empty input region).
4. The surface fades in over 0.26 s showing the old wallpaper, then the real wallpaper is
   switched underneath.
5. The new image is revealed with a GPU mask (gsk masks, gradients and paths; about 2 textures
   per frame).
6. The surface holds until Plasma's own fade has finished (≈ 1.9 s after the switch), then fades
   out and is destroyed.

The desktop widgets share that layer and sit under the surface during the effect: they fade out
and back in with it. A new change during an animation ends the previous one. When the screen is
locked, or transitions are Off, the wallpaper is just set.

**Automatic changes** (`auto.rs`) run in the resident instance:

- **Timer:** checked every 30 s against the time of the last change, manual changes included.
- **At login:** the `--daemon` start of the systemd unit.
- **After sleep:** logind `PrepareForSleep(false)` on the system bus.
- **After locking:** `org.freedesktop.ScreenSaver.ActiveChanged(true)` is remembered.

Lock and sleep changes are made at **unlock** (`ActiveChanged(false)`), so the new wallpaper
arrives with its transition instead of invisibly behind the lock screen. A suspend that also
locks therefore changes things once. Without a lock (lock-on-resume off) a wake change is made at
once. Events within 10 s on the monotonic clock (suspended time does not count) are one burst.

Robustness:

- Layout changes go through one worker; requests made during an apply are merged, and the newest
  wins. A lock file (`~/.local/state/desktop-layouts/.apply.lock`) also serializes the CLI.
- A transition switches the real wallpaper and cleans up on timers too, so it finishes on time
  even when windows cover the desktop and the compositor sends no frames.
- Thumbnails that fail to load are not retried until the picker is reopened.
- Indexing decodes at most 4 images at once.
- Letter shortcuts work with the Arabic keyboard layout active: the physical key is read in the
  first layout.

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
4. Copy the layouts file back to `dotfiles/.config/desktop-layouts/layouts.toml` in this repo.
5. Capture its card: `python3 "$REPO/scripts/capture-layout-previews.py" --repo <id>` (nothing
   playing; windows are minimized and restored). Without an overlay, the card is blank.

On a monitor that is not 16:9, layouts are stretched (x and y are scaled separately): adjust
`cx`/`cy`/sizes in the editor, then re-capture all overlays.

Widget-editor changes are **not** saved into `layouts.toml`: the next switch replaces them.

Widget types are Noctalia built-ins (`clock`, `calendar`, `sysmon`, `button`, `media_player`,
`audio_visualizer`, `fancy_audio_visualizer`, …) or plugin entries `"<author>/<plugin>:<entry>"`.

## Plugins (third-party code: reviewed, and running only when needed)

Noctalia plugins are Luau scripts running in isolated VMs. Through the plugin API they can still
run processes, read and write files, and make HTTP requests, so each one was read before enabling.
Revisions reviewed: community-plugins `2aa247e`, official-plugins `21e572e` (2026-12-20).
Noctalia always downloads the newest revision, so the installer compares each plugin's folder
with `2aa247e` and **does not enable a plugin whose code changed since the review**. It prints
the `git diff` command to read the change; enable it by hand only after reviewing it.

**On demand.** A layout's `plugins = [...]` are enabled only while that layout is shown, and
disabled when you switch away (≈ 1.5 s per switch). So on the default Lock Screen no third-party
plugin code runs at all.

| Plugin | Version | Layout | Uses | Review result |
|---|---|---|---|---|
| `nirusaki/clearclock` | 1.2.2 | ClearClock | runs its own `render.py` (Pillow) + `fc-match` | renders the clock image into its own cache; no network |
| `styrish/modernclock` | 1.0.2 | Mond | bundled fonts | pure UI |
| `mezoahmedii/quranwidget` | 1.0.1 | Quran | HTTP GET `api.alquran.cloud` (ayah + tafsir); `xdg-open quran.com` on click | nothing personal is sent |
| `yahya637/process-monitor` | 1.0.4 | Dashboard | runs its own `sampler.py` reading `/proc` and amdgpu sysfs | read-only sampling; kill/stop buttons need a second click |

`[plugins].auto_update = "official"` is set in `~/.config/noctalia/config.toml`:

- Official plugins update by themselves.
- Community plugins, which run Python helpers, do not. To update them after reading the new code,
  run `noctalia msg plugins update community`.

`noctalia config validate` warns `plugin_settings.<id>: no loaded plugin` for a layout that is not
shown. This is expected: its settings stay stored for next time.

## Rebuild on a fresh install

After Phase E of `docs/01-build-guide.md` (Noctalia running in the Plasma session):

```bash
sudo pacman -S --needed rust gtk4 gtk4-layer-shell ttf-fira-sans python-numpy python-pillow
bash    "$REPO/scripts/install-andalus-studio.sh"   # build (~1 min), install, layouts, overlays, plugins, index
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
2. Win+Alt+L shows eight layout cards drawn over the current wallpaper. Enter switches the
   desktop.
3. `andalus-studio layout current` names the active layout.
4. On Clean or Lock Screen, `noctalia msg plugins list | grep ' enabled$'` shows no layout plugin.
5. `andalus-studio wall random` changes the wallpaper with an animated effect (minimize windows
   to watch it).
