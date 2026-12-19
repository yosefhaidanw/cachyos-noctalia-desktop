# 05 — Golden seed (the known-good restore point)

Create it only after: `verify.sh` is all OK, a logout/login, a full reboot, and `verify.sh` again.

```bash
sudo snapper -c root create -t single -u important=yes \
  -d "GOLDEN SEED $(date +%F): Plasma + Noctalia + keyd, polished" --print-number
```
- `-t single` with no cleanup algorithm → snapper's timeline/number cleanup never deletes it.
- Root snapshots do **not** include `/home` (separate `@home` subvolume). Also save the user layer:
```bash
mkdir -p ~/Backups/golden-seed-$(date +%F)
cp -a ~/.config ~/.local/share/applications ~/.local/state/noctalia ~/Scripts ~/Backups/golden-seed-$(date +%F)/
```
- Copy `~/Backups` to an external disk or cloud — snapshots and ~/Backups live on the same SSD.
- Record the snapshot number in the repo (`docs/history/HANDOFF.md`) and tell the user.

Restore: boot the snapshot from the GRUB "snapshots" submenu (grub-btrfs) or Btrfs Assistant →
roll back; then copy the saved user layer back to `~/.config`.

Reference machine: golden seed **#196** (2026-12-19).
