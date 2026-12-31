# 09 — Andalus Studio: wallpapers, desktop layouts, widgets, taskbars (Win+Alt+W / L / E / B)

> Names: 0.3 "Andalus Studio" (id andalus-studio), 0.4-0.5 "Andalus Desktop", from 0.6 **Andalus Studio** (استوديو أندلس) again, as its own package `andalus-studio` (binary and internal id `andalus-desktop` kept). Up to 0.5 the package `andalus-studio` was the setup app, which is now **Andalus Center** ([docs/13](13-andalus-center.md)).
> The installer retires the 0.3 build's `~/.local/bin/andalus-studio`, unit and launchers and
> moves its data; re-run `scripts/apply-shortcuts.py` afterwards.

**Andalus Studio** is this repo's own app (Rust, GTK 4, `apps/andalus-desktop/`). It is a
full-screen overlay with slanted image cards, in the style of the
"wallpaper carousel" pickers in other Wayland setups. It does three jobs:

- **Wallpapers.** You browse `~/Pictures/Wallpapers` as a carousel or a grid. Behind the cards is
  a **live preview**: it opens on your desktop's current wallpaper, softly blurred and dimmed, like
  a frosted pane over your own desktop, and follows the focused wallpaper as you move left and
  right. **Esc** (or a click outside) closes without changing anything. Filters: colour, favourites, folder and search. Hold **P** to see the
  focused wallpaper full screen. **Enter** makes the card grow into the wallpaper (its slant
  straightens as it fills the screen). Applying goes through Noctalia, so the whole colour theme
  follows it.
- **Desktop layouts.** You pick one of eight ready-made Noctalia desktop-widget layouts. Each
  card shows the layout drawn over *your current wallpaper*, so you see the real result. Behind the
  cards (Layouts and Taskbars tabs) the focused card fills the screen, softly blurred and dimmed.
- **Taskbars.** Six bar styles for Noctalia's bar (Glass Pill, Islands, Centered, Cupertino,
  Minimal, Side Rail). Each card shows the whole screen with that bar over your wallpaper.
  See [Taskbars](#taskbars) below.
- **Transitions and automatic changes.** Every wallpaper change is animated: a different effect
  each time (slanted wipe, growing circle, slanted blinds, split, wave, tiles, zoom dissolve).
  Wallpaper and/or layout can change by themselves: on a timer, at login, after sleep, or after
  the screen was locked (made at unlock, so you see the transition).

It replaces Noctalia's own wallpaper panel on Win+Alt+W. It also replaces the earlier Python
`desktop-layout` script, which cycled layouts blindly. The app runs resident in the background,
started at login as a systemd user unit (`andalus-desktop.service`, `--daemon`, restarted if it
ever crashes), so it opens instantly. With the package, the app enables that unit itself the
first time it runs (once per user; a later `systemctl --user disable` is respected). The bar's wallpaper button opens it too (left click:
wallpapers, right click: layouts) instead of Noctalia's own picker. Pressing the same shortcut again closes it.

![All eight layouts](images/layouts/overview.jpg)

## Keys

