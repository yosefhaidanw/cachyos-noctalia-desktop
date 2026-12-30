# 18. The lab: looking into a game that runs

A tab in **Games** for people who take programs apart. It is off, and nothing in the app mentions it,
until someone presses the version number in **Settings > About** seven times. The switch to put it
away again is then in the same place. (Hidden, not secret: this page and the code are public.)

## What it does

- shows the Windows games that run now with Proton, and opens **Cheat Engine** in one of them, with a
  table (`.CT`) if you like;
- remembers each game's table, and starts the game with it: **Play with the table** asks Steam to
  start the game, waits until it has run for 20 seconds (up to ten minutes for it to come up), then
  opens Cheat Engine with the table. It goes on while you are on another page, not when Andalus Center
  is closed. Started from Steam, the game is as always;
- keeps a copy of a folder of a game (or of its saves) before you change it, and puts it back;
- leads to Ghidra and ImHex on the Apps page.

It is for games you play alone.

## How a program gets into the game's session

A memory tool must run in the same Wine session as the game. The game's own processes say which one
that is: the Proton that started it, `STEAM_COMPAT_DATA_PATH` and the other variables. Andalus reads
them in `/proc` (they belong to the same user) and runs `proton run cheatengine-x86_64.exe` with them.
So there is no launch option to set, no restart of the game, no `protonhax`, no administrator, and
neither Steam's files nor `ptrace_scope` are changed. `LD_PRELOAD` (overlays) and `PROTON_LOG` (it
would write over the game's log) are left out.

Steam's Flatpak is not covered: its Proton is not a file outside the sandbox.

## Limits, on purpose

- **An anti-cheat that runs in the game closes the door**, with no way around it (Easy Anti-Cheat,
  BattlEye, nProtect GameGuard, XIGNCODE3, PunkBuster). It is looked for in what the game has loaded,
  and once more in the moment of opening. A game that only has one lying in its folder is not refused.
  An anti-cheat that is not on this list is not seen.
- **Cheat Engine is not shipped, mirrored or downloaded.** Its licence allows only the link to its own
  page. The person brings the installer, an archive or a folder; the program is looked for
  inside, and a copy that lies in `~/Tools`, `~/Downloads` and the like is offered by itself. The
  official page also has a Linux version: it runs beside the game, not in its session, so the lab says
  so and does not take it. Tables may come in an archive too.
- The installer runs in `bwrap` with a Wine folder that is thrown away after: no network (so nothing
  extra can be fetched), and no view of the home folder. It gets a desktop of its own that nobody
  sees, because it asks for a window even when told to be silent. Only the program's folder is taken
  out, to `~/.local/share/andalus/lab/`. Needs `wine`; where it is missing the page offers to install
  it. Someone who has the folder already does not need it.
- The file the official page gives may be only a **downloader**: a small installer that fetches the
  real one. Without a network it cannot finish. The lab reads in its log where it wanted to fetch from,
  shows that address, and opens it in the browser if the person wants; it fetches nothing itself.
- The page has no checksum to compare with, so the program that comes out is checked for its maker's
  signature (`winexe.rs`: the file is unchanged since it was signed, and the name signed is Cheat
  Engine's). The chain up to a known authority is not checked. Without it, the lab asks first.
- **A table made for another version of the game** is told before it opens, when the table names the
  version it is for (`tablever`). If another table in the same folder is nearer to the game's version,
  it is offered. "Open anyway" is remembered until the game or the table changes.
- Once it is open, Cheat Engine is a program like any other in that session and can reach the home
  folder, and so can a script in a table. A table with a script is taken only after a question, and is asked about
  again when the file has changed.

## Copies

In `~/.local/share/andalus/lab/copies/<game>/`. Only folders of that game (its own, and its Proton
folder), up to 10 GiB, links left out. Putting one back needs the game closed, keeps what is there now
as a copy first, and leaves files that came later. Andalus never deletes a copy. Steam Cloud may bring
its own version of a save afterwards.

Code: `crates/andalus-core/src/lab.rs`, `winexe.rs`, `apps/andalus-center/src/pages/lab.rs`.
