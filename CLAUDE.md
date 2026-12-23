# Working on this repository

- **Nothing large in /tmp, and nothing that stays there.** `/tmp` is a tmpfs on most systems: what lies
  in it takes memory until it is deleted or the PC restarts, and no process list shows it. That goes for an
  agent's scratch folder in `/tmp` too.
  - Compile with `CARGO_TARGET_DIR=~/.cache/andalus-build/main`, build packages with
    `scripts/build-package.sh` (one folder on the disk, used again for each version).
  - Disk images of virtual machines, unpacked archives and extra worktrees go under
    `~/.cache/andalus-build` too.
  - One fixed folder for a purpose, never a new one for each version or run.
- **Temporary files are removed on success, on failure and when interrupted:** `trap … EXIT` in shell
  scripts, `atexit` or a `with` block in Python, `andalus_core::scratch::Scratch` in Rust tests (it lies in cargo's
  target folder and also removes what an interrupted run left).
- **What the app deletes on a user's PC** (see `data/troubleshoot/temp-files.sh`): only what is certainly
  left over, always listed first.