| Key / entry | Action |
|---|---|
| **Win+Alt+W** | open on the wallpapers (again = close; open on another tab = switch to it) |
| **Win+Alt+L** | open on the desktop layouts (same) |
| **Win+Alt+B** | open on the taskbars (same) |
| **Win+Alt+E** | your own page: choose and arrange widgets (see *My page* below) |
| 1 / 2 / 3 | switch tab: wallpapers / layouts / taskbars |
| **4** / **e** | arrange your own page |
| ↑ ↓ on the first layout card | the next of your own pages, when there are several |
| **?** / F1 / keyboard button | the shortcuts card (also shown the first time the picker opens) |
| Launcher → **Andalus Studio** | same; right-click: Wallpapers / Desktop layouts / Random wallpaper |
| ← → (h l), wheel, hover | move between cards |
| ↑ ↓ (j k) | rows, in grid view |
| PgUp / PgDn, Home / End | jump 5 cards / first / last |
| **Enter** / click on the centred card | apply and close |
| **Space** | apply and stay open (with a transition effect) |
| **p** (hold) | peek: the focused wallpaper full screen, without applying |
| Tab / Shift+Tab | next / previous filter (All → Favourites → 8 colours) |
| **g** | slanted strip ⇄ slanted grid |
| **f** / right-click | favourite on/off |
| **r** | jump to a random card |
| **m** | with two screens or more: the next screen (all → 1 → 2 → …) |
| **s** | settings: transition effect and speed, automatic changes |
| **/** | search (file name, folder) |
| Esc, q, click on the dark background | close |

Toolbar, left to right:

- Wallpapers | Layouts | Taskbars tabs.
- All.
- Favourites.
- 8 colour swatches: red, orange, yellow, green, blue, purple, pink, mono.
- Folder menu.
- Grid toggle.
- Search.
- Position counter.
- **Language:** every text of the Studio is English or Arabic. Settings › General › Language (the
  small choice at the end): **System** (the default: Arabic only when the session's messages
  locale is Arabic — `LC_ALL`, else `LC_MESSAGES`, else `LANG`, with the first entry of
  `LANGUAGE` first, as gettext and KDE's Language setting use it; Arabic formats such as `LC_TIME`
  alone keep English), **English** or **العربية**, saved as `"language"` in
  `~/.config/andalus-desktop/settings.json`. A new choice restarts the resident instance at once
  and reopens the picker with the settings. Andalus Center's own language no longer changes the
  Studio. `ANDALUS_LANG=en|ar` overrides both for one run.
- **Keyboard shortcuts** (keyboard icon, `?` or F1): a card with the four global shortcuts and
  the picker's keys, in the Studio's language (below). Shown by itself the first time the picker opens, until "Don't show this again" is
  left ticked (`~/.local/state/andalus-desktop/shortcuts-card-seen`). When a shortcut does not
  work yet, or KDE uses the key for something else (Win+Alt+L is "Switch to Last-Used Keyboard
  Layout" on a fresh KDE), the card says so; for a taken key it offers **Use it for Andalus
  Studio**, which frees the key and gives it to the launcher.
- **Settings** (gear, or `s`), two pages; the Taskbars tab opens the Taskbar page:
  - **Wallpaper transition:** Random (a different effect each time, never the same twice in a
    row) or one fixed effect, or Off (Plasma's plain fade).
  - **Speed:** Quick, Normal, Slow or Very slow (0.8 to 2.6 s).
  - **Change the wallpaper automatically:** never / every 15, 20 or 30 min / every 1, 3 or 6 h /
    every day, plus at login, after sleep and after the screen was locked. The new wallpaper is picked
    at random from the filter and folder last used in the picker.
  - **Change the desktop layout automatically:** the same options; a random other layout.
  - **Wallpaper folder:** the library root (Enter to use it; subfolders become categories; empty =
    `~/Pictures/Wallpapers`). Takes effect when the picker is reopened.
  - **Use the same wallpaper on the lock screen** (on by default): every change also writes
    `~/.config/kscreenlockerrc` `[Greeter][Wallpaper][org.kde.image][General] Image`, so KDE's
    lock screen shows the desktop wallpaper (blurred by Breeze when the password box appears).
    The login screen (Plasma Login Manager) is system-wide: System Settings → Login Screen →
    *Apply Plasma Settings* copies the current wallpaper there (asks for the password).

The toolbar fits the screen's width (logical pixels, from 1280x720 up):

- 1760 and wider: everything as above.
- 1500 to 1759: the brand shows only its icon, the search field is shorter, the buttons are tighter.
- Below 1500: also the 8 swatches move into one colour button (it shows the active colour, or all of
  them), and the hints for Tab, G, R and / are left out of the hint row (the keys still work).

With two screens or more a second, small bar shows the screens (see [Several screens](#several-screens)).

With no wallpapers yet, the backdrop still shows the desktop's wallpaper: Noctalia's, the last one
set here, Plasma's `Image=`, or the default of the Plasma global theme (`Next` on Breeze); only
when there is none at all a calm grey gradient.

The caption under the cards shows:

- the name;
- the folder, resolution and colour tags (wallpapers) or the description (layouts);
- the key hints.

Win+Alt+L used to be KDE's "Switch to Last-Used Keyboard Layout". With exactly two keyboard
layouts (us, ara) that is the same as **Win+Space**, so `apply-shortcuts.py` clears it.

### How the shortcuts stay working (`src/shortcuts.rs`)

The keys belong to the launchers `andalus-desktop-{wallpapers,layouts,bars}.desktop`
(`X-KDE-Shortcuts`); KDE's kglobalaccel (inside KWin) builds a component from each and runs the
launcher on the key. On a running session this breaks in two ways, both seen on real machines:

- kglobalaccel keeps the launcher's *file path*. Replacing a copy in `~/.local/share/applications`
  by the package's (the Andalus Studio task does) leaves the component pointing at a deleted file:
  the key is caught and nothing opens (KWin logs `Error opening service …`), or the component is
  inactive, until the next login. Registering the shortcut over D-Bus before KDE built the
  component (`doRegister`) makes a plain component that never starts the launcher.
- a key held by another action (see above) leaves the launcher without a key.

The resident instance checks the three at start (`andalus-desktop shortcuts` shows the same) and
rebuilds a broken component: it unregisters it, then makes KDE's application database change twice
(a short-lived copy of the launcher in `~/.local/share/applications`, then without it), which is
when kglobalaccel drops old components and builds new ones. A key the user set in System Settings
is kept. A key taken by another action is never taken silently: the shortcuts card asks (or
`andalus-desktop shortcuts claim`). keyd's `leftmeta = overload(meta, macro(leftmeta+s))` does not
interfere: a Win held with other keys is a plain Meta (checked in the test VM).

The resident instance also restarts itself (same process, so systemd keeps tracking it) once a
package update replaced its program file, as soon as the picker is closed: before, an update only
took effect at the next login, so an old copy kept running with old bugs.

## CLI

```text
andalus-desktop [wallpapers|layouts|bars] open the overlay (same command again closes it)
andalus-desktop layout next|prev|set <id>|list|current
andalus-desktop bar list|current|next|prev|show [id]
andalus-desktop bar set <id> [--dry-run]   switch the taskbar (--dry-run prints the config)
andalus-desktop wall set <path> | random [--filtered] | current   (with the transition)
andalus-desktop bar tune key=value … [--dry-run]   the taskbar settings (below), checked, saved and applied
andalus-desktop screens                   the screens, and what each of them shows
    … --screen <name|number|main|all>     with layout, bar and wall: one screen only (default: all)
andalus-desktop trace [seconds]           opens the picker, records while you browse (20 s) and prints a
                                         short report (see Smooth on every machine)
andalus-desktop index                     build thumbnails + colour index now
andalus-desktop shortcuts [check|repair|claim]   the four global shortcuts: state, rebuild a
                                         broken one, take a key another action holds
andalus-desktop wallpapers --settings     open with the settings popover
andalus-desktop --daemon                  start resident without showing (systemd unit; runs the
                                         automatic changes)
andalus-desktop --quit                    stop the resident instance
andalus-desktop render-backdrop <img> <out.png>   render the picker backdrop offscreen (for checking)
andalus-desktop render-visual <layout> <W>x<H> <wallpaper> <out.png> [music|video|idle]
                                         a layout's own visual (clock, lines, side card) with a
                                         demo signal, as a transparent PNG (also headless)
andalus-desktop render-ui <wallpapers|layouts|bars> <W>x<H> <out.png>
                                         the picker at a screen size, drawn into a PNG (a plain
                                         window; run it in a headless compositor, e.g.
                                         `kwin_wayland --virtual --width W --height H`, never over
                                         the desktop)
```

## Several screens

With one screen nothing here is seen and nothing works differently.

**In the picker** a small bar under the toolbar holds **All screens** and a map: each screen as a
numbered rectangle, in its real place, size and rotation (also in Arabic: left is left). What is
applied next, on any of the three tabs, goes to the selected one; the cards, the picture behind
them and "in use" follow it. `m` goes through them. One screen can also have **No taskbar**.

The picker starts on **All screens**. Where the screens already differ in what the open tab
chooses, it starts on the screen it is on instead: a quick Enter there would otherwise replace what
was chosen for the others.

**Which screen is which** (`src/screens.rs`). A screen is known by maker, model and serial number
(as far as it tells them), so its choices follow it to another port; two equal ones are told apart
by the connector. The main screen is KDE's (the compositor's `kde_output_order_v1`), else the
first. Screens are followed by events (GDK's monitor list, size and scale), never by polling; 0.6 s
after the last one, what changed is put right quietly: widgets and taskbar on a new screen,
positions after a new size, rotation or scale, the wallpaper and choices of a screen that is back.
Nothing is written when nothing changed, and nothing is decided while no screen is on (suspend).

**Kept in** `~/.config/andalus-desktop/screens.json`, only once a screen has something of its own.
Choosing for "All screens" clears the separate choices of that kind; with one screen connected (a
laptop away from its dock) those of the absent ones stay.

**Wallpapers.** Noctalia sets one per connector, but hands each change to Plasma for *every* screen
(`plasma-apply-wallpaperimage` knows no screens), so the others would lose theirs on the Plasma
desktop. Andalus Studio writes the right picture back to each through Plasma's own scripting, a few
milliseconds later. Without Noctalia it uses that scripting alone.

**Layouts.** Each screen has its own copies of the widgets, placed for its size. On an upright screen
the layout is drawn whole in a 16:9 band across the middle.

**Taskbars.** `[bar.<name>.monitor."<connector>"]` switches a style on or off per screen and holds
that screen's own settings (`bar tune … --screen`).

**Transitions.** Every screen that changes has its own surface, at its own size and refresh rate,
on one time line; a picture is decoded once and equal screens share it. Above 9 million pixels in
total (more than two 1440p screens or one 4K) only the screen in use gets the effect and the others
a plain fade, which costs the graphics card one picture instead of two and a mask. While the picker
is open the music visual stands still on all screens; while a transition plays it stands still on the
screens the transition covers and goes at half rate on the others. The surfaces come up one after
another and take one picture per frame, unseen: a picture of the screen's size keeps the drawing
thread busy for some 40 ms the first time, and all in one frame were a visible stop of the picker.

**Screens with different refresh rates** (from the sources of GTK 4 and KWin; not measured on such a
pair). KWin paces each output by itself, and GTK gives each of our surfaces a frame clock that waits
for that output's frame callbacks: a 180 Hz screen is not held to 60, nor the other way round. What
they share is our one drawing thread: work for the slow screen takes its time from the fast one's
5.5 ms. So while the picker is used nothing of ours is drawn on the other screens, and animations
follow the clock's time, not a count of frames.

## Smooth on every machine

The picker is drawn so that it costs little (`slant.rs`, `stage.rs`): the slanted ends of the cards
are two small masks made once (a path would be rasterised on the CPU for every card in every
frame), the shadow is a small blurred picture, and the backdrop's dimming, shades and vignette are
worked into its 320x180 copy on a worker thread instead of being full-screen layers.

A machine that still does not keep up gets a simpler picture, step by step (`pace.rs`). The frames of
the picker's own movements are timed: 9 late ones among 24 are one step. A frame is late when it
missed its turn on the screen, but never under 14 ms, so a 180 Hz screen alone costs nothing.

1. no film grain; the backdrop follows, and the screen-size picture is decoded, after a longer pause;
2. no cross-fade of the backdrop, no faint line around the cards, wallpaper changes fade;
3. the backdrop is its mean colour, the cards are scaled more simply.

After 360 smooth frames the step before is tried again; when that fails it waits twice as long, and
after three failures it stays. An effect that came out choppy is replaced by a fade for the next
changes, and then tried again. All of this lasts for the session and is not a setting.

### Ember and Peridot

When Andalus Center is set to **Ember** (black and red) or **Peridot** (black and green, docs/13), the picker, its cards, "Arrange" and
the menu of an app take the same colours the next time they open (`ember.rs`, laid over the colours of
the desktop). What stands on the desktop, widgets and layouts, does not change with it.
The colours are said twice, as `@define-color` and as libadwaita's variables: with only the first, letters kept
the colour of a light desktop and were black on black. When the desktop itself went from light to dark since the
Studio began, its colours are read again too: GTK does that only once, at the start.

### What it costs while it runs

Measured in 0.20.2 on the reference PC at 2560x1440, in percent of **one** processor core:

| | 0.20.1 | 0.20.2 |
|---|---|---|
| nothing moves | 0 | 0 |
| bars while music plays ("Mond") | 16.6 | 3.5 |
| ridgelines while music plays ("Music") | 16.6 | 7.8 |
| the programs widget ("Dashboard") | 0.7 | 0.4 |
| memory of its own after a wallpaper change | 117 MB | 19 MB |

The layout and taskbar cards, which are made anew at each wallpaper change: 2.6 s of processor time on
up to 9 cores at once (5.3 s in daily use), now 0.18 s on three.

The rules behind it, for whoever adds a drawing that moves:

- **No path in a frame.** GTK paints `push_fill` and `push_stroke` on the processor and uploads the
  picture, every frame. Bars are rounded rectangles (`visual::pills`), which the graphics card draws.
  A line that bends is painted into a mask (`slant::mask_texture`) and kept for as long as it is the
  same: of the ridgelines only the newest one is painted for each frame.
- **Write a file in one piece** (`library::save_jpeg`): an image encoder hands over single bytes.
- **Give memory back** (`pace::give_back`) after pictures of the screen's size were decoded: glibc
  keeps their room otherwise.
- **End what you start** before the new version takes the place of the old one: `exec` keeps the
  children (`procs::end_leftovers` ends those of versions before 0.20.2).
- The kernel's threads are counted at every fifth look at the processes, a program's memory at every
  third, its open graphics devices every ten seconds.

`andalus-desktop trace` shows what happens on a machine: it opens the picker, records for 20 seconds
and prints the screens (size, refresh rate, scale), the graphics card and processor, the time
between frames for each kind of movement, how long the drawing thread was busy, and the steps above.
There are no names of files, people or the computer in it and no serial numbers, and nothing is sent.

## The layouts

All positions are for 2560x1440 and scaled to the real output. Order = order in the Layouts tab.

| id | Name | Widgets |
|---|---|---|
| `mine`, `mine-2`, … | My page, or the name you gave it | Yours: empty until you put widgets on it (see *My page*). They are not in `layouts.toml`. |
| `clean` | Canvas (default) | No widgets: just the wallpaper. |
| `mond` | Horizon | Plugin `styrish/modernclock`: a wide Octahedron weekday, a spaced date and `- HH:MM -` (Poppins; both fonts installed with Andalus Studio, see *Display fonts* below). A symmetric bottom row with both cards in the corners (as in Vantage): the **side card** (left, see *Side card* below; up to 0.7.0 a media-player widget that also showed videos), **sound bars** drawn by Andalus Studio (centre: `visual = { style = "bars", … }`, 26 rounded bars a side mirrored from the middle, coloured from the album art, with a faint reflection and slowly falling peak caps; invisible in silence) and a calendar (right). |
| `lockscreen` | Vantage | Date (accent) over a big Inter Display clock. Four pills with labels: **CPU, GPU, RAM, VRAM** usage. Glass calendar in the bottom-right corner and, mirrored in the bottom-left one (same size and glass), the **storage card** drawn by Andalus Studio (`visual = { style = "plain", card2 = "storage", … }`, see *Second card*): the drives and the network. Up to 0.7.3 a media card stood there, which also showed YouTube videos. |
| `clearclock` | Script | Plugin `nirusaki/clearclock`: a huge Outfit clock with a hand-written weekday (Smooch) across it in teal `#7FD0E0`, and a spaced date. Under it the **day line** drawn by Andalus Studio (`card2 = "day"`, see *Second card*): a hand-written greeting in the same Smooch and teal, the day as a line from midnight to midnight, the week and day of the year and what is left of today. Up to 0.7.3 a media player stood at the bottom. |
| `stretched` | Signature | A giant **hand-signed clock** (Smooch, warm white `#F6EFE4`) with soft depth: a second, dark (`#00000070`) copy of the clock drawn first, 13 px right and 16 px down. The date in **Noto Serif Display Light** under it. No plugins. |
| `music` | Resonance | Drawn entirely by Andalus Studio (`visual = "music"`, see *Music visual* below). A **liquid-glass clock**: big frosted-glass numerals that refract the wallpaper, with an extruded side, a contact shadow, lit inner edges and a light sweep; each new minute lifts the old digit away and lets the new one rise. A spaced date above it. While music plays: a glow made from the album art rises from the bottom, seven silk lines ripple with the sound and drift back, and the track title (serif italic) and artist sit above them. A **side card** bottom left (*Side card* below): the system at a glance, the song while music plays (then the centred title is left out); mirrored bottom right, the **sound card** (*Second card*). Both sit a little lower than up to 0.7.3. No plugins. |
| `quran` | Quran | A fine clock (Inter Display ExtraLight) and date (Light, accent). Plugin `mezoahmedii/quranwidget`: a random ayah (Uthmani script) with At-Tafsir Al-Muyassar (`ar.muyassar`), refreshed every 30 min. |
| `dashboard` | Dashboard | All drawn by Andalus Studio, near the edges, with the clock high in the middle. Left **At a glance** (`andalus:glance`): the player with its buttons, the network with its graph, the drives (a click opens one), the volume (press, drag or wheel on the bar; the loudspeaker turns the sound off) and, where there is one, the battery. Middle: clock, day and date, and a small calendar: the arrows, the wheel or a grey day go to another month, a click on the month comes back to today (it does so by itself after ten minutes). Right, the same size, **Top apps** (`andalus:top`): processor, graphics and memory, and the apps that use them; a click on an app opens a panel over the dimmed card that closes, pauses or force closes it. |

Per-layout screenshots: `docs/images/layouts/<id>.jpg`.

Earlier Music designs were replaced. A 3600 px `fancy_audio_visualizer` ring had blinding bloom,
and its surface covered the screen and swallowed desktop clicks. Noctalia's `audio_visualizer`
strips were too plain. Desktop widgets cannot follow the mouse without blocking clicks under them
(they only get pointer events inside their own surface), so the reactive design uses the audio.

Removed after review: **Cookie** (`imkruma/cookie-clock`), **Focus** (`noctalia/timer`) and
**Now Playing** (`noctalia/lyrics`). Temperatures and the Mission Center button were taken out of
Lock Screen (Mission Center stays on Ctrl+Shift+Esc and the bar's sysmon widget).

### Layout cards: the layout over your wallpaper

The Layouts tab does not show fixed screenshots. For each layout the repo has a **transparent
widget layer**, `dotfiles/.local/share/andalus-desktop/overlays/<id>.png` (960x540 RGBA, ≈ 90 KB),
installed to `~/.local/share/andalus-desktop/overlays/`. When the tab opens, each overlay is
composited over the current wallpaper's thumbnail (≈ 10 ms per card, cached in
`~/.cache/andalus-desktop/layout-cards/`, old cards deleted when the wallpaper changes).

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

## Install

Two ways, with the same result for the user:

- **Package** `andalus-studio` (from a release or `packaging/arch/PKGBUILD`, see the
  [README](../README.md#the-two-apps)). It works on its own; Andalus Center is not needed. It
  depends only on `gtk4` and `gtk4-layer-shell`; `noctalia-shell` (layouts, taskbars, theming),
  `inter-font`, `noto-fonts`, `pipewire` (the sound bars) and `libnotify` are optional. On KDE,
  Win+Alt+L stays taken by "Switch to Last-Used Keyboard Layout" until it is cleared
  (`scripts/apply-shortcuts.py`, or Andalus Center's shortcuts step).
- **From the repository**, into your home folder: `scripts/install-andalus-desktop.sh` (see
  [Rebuild on a fresh install](#rebuild-on-a-fresh-install)).

Andalus Center's "Andalus Studio app" step (part of the Andalus desktop) runs
`data/tasks/andalus-desktop.sh`. When the package is installed, the task uses the package's
launchers, unit, layouts and font, and removes copies that an earlier run or the repository
installer put in the home folder (backed up; data files only when unchanged). Without the package
it installs everything into the home folder as before. Either way it also sets up the lock screen,
the reviewed plugins and the wallpaper index for that user.

What the package installs:

| Path | What |
|---|---|
| `/usr/bin/andalus-desktop` | the app |
| `/usr/share/applications/andalus-desktop.desktop` | the launcher |
| `/usr/share/applications/andalus-desktop-{wallpapers,layouts,bars}.desktop` | hidden launchers with default shortcuts (`X-KDE-Shortcuts=Meta+Alt+W/L/B`) and Arabic names |
| `/usr/lib/systemd/user/andalus-desktop.service` | the resident instance (`--daemon`) |
| `/usr/share/andalus-studio/layouts.toml` | the eight layouts |
| `/usr/share/andalus-studio/overlays/`, `bar-overlays/` | the preview layers of the layouts and taskbars |
| `/usr/share/fonts/andalus-studio/` | the layouts' display fonts (SIL OFL 1.1, licences in `/usr/share/licenses/andalus-studio/`): Smooch (Signature, Script), FN Octahedron and Poppins (Horizon), Outfit (Script), Kitab (Quran) |
| `/usr/share/fontconfig/conf.avail/61-andalus-display-fonts.conf` | no synthetic bold on the layouts' thin faces (enabled through `conf.default`) |
| `/usr/share/icons/hicolor/…/andalus-desktop.svg` | the icon (scalable, 16/24/32 px, symbolic) |

The app reads `/usr/share/andalus-studio` only where you have no own copy:
`~/.config/desktop-layouts/layouts.toml` and `~/.local/share/andalus-desktop/{overlays,bar-overlays}/`
win. To edit the layouts, copy the package's `layouts.toml` there.

## Files

| Repo path | Installed to (repository install) | What |
|---|---|---|
| `apps/andalus-desktop/` | `~/.local/bin/andalus-desktop` | the app: Rust source, `Cargo.toml`, `Cargo.lock` |
| `dotfiles/.config/desktop-layouts/layouts.toml` | `~/.config/desktop-layouts/layouts.toml` | every layout: widgets, boxes, settings, plugin settings |
| `dotfiles/.local/share/applications/andalus-desktop.desktop` | `~/.local/share/applications/` | visible launcher entry |
| `dotfiles/.local/share/applications/andalus-desktop-{wallpapers,layouts,bars}.desktop` | same | hidden launchers that carry the global shortcuts |
| `dotfiles/.config/systemd/user/andalus-desktop.service` | `~/.config/systemd/user/` | resident instance at login (`--daemon`, no window, `Restart=on-failure`); enabled for `graphical-session.target` |
| `dotfiles/.local/share/andalus-desktop/overlays/*.png` | `~/.local/share/andalus-desktop/overlays/` | transparent widget layer of each layout (Layouts tab) |
| `data/bars/*.toml` | built into the binary | the six taskbar presets (Noctalia `[bar…]` tables) |
| `dotfiles/.local/share/andalus-desktop/bar-overlays/*.png` | `~/.local/share/andalus-desktop/bar-overlays/` | transparent bar layer of each taskbar preset (Taskbars tab) |
| `scripts/capture-layout-previews.py` | — | re-creates the overlays and the docs images (`--bars`: the taskbar ones) |
| `scripts/install-andalus-desktop.sh` | — | builds and installs everything above, fits the layouts to the primary output, enables every plugin once, indexes wallpapers, applies `clean` |
| `scripts/apply-shortcuts.py` | — | binds Win+Alt+W / L / B / E, unbinds Noctalia's wallpaper launcher, clears the conflicting KDE action |
| `dotfiles/.local/share/fonts/andalus/` | `~/.local/share/fonts/andalus/` | the layouts' display fonts (SIL OFL 1.1, each with its licence): Smooch, FN Octahedron, Poppins, Outfit, Kitab |
| `dotfiles/.config/fontconfig/conf.d/61-andalus-display-fonts.conf` | `~/.config/fontconfig/conf.d/` | Noctalia's clock always asks for bold; this keeps Smooch and the thin faces of Noto Serif Display, Fira Sans Compressed and Inter Display from being synthetically thickened |
| `dotfiles/.local/share/plasma/shells/org.kde.plasma.desktop.andalus/` | `~/.local/share/plasma/shells/` | the Andalus lock screen (see below) |
| `dotfiles/.config/systemd/user/plasma-kwin_wayland.service.d/andalus-lock.conf` | `~/.config/systemd/user/plasma-kwin_wayland.service.d/` | selects it for the screen locker only |

The app's own data:

| Path | What |
|---|---|
| `~/.cache/andalus-desktop/thumbs/*.jpg`, `index.json` | 960x540 thumbnails and colour tags (≈ 50 MB for 600 images; safe to delete, it is rebuilt) |
| `~/.local/state/andalus-desktop/favorites.json` | favourites |
| `~/.local/state/andalus-desktop/ui.json` | last view, filter, folder, wallpaper |
| `~/.local/state/desktop-layouts/current` | current layout id |
| `~/.config/andalus-desktop/settings.json` | transition and automatic-change settings |
| `~/.config/andalus-desktop/screens.json` | choices of single screens (only when there are some) |
| `~/.local/state/andalus-desktop/auto.json` | time of the last wallpaper / layout change (the timer counts from it) |
| `~/.config/andalus-desktop/page.toml`, `pages/` | your own pages; removed ones in `pages/removed/` (see *My page*) |
| `~/.local/state/andalus-desktop/todo.json` | which tasks of the *To do* widgets are ticked |
| `~/.local/share/andalus-desktop/pictures/` | pictures that came inside a page someone shared |
| `~/.cache/andalus-desktop/layout-cards/` | layout cards for the current wallpaper |

Version 0.1 had a slideshow systemd timer (`andalus-slideshow.timer`). It is removed
automatically on first start; if it was on, the setting becomes "every 20 minutes".

Environment overrides:

- `ANDALUS_WALLPAPERS` sets the library root. The default is `~/Pictures/Wallpapers`: files at
  the root plus one level of folders, and each folder becomes a filter.
- `DESKTOP_LAYOUTS` sets the layouts file.
- `ANDALUS_STUDIO_DATA` replaces `/usr/share/andalus-studio` (the package's defaults).
- `ANDALUS_PACE=0…3` holds one of the picture steps of "Smooth on every machine" (for tests).
- `ANDALUS_TRACE=1` (on the resident instance) logs every transition's frame times and stutters
  (`trace: DP-1: … median 5.56 ms, late anim@73:16.9`); `ANDALUS_DEMO=grow|peek` runs the card-grow
  or the peek 1.5 s after the picker opens. Both are for testing and screenshots.

## How it works

**Window.** A `gtk4-layer-shell` surface:

- on the overlay layer, anchored to all edges;
- exclusive keyboard focus;
- namespace `andalus-desktop`.

KWin supports `zwlr_layer_shell_v1`. The cards are drawn by one custom widget (`carousel.rs`):

- Each card is a parallelogram: the texture scaled to cover, cut by masks at the slanted ends.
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
- **Colour tags** are computed in OKLab / OKLCh, where equal steps look equal and the hue does not
  drift with lightness (HSV tagged dark, cool shadows "blue": 401 of 639 wallpapers were blue).
  The thumbnail is reduced to 96x54 and every pixel counts by the **area** it covers (vividness
  only softens the weight), so a small saturated sun, logo or anime accent no longer outvotes a
  large sky. Near-black and near-white pixels are ignored; a pixel counts as coloured in
  proportion to its chroma above grey. Hue sectors follow how colours are named: dark wine is red
  but light rose is pink, terracotta, rust, beige and sand are orange, dark yellow is olive (green)
  or brown (orange), magenta is pink. The largest coloured area is the colour, a second one when it
  is nearly as large; muted pictures also get "mono". Pictures with little coloured area are
  "mono", plus an accent covering at least 6% of the picture, or plus a coherent warm/green tint
  (a foggy forest, rocks in shade); a strong tint becomes the colour. Cool blue-violet tints never
  count, so dark Nord / Catppuccin backgrounds and cool photo shadows stay grey. Checked against
  hand labels of a 639-image library: wrong main colour in 16 images (2.5%), against 168 with index
  version 4 and 49 with version 5. Index version 6: an older index is recomputed from its existing
  thumbnails (under a second for 639 images).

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
4. **Warm-up:** the surface is shown invisibly for 5 frames. A new surface gets its first 3-4
   frames at 60 Hz and the textures are uploaded to the GPU on the first frame. Both would
   otherwise stutter at the start.
5. The surface fades in (0.24 s) with the old wallpaper.
6. The new image is revealed with a GPU mask (gsk masks, gradients and one path per frame:
   blinds and tiles are a single path, as separate fills halved the frame rate).
7. **Only then** the real wallpaper is switched. Plasma decodes it and cross-fades (1 s), and
   Noctalia and the apps recolour. That busy moment happens behind a still image, not during the
   effect (switching earlier caused the stutters in the middle).
8. The surface holds until Plasma is done: 250 ms + 1.3 × our own decode time of the image +
   1 s + 350 ms (≈ 1.7 s; more for a large PNG). A fixed wait let big images finish their own
   fade after ours (a second fade at the end). Then it fades out (0.42 s) and is destroyed.

Measured on this machine (`ANDALUS_TRACE=1`, 180 Hz): before, 3-4 dropped frames at the start
of every effect, blinds at half rate, and scattered drops in the middle. After, a steady
5.56 ms per frame through 9 effects in a row.

**Card grows into the wallpaper** (`stage.rs`, `transition::cover`). On Enter the picker
animates the focused card to full screen (0.68 s). Its bounding box grows to the screen, the
slant goes to zero and the rest of the UI fades out. The image is the focused wallpaper at
screen size, decoded in the background while browsing (200 ms after the focus stops).

The picker then hands over:

1. The same image is put on the bottom-layer surface, without an effect.
2. Once it is on screen, the picker fades out over 0.26 s, revealing the windows over the new
   wallpaper.
3. The real wallpaper is switched under the surface, which fades out when Plasma is done.

Space applies with the normal effect and keeps the picker open.

**Picker backdrop and peek** (`stage.rs`):

- **Live preview (Wallpapers tab):** the backdrop opens on the wallpaper that is on the desktop
  now and then follows the focused card: after a 150 ms pause (fast scrolling does not cross-fade
  through every card), from the card's thumbnail, with the two neighbours on each side decoded
  ahead. Only the picker's own backdrop changes. The real wallpaper, Noctalia's colour theme
  (Material You), the lock screen and the history change on **Enter**/**Space** only, so **Esc**,
  a click outside, closing it from the shortcut, or a crash leave the desktop exactly as it was:
  there is nothing to restore. (Switching Plasma's real wallpaper per card was not done: the
  picker covers the screen, so it would not be seen, and every switch would make Plasma decode and
  cross-fade a full image and Noctalia re-theme.) The preview is never saved as the persisted
  "last desktop backdrop".
