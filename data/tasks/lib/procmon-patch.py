#!/usr/bin/env python3
"""One sampler only for the community plugin yahya637/process-monitor (reviewed at 2aa247e).

Upstream bug: service.luau's watchdog measures silence with os.time(), the wall clock, which also
runs while the PC sleeps. After every resume it starts a second sampler loop and nothing ends the
first (runStream has no close; the old pipe stays open), so one more sampler keeps running per
suspend (measured: 4 at once, ~1.1 % of a core instead of ~0.3 %).

The patch, made in place in Noctalia's exported copy of the plugin (MIT), changes two things:
  service.luau  the watchdog counts its own 5 s ticks without a line (a sleep is one tick)
  sampler.py    a new sampler ends the previous loop (its wrapper shell, then itself), found
                through $XDG_RUNTIME_DIR/noctalia-process-monitor.pid
Each edit needs its exact upstream text; if the plugin changed, nothing is touched (exit 2).

usage: procmon-patch.py <plugin dir> check|apply
  check: exit 0 patched (or no plugin), 1 needs the patch, 2 cannot patch this version
"""
import os
import sys

MARK = "andalus: one sampler"

SERVICE = [
    ("local lastLineAt = 0\n",
     "local lastLineAt = 0\nlocal quietTicks = 0 -- " + MARK + " (ticks, not the wall clock)\n"),
    ("    lastLineAt = os.time()\n    noctalia.state.set(\"snapshot\", line)\n",
     "    lastLineAt = os.time()\n    quietTicks = 0\n    noctalia.state.set(\"snapshot\", line)\n"),
    ("    if os.time() - lastLineAt > math.max(15, interval * 6) then\n",
     "    quietTicks += 1\n    if quietTicks * 5 > math.max(15, interval * 6) then\n        quietTicks = 0\n"),
]

SAMPLER_FN = '''

def single_instance():  # ''' + MARK + '''
    """End an older sampler loop (left running by a watchdog restart), then take its place."""
    run = os.environ.get("XDG_RUNTIME_DIR")
    if not run:
        return
    pidfile = os.path.join(run, "noctalia-process-monitor.pid")
    try:
        old = int(open(pidfile).read().strip())
    except (OSError, ValueError):
        old = 0

    def cmdline(pid):
        try:
            with open("/proc/%d/cmdline" % pid, "rb") as f:
                return f.read().replace(b"\\0", b" ").decode("utf-8", "replace")
        except OSError:
            return ""

    if old > 1 and old != os.getpid() and "process-monitor/sampler.py" in cmdline(old):
        import signal
        try:
            with open("/proc/%d/stat" % old) as f:
                ppid = int(f.read().rsplit(")", 1)[1].split()[1])
        except (OSError, ValueError, IndexError):
            ppid = 0
        for pid in (ppid, old):  # the wrapper loop first, or it would start the sampler again
            if pid > 1 and pid != os.getppid() and "sampler.py" in cmdline(pid):
                try:
                    os.kill(pid, signal.SIGTERM)
                except OSError:
                    pass
    try:
        tmp = "%s.%d" % (pidfile, os.getpid())
        with open(tmp, "w") as f:
            f.write("%d\\n" % os.getpid())
        os.replace(tmp, pidfile)
    except OSError:
        pass
'''

SAMPLER = [
    ("\n\nif __name__ == \"__main__\":\n    die_with_parent()\n",
     SAMPLER_FN + "\n\nif __name__ == \"__main__\":\n    die_with_parent()\n    single_instance()\n"),
]


def state(path, edits):
    """'done', 'todo' or 'unknown' for one file."""
    try:
        text = open(path, encoding="utf-8").read()
    except OSError:
        return "unknown", None
    if MARK in text:
        return "done", text
    if all(text.count(old) == 1 for old, _ in edits):
        return "todo", text
    return "unknown", text


def main():
    if len(sys.argv) != 3 or sys.argv[2] not in ("check", "apply"):
        print("usage: procmon-patch.py <plugin dir> check|apply", file=sys.stderr)
        return 2
    d, mode = sys.argv[1], sys.argv[2]
    if not os.path.isdir(d):
        return 0  # plugin not set up: nothing to do
    files = [(os.path.join(d, "service.luau"), SERVICE), (os.path.join(d, "sampler.py"), SAMPLER)]
    states = [state(p, e) for p, e in files]
    if any(s == "unknown" for s, _ in states):
        return 2
    if all(s == "done" for s, _ in states):
        return 0
    if mode == "check":
        return 1
    for (path, edits), (s, text) in zip(files, states):
        if s != "todo":
            continue
        for old, new in edits:
            text = text.replace(old, new, 1)
        tmp = path + ".andalus-new"
        with open(tmp, "w", encoding="utf-8") as f:
            f.write(text)
        os.chmod(tmp, os.stat(path).st_mode & 0o777)
        os.replace(tmp, path)
    return 0


if __name__ == "__main__":
    sys.exit(main())
