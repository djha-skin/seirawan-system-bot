#!/bin/bash
set -euo pipefail
while systemctl --user is-active --quiet seirawan-v023-ledger-variants.service; do sleep 5; done
D="$PWD/microscope/weak-areas"
basefeat=local-force-reserves,profile-compact-memo,profile-grouped-moves,profile-packed-order,profile-material-facts,profile-static-space
cp ../seirawan-system-v023-preprocess-opt/microscope/preprocess/space "$D/baseline"
cargo build --release --locked --features "$basefeat,profile-weak-areas" -j1
cp target/release/seirawan-system "$D/areas"
cargo test --release --locked --features "$basefeat,profile-weak-areas" -j1
exec ../seirawan-system-audit/.venv/bin/python -u "$D/bench.py"