- **Backdrop:** on the Wallpapers tab, the focused wallpaper (above); on the Layouts
  and Taskbars tabs, the focused card. The picture is shrunk to 320x180, blurred on a worker thread
  (sigma 6, so it stays recognisable), scaled up by the GPU and cross-faded over 0.32 s when it
  changes. It is dimmed by its own brightness (a near-black layer of 12-55 %: bright pictures
  more, dark ones hardly at all), a little more behind the toolbar and the caption, with a light
  vignette and a faint film grain against banding.
- **Peek (hold P):** draws the screen-size image above the UI, fading in over 0.22 s.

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
  the layout names. Horizon (`mond`) keeps its look in plugin settings. Everything else (wallpaper, theme,
  pinned apps) is untouched.
- Each write is staged next to the file, checked with `noctalia config validate`, then renamed
  over it atomically. If validation fails, nothing changes.
- Coordinates in `layouts.toml` are centres (`cx`, `cy`) and boxes (`w`, `h`) on a 2560x1440
  canvas, scaled to `width`/`height` at the top of the file. `output = "auto"` and
  `width`/`height = 0` (the defaults) take every screen with its own connector and logical size, so
  the same file works on any machine; set a connector (e.g. `"DP-3"`) to keep to that one.
- Widget ids are reused across layouts (`time`, `date`, `media`), so Noctalia keeps widget
  instances where it can.

