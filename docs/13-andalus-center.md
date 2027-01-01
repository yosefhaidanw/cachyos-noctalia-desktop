# 13 — Andalus Center: install and use

Andalus Center (مركز أندلس) sets up a fresh CachyOS (KDE Plasma edition), or another Arch system,
in one go: drivers, apps, gaming, system settings and, if you want, the Andalus desktop (Noctalia,
themes, Windows-style shortcuts, Andalus Studio with its layouts, taskbars and wallpapers).

**Safety:**

- It shows everything before it changes anything.
- It asks for your password once per run (paru asks again when there are AUR packages).
- It takes a snapshot first.
- It can undo the settings it changed.

How it works inside: [docs/10](10-andalus-platform-plan.md) (the plan),
[docs/11](11-andalus-core.md) (catalog, roles, profiles, tweaks, plans) and
[docs/12](12-andalus-helper.md) (the root helper, apply, undo).

## Install

Andalus Center is the package `andalus-center`. The wallpaper, layout and taskbar app, **Andalus
Studio**, is a separate package, `andalus-studio` ([docs/09](09-andalus-desktop.md)). The
Andalus desktop needs it: install both if you want that desktop. Both come from one PKGBUILD,
`packaging/arch/PKGBUILD` (pkgbase `andalus`).

**From a release.** Download the package files from the
[Releases](https://github.com/yosefhaidanw/cachyos-noctalia-desktop/releases) page, then:

```bash
sudo pacman -U andalus-center-*.pkg.tar.zst andalus-studio-*.pkg.tar.zst
```

Leave out `andalus-studio-*` if you only want the setup app.

**From source.** You need internet and the `base-devel` and `git` packages, which CachyOS has by
default:

```bash
git clone https://github.com/yosefhaidanw/cachyos-noctalia-desktop.git
```

```bash
cd cachyos-noctalia-desktop/packaging/arch && makepkg -si
```

`makepkg` builds both packages (a few minutes: it compiles the Rust code) and runs the tests.
Then it asks for your password and installs both. For one package only, run `makepkg -s` and
then `sudo pacman -U andalus-center-*.pkg.tar.zst`. The PKGBUILD builds what is on GitHub; for
your local clone, put `ANDALUS_SRC="git+file:///path/to/the/clone"` before `makepkg`. The packages
target `x86-64-v2` (any x86-64 CPU from about 2009 on), so they can be shared; `ANDALUS_CPU=native`
before `makepkg` builds them for this PC only.

`andalus-center` installs:

| Path | What |
|---|---|
| `/usr/bin/andalus-center` | the app (app id `org.andalus.Center`) |
| `/usr/bin/andalus` | the same engine on the command line |
| `/usr/lib/andalus/andalus-helper` | the part that changes the system, as root |
| `/usr/lib/andalus/andalus-keylight` | sets the colour of the keyboard's light, as root, and can do nothing else |
| `/usr/share/andalus/` | the catalog, tweaks, profiles, Arabic texts and desktop files (read-only) |
| `/usr/share/polkit-1/actions/org.andalus.center.policy` | the polkit action `org.andalus.center.apply` (the password prompt) |
| `/usr/share/polkit-1/actions/org.andalus.keylight.policy` | `org.andalus.center.keylight`: no password, only for the person at the PC ([docs/12](12-andalus-helper.md)) |

It depends on `ttf-ibm-plex`: the interface uses IBM Plex Sans and Plex Sans Arabic for all text,
whatever the desktop font is, IBM Plex Serif for English page titles and IBM Plex Mono for commands
and logs. `paru`, `flatpak`, `snapper`, `ufw`, `power-profiles-daemon`, `noctalia-shell` and
`andalus-studio` are optional; a plan adds paru and flatpak itself when it needs them.

To update later: install the newer release files the same way, or `git pull` in the clone and
`makepkg -si` again in `packaging/arch`. To remove it: `sudo pacman -R andalus-center`. The
changes it made stay; undo them first if you want them gone.

### Upgrade from 0.5

Up to 0.5, the setup app was called "Andalus Studio" and came as the package `andalus-studio`
(release v0.5.0), which also contained the wallpaper app. From 0.6:

| 0.5 | 0.6 |
|---|---|
| package `andalus-studio`: setup app + wallpaper app | package `andalus-center`: the setup app, `andalus`, the helper |
| | package `andalus-studio`: only the wallpaper app (Andalus Studio) |

`andalus-center` conflicts with `andalus-studio` older than 0.6, so install both new packages in
one command:

```bash
sudo pacman -U andalus-center-*.pkg.tar.zst andalus-studio-*.pkg.tar.zst
```

From source, `git pull` and `makepkg -si` do the same. Installing only the new `andalus-center`
makes pacman offer to remove the old `andalus-studio`, which takes the wallpaper app with it until
you install the new `andalus-studio`.

Your settings (`~/.config/andalus/`) and your run history with its undo journal
(`~/.local/state/andalus/`) stay where they were. If the Desktop page lists **Andalus Studio
app** as not applied, apply it once: the desktop then uses the package's launchers, user unit and
layouts, and the copies an earlier run put in your home folder are removed (backed up).

## The window's own looks

Light, dark, **Ember** (جمر), **Peridot** (زبرجد) or like the system: in Andalus settings, in the main menu and on the first
page of the setup. It is kept in `studio.json` (`appearance`: `light`, `dark`, `ember`, `peridot`,
`system`);
`ANDALUS_CENTER_SCHEME` stands in for it for one run. Nobody gets one of the two black looks
without choosing it, and they change nothing on the desktop: for libadwaita they are dark looks, for KDE and
other apps they do not exist. The windows of Andalus Studio follow them, each time one opens (`andalus-desktop/src/ember.rs`);
with every other choice they keep the desktop's colours.

Ember is near black with one red, and red says one thing: active (chosen, on, under way, measured).

| What | In Ember |
|---|---|
| active | a red field `#d8222a` with white letters; as a line or a word `#ff5a52` |
| wrong, or it takes something away | pale `#ffc9bf`, on a button with dark letters; always with a sign or the word |
| needs a look | amber `#ffac26` |
| in order | green `#5fb894` |
| signs, and what leads somewhere | ash and white, red under the pointer |
| what can be pressed or written in | a thin line `#77757b` around it |

Peridot is the same black house with the bright green that people know from their graphics card's own app
(colours only: no name, logo or arrangement of anybody's). Green says active, and in order, for that is no
other matter here; so what is wrong can be a red again.

| What | In Peridot |
|---|---|
| active | a green field `#76b900` with black letters; as a line or a word the same green |
| wrong, or it takes something away | pale red `#ff9d94`, on a button with dark letters |
| needs a look | light amber `#ffce5c` |
| in order | green, with a sign or the word |
| what can be pressed or written in | a thin line `#74796f` around it |

Body text has a contrast of 7:1 and more on every ground, small text and coloured words 4.5:1, edges
3:1, and the colours of the states stay apart for the three common kinds of colour blindness. Tests in
`theme.rs` hold that.

For whoever adds to a page: colours come from the tokens (`theme.rs`, `css()`), never from a value in a
stylesheet or a drawing. `theme::look()` says which look it is, `theme::on_look` tells when it changes
(libadwaita says nothing between the dark ones), `theme::seen` brings the colours of a scene into it.
`--act` is for lines and words, `--act-fill` and `--act-face` for fields, `--sign`, `--link` and `--good`
for what is not active. What only the two black looks have is in `ember.css`; what differs
between them is a token.

**Changing the look** fades the colours from what is seen at that moment, between all of them and
in every direction, also when another one is chosen on the way. Where the desktop asks for no animations
nothing moves: the light and the shadows stay in their place and only the colours change, in about a
second. Without a graphics card, or where it was not smooth, the look changes at once. Measured on the
reference PC (1440x900, 60 Hz), per change:

| | frames | between two | processor |
|---|---|---|---|
| at once | – | – | 25 to 48 ms |
| only the colours, light and dark or Ember | 64 | 16.7 ms (95 %: 17.9) | 95 to 125 ms |
| only the colours, dark and Ember | 45 | 16.7 ms (95 %: 17.2) | 65 ms |
| with the light, light and dark or Ember | 88 | 16.7 ms (95 %: 17.5) | 122 to 173 ms |

Before and after it costs nothing: no frame is drawn for it.
(`ANDALUS_CENTER_SHOT_CHECK=suntime`, `ANDALUS_CENTER_SUN=dark,ember` for the pair.)

## Two languages

The app's language and the PC's are two settings, side by side in Andalus settings, and neither moves the
other: an English PC with this app in Arabic is as good as the other way round.

- **This app**: `language` in `studio.json`. Nothing else is written. Until one is chosen the app follows
  the session.
- **The whole PC**: `[Translations] LANGUAGE` in `~/.config/plasma-localerc`, the place KDE's own page
  writes to (`andalus-core/src/pclang.rs`). It holds from the next sign-in on, needs no password, nothing is
  generated or fetched, and Undo takes it back. Dates, numbers and money stay as they are. When this app
  followed the session until then, its language is written down first, so that it stays. Only under KDE, and
  not where the locale is the bare `C`, which knows no languages.

## Use

Open **Andalus Center** from the app launcher (or run `andalus-center`). The first setup asks one
question a page. Its steps are the dots at the top; a press on one that is done goes back to it.
"As it is now" is always the first answer, looking at something never chooses it, and going through
with Continue alone changes nothing. **Decide later** opens the control center: answers and place are
kept, and Andalus settings goes on from there.

1. **Welcome**: English or Arabic (the Arabic interface is right-to-left, and every app, category,
   setting and plan step has an Arabic text), light, dark, Ember or Peridot. Until a language is picked here or in the
   main menu, the window follows the session: Arabic only when the system's language is Arabic,
   English otherwise.
2. **Everyday apps**: which app opens websites, files, pictures, videos, music, PDF, text and
   archives, and which one is the terminal. Beside each job stands what does it now; a press lists two
   to four others with a sentence on whom each suits. The chosen one becomes the default for its job
   (its role, `data/catalog/roles.toml`). The app of before stays, unless "Also remove" is ticked.
3. **What for**: games, office, talking to people, pictures, videos, programming. Each brings a few
   apps (games also their settings), listed beside it with a tick each; what is there already is not
   listed. LACT is never chosen for you, here or anywhere else (docs/15).
4. **Look**: as it is, the whole Andalus desktop, or a ready look. A press shows it large; the button
   under it or the plus chooses it. The `andalus-studio` package is in no repository: when it is
   missing, this page and Review say so and where to get it.
5. **Comfort**: a few settings that suit a plain desktop, all off. When a driver profile is missing, a
   switch here lets CachyOS's `chwd` pick it (the system is updated first, `pacman -Syu`).
6. **Review**: the plan in one sentence, then every thing in it with a cross to leave it out, and what
   stands in the way on this PC (no internet, little disk space, a pacman lock). The confirmation
   dialog repeats what is removed. An app that is chosen is never removed, whatever else asks for it.
7. **Apply**: see below.
8. **Done**: what was done, what failed by name, where to go next, the run id for undo, and a profile
   export.

The everyday jobs are also the part **Default apps** of Apps: the same list; there a choice waits in the
bar at the bottom until it is reviewed. (The setting "one default app for each job" has no card of its own.)

What is asked is data: `data/guides/tour.toml` (jobs, uses, settings); a test checks every id in it.

**Like the Andalus PC.** `andalus-center --preset andalus` starts the setup with everything chosen
as on the Andalus reference PC: its apps plus Free Download Manager, its gaming apps and settings,
its system settings, the Andalus desktop and its look.

### When the data cannot be loaded

Every page waits for the same data (catalog, tweaks, this PC's state). If it cannot be loaded,
each page that waits shows the error and a **Retry** button instead of a spinner that never ends;
Retry loads it again. An Apply that was waiting stops with the error; nothing is changed.

### The system update on the Review page

At the bottom of the Review stands **Recommended: Update the whole system too**, with how much waits
as far as the last check knows. It is never ticked by itself, and the changes work without it. Once
added it stays for the next run only. Only where the changes cannot be done without it ("Needed this
time") is it part of them, and the row says why ([docs/11](11-andalus-core.md)). For that the page
asks the package servers whether the files are still there; nothing is downloaded. When an
installation fails because the lists of this PC were too old after all, nothing was changed, and the
Done page offers **Update and try again**.

### The Apply page

- At the top: step *n* of *m*, the percentage, the time taken so far and a rough time left.
- A strip of phases: Snapshot, System update, Packages, AUR, Web apps, Replaced apps, Settings,
  Desktop. Web apps are made after the AUR builds and shown there (they used to be listed under
  Packages). The system settings that need root run in the first password step, before the AUR
  builds, but are shown under Settings.
- Apps are only removed once what replaces them is installed. If the system update, the
  package installation or the Flatpak installation fails, nothing is removed. An app that an AUR
  build or a web app replaces (the "Replaced apps" phase) is removed after that build, in a second
  step that asks for the password once more, and only if the build really installed; otherwise
  it stays and the step says why.
- Every step, grouped by phase, with its state and how long it took.
- When a step fails, the others continue; the failures are named under the overview and on Done.

**Packages from the AUR** (some themes, for example) are built by `paru` in a terminal window,
so you can read their build files before they install. The Review and Apply pages explain what
to press there, and so does the top of the terminal:

| paru shows | Do |
|---|---|
| a question ending in `[Y/n]` | press Enter (the capital letter is the default) |
| a password prompt | type it and press Enter; nothing appears while you type. Asked once, before the build |
| a number choice between variants of a package | press Enter for the default |
| the build files (PKGBUILD) in a viewer | read them if you like, then press `q` |

Andalus Center runs `paru -S --needed --noprovides --sudoloop`: `--noprovides` because it names
exact packages, so paru does not ask which provider to use; `--sudoloop` so the password is asked
once, early, and not again after a long build. The window closes by itself when paru is done.

### The control center

After the first run, the same window is a **control center**. A thing lives with what it is about: ten
places on the rail (Home, Apps, Appearance, Devices, Network & phone, Games, Computer, Updates & undo,
Help, Andalus settings), their parts in a strip under the search, and in Help a map of all of it
([docs/19](19-order.md)). The parts:

| Section | What it does |
|---|---|
| Home | a drawing of this PC with live values (temperature, load, memory, disk, battery), what waits for you with its button, the power mode, and the last change with Undo. A click on a part opens its page. "All checks" has the full list and the profile you applied last compared with the PC now |
| Updates → Updates | what waits (repositories, AUR, Flatpak) in groups, its size, whether a restart or signing out is needed, and the news of Arch and CachyOS since your last update, marked when they name a package of this PC. The network is asked only when you press **Check**, with a private copy of the package lists in `~/.cache/andalus/updates`: pacman's own database is never touched (this needs `fakeroot`). **Update…** opens your terminal with `paru -Syu` (or `sudo pacman -Syu`), then `flatpak update` when Flatpaks wait. Beside it: what the last update left to do (restart, programs to reopen, `.pacnew` files). pacman's own lock (`/var/lib/pacman/db.lck`) comes back with every snapshot that was taken before an update, and stays when an update is cut off: the page, Home and Review then offer to remove it, after a check that nothing uses it |
| Updates → Backups | whether snapshots of the system (snapper, Timeshift), a copy of your own files (Kup, Pika Backup, Vorta, Déjà Dup) and of game saves (Ludusavi) are there, and when each last noted a success; what cannot be read is called "not known". For what is missing: the app, and what to press in it. The page sees by itself when a drive is plugged in. "The PC from before an update" shows each key of the way back from a snapshot. Andalus makes no backup itself |
| Apps → Get apps | the search first: by a name, by a job, or by the Windows program it takes the place of. Below it three wishes that change each week (`data/guides/wishes.toml`; "Not for me" puts one away, Andalus settings bring them back), the sections, and on a new PC the ready sets. An app's own window says what it does, what is good to know, where it comes from, and offers the default and what it could replace. **Get** only chooses: everything is installed after the review. "Recommended" stands on what we would pick among its like. An app in no repository (Ohman, for HP OMEN and Victus laptops) has **How** instead: its maker's page and command to read and copy, which Andalus never runs. Without internet one can still choose. After the installation the Done page has a row for each new app: its first step (`data/guides/first.toml`; commands are shown and copied, never run), Open, or why it has no window |
| Apps → On this PC | every program of the menu, whoever installed it, by name, size or date; tools without a window and the parts of the desktop in folds. **Remove…** asks one question that names what goes along and what then opens its files; your own files stay. "Remove several" puts tick boxes there and takes them out in one run, with one password. What cannot be removed says why |
| Apps → Default apps | who opens websites, folders, pictures and so on, worked out by the rules KDE and `xdg-open` really follow (`crates/andalus-core/src/opens.rs`). It says so when nobody has chosen, or when two kinds of programs would open different apps. An app that is here is set at once, with Undo; one that is not waits for the review |
| Apps → Starts with the PC | see Computer below |
| Apps → Coming from Windows | what does the job of the programs you used there, said honestly when it is not the same; where the places of Windows are here; your files on a Windows disk, which is only ever opened for reading and only when you press the button; the way to the browser's own import (passwords are never read). Its texts are in `data/guides`. |
| Network & phone → Phone and sharing | LocalSend for files now and then, or KDE Connect for phone and PC working together, step by step with what is really so on this PC, and what to look at when the phone is not found. See the last section. |
| Computer → Parts, Heat and fans, Storage | every part with its value; each part's page shows the last two minutes, what you can do and where to look when something is wrong. "All sensors" lists every temperature and fan. "Starts with the PC" (in Apps) shows what opens at login, what it is and the memory it uses now, with a switch for each: a system entry is switched off by a copy with `Hidden=true` in `~/.config/autostart`, your own entry changes in that one line, a service of yours loses its link in `~/.config/systemd/user/*.wants`. Undo puts back the same bytes. "Add a program" copies a program's menu entry into `~/.config/autostart` (never over a file that is there), with its own argument for starting without a window where `data/guides/startup.toml` names one; what was added there can be taken out again as long as nobody changed it. Nothing that runs is stopped, and the desktop's own parts have no switch. The disk's page leads to "Where did my space go?": after a press it counts the home folder and the big places of the system by kind and by folder, at the lowest priority, on the same disk only, without following links; hard links count once, folders you may not open are named, and it never deletes: a row opens the folder or the fix that exists |
| Help → What does not work? | checks and repairs by area; those of the network also stand with their thing, and "Something wrong?" at the end of a strip leads to the ones of the open part |
| the single settings | each with what it is about: a keyboard setting under Keyboard, a speed setting under Computer → Speed |
| Devices → Keyboard | languages, switch keys, easy key changes, repeat, shortcuts, the light behind the keys. Languages, keys and light work at once through KDE's own settings and each has Undo; the shortcut switches wait for the review |
| Devices → Mouse and touchpad | for each device: speed, acceleration, scrolling speed and direction, left hand; a touchpad also has taps, the right click, and rest while typing. KWin keeps them; what it does not take is put back |
| Devices → Night light, Computer → Power and sleep | the night light (from sunset in a city you pick, at fixed times, or off; how warm) and when the screen dims, turns off and the computer sleeps, with the power button and the lid, apart for mains and battery. KDE's own settings, each with Undo. The city is never looked up on the internet; charge limits and brightness are not touched |
| Devices → Sound | how loud, where the sound comes from, the programs that play and the microphone; under "More" the balance and the sound of a Bluetooth headset. Works at once through the sound service (`pactl`), as the volume keys do, so there is nothing to undo. The microphone is opened by its test only |
| Devices → Bluetooth | your devices with Connect and Disconnect, looking for new ones (a minute, and only when asked), pairing with its number or code, and how each kind of device is made ready. Before the last mouse or keyboard goes, it asks |
| Devices → Printers | which printer is ready, a test page, the one programs print on, what waits. Where printing is not set up, one button leads to the review of the setting that does it; adding a printer happens on KDE's page |
| Devices → Connected now | the mice, keyboards, headsets, controllers and drawing tablets that are connected, those with a battery first; behind each how it is connected and the apps made for that model, as an offer. It only reads: no device is opened or asked |
| Appearance | the look of the desktop, part by part, with presets, Undo and save / load (see [Desktop look](#desktop-look)) |
| Updates → What changed | past runs, each change with its value from before, and **Undo** for each run |
| Games > The lab | hidden until it is turned on: Cheat Engine in a running game, copies of a game's files ([docs/18](18-lab.md)) |
| Updates → Take my setup along | export this PC (a save dialog that starts in ~/Documents, then "Open folder"); import a profile file from another PC and see what it would change here. An export installs and sets defaults, but never removes the other PC's own apps (`replace_defaults = false`). **From the community**: packs, which only name apps and looks that Andalus knows ([docs/17](17-packs.md)); "Look for new ones" fetches the list when pressed, "Make a pack" saves one's own. The known profiles and presets below have distinct names: "Andalus (full setup)" (the profile: apps, drivers, settings, desktop) and "Andalus apps" (the preset: only the apps of the reference PC) |
| Games | one launch line for every game, built from the options you switch on (overlay, performance mode, frame limit, HDR, the "Steam DLL fix", …), with the overlay's keys and the way to the Easy Anti-Cheat guide below. Only what is installed goes into the line: a wrapper Steam cannot find would stop the game |
| Games → Will my game run? | your Steam library and any game by its name: works, needs a setting, no online play, or not known, with the reason, the source and the date. The table is [AreWeAntiCheatYet](https://areweanticheatyet.com/)'s (MIT licence, © 2021 Starz0r, Curve): it is not part of this repository and is downloaded whole only when you press the button; your games are compared on the PC and nothing about them is sent. **Every game of Steam** (a switch, off at first) adds the pictures, any game of Steam's store by its name and the medal its players gave on [ProtonDB](https://www.protondb.com/): the typed name goes to Steam, the numbers of the games shown (the library's too) go to Steam and ProtonDB, only while the page is open, without an account. Ratings are kept for a week and at most 30 MB of pictures, in `~/.cache/andalus-center/games`. Neither site promises these addresses: when one changes the page says so and the rest works on. Andalus is not affiliated with Valve or ProtonDB; pictures belong to the games' makers and are not part of this repository. The library's own pictures are read from Steam's cache on the PC. Steam's files are never changed. |
| Andalus settings | light, dark, Ember, Peridot or like the system, the language of this app, the language of the whole PC (below), the shape of the PC in the drawing (found by itself, or chosen), how changes are kept safe, the first setup again |

**Help → What does not work? → System & Storage → Memory full of temporary files** answers "why is so much memory in use when no
app uses it": `/tmp` lies in memory on most systems. It finds what is useless there and offers only that:
entries that are yours, open in no program, untouched for a day, without sockets, locks or git projects;
and, also inside folders in use, build caches that their maker marked as replaceable (`CACHEDIR.TAG`), which
no program uses and nothing changed for an hour. What is in use or new is not offered (it is in the details).
Shader caches are elsewhere and stay. Home mentions it only when temporary files fill the memory (4 GB
and a tenth of it, or 90 % of the space) and at least 1 GB of them can go.

Both apps are called by the system's language (Andalus Center / مركز أندلس), whatever language their
windows are set to.

Ctrl+K searches pages, settings, tweaks, looks, apps, repairs and tests. Type in English or in
Arabic, whatever the app's language is: "screen" also finds الشاشات. What is found stands under the
name of its place, in the app's language, and Enter opens it. Everything about the parts is read
only: the app changes no voltage, clock or fan; the power mode is the desktop's own
(power-profiles-daemon).

A profile is one small TOML file: the catalog apps, the default app for each job and the
settings already applied. Copy it to another PC (USB stick, cloud, LocalSend) and open it there
under Updates → Open a file. Andalus settings starts the setup again, with what is so now.

### Desktop look

The setup's **Look** step (whole looks) and the control center's **Appearance** page (every part) set how the desktop
looks. The page reads what is set now (every part shows its current value; a value set by hand
that no option matches shows as "Set by hand: …") and changes nothing until you apply.

**Presets** (one card each; the card in effect says "In use"):

| Preset | What it sets |
|---|---|
| Andalus | the Andalus reference PC: Inter, Klassy title bars with Windows 11 buttons, Darkly, colours from the wallpaper (KDE Material You Colors), the Andalus icons, Bibata pointer, glass terminal, blur, magic lamp, the login screen matched to the desktop. Needs AUR packages on a fresh system |
| Windows-like | Windows button order, Breeze title bars and style, Breeze Dark, Papirus icons, Bibata pointer, Inter. Repository packages only |
| macOS-like | coloured circle buttons on the left (Klassy), WhiteSur icons and pointer (AUR), Inter with IBM Plex Sans Arabic, Breeze Dark with Darkly |
| KDE defaults | Plasma's own look: Breeze everywhere, Noto Sans, Hack, the stock login screen. The way back after trying another look |

A preset only sets the parts it names; the boot animation, the Kvantum theme, the Konsole
profile and fastfetch are never touched by a preset ("Presets leave it alone").

**Single parts.** Open a part (Fonts, Window buttons, Style, Colours, Icons, Pointer, GTK apps,
Terminal, Translucency, Login and start-up), pick an option (each shows a preview: the font
itself, the icons, the pointer, the title-bar buttons, the colours) and see it on the small desktop
beside the options: a Qt window, a GTK window, a terminal, a Plasma pop-up and the panel wear
everything you have chosen; the minimise animation plays there, Alt+Tab
and the login, splash and boot screens have a scene of their own. Then press that part's
**Apply**. Review shows exactly what changes, then Apply runs it. Badges: **AUR** (built with
paru, see above), **Community package**, **Default** (Plasma's stock option), **Andalus** (the
reference PC's option). In Arabic the Arabic font comes first; the button previews are not mirrored
on purpose (title-bar buttons are not mirrored in a right-to-left desktop either).

**What needs a password.** Fonts, buttons, styles, colours, icons, pointer, GTK, terminal and
effects are your own settings: no password, unless a package has to be installed first. Two parts
are system-wide and show **Needs your password**: the **login screen** (match the desktop, or the
system default) and the **boot animation** (Plymouth; **Takes about a minute**, the boot image is
rebuilt). "Match the desktop" copies your pointer, fonts, colours, icons and Plasma style to the
login screen at the moment you apply it; after you change the look, the login screen part says
"Apply again to update the login screen" and offers **Apply again**. (With colours from the
wallpaper the scheme is made during the run, so the first Apply asks for Apply again too.)

**Undo.** Every apply is a run in **What changed**, with each value from before. A part that the
newest run changed on its own shows **Undo** (the undo dialog for that run); when the run
changed more, the button is **What changed**. Undo puts back the settings and files exactly, also the
login screen and the boot animation (password again); packages stay installed. Runs that were
undone say **Undone** there. Undo the newest run first: Andalus never overwrites a system file
that a later run changed, and says so ("was changed since run …").

**Save and share.** **Save my look…** writes the option in effect in every part to a small TOML
file (in ~/Documents by default). **Load a look…** reads such a file, on this PC or another, and
opens Review with only the parts that differ; the setup takes them as its picks. A file from a
newer Andalus, an empty file or one with two options for one part is refused; unknown options are
skipped with a note. Values set by hand are listed in the file for information and not loaded.
From the terminal: `andalus look`, `andalus look apply <preset|option>`, `andalus look export
<file>`, `andalus look import <file>`.

The Arabic font is read the way fontconfig really picks it (`fc-match 'sans-serif:lang=ar'`), so
an older rule (the old dotfiles' `60-arabic-naskh.conf`) shows as what it is. Andalus's own rule
is `~/.config/fontconfig/conf.d/55-andalus-arabic.conf`; it sorts before the old file, so the
font you pick wins.

### Fortnite and Easy Anti-Cheat

Fortnite's Linux beta needs Easy Anti-Cheat v2, which only runs in a locked-down boot (Secure
Boot, TPM 2.0, IOMMU). CachyOS ships it as the EAC environment, set up by `eac-setup` from
cachyos-settings (1.4.4 or newer). The guide (control center, or the link on Gaming):

- asks first, then shows only what applies. **What do you want to play?** Fortnite (or another
  game that asks for the EAC boot), or another game with Easy Anti-Cheat; the second answer needs
  no setup (Proton in the normal system) and gets a short "how to play" instead of the steps.
  **Is Windows also installed?** Pre-selected from what the PC shows (the "Windows Boot Manager"
  firmware entry, Microsoft reserved or Windows recovery partitions, a BitLocker partition), with
  the reason under the answer. Only "yes" brings the BitLocker recovery-key notice, the check that
  Microsoft's keys are enrolled, "start Windows once to check it" and the Windows way to play. The
  answers are kept in `~/.config/andalus/eac.json` and can be changed at any time; until the first
  answer only the first question shows (or "Fortnite" is pre-selected when part of the EAC setup is
  already on the PC);
- reads, without a password, what this PC has, and shows it inside each step: UEFI, Secure Boot and
  Setup Mode, TPM 2.0, IOMMU, which keys are in the firmware's db (CachyOS EAC CA, sbctl's own
  key, Microsoft's Windows CA), the boot manager that started the system (LoaderInfo, the
  BootCurrent entry, else what is installed), the cachyos-settings version, the EAC kernel, the
  "CachyOS EAC" firmware entry (with its number) or eac-setup's menu entry, NVIDIA and other DKMS
  modules, LUKS and the Epic Games Launcher. The summary at the top names the next step;
- steps: before you start, firmware settings (TPM, IOMMU, Setup Mode), run `eac-setup`, firmware
  settings (Secure Boot on), install the Epic Games Launcher, start the EAC environment and check
  it with `eac-status`, back to your normal system; then, when anything of it is installed, a
  folded "Remove the EAC setup" with the commands for this PC (the entry number, the installed
  packages, the ESP path);
- shows each root command to copy into a terminal. Andalus Center never runs them itself. It can
  restart into the firmware settings after asking (`systemctl reboot --firmware-setup`, allowed
  for the user of the active session).

For testing: `andalus-center --eac-state` prints what the guide reads (JSON);
`ANDALUS_CENTER_EAC_STATE=<file>` renders the page from such a file.

Background and the bootloader matrix: [docs/06](06-fortnite-eac-optional.md).

### From the terminal

```bash
andalus plan andalus          # what the full Andalus profile would change here (changes nothing)
```

```bash
andalus apply andalus         # do it (asks first)
andalus apply andalus --update   # the same, with the full system update first (recommended)
```

```bash
andalus undo                  # put back what the last run changed
```

`andalus-center --page <name> --lang en|ar` opens a page directly; `andalus-center --help` lists
the pages and the test switches.

## Notes

- **Back up before a big change.** A snapper snapshot is taken before each run (when snapper is
  set up, as on CachyOS), but a snapshot is not a backup.
- **Undo:**
  - Installed packages are not removed by undo. They are listed, so you can remove them yourself.
  - Removed packages (orphans, replaced apps) are listed with the `pacman -S` line that reinstalls
    them.
  - Driver profiles stay installed; `chwd -r <profile>` removes one.
  - Group membership is not undone either.
  - The firewall is turned off again if it was off before that run.
  - Default apps are put back.
  - Desktop tasks keep their own backups in `~/Backups/andalus-*`.
- **After applying the Andalus desktop**, log out and in once.
- **For testers:** run `andalus plan <profile>` first and send the output along with any problem.
  The logs of every run are in `~/.local/state/andalus/runs/`.

### Connected now

`andalus_core::gear` reads the kernel's list of input devices, the USB and power folders of `/sys`,
and what UPower holds ready. One device appears once, however many entries it has. The case's
buttons, light controllers, webcams, hubs, security keys and programs that act as a keyboard are left
out. Serial numbers and addresses never leave the module.

Which app suits which model is in `data/hardware/devices.toml`: vendor and product numbers taken from
each app's own list, with the version, the source and the date. A model on no list gets no suggestion;
the page says that it works as it is. What is built into the PC is not shown. `andalus data check` checks the file. To add models, take them
from the app's list, never from a similar name.

While the page is seen, the list is compared every two seconds and batteries are read every ten;
otherwise nothing is read. Pictures use made-up machines (`ANDALUS_LIVE_ROOT`): the tests write them
with `ANDALUS_SAMPLES=<folder> cargo test -p andalus-core gear`.

### What the start costs

The window is drawn before the PC has been looked at; the questions run side by side meanwhile. Since
0.20.2 the answers that only change with something else are kept, each with what it depends on: the list
of repositories (the package lists' dates), `pacman -Qdtq` (`unneeded.cache`: what is installed, in
which version and whether for itself) and the height of the title font (`~/.cache/andalus/title-font-height`:
the font, the font folders and Qt). A task's `--check` reads a program's settings once, not one program
start for each value. The power profiles are asked over D-Bus, not through a Python program. Of the 0.94 s of
processor time that the helper programs took at each start (spread over all cores), 0.56 s are left.

## Suggestions, and settings that will not settle

A setting that is not on is an offer, never a duty (`suggest.rs`). The home page shows at most three
under "You may like these" for three days, then nothing until 14 days after that round began, then
others. × puts one away for good, "Not now" ends the round, Settings switches them all off. What was
applied here once is never offered again, whatever its check says. The number on the rail and the
headline count problems of the PC only; a difference from the saved setup is a note in "All checks".

Four things kept coming back after every apply (fixed in 0.14.0). The rules that follow from them:

- A task's `--check` does not compare what a look option sets (`noctalia.sh`: `shell.font_family`).
- Applying a bundle that brings a look along keeps the look parts chosen since (`keep_looks`).
- "Close the browser and apply again" is told once (`window-buttons.sh`: `waiting`), then it does
  not count as missing while the browser is open.
- A step that would do nothing is not in the plan (`remove-orphans`), and a package that a setting
  or a look installs is never an orphan.

## Phone and sharing

`pages/phone.rs`. The phone that is connected comes first, with its battery (`handset.rs`) and what one
does with it: send files, send what was copied, let it ring. Without one: how to connect it, with a
code for the camera (`qr.rs`: the two shop addresses, drawn from numbers in the source). Beside it
LocalSend, for files without pairing, and, folded, what to look at when the phone does not appear.

- `andalus_core::phone` reads this PC without a password: ufw's own files (the first rule that fits
  decides, for TCP and UDP, for all of the home network), the routes, VPN devices, whether LocalSend
  runs and listens. firewalld, nftables and iptables cannot be read that way: the page says so and
  leaves them in charge. No firewall at all is fine and is not counted as a problem.
- The firewall is opened by the tweak `firewall-lan-sharing`, through the review: only for the network
  this PC is on now. On another network the page says for which one the rule was. Two networks with
  the same address range (192.168.1.0/24 is common) cannot be told apart by it.
- That tweak is also there in single steps, a switch each on the page Firewall: `firewall-on`,
  `firewall-kdeconnect`, `-localsend`, `-steam`, `-minecraft`, `-sunshine`. The rules are the same ones, so
  each side sees what the other did and an old run can still be undone (`tests/firewall_undo.rs`). It
  stays in the data, without a card, for the profiles, the tour and the history.
- `kdeconnect.rs` asks KDE Connect on the session's bus and never starts it; it follows its signals, so
  nothing asks again and again. The page can ask a phone to pair and shows the code; a phone that asks
  from its side is answered in KDE Connect's own window. Names of devices pass
  `clean_name` and are never logged.
- What the page says of Android and iPhone is from the projects' own pages (named in
  `strings_more/phone.rs`). What could not be confirmed there is not on the page.
- `pages/net.rs` (Internet) reads NetworkManager through `nm.rs` and follows its signals. It never
  searches for networks by itself, only at "Look again", and not while a game runs. A saved network is
  joined from here, and so is a new one: the desktop's own window asks for the password (a company network:
  KDE's page). We never read one or show one. A new profile is written only once it is connected.
- `pages/firewall.rs` has a row for each program that is here, standing as the firewall itself has it
  (`andalus_core::reach`), not as the setting's own check says. A tick waits for the review.
- Pictures and tests: `ANDALUS_PHONE_ROOT`, `ANDALUS_CENTER_OPEN`, `ANDALUS_CENTER_PHONE_PRESS` (`main.rs`).
