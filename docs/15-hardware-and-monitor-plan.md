# 15. Plan: fans, temperatures and an Andalus build of Mission Center

Status: study only (2026-12-23). Nothing here is built yet.

## Fans, profiles and temperatures

**Decision: read sensors ourselves, hand control to tools that already do it safely.** No fan-curve
service of our own: a crash or a missed resume from sleep would leave a fan at its last speed.

| Part | Who does it | Works on |
|---|---|---|
| Temperatures and fan speeds (read only) | Andalus, from `/sys/class/hwmon` | every PC |
| Quiet / Balanced / Performance | the kernel's `platform_profile`, or power-profiles-daemon | most laptops (HP OMEN/Victus, ASUS, Lenovo, Acer, Dell), desktops through power-profiles-daemon |
| Graphics card fan curve | LACT (MIT, JSON over a local socket) | AMD, NVIDIA; Intel has no fan control |
| Case, CPU and pump fans | CoolerControl (GPL-3.0, local HTTP API) | boards whose fan chip has a Linux driver |

What a page must say plainly instead of showing an empty control:

- **No driver for the board's fan chip.** The reference PC is such a case: no motherboard fan is
  visible. Its chip is probably an ITE IT8696E (not confirmed), which only the out-of-tree
  `it87-dkms-git` knows.
- **RX 7000/9000 curves need overdrive** switched on and a restart.
- **HP OMEN/Victus:** modes work by board; manual speed only from kernel 7.0 and on listed boards.

Rules: never 0 % for a CPU fan or pump; one owner per fan (LACT for the graphics card, CoolerControl
for the rest); LACT's "revert unless confirmed" stays on; `ignore_resource_conflict` only for it87,
never `acpi_enforce_resources=lax`.

| Phase | Content | Size |
|---|---|---|
| F1 | "Temperatures and fans" page, read only, with clear names and the reasons above | small |
| F2 | Quiet / Balanced / Performance switch | small |
| F3 | Graphics card presets and curve through LACT | medium |
| F4 | CoolerControl: install, one-time token, list and switch its modes | medium |
| F5 | The right driver or tool for the detected hardware, opt-in (it87, nct6687, asusctl, LenovoLegionLinux, nbfc) | medium, needs testers |

## Mission Center

GPL-3.0-or-later: we may change it and ship our build, with the licence, the notice that it is
modified, and the matching source next to the package. Andalus stays MIT (a separate program).

**Decision: a small patched package, not a fork.** `mission-center-andalus`, built once and attached to
our releases, every patch also offered upstream (they merge outside work in days to weeks). A full
fork is about 47,000 lines of Rust to keep up with.

| Phase | Content |
|---|---|
| M1 | A tested snapshot of upstream `main`: reported fixes for slow start and freezes that 1.2.0 lacks |
| M2 | Show and hide columns (upstream !585); do not wake a sleeping laptop GPU (!558) |
| M3 | Priority and CPU affinity in the right-click menu; user, start time and CPU time columns |
| M4 | High-usage colours, Name column width, the rest of the Arabic translation |

Andalus itself gets what does not belong there: startup apps and fan control. It must also handle the
swap with the official package, updates, and "back to the official version".

Open before M1: which shortcomings matter most to the owner, and a before/after measurement of start
time and CPU use.