**Music visual** (`visual.rs`, `audio.rs`, `mpris.rs`). A layout with `visual = "music"` makes
the resident instance draw a full-screen surface on the bottom layer: under the windows and the
bar, and clicks pass through it.
The design follows two community favourites, Apple Music's full-screen album-art background and
ridgeline ("Unknown Pleasures") visualizers:

- **What is playing** is read every 1.2 s from any MPRIS player (title, artist, `mpris:artUrl`).
  Only local art files are used (Brave/Chromium write them to `/tmp`). Nothing is downloaded;
  without art, the wallpaper is used.
- **Sound** is captured only while something plays: `pw-record` on the default output's monitor
  (`stream.capture.sink=true`, raw f32 to a pipe), analysed in memory (2048-point FFT every
  10.7 ms, 48 log bands 40 Hz-12 kHz, slow automatic gain). Nothing is stored or sent.
- **Aura:** the art, blurred and saturated once per track, as four soft copies turning slowly in
  the lower part of the screen (at most 30 % opacity; bass adds +5 % and +2 % size, with a 0.9 s
  release, so it never flashes; mids speed the rotation up to 1.4x).
- **Silk:** 7 lines, 1840 px wide. The newest is the live spectrum (mirrored, bass in the middle,
  ends tapered flat). Every 90 ms it moves one line up and fades. Colour: the art's most
  chromatic hue, lightened, cross-faded over 1.2 s.
