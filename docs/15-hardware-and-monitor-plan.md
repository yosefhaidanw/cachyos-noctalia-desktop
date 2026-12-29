# 15. Plan: fans, temperatures and an Andalus build of Mission Center

Status (2026-12-23): F1 is built (0.7.13). The rest is a plan.

## Fans, profiles and temperatures

**Decision: read sensors ourselves, hand control to tools that already do it safely.** No fan-curve
service of our own: a crash or a missed resume from sleep would leave a fan at its last speed.

| Part | Who does it | Works on |
|---|---|---|
| Temperatures and fan speeds (read only) | Andalus, from `/sys/class/hwmon` | every PC |
| Quiet / Balanced / Performance | the kernel's `platform_profile`, or power-profiles-daemon | most laptops (HP OMEN/Victus, ASUS, Lenovo, Acer, Dell), desktops through power-profiles-daemon |
| Graphics card: a lower power limit, back to factory | LACT (MIT, JSON over a local socket) | AMD desktop cards from RX 5000; curves, clocks and undervolting stay in LACT's own window |
| Case, CPU and pump fans | CoolerControl (GPL-3.0, local HTTP API) | boards whose fan chip has a Linux driver |

What a page must say plainly instead of showing an empty control:

- **No driver for the board's fan chip.** The reference PC is such a case: no motherboard fan is
  visible. Its chip is probably an ITE IT8696E (not confirmed), which only the out-of-tree
  `it87-dkms-git` knows.
- **RX 7000/9000 curves need overdrive** switched on and a restart.
- **HP OMEN/Victus:** modes work by board; manual speed only from kernel 7.0 and on listed boards.

### What Andalus never does

Where software is known to have spoiled hardware, it wrote into a part's permanent memory (lights,
memory modules, monitors, firmware), raised voltage or power above factory, or slowed the cooling.
Andalus Center does none of the three:

- no voltage, no clocks, no memory timings, no EXPO/XMP; no power limit above the card's normal value;
- no fan speed, curve or calibration of our own, and never a mode with a pump, a CPU fan or an
  unnamed channel standing still;
- no writes to SMBus/I2C, UEFI variables, monitors (DDC) or drive and board firmware; no secure erase;
- no kernel option that lifts a safety: `ignore_resource_conflict` (the it87 driver's own README calls
  it inherently risky), `acpi_enforce_resources=lax`, forced chip ids, `amdgpu.ppfeaturemask`;
- no nbfc and no raw writes to a laptop's controller.

Tools that can do such things (LACT, CoreCtrl, CoolerControl, OpenRGB, ROG Control Center, Ohman) are never
preselected or part of a preset, and each says what can go wrong before it is installed (`caution` in
the catalog; the test `hardware_tools_are_never_preselected` holds this). For everything we do change:
one owner per part, the state before is saved first, the result is read back, unknown means no.


| Phase | Content | Size |
|---|---|---|
| F1 (built) | "Temperatures and fans" page, read only, with clear names and the reasons above | small |
| F2 | Quiet / Balanced / Performance switch | small |
| F3 | Graphics card through LACT (0.10.1 or newer): "quiet" = a lower power limit, and back to factory; no curve | medium |
| F4 | CoolerControl (5.1.2 or newer, not in the repository yet): switch between the person's own modes, after reading each one | medium, needs testers |
| F5 | Recognise the hardware, explain what is missing and link to the tool; nothing is installed or loaded by us | small |

### F1: how the sensors are read

Code: `crates/andalus-core/src/sensors.rs` (the reader, `andalus sensors`) and
`apps/andalus-center/src/pages/sensors.rs`. Plain sysfs, because `sensors -j`, libsensors and the
`sysinfo` crate read everything at once, and choosing what *not* to read is the safety of it.

| Known problem | What we do |
|---|---|
| Reading wakes a sleeping graphics card (amdgpu before kernel 6.13, `xe`, `nvidia-smi`: KDE bug 497024) | the card's power state is looked at first; asleep = not read |
| Reading resets the card's idle time, so it never falls asleep | a card that drives no screen is read at most every 15 s and three idle times; NVIDIA's not at all |
| `asus_wmi_sensors` (ASUS X370/X399/B450/X470): polling can stop or max the fans (kernel docs) | never read |
| `drivetemp` can keep a spinning disk from resting (kernel docs) | spinning disks are not read, SATA SSDs are |
| Firmware reads (WMI, SMM, EC) are slow, some hang for seconds | every 10 s (drives every 20 s), one thread per device, never two questions at once |
| Devices answer nonsense after sleep | 5 s of quiet after waking |
| 0, 127, 255, -274 °C, limits of 65261 °C, floating AUXTIN inputs | not shown |

Nothing is read while the window is minimised or the page is closed. There is one reader for the
whole program, so opening the page often does not ask a slow device more often.

Open:

- a test on real laptops with a second AMD, NVIDIA or Intel card (all rules above were tested with
  made-up devices and on one desktop);
- whether `chwd` wakes a powered-down card is not measured; Andalus reads chwd's own record of what it
  installed instead of running it, and names the cards from sysfs.

## What your laptop allows

Performance > Fans tells on a laptop, line by line, whether Linux can show the fans' speed, change power
modes, ask for full speed, set a speed by hand, and light the keys. It comes from the board name, the
kernel version and the files of the drivers, with `data/hardware/laptops.toml` for what the files cannot
tell. Andalus writes to no fan. `andalus hardware report` prints the same facts to send to us.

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
