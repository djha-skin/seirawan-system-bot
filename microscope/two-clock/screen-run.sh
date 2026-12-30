#!/bin/bash
set -euo pipefail
cd "$HOME/Code/djha-skin/seirawan-system-v023-two-clock"
D=microscope/two-clock
while systemctl --user is-active --quiet seirawan-v023-two-clock-build; do sleep 5; done
test -x "$D/engine"
grep -q 'UCI smoke passed' "$D/smoke.log"
exec "$HOME/Code/djha-skin/seirawan-system-audit/.venv/bin/python" "$D/screen.py" "$1"