- Fades in over 1 s, out over 4 s, then stops drawing and stops capturing. About 9 % of one core
  while playing (60 frames a second), nothing while idle.
- `ANDALUS_VISUAL_DEMO=1` on a test instance shows it with a synthetic signal (no sound needed),
  and makes the clock's "minute" change every 4 s.

Per layout, `visual` is `"music"` (everything), `"silk"` (the lines only), `"bars"` (rounded
spectrum bars) or a table that starts from one of them and overrides parts (design units, the
2560x1440 canvas): `visual = { style = "bars", y = 1250, width = 1000, amplitude = 210 }`.
Also: `aura`, `title`, `clock`, `bars` (true/false), `lines`, `cx`, `clock_y`.

**Side card** (`card.rs`, `sysstat.rs`). Horizon and Resonance have a card in the bottom-left
corner, drawn by Andalus Studio on the layout's visual surface (`visual = { …, card = "music" }`;
`card_style`, `card_cx`, `card_cy`, `card_w`, `card_h` in design units). It replaces Horizon's
media-player widget, which showed whatever played, a YouTube video included. Community rices
(Plasma, Rainmeter, Noctalia) fill such a corner with weather, an agenda, system stats or a
now-playing card. Weather needs a location (Noctalia's `[location]` is empty here, and auto-locate
asks a web service), the calendar has no event source, so the card shows what is always there:

- **System** (`card = "system"`): CPU, GPU and memory load, CPU and GPU temperature, uptime. Read
  from `/proc/stat`, `/proc/meminfo`, `/sys/class/drm/card*/device/gpu_busy_percent` and the
  hwmon sensors (`k10temp`/`zenpower`/`coretemp`, `amdgpu`) every 2 s; nothing is run or sent.
- **Music** (`card = "music"`, the default of both layouts): the system card, and while **music**
  plays the song instead: album art (local files only, as for the aura), title, artist, progress.
  Music = a music player, or a music site in a browser (YouTube Music, Spotify, SoundCloud,
  Deezer, Apple Music, Tidal, Bandcamp); a plain YouTube tab or a film in mpv/VLC is not
  (`mpris::looks_like_music`). The two cross-fade over 0.6 s.

Looks: **calm** (Horizon) is a glass card like Noctalia's calendar on the other side (the theme's
surface colour at 58 %, radius 24, Inter Display, thin accent meters). **eq** (Resonance) is smoked
glass with level bars standing like a spectrum in the album colour, the serif italic title, a small
live spectrum and the progress; Resonance leaves its centred title out while the card shows the
song. Settings › General › *Side card on Horizon and Resonance*: as the layout does / the system and
the song / the system only / nothing (`settings.json` `side_card`). While idle the card is redrawn
every 2 s (the rest of the surface stays still).

**Second card** (`card.rs` `draw2`, `sound.rs`, `sysstat.rs`; added after 0.7.3). Three layouts get a
second element drawn on the same surface, in the same glass and type, where it balances the first
(`visual = { …, card2 = "…", card2_style, card2_cx, card2_cy, card2_w, card2_h, card2_color }`).
A media player used to stand in two of these places; it also showed YouTube videos, and it was
empty most of the time. Each one now shows something that is always there and works offline:

- **Sound** (Resonance, bottom right, the mirror of the side card): where the sound goes and how
  loud. The default output's short name in the serif italic of the track title ("Studio
  Headphones"), how it is connected (USB, Bluetooth, HDMI, built-in) and, while the device is open, the
  format it runs at (`OUTPUT · 48 kHz · 24-BIT`); a wedge of 24 rising bars lit up to the volume in
  the album colour (grey when muted); the volume and the microphone (`OFF` when muted). Read with
  `wpctl get-volume` / `wpctl inspect` and `/proc/asound/card*/pcm*p/sub0/hw_params`; nothing is
  changed. A music layout is where the output matters: which headset, how loud, is the mic open.
- **Storage** (Vantage, bottom left, the mirror of the calendar): the pills above show the load,
  the card shows what they do not: each drive (one per device, `/` = System, `/home` = Home, else
  the mount's name, at most 3, no EFI/snaps) with used / size and a meter that turns warm above
  90 %, and the network the default route goes through (Wi-Fi / Ethernet / offline) with its
  download and upload rate. `statvfs`, `/proc/mounts`, `/proc/net/route`, `/proc/net/dev`.
- **The day** (Script, under the clock, frameless): the layout is a typographic one (a hand-written
  weekday across a bold clock), so its addition is written too: a greeting in the same Smooch
  and teal (`Good morning` 5-11 h, `Good afternoon` 12-16 h, `Good evening` 17-21 h, else
  `Good night`), the day as a fine line from midnight to midnight with hour ticks (06, 12, 18), the
  hours gone inked in the teal and a dot at now, and under it `WEEK 52 · DAY 356 OF 365` and
  `7 H 12 MIN LEFT TODAY`.

Layouts with only cards (`style = "plain"`) draw no clock, aura or lines and never capture sound.
Settings › General › *Second card on Resonance, Vantage and Script*: as the layout does / nothing
(`settings.json` `second_card`).

**Display fonts** (fixed after 0.7.3). Horizon's weekday is FN Octahedron and its date and time
Poppins, Script's clock Outfit, Quran's ayah Kitab: fonts that come inside their Noctalia plugins,
which register them in Noctalia's own process at run time (`noctalia.loadFont`, fontconfig
"application fonts"); nothing else on the system knows these families. When that registration
is gone, the plugin asks for "FN OCTAHEDRON" by name and fontconfig falls back to the generic
sans-serif: with Andalus Center's Arabic font rule (`55-andalus-arabic.conf`, Noto Naskh Arabic
first for sans-serif) and a new interface font (Noctalia's live font swap rebuilds its font
cache) this showed after the font settings arrived: the user's running Noctalia showed Horizon
with neither Octahedron nor Poppins open, the weekday in a plain face. (A headless session did not
lose them, so the exact trigger is not certain.) The fix does not depend on the trigger: Andalus
Studio now installs these fonts (`/usr/share/fonts/andalus-studio/`, or
`~/.local/share/fonts/andalus/` from the repository), so the families resolve by name whatever
happens to the plugin's registration and whatever the global font settings are. A running Noctalia
picks them up at its next start (log out and in once).

