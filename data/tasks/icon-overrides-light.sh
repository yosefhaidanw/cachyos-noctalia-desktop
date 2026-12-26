#!/usr/bin/env bash
# The Andalus app icons on top of the light klassy icon theme: icon-overrides.sh for the light theme.
TASK_CAN_UNDO=1
ANDALUS_ICON_THEME=klassy exec bash "$(dirname "$0")/icon-overrides.sh" "$@"
