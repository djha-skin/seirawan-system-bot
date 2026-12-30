#!/bin/bash
set -euo pipefail
cd "$HOME/Code/djha-skin/seirawan-system-v023-two-clock"
export PATH="$HOME/.cargo/bin:/usr/local/bin:/usr/bin:/bin"
FEATURES=local-force-reserves,profile-compact-memo,profile-grouped-moves,profile-packed-order,profile-material-facts,profile-static-space,profile-weak-areas
cargo test --release --locked --offline -j1 --features "$FEATURES"
cargo build --release --locked --offline -j1 --features "$FEATURES"
cp target/release/seirawan-system microscope/two-clock/engine
sha256sum microscope/two-clock/engine