The desktop's own text is always English, left to right, with Western digits: the side card, the
Resonance clock and its date (`MONDAY · 21 DECEMBER` from fixed English names, not the session's
`LC_TIME`). Andalus Center's language only changes the app windows (0.7.2 showed the card in
Arabic when Andalus Center was set to Arabic). Noctalia's own widgets (the calendar, the Horizon
clock plugin) format dates with the session locale: the calendar's top line is Noctalia's
`[shell] date_format = "%A, %x"`, "Monday, 12/21/2026" with `en_US`; with a Malaysian `LC_TIME`
`%x` already holds the weekday, so it reads "Isnin, Isnin 21 Dis 2026".

**Liquid-glass clock** (`glassclock.rs`), after the iOS 26 lock-screen glass clock and the
watchOS 26 Flow face; the digit change follows Fliqlo's idea that each minute is an event. It is
Inter Display Bold at 330 px with tabular digits and its own round colon. The glyphs are a mask
for the glass:

- the wallpaper behind it, blurred and scaled 1.07x around the clock (refraction), lightly tinted
  with the album colour;
- 10 offset copies form the extruded side, with a far and a near contact shadow;
- lit top-left and shaded bottom-right inner edges, and a light sweep.

The settled clock is rendered once (per minute, wallpaper or colour) into a texture; while music
plays, that texture breathes with the bass and drifts slowly, the colon beats each second and the
accent glow swells. Only the half-second digit change is drawn from the glyphs. (Drawing the
glyphs at a bass-driven scale every frame made GSK rasterise them at a new size each frame: about
10 % of a core and a glyph cache that grew by ~2 MB/s.) Idle, it is still and is only redrawn
when the minute changes. A true perspective tilt was tried and dropped: GTK's renderer left hairlines at
the edges of its offscreen buffers.

**Single instance.** GApplication `org.andalus.Desktop` over D-Bus. A second invocation is
forwarded to the resident process and toggles it.

## Taskbars

![The six taskbars](images/bars/overview.jpg)

| Preset | Look |
|---|---|
| **Glass Pill** | the default: a floating glass pill at the bottom, capsules grouped by role (launcher + wallpapers + CPU · media · apps · tray · keyboard/network/bluetooth/volume · clock · control center); hides until the pointer reaches the edge |
| **Islands** | an invisible 44 px bar along the bottom (up to 0.7.0: the top) holding content-sized glass islands: tools and performance (launcher, wallpapers, CPU, media) · apps · status (tray, keyboard, network, bluetooth, volume, notifications) · an accent pill with the clock and control center. Clicks between the islands reach the windows below. The tray's drawer (the apps running in the background) opens as a floating island of its own (see below) |
| **Centered** | Windows 11: a flat full-width 48 px bar at the bottom; CPU + media on the left, start + apps in the middle, two-line clock on the right |
| **Cupertino** | macOS: a 32 px translucent menu bar on top (start, the focused app, status, clock) and Noctalia's magnifying dock at the bottom, always shown, with your pinned apps and the open ones (dots under running apps) |
| **Minimal** | a 30 px solid strip on top: workspaces, the time, a few status icons |
| **Side Rail** | a floating vertical glass rail on the left or right edge (taskbar settings › Side Rail edge); hides until needed |

**Taskbar settings** (gear → Taskbar, EN/AR): how the taskbar behaves, the same for every style
(before, each style decided: Glass Pill and Side Rail hid themselves, the others never did). Each
choice starts at "As the taskbar style does" (nothing changes); a change is saved in
`settings.json` (`taskbar`) and the taskbar in use is re-applied at once. Only what Noctalia 5.8
supports (its `bar` schema):

| Setting | Noctalia keys |
|---|---|
| When windows are open: always visible / hide while windows are open (shown on an empty desktop) / always hide until needed | `auto_hide`, `smart_auto_hide` (bar and dock) |
| Room for windows (visible bar): windows stop at it / go under it | `reserve_space` |
| Hiding: at once / after a moment / after a second | `auto_hide_delay_ms` |
| Make room for it only while it is shown | `auto_hide_reserve_space` |
| Show it for a moment when switching desktops | `show_on_workspace_switch` |
| Keep it above full-screen apps | `layer = "overlay"` |
| Position: bottom / top / left / right | `position` |
| Size: compact / large | `scale` × 0.88 / 1.15 |
| Shape: floating (away from the edge) / attached to the edge | `margin_edge`, `margin_ends`, `radius` |
| Background: solid / 85 / 70 / 50 % | `background_opacity` (Islands keeps its invisible bar) |
| Screens: every screen / the main screen only | `[bar.<name>.monitor."<connector>"] enabled = false` |
| Side Rail edge: left (default) / right (only the Side Rail style; a Position choice wins) | `position` of `[bar.rail]` |

The same settings from the command line:

```text
andalus-desktop bar tune position=left size=large [--screen <name|number|main|all>] [--dry-run]
```

Keys and values are those of `taskbar` in `settings.json`, with `style` for "as the taskbar style
does" (`bar tune` alone lists them): `position`, `visibility`, `size`, `shape`, `space`, `opacity`,
`delay_ms`, `reserve_while_shown`, `show_on_workspace_switch`, `above_fullscreen`, `screens`,
`rail_side`. An unknown key or value ends with an error and changes nothing. Only the keys named are
written, under a lock, into the file as it is at that moment, and the settings page of the running
app follows the file; it writes the same way, so neither undoes the other. With `--screen` the
values are kept for that screen (`screens.json`) over the shared ones; setting a key for all
screens again clears it there.

**Islands' tray drawer** (fixed after 0.7.3). Noctalia's tray drawer is by default *attached*: a
panel that grows out of the bar's edge, in the bar's colour, with flared corners where it meets the
bar. On Islands the bar itself is invisible, so the drawer showed as a tab in another colour
(the panel colour, not the islands' `surface_container`), flat and cut off where it met the
invisible bar, next to the island it belongs to. The preset now has its own tray widget
(`[widget.isl-tray]`, `type = "tray"`) with `detached_panel = true` (a floating, rounded,
bordered panel above the button, in the same glass as the islands), 4 columns and 24 px icons;
the shared `[widget.tray]` of the other styles is untouched. Noctalia keeps pins per tray widget,
so applying Islands copies the apps pinned on the shared tray (Noctalia's state file first, then
the config) into it; pins made on the island's tray are saved by Noctalia and win.

**Cupertino's dock** (fixed after 0.7.0). It did not show reliably and never showed pinned apps:

- the preset had the dock on `auto_hide = true`, so it hid and only came back when the pointer was
  held at the very bottom edge (`auto_hide_reveal_delay_ms`), and with windows open it looked
  missing;
- Noctalia keeps the dock's pinned list (`[dock] pinned`, desktop entry ids) apart from the
  taskbar's (`[widget.taskbar] pinned`, which Noctalia saves in `~/.local/state/noctalia/settings.toml`),
  and the dock's starts empty.

Now the dock stays on screen (`auto_hide = false`, `reserve_space = true`, `show_running = true`;
the "When windows are open" setting still applies to it), and applying the preset copies the
taskbar's pinned apps (state file first, else the config) into `[dock] pinned`. Pins made on the
dock itself are saved by Noctalia in its state file, which wins over the config. Checked in the
VM: pinned (Thunar, Dolphin, Brave) and open apps (Kate, Ghostty, with dots).

A hidden taskbar comes back when the pointer touches its edge (Noctalia's own reveal). Every
combination of the six styles was checked with `noctalia config validate`.

How switching works (`src/bars.rs`):

- Only the bar part of `~/.config/noctalia/config.toml` changes: every `[bar…]` table, the
  `[widget.<preset>-…]` tables the presets define (`win-clock`, `mac-menu`, …), and `[dock]`, which
  only Cupertino turns on. The rest of the file, comments included, stays as it is.
- The preset goes at the end of the file between `# >>> andalus-desktop taskbar: <id>` and
  `# <<< andalus-desktop taskbar`, so the next switch replaces exactly that block.
- The new file is checked with `noctalia config validate` first; an error, or a warning about the
  bar or dock, leaves the config untouched and shows a notification. Then Noctalia reloads it.
- The config from before the first switch is kept in
  `~/.local/state/andalus-desktop/noctalia-config.before-bars.toml`, the one before the last
  switch in `noctalia-config.prev.toml`. Switching back to Glass Pill gives the same settings as
  this repo's `config.toml`.
- Noctalia anchors every bar to both ends of its edge (centred, `margin_ends` on each side), so
  islands are one transparent bar with a capsule group per island, not several bars.
- Stock KWin gives Noctalia surfaces little or no blur, so the glass comes from opacity, borders
  and shadows.
- The cards: each preset's bar layer (`bar-overlays/<id>.png`, captured on an empty desktop with
  auto-hide off and without the media and window-title widgets) drawn over the current
  wallpaper. The Taskbars tab draws upright, rounded 16:9 cards (not slanted), each a whole
  miniature screen, so a bar is seen where it really sits.
  Re-capture: `python3 scripts/capture-layout-previews.py --bars --repo` (about 50 s; windows are
  minimized and the wallpaper flashes black/white, then everything is restored).

## Lock screen (Andalus)

KDE's own lock screen stays: it is the one that is safe with KWin, and Noctalia's needs
ext-session-lock, which KWin lacks. Only its look changes:

- The **Mond clock**: the weekday in FN Octahedron, letter-spaced; the date and `- HH:MM -` in
  Poppins. The fonts are bundled in the package (`fonts/`, SIL OFL 1.1, licences included).
- **Locking:** the weekday "tracks in" (its letter spacing closes from wide to Mond's while it
  fades in), then the date and the time rise into place.
- **Idle** (before you touch anything): only the clock, large and centred, over the wallpaper with
  a soft vignette.
- **Prompt** (any key or click): the wallpaper blurs and dims (frosted glass). The clock rises and
  shrinks to the top. The avatar rises and grows into place, then the field follows. The avatar appears in a 120 px circle with a fine light ring and a soft
  shadow, with your name in Inter Display.
- **Password:** a glass pill. Each typed character appears as a dot that pops in. While the
  password is checked the dots breathe. A wrong password tints the pill's edge red and shakes the
  block. Caps Lock shows in amber, errors in soft red.
- Sleep and Switch User are small round glass buttons (name on hover).
- The wallpaper is the desktop's (`Use the same wallpaper on the lock screen` in the settings).

How it is wired, so that only the lock screen is affected:

- `kscreenlocker_greet` loads `lockscreen/LockScreen.qml` from a *Plasma/Shell* package. It reads
  the package id from `plasmashellrc [Shell] ShellPackage`, else from `$PLASMA_DEFAULT_SHELL`,
  else it uses `org.kde.plasma.desktop`. Look-and-Feel packages are not used for this.
- Our package `org.kde.plasma.desktop.andalus` contains only `contents/lockscreen/` and declares
  `X-Plasma-FallbackPackage: org.kde.plasma.desktop`.
- The variable is set **only in KWin's unit**
  (`plasma-kwin_wayland.service.d/andalus-lock.conf`). KWin passes its environment to the
  greeter.
- plasmashell is a separate unit and never sees the variable, so the desktop shell is untouched.
- Never set `ShellPackage` in plasmashellrc. plasmashell would then load this package as the
  desktop.
- The QML is KDE's stock 6.8.4 lock screen. Authentication code (the authenticator, PAM and
  password wiring) is unchanged. The visual edits are:
  - `LockScreenUi.qml`: `MondClock` with its idle/prompt positions; `AndalusFader`;
    `AndalusActionButton`.
  - `MainBlock.qml`: the field's look, the dots and the failure tint.
  - `Andalus*.qml`: copies of Breeze's `WallpaperFader`, `SessionManagementScreen`, `UserList`
    and `UserDelegate`, restyled, plus a new small action button.

