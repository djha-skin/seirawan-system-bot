#!/bin/bash
set -euo pipefail
for i in {1..180}; do
  if test -s microscope/world-validation-144.json && ../seirawan-system-audit/.venv/bin/python -c 'import json;assert len(json.load(open("microscope/world-validation-144.json"))["fixtures"])==144' 2>/dev/null; then
    exec ../seirawan-system-audit/.venv/bin/python -u microscope/validate_force.py world-validation-144
  fi
  sleep 5
done
exit 1
