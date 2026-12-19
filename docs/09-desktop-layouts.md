# 09 — Desktop layouts (Win+Alt+L)

Nine ready-made desktop-widget layouts for Noctalia, switched with one key. Each is a different
design, not a variation of one: a lock-screen clock, two typographic clocks from community plugins,
a music scene, a playful analog clock, a Quran ayah, a Pomodoro desk, a glass dashboard, and an
empty desktop.

![All nine layouts](images/layouts/overview.jpg)

| Key / entry | Action |
|---|---|
| **Win+Alt+L** | next layout (notification shows its name, `n/9`) |
| **Win+Alt+Shift+L** | previous layout |
| Launcher → **Desktop Layouts** | menu of all layouts (kdialog); right-click actions = one per layout |
| `desktop-layout list \| current \| set <id> \| next \| prev \| pick` | the same from a terminal |
| **Win+Alt+E** | fine-tune the current layout in Noctalia's own widget editor |

Win+Alt+L was KDE's "Switch to Last-Used Keyboard Layout". With exactly two keyboard layouts
(us, ara) that is the same as **Win+Space**, so `apply-shortcuts.py` clears it.

## The layouts

| id | Name | Widgets (all positions for 2560x1440, scaled to the real output) |
|---|---|---|
| `lockscreen` | Lock Screen (default) | date (accent) over a big Inter Display clock; pill gauges CPU %, CPU °C, GPU %, RAM % + Mission Center button; glass calendar bottom-right; media player bottom-left (hidden when nothing plays) |
| `clearclock` | ClearClock | plugin `nirusaki/clearclock`: huge Outfit clock, hand-written weekday (Smooch) across it in teal `#7FD0E0`, spaced date; media player bottom-center |
| `mond` | Mond | plugin `styrish/modernclock`: wide Octahedron weekday, spaced date and `- HH:MM -` (Poppins); media player |
| `music` | Music | Noctalia `fancy_audio_visualizer` (bars + rings, ring always visible) with clock and date inside it; synced lyrics (`noctalia/lyrics`, no background); media player |
| `cookie` | Cookie | plugin `imkruma/cookie-clock`: 9-sided Material-You analog clock with day/month bubbles; glass calendar under it; media player |
| `quran` | Quran | small clock + date; plugin `mezoahmedii/quranwidget`: a random ayah (Uthmani script) with At-Tafsir Al-Muyassar (`ar.muyassar`), refreshed every 30 min |
| `focus` | Focus | clock; plugin `noctalia/timer` desktop timer; buttons **Focus 25** / **Break 5** (`noctalia msg plugin noctalia/timer:timer all start 25`); calendar |
| `dashboard` | Dashboard | clock + full date; glass calendar; 6 vertical gauges (CPU %, CPU °C, RAM %, GPU %, GPU °C, VRAM); CPU/GPU and network graphs; plugin `yahya637/process-monitor` (top apps by CPU/RAM/GPU); Mission Center button |
| `clean` | Clean | no widgets |

Per-layout screenshots: `docs/images/layouts/<id>.jpg` (media titles are blurred on purpose).

## Files

| Repo path | Installed to | What |
|---|---|---|
| `scripts/desktop-layout.py` | `~/.local/bin/desktop-layout` | the switcher (Python 3 stdlib only, no build step) |
| `dotfiles/.config/desktop-layouts/layouts.toml` | `~/.config/desktop-layouts/layouts.toml` | every layout: widgets, boxes, settings, plugin settings |
| `dotfiles/.local/share/applications/desktop-layout-{next,prev}.desktop` | `~/.local/share/applications/` | hidden launchers that carry the global shortcuts |
| `dotfiles/.local/share/applications/desktop-layouts.desktop` | same | visible launcher entry (menu + one action per layout) |
| `scripts/apply-desktop-layouts.sh` | — | installs the above, fits the layouts to the primary output, enables every plugin once (downloads/exports it), applies `lockscreen` (which turns the on-demand ones off again) |
| `scripts/apply-shortcuts.py` | — | binds Win+Alt+L / Win+Alt+Shift+L, clears the conflicting KDE action |

State: the current layout id is kept in `~/.local/state/desktop-layouts/current`.

## How it works

- Noctalia keeps desktop widgets in the GUI state file `~/.local/state/noctalia/settings.toml`,
  table `[desktop_widgets]`, and reloads that file live when it changes.
- `desktop-layout set <id>` rewrites **only** `[desktop_widgets]` and the
  `[plugin_settings."<plugin>"]` tables the layout names (Mond keeps its look in plugin settings,
  not in widget settings). Everything else in the file (wallpaper, theme, pinned apps) is untouched.
- Each write is staged next to the file, checked with `noctalia config validate`, then atomically
  renamed over it; if validation fails, nothing changes.
- Widget coordinates in `layouts.toml` are centers (`cx`, `cy`) and boxes (`w`, `h`) on a
  2560x1440 canvas; the script scales them to `width`/`height` at the top of the file.
  `apply-desktop-layouts.sh` writes this machine's primary output (connector, logical size) there.