It takes effect at the **next login**: KWin reads its environment when the session starts. To
check, lock once and run
`journalctl --user -b -t kscreenlocker_greet | grep -o 'shells/[^/]*' | tail -1`: it should say
`shells/org.kde.plasma.desktop.andalus`.

Test without locking (a normal window; real PAM, closes when unlocked):

```bash
/usr/lib/kscreenlocker_greet --testing --shell org.kde.plasma.desktop.andalus
```

Risks and recovery:

- If the QML fails to load (for example after a Plasma update), the greeter shows KDE's plain
  fallback lock screen. Unlocking still works there.
- After a Plasma update, compare the copy with the stock files:
  `diff -r /usr/share/plasma/shells/org.kde.plasma.desktop/contents/lockscreen ~/.local/share/plasma/shells/org.kde.plasma.desktop.andalus/contents/lockscreen`.
  Then re-copy the stock files and re-apply the two edits.
- The installer only installs it on kscreenlocker 6.8.
- If a lock screen ever cannot be unlocked: press Ctrl+Alt+F3, log in, and run
  `loginctl unlock-sessions`.
- Undo:

  ```bash
  rm ~/.config/systemd/user/plasma-kwin_wayland.service.d/andalus-lock.conf; systemctl --user daemon-reload
  ```

  Then log out and in. Deleting the package alone also brings the stock lock screen back.

The login screen (Plasma Login Manager) is system-wide and has no QML theming. System Settings
→ Login Screen → *Apply Plasma Settings* copies the wallpaper there (asks for the password).

## My page: your own widgets

The first card of the Layouts tab is an empty page of your own. **Widgets** in the toolbar (key 4),
`e` on that card, Win+Alt+E or `andalus-desktop widgets` open the arranging screen. The presets are
never changed; *Start from a copy of a layout* puts a copy of one on your page.

| Action | How |
|---|---|
| add | click a widget in the list (it takes a free place), or drag it out |
| move | drag, arrow keys (Shift: larger steps); edges and middles meet lines, Alt places freely |
| size | drag a corner; most widgets keep their shape |
| options | click a widget: the list turns into its options, in four parts: Content, Text, Colours, Background |
| one more / remove / order | Ctrl+D / Delete / Page Up, Page Down |
| the widget underneath | click again on the same place; Ctrl+Tab goes round all of them |
| undo / redo | Ctrl+Z / Ctrl+Shift+Z |
| keep and show | **Done** or Ctrl+Enter; Esc asks before it drops changes |

With several screens one page serves them all, and each screen can have a page of its own.

**The look of a widget.** Every widget has the same choices, as far as they mean something for it (`look.rs`):

| Part | Choices |
|---|---|
| Text | font, thickness, size, place, digits (123 / ١٢٣), language, shadow |
| Colours | the text, and what stands out: from a row of colours, or one's own by three sliders or its number |
| Background | none, faint, glass, light, white, dark, black, or a colour of one's own; how solid; corners; edge |

A colour nobody chose follows the background: words turn dark on a light one, and are at least 4.5 : 1 clear
on every new background. A chosen colour is left alone. *This font / These colours / This background for
all widgets* does the same to all widgets of the page, in one step that Ctrl+Z takes back. Choices that
do nothing at the moment (corners without a background) are there but cannot be used. A page saved before 0.21 looks as
it did, except where words or lines could hardly be seen, mostly in the light theme.

**Day of the month, Hijri date, prayer times, time gone by, your words, your apps, pictures in turn:**

- *Hijri date* (and *Calendar* in the date): the Umm al-Qura calendar from a table, 1356 to 1500 (`hijri.rs`), with a
  shift of up to two days for where the month began on another one. Outside the table it says so.
- *Prayer times* are computed here (`prayer.rs`), for a city of the world clock's list, by the method that is named in
  the options (Umm al-Qura, Muslim World League, Egypt, Karachi, ISNA, Kuwait, Qatar) and the Asr that was chosen. No
  network, no place is read. Compared with aladhan.com in six cities on days of all seasons: within 1.5 minutes, its
  Asr near the equinox within 2.5. A mosque's own table can differ by some minutes.
- *Your apps* starts what is clicked in a scope of its own, by the name of its desktop file only.
- *Your words* are what is written in the options, one on each line; none come with it. *Pictures in turn* shows a folder.
- *Verse of the Quran*, *Clear clock* and *Spaced weekday* are drawn by the Studio too (`ayah.rs`, `more.rs`). The verse is
  asked for at `api.alquran.cloud`, as Noctalia's plugin does: the number of a verse is sent and nothing else, only while the widget is on
  the desktop, and what came is kept. Without a network the last ones stay.

**Several pages.** The button with the page's name, at the top of the arranging screen, opens *Your
pages*: make, rename, duplicate, switch, remove. Removing asks first and keeps the page under *Removed
pages*, from where it can be brought back; the last page cannot be removed. In the Layouts tab all of
them share the first card: their names stand under it (click, or ↑ ↓). Next/previous layout, the choice
for one screen and the automatic change treat each page as a layout.

**Sharing a page.** In *Your pages* a page can be saved as one file (`….andalus.toml`) and such a file
opened. Saving lists the texts inside (notes, tasks), which can be left out; your pictures
go along only if you tick them, and their paths never do. Opening shows a preview, what it brings and what
is missing here before anything changes, and always adds a new page. The file is read as a stranger's:
only known widgets and options, at most 60 widgets, 12 pictures and 12 MB, numbers held to
their limits, no commands, paths or addresses. Settings of Noctalia's plugins do not travel. The same in a
terminal:

```bash
andalus-desktop page list
andalus-desktop page export mine page.andalus.toml [--without-texts] [--with-pictures]
andalus-desktop page import page.andalus.toml          # shows what is in it
andalus-desktop page import page.andalus.toml --add    # adds it as a new page
```

