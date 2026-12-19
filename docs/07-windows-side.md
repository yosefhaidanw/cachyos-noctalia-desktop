# 07 — Windows side (for the USER, done inside Windows — the Linux AI must not touch Windows)

Symptom on the second PC: after installing Easy Anti-Cheat / Epic / Fortnite, Bluetooth stopped
working **in Windows** and the Linux boot entry disappeared.

## Bluetooth in Windows
1. Settings → Windows Update → install all updates, including **Optional updates → Driver updates**.
2. Device Manager → Bluetooth → right-click the adapter → *Uninstall device* (tick "attempt to remove
   the driver" only if offered) → reboot (Windows reinstalls it). Then install the latest Bluetooth
   driver from the **motherboard vendor's support page** (e.g. GIGABYTE → model → Support → Drivers).
3. If it is still broken: Apps → Installed apps → uninstall Easy Anti-Cheat (and Epic if not needed),
   reboot, retest. Then System Restore to a point before the install if needed.
4. Turn off **Fast Startup**: Control Panel → Power Options → *Choose what the power buttons do* →
   *Change settings that are currently unavailable* → untick *Turn on fast startup*. Fast Startup
   leaves the Bluetooth/Wi-Fi combo chip and NTFS disks in a half-hibernated state that breaks the
   other OS and often Bluetooth itself after switching OS.
5. Full power cycle: shut down, switch the PSU off for 30 s (clears the BT/Wi-Fi controller state).

## Linux entry
Windows can re-order or drop NVRAM entries. After the Linux AI repairs the bootloader
(`04-boot-repair.md`), set the Linux entry first in BIOS, keep Fast Startup off, and avoid tools that
"repair boot" from Windows (they rewrite the boot order).
