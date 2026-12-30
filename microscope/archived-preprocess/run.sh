#!/bin/bash
set -euo pipefail
D="$PWD/microscope/preprocess"
basefeat=local-force-reserves,profile-compact-memo,profile-grouped-moves,profile-packed-order,profile-material-facts
B="$PWD/../seirawan-system-v023-profile-integration/microscope/integration/integrated"
for i in {1..360}; do if test -x "$B"; then break;fi; sleep 2; done
test -x "$B";cp "$B" "$D/baseline"
for n in space masks both; do
 case "$n" in space) f=profile-static-space;; masks) f=profile-reserve-masks;; both) f=profile-static-space,profile-reserve-masks;; esac
 echo "BUILD $n"
 cargo build --release --locked --features "$basefeat,$f" -j1
 cp target/release/seirawan-system "$D/$n"
 sha256sum "$D/$n"
done
cargo test --release --locked --features "$basefeat,profile-static-space,profile-reserve-masks" -j1
exec ../seirawan-system-audit/.venv/bin/python -u "$D/bench.py"
