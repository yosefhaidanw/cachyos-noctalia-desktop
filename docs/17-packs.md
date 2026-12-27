# 17. Packs: apps and looks that people give to each other

A pack is a small text file: a name, a line about it, some apps, a look, or both. In Andalus Center
it is under **Updates & undo > From the community**; a file from a friend opens with **Open a file**.

## Why a pack from a stranger is safe to open

Its safety does not rest on who made it. A pack can only *name* what Andalus knows already:

- apps of the catalog (`data/catalog/`), by their id;
- options of Appearance (`data/appearance/`), by their id, one of a group. Not the login screen
  or the boot splash.

There is no word in it for a command, an address, a path, a package name, a system setting, a
removal or a default app. What is not known is left out and counted, texts are cleaned and cut. A pack
opens the usual review, which shows every app and setting before anything happens, and what it did is
in What changed, with Undo. (`crates/andalus-core/src/pack.rs`, with tests that try to do more.)

That is also why packs carry no signature: one would only say who wrote a list of names. A *profile*
is more: it can hold system settings and removals. Open one only from someone you know, and read its
review.

## Make one

**Updates & undo > Make a pack.** Tick apps, include how the desktop looks now if you like, save the file.
Nothing is ticked beforehand and nothing else goes in: no computer name, no paths, no user name.

```toml
schema = 1
format = "andalus-packs"

[[pack]]
id = "study-desk"            # small letters, digits, "-"
name = "Study desk"
name_ar = "طاولة الدراسة"
about = "Write, read and mark PDFs."
about_ar = "اكتب واقرأ وعلّم على ملفات PDF."
by = "Your name"             # optional, everyone sees it
apps = ["onlyoffice", "okular"]        # andalus catalog
look = ["look-colors-nord"]            # andalus look
```

```
andalus pack check my.andalus-pack.toml    # is it in order
andalus pack plan my.andalus-pack.toml     # what it would change here (changes nothing)
```

## Offer it to everyone

Open an issue with the "A pack for everyone" form and paste the file, or make a pull request that
adds the `[[pack]]` to `data/packs/community.toml`. Then `andalus data check` must be content: it
wants the name and the line about it in English and Arabic; whoever takes it in can add the one that
is missing.

Before taking one in: does the name say what it is, does it pretend to be somebody's, do the apps
belong together, and does no ready profile or pack do the same already.

The file comes with every release. **Look for new ones** reads the one on the `main` branch, over
https and only when it is pressed; it says nothing about the person. The newer of the two counts as a
whole, so a pack that was taken out is gone for those who look again.
