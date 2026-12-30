#!/bin/bash
set -euo pipefail
D="$PWD/microscope/profile-variants"
for name in memo grouped packed combined; do
  case "$name" in
    memo) features=profile-compact-memo;;
    grouped) features=profile-grouped-moves;;
    packed) features=profile-packed-order;;
    combined) features=profile-compact-memo,profile-grouped-moves,profile-packed-order;;
  esac
  echo "BUILD $name $features"
  cargo build --release --locked -j1 --features "local-force-reserves,$features"
  cp target/release/seirawan-system "$D/$name"
  sha256sum "$D/$name"
done
cargo test --release --locked -j1 --features local-force-reserves,profile-compact-memo,profile-grouped-moves,profile-packed-order
exec ../seirawan-system-audit/.venv/bin/python -u "$D/bench-variants.py"
