#!/bin/bash
set -euo pipefail
D="$PWD/microscope/eval-variants"
for n in material weak combined; do
  case "$n" in material) feat=profile-material-facts;; weak) feat=profile-weak-fast;; combined) feat=profile-material-facts,profile-weak-fast;; esac
  echo "BUILD $n $feat"
  cargo build --release --locked -j1 --features "local-force-reserves,$feat"
  cp target/release/seirawan-system "$D/$n"
  sha256sum "$D/$n"
done
cargo test --release --locked -j1 --features local-force-reserves,profile-material-facts,profile-weak-fast
cargo test --release --locked --features local-force-reserves,profile-material-facts,profile-weak-fast --lib profile_terms -- --ignored --nocapture >"$D/combined-micro.log" 2>&1
exec ../seirawan-system-audit/.venv/bin/python -u "$D/bench.py"
