# Icon overrides (layer on top of klassy-dark → Win11-dark)

| File | Used for | Source (GPL-3.0) |
|---|---|---|
| org.xfce.thunar.svg (+ thunar, Thunar, system-file-manager links) | File Explorer (Thunar) — real Windows 11 Explorer look | Win11-icon-theme `system-file-manager` (yeyushengfan258) |
| btop.svg | btop++ | Fluent-icon-theme `bashtop` (vinceliuice) |

WhatsApp (Brave app) uses `Icon=whatsapp` (set by `data/tasks/brave-user.sh`); the current WhatsApp,
Discord and Teams icons are the "brand-app-icons" tweak (`data/tasks/brand-icons.sh`, see `icons/brand/README.md`).
The Fluent Discord icon that used to be here is gone: Discord's own package icon is current.
Applied by `scripts/apply-icon-overrides.sh` (after Klassy generated klassy-dark).
