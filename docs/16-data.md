# 16. The data files: how to add to Andalus

What Andalus offers is data, not code. After any change here:

```
ANDALUS_DATA=$PWD/data cargo run -p andalus -- data check
```

It names every slip: unknown fields, ids that do not exist or are there twice, texts without
Arabic, missing pictures and licences, tasks without an undo. `cargo test` runs the same, and no
package is built without it.

## Rules for every file

- **`schema = 1`** stands before the first table. It goes up only when an older Andalus would read
  the file *wrongly*. A newer number is refused with "update Andalus"; no number reads as 1.
- **An unknown field is an error.** A new field goes into the Rust struct first.
- **An id never changes its meaning and is never used again.** People's history, profiles and saved
  looks name it for ever. To rename: change the id, then add `old = "new"` to `data/renamed.toml`
  under its kind (`""` when nothing took its place). `data/ids.txt` lists every id a release had;
  the check fails when one is lost. Before a release: `andalus data ids > ids.new`, then put that
  file in its place.
- **Every text in English and Arabic.** English in the file, Arabic in `data/i18n/ar/*.toml` as
  `[<kind>.<id>]` with the same field names. App names are brands: Arabic is optional.

## Adding …

| what | where | needs |
|---|---|---|
| an app only its maker hands out | as below, with `source = "own"` and `[app.own]`: `page`, `command`, `remove`, `file` (there when it is installed), `fits` (`hp-gaming`: HP OMEN and Victus) | a `caution`; never in a set and never needed by another app. Andalus shows the page and the command and never runs it. Read its installer first, and note the version that was read |
| an app | `[[app]]` in `catalog/apps-extra.toml` (`apps.toml`: the hand-picked ones) | id, name, description, category, `packages`, `license` (and `part` in a section that has parts: `catalog/launchers.toml`). The description is one whole sentence of at most 80 letters that says what one can do with it, without the words of the trade; `notes` is "Good to know" for the person, `# packaging:` a comment for us; `tags` are words the search should also find (tests hold all of it); Arabic `[app.<id>]` in `i18n/ar/apps-extra.toml`. `andalus catalog check` also asks the repositories for the package names |
| a launcher shown by name (EA app, ...), a part of a long section | `[[launcher]]`, `[[part]]` in `catalog/launchers.toml` | the app it comes through, what to press there; Arabic `[launcher.<id>]`, `[part.<id>]` in `i18n/ar/launchers.toml` |
| a tweak | `[[tweak]]` in `tweaks/*.toml` | id, name, description, category, risk, `[[tweak.action]]`; Arabic `[tweak.<id>]` in `i18n/ar/tweaks.toml` |
| a look option | `[[tweak]]` with `choice = "<group>"` in `appearance/<section>.toml` | the same, plus `preview`; a font, icon theme or pointer also needs its picture in `appearance/previews/` and a line in the `CREDITS.md` there; Arabic in `i18n/ar/appearance.toml` |
| a desktop task | `tasks/<id>.sh` and `[[task]]` in `tasks/tasks.toml` | `--check`, and `--undo` or `no_undo = "why, and what to do instead"` |
| a pack (apps and a look, from anyone) | `[[pack]]` in `packs/community.toml` | [docs/17](17-packs.md); its Arabic is in the same file |
| a person's PC, a style, a tool | `catalog/handhelds.toml`, `bars/`, `troubleshoot/` | see the head of each file |
| what goes wrong, and the words people use for it | `troubleshoot/symptoms.toml`, `troubleshoot/words.toml` | their heads; own sentences to try: `ANDALUS_SENTENCES=<file.tsv> ANDALUS_SHOW=1 cargo test -p andalus-core other_sentences -- --nocapture` |

Actions a tweak may use: `Action` in `crates/andalus-core/src/tweaks.rs`. Adding a kind there does
not compile until `datacheck.rs` (`goes_back`) says what Undo does with it.

## A task with an undo

```bash
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
records "file|$CFG/app.conf" "ini|$CFG/shared.rc"      # what it may change; kinds: lib/record.py
if [ "$UNDO" = 1 ]; then echo "App: back to before"; undone; fi
```

`records` keeps the state from before the *run* (the engine asks for it before packages are
installed) until the undo. Undo gives back only what the task changed and the person did not.

## A new kind of file (a page's guides, hardware lists, …)

1. A folder under `data/`, added to the `cp -r` line in `packaging/arch/PKGBUILD` (a test reminds you).
2. A struct with `#[serde(deny_unknown_fields)]` and `data::read_toml(path)`: schema, refusal of
   newer files and errors with file and line come with it.
3. In `datacheck.rs`: read it in `Data::load`, its texts in `texts()` and `fields()`, its ids in
   `ids()`, its references in `references()`. From then on the check covers it.

A guide for a page is step 2 and 3 with the page's id as the id and its texts as fields.

## A person's own files

Profiles and looks may come from a newer Andalus: unknown fields in them are passed over, and old
ids are read as the ones of now. The state (`~/.local/state/andalus/`) has a number in `version`:
`state::STEPS` brings older files along and keeps a copy in `before-<n>/`; a state from a newer
Andalus is not touched.