- Widget ids are reused across layouts (`time`, `date`, `calendar`, `media`), so switching keeps
  Noctalia's widget instances where it can.
- Widget types are Noctalia built-ins (`clock`, `calendar`, `sysmon`, `button`, `media_player`,
  `fancy_audio_visualizer`, …) or plugin entries `"<author>/<plugin>:<entry>"`.

### Adding or changing a layout

1. Arrange widgets with **Win+Alt+E**, or copy a `[[layout]]` block in
   `~/.config/desktop-layouts/layouts.toml` and edit it. Give it a unique `id`.
2. To read exact positions made in the editor: `awk '/^\[desktop_widgets/,0' ~/.local/state/noctalia/settings.toml`
   (`cx`, `cy`, `box_width`, `box_height`, `type`, `settings`).
3. `desktop-layout set <id>`. The new layout joins the Win+Alt+L cycle in file order.
4. Copy the file back to `dotfiles/.config/desktop-layouts/layouts.toml` in this repo. Regenerate the
   launcher actions only if you want the new id in the launcher's right-click menu
   (the `Actions=` line of `desktop-layouts.desktop`).

Widget-editor changes are **not** saved into `layouts.toml`: the next switch replaces them.
Copy what you like into the file first.

## Plugins (third-party code: reviewed, and running only when needed)

Noctalia plugins are Luau scripts running in isolated VMs. Through the plugin API they can still run
processes, read and write files, and make HTTP requests, so each one was read before enabling.
Revisions reviewed: community-plugins `2aa247e`, official-plugins `21e572e` (2026-12-20).

**On demand.** A layout's `plugins = [...]` are enabled by `desktop-layout` only while that layout
is shown and disabled when you switch away (≈1.5 s per switch). So on the default Lock Screen no
third-party plugin code runs at all, the process sampler does not poll in the background, and the
lyrics service is not looking up every track you play. `noctalia/timer` is the exception: it stays
enabled so switching layouts never cancels a running Pomodoro.

| Plugin | Version | Layout | Uses | Review result |
|---|---|---|---|---|
| `nirusaki/clearclock` | 1.2.2 | ClearClock | runs its own `render.py` (Pillow) + `fc-match` | renders the clock image into its own cache; no network |
| `styrish/modernclock` | 1.0.2 | Mond | bundled fonts | pure UI |
| `imkruma/cookie-clock` | 2.0.0 | Cookie | bundled SVG faces | pure UI |
| `mezoahmedii/quranwidget` | 1.0.1 | Quran | HTTP GET `api.alquran.cloud` (ayah + tafsir); `xdg-open quran.com` on click | nothing personal is sent |
| `yahya637/process-monitor` | 1.0.4 | Dashboard | runs its own `sampler.py` reading `/proc` and amdgpu sysfs | read-only sampling; kill/stop buttons need a second click |
| `noctalia/lyrics` | 1.3.0 (official) | Music | sends the **title/artist/album of what is playing** (any MPRIS player, including a YouTube tab in Brave) to lrclib.net, Deezer, MusicBrainz, lrcmux.dev, lyricsplus.binimum.org, Kugou and NetEase | works as described; privacy trade-off, hence on demand: only while the Music layout is shown. Remove `plugins`/the `lyrics` widget from the Music layout to never send anything |
| `noctalia/timer` | 1.5.1 (official) | Focus (always enabled) | timer service + desktop widget | offline |

Not used: `tausif/ncs-visualizer` (needs a separately built GPU renderer `aurora-ncs` and cava; the
built-in `fancy_audio_visualizer` covers the Music layout); `remo/noctes` (its helper rewrites
`settings.toml`, which would fight the layout switcher).

`[plugins].auto_update = "official"` in `~/.config/noctalia/config.toml`: official plugins update by
themselves, community plugins (which run Python helpers) do not. To update them after reading the
new code: `noctalia msg plugins update community`.

`noctalia config validate` warns `plugin_settings.styrish/modernclock: no loaded plugin` while Mond
is not shown: expected (its settings stay stored for next time).

## Rebuild on a fresh install

After Phase E of `docs/01-build-guide.md` (Noctalia running in the Plasma session):

```bash
bash    "$REPO/scripts/apply-desktop-layouts.sh"   # switcher, layouts, plugins, default layout
python3 "$REPO/scripts/apply-shortcuts.py"         # Win+Alt+L / Win+Alt+Shift+L
```

ClearClock needs `python-pillow` (already pulled in by `kde-material-you-colors`); the picker uses
`kdialog`, notifications `notify-send` (libnotify) — all in the base build. Fonts used: Inter Display
(`inter-font`), plus the fonts bundled with the plugins.

Verify: press Win+Alt+L nine times → nine different desktops and a notification each time;
`desktop-layout current` names the active one; on Lock Screen `noctalia msg plugins list | grep ' enabled$'`
shows only `noctalia/timer` (plus any plugin you enabled yourself).
