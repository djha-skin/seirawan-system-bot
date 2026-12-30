#!/bin/bash
set -euo pipefail
R="$HOME/Code/djha-skin/seirawan-system-v023-two-clock"
OLD="$HOME/Code/djha-skin/seirawan-system-v023-weak-area-opt"
D="$R/microscope/two-clock"
while systemctl --user is-active --quiet seirawan-v023-two-clock-bullet; do sleep 5; done
cd "$OLD"
PY="$HOME/Code/djha-skin/seirawan-system-audit/.venv/bin/python"
"$PY" microscope/profile-native/workload.py "$OLD/microscope/weak-areas/areas" 8 >"$D/fixed-old.jsonl"
"$PY" microscope/profile-native/workload.py "$D/engine" 8 >"$D/fixed-new.jsonl"
"$PY" - "$D" <<'PY'
import json,sys,pathlib
d=pathlib.Path(sys.argv[1]); keys=('id','depth','score','move','pv','nodes')
def rows(n):return [{k:x[k] for k in keys} for l in (d/n).read_text().splitlines() if l.startswith('{') for x in [json.loads(l)]]
a,b=rows('fixed-old.jsonl'),rows('fixed-new.jsonl');assert len(a)==len(b)==24
diff=[(x,y) for x,y in zip(a,b) if x!=y];s={'roots':24,'exact':24-len(diff),'diff':diff}
(d/'parity.json').write_text(json.dumps(s,indent=2));print(json.dumps(s));assert not diff
PY
