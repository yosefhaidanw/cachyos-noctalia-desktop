#!/usr/bin/env bash
# Desktop layouts: install the `desktop-layout` switcher, its layouts file, enable the reviewed
# Noctalia plugins the layouts use, and apply the default "Lock Screen" layout.
# Run inside the Plasma session with Noctalia running (systemctl --user start noctalia), NOT as root.
# Then run scripts/apply-shortcuts.py for Win+Alt+L / Win+Alt+Shift+L. See docs/09-desktop-layouts.md.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
bk="$HOME/Backups/desktop-layouts-$(date +%Y%m%d-%H%M%S)"; mkdir -p "$bk"

command -v noctalia >/dev/null || { echo "noctalia not installed"; exit 1; }
noctalia msg plugins list >/dev/null 2>&1 || { echo "Noctalia is not running: systemctl --user start noctalia"; exit 1; }

# 1. The switcher (single-file Python 3 script, stdlib only) and the layouts file
install -Dm755 "$here/scripts/desktop-layout.py" "$HOME/.local/bin/desktop-layout"
lay="$HOME/.config/desktop-layouts/layouts.toml"
[ -e "$lay" ] && cp "$lay" "$bk/"
install -Dm644 "$here/dotfiles/.config/desktop-layouts/layouts.toml" "$lay"

# 2. Fit the layouts to this machine's primary output (connector + logical size)
python3 -I - "$lay" <<'EOF'
import json, re, subprocess, sys
p = sys.argv[1]
try:
    outs = json.loads(subprocess.run(["kscreen-doctor", "-j"], capture_output=True, text=True).stdout)["outputs"]
except Exception:
    sys.exit("kscreen-doctor failed; edit output/width/height in " + p + " by hand")
outs = sorted((o for o in outs if o.get("enabled")), key=lambda o: o.get("priority", 99))
o = outs[0]
m = next(x for x in o["modes"] if x["id"] == o["currentModeId"])["size"]
s = float(o.get("scale") or 1)
w, h = round(m["width"] / s), round(m["height"] / s)
t = open(p).read()
t = re.sub(r'(?m)^output = ".*"$', f'output = "{o["name"]}"', t, count=1)
t = re.sub(r"(?m)^width = \d+$", f"width = {w}", t, count=1)
t = re.sub(r"(?m)^height = \d+$", f"height = {h}", t, count=1)
open(p, "w").write(t)
print(f"layouts fitted to {o['name']} {w}x{h}")
EOF

# 3. Plugins the layouts use (code-reviewed; see docs/09-desktop-layouts.md). Enabling one at a
#    time with a pause: a burst of IPC calls can fail with "Resource temporarily unavailable".
plugins=(nirusaki/clearclock styrish/modernclock imkruma/cookie-clock mezoahmedii/quranwidget
         yahya637/process-monitor noctalia/lyrics noctalia/timer)
for p in "${plugins[@]}"; do
  for try in 1 2 3; do
    if noctalia msg plugins enable "$p" >/dev/null 2>&1; then echo "  enabled $p"; break; fi
    sleep 3
  done
  sleep 5
done

# 4. Default layout (also writes the Noctalia settings for it)
cp "$HOME/.local/state/noctalia/settings.toml" "$bk/" 2>/dev/null || true
sleep 3
"$HOME/.local/bin/desktop-layout" set lockscreen
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
kbuildsycoca6 >/dev/null 2>&1 || true
echo "Done (backup in $bk). Next: python3 scripts/apply-shortcuts.py  -> Win+Alt+L cycles layouts."