**To do, battery, world clock.** Tasks are written in the options, one on each line; a click on the
desktop ticks one (with the keyboard: in the options). A tick belongs to the task's words, so changing
the words clears it. The battery widget is offered only where there is a battery, and only reads it. The
world clock knows 85 cities and needs no network.

- **Files:** the first page is `~/.config/andalus-desktop/page.toml` (the one before: `page.toml.bak`), the
  others `pages/mine-N.toml` beside it, removed ones `pages/removed/`. Numbers are not used twice. A
  file that cannot be read is never written over: it is put aside as `….broken-N.toml` first.
- **Code:** `widgets.rs` (one table of widgets and how each is drawn), `desk.rs` (the surface on the
  desktop, drawn at most every 2 s; Dashboard's Top apps costs about 1.3 % of one core. It rests when
  KWin sends it no frames, but KWin 6.8 sends them to covered surfaces too, and tells scripts nothing
  that sets a see-through window apart from a solid one, so it does not rest behind windows), `feed.rs` (one thread reads what
  the shown widgets need), `procs.rs` (apps), `others.rs` (Noctalia's widgets, copies of presets),
  `arrange.rs` (the arranging screen), `page.rs` (the files), `share.rs` (a page as one file), `todo.rs` (ticks), `battery.rs`, `cities.rs`.
- **Top apps:** all processes of an app are counted as one, by its systemd scope, Steam game or Wine
  prefix. The card's load is the mean of a reading every 250 ms. The compositor does not let its
  graphics use be read, so *Desktop and system* gets what the other apps leave of the total. A click on a
  column sorts by it for five minutes. A click on an
  app opens a small panel (`appmenu.rs`): **Close** asks its windows to close, as their own ✕ does (an app without
  one gets a polite request to end), **Pause / Resume** (SIGSTOP / SIGCONT), and **Force close**, which asks once more. Esc, a click
  outside and ✕ leave it. Only the user's own processes that were counted for that app are reached, each by its
  pidfd and start time, never the desktop's own parts; *Desktop and system* cannot be pressed. NVIDIA cards are read with
  `nvidia-smi` and have not been tried yet.
- **Checking its look** (headless compositor): `andalus-desktop render-widgets all 2560x1440 out.png`,
  `andalus-desktop render-arrange 2560x1440 out.png`. `render-widgets all:white …` puts all of them on that
  background; `ANDALUS_ARRANGE_PART=text|colours|background` shows that part of the options. Two tests need a display
  that is not one's own desktop (`cargo test -p andalus-desktop -- --ignored <name>` in a headless compositor, one at a time):
  `every_choice_works_and_can_be_undone` presses every control of every widget, `everything_stays_in_its_box` draws
  each on every background, in both themes and languages, at its size and its smallest.

### Changing a ready-made layout

Every preset but Canvas can be changed for itself: **Change this layout** under its card (or `E`), Win+Alt+E while it
is on the desktop, or *Pages* in the arranging screen. Fonts, colours, sizes, places, widgets
taken off or put on. **Reset** (Ctrl+R) puts one back as the layout was made, **Reset the whole layout…**
all of it (it asks first), and what was taken off is listed with **Bring back**. A page of one's own has **Clear the page…**
instead, which asks too; there *Reset* gives the gallery's look and keeps what was written in it.
Until the screen is closed Ctrl+Z undoes any of them.

- **The original is never written to.** `edits.rs` keeps only the changes, in
  `~/.config/andalus-desktop/layouts/<id>.toml` (the one before: `.toml.bak`). Without the file the layout is as it
  was made. A widget that was not touched follows updates of the layout.
- A changed widget of Noctalia's is drawn by the Studio from then on; an untouched one stays as it is. So do
  the plugins' widgets (Horizon's weekday, Script's clock, Quran; `others.rs`, `twin`): the plugin draws them until
  something is changed, and again after Reset. Weather stays Noctalia's; its font, colour and card are handed on to it. What hangs on a widget goes with it: a gauge's label, Signature's dark copy.

### Fonts

Every widget with words has a **Font** list (`fonts.rs`): the looks it always had, then every installed font that has digits and letters,
the ones that suit a clock or a note first. Each name is written in its font, with "12:30" (and
"أبجد" where it has Arabic) beside it; type to search. 35 free fonts come with
the Studio (`data/fonts`, 14 of them with Arabic). All have a **Thickness**.
The page keeps the font's name (`font`, `weight` in the widget's settings); where it is not
installed, the widget's usual font is used.

### From the desktop's menu

Widgets are edited in one place. With the tweak *Refresh, and Edit widgets, on the desktop*
(`desktop-refresh`), right click on the desktop → **Edit widgets** opens the arranging screen; it
stands where Plasma has "Enter Edit Mode", and Plasma's mode does not come up first. When the
arranging screen opens, from there or from anywhere else, Plasma's Edit Mode and Noctalia's own
widget editor are closed.

Plasma's mode (to add Plasma widgets or panels) begins with **Plasma's own widgets and panels…** at
the foot of the arranging screen, each time anew; a button in it leads back. It shows a still picture
of our widgets: KWin hides everything but Plasma's desktop while it lasts, and any window that opens
ends it. How it works is at the head of `editmode.rs`. Without the Studio running, Plasma's own line
is in the menu. An update of Andalus reaches the desktop's copy at the next login.

## Adding or changing a layout

(For your own desktop use *My page*, or change a preset as above: this is for adding one.)

1. Copy a `[[layout]]` block in
   `~/.config/desktop-layouts/layouts.toml` and edit it. Give it a unique `id`.
2. To read exact positions made in Noctalia's editor (`noctalia msg desktop-widgets-toggle-edit`), run
   `awk '/^\[desktop_widgets/,0' ~/.local/state/noctalia/settings.toml`. The fields are `cx`, `cy`,
   `box_width`, `box_height`, `type` and `settings`.
3. Run `andalus-desktop layout set <id>`. The new layout appears in the Layouts tab in file order.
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
| `nirusaki/clearclock` | 1.2.2 | Script (`clearclock`) | runs its own `render.py` (Pillow) + `fc-match` | renders the clock image into its own cache; no network |
| `styrish/modernclock` | 1.0.2 | Horizon (`mond`) | bundled fonts | pure UI |
| `mezoahmedii/quranwidget` | 1.0.1 | Quran | HTTP GET `api.alquran.cloud` (ayah + tafsir); `xdg-open quran.com` on click | nothing personal is sent |

Up to 0.11 Dashboard used `yahya637/process-monitor`. The Studio takes its widget off the desktop and
stops it at the first start after the update (`layouts::retire`). The same for the widgets of Noctalia's that
Dashboard had up to 0.18: those an update leaves behind are known by their names, so anything put there by hand stays.

`[plugins].auto_update = "official"` is set in `~/.config/noctalia/config.toml`:

- Official plugins update by themselves.
- Community plugins, which run Python helpers, do not. To update them after reading the new code,
  run `noctalia msg plugins update community`.

`noctalia config validate` warns `plugin_settings.<id>: no loaded plugin` for a layout that is not
shown. This is expected: its settings stay stored for next time.

## Rebuild on a fresh install

The simplest way is the `andalus-studio` package (see [Install](#install)), or Andalus Center's
Andalus desktop, which sets up everything around it. By hand, from the repository, after Phase E
of `docs/01-build-guide.md` (Noctalia running in the Plasma session):

```bash
sudo pacman -S --needed rust gtk4 gtk4-layer-shell ttf-fira-sans python-numpy python-pillow
bash    "$REPO/scripts/install-andalus-desktop.sh"   # build (~1 min), install, layouts, overlays, plugins, index
python3 "$REPO/scripts/apply-shortcuts.py"          # Win+Alt+W / L / B / E
```

Built and tested with:

- rust 1.100.1;
- gtk4 4.24.2;
- gtk4-layer-shell 1.3.0;
- crates pinned by `Cargo.lock` (gtk4-rs 0.10, gtk4-layer-shell 0.6, image 0.25).

Other requirements:

- Script (`clearclock`) needs `python-pillow` (already pulled in by `kde-material-you-colors`).
- Fonts: Inter Display (`inter-font`) and Fira Sans Compressed (`ttf-fira-sans`), plus the fonts
  bundled with the plugins.
- Wallpapers: put your images in `~/Pictures/Wallpapers/<Folder>/` before running the installer,
  or run `andalus-desktop index` later.

Verify:

1. Win+Alt+W opens the overlay with slanted cards over your blurred wallpaper. Enter on a card changes the wallpaper and
   the theme colours.
2. Win+Alt+L shows your own page and eight layout cards drawn over the current wallpaper. Enter switches the
   desktop.
3. `andalus-desktop layout current` names the active layout.
4. On Clean or Lock Screen, `noctalia msg plugins list | grep ' enabled$'` shows no layout plugin.
5. `andalus-desktop wall random` changes the wallpaper with an animated effect (minimize windows
   to watch it).
