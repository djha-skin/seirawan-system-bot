#!/usr/bin/env bash
# Optional, local CPU-specific build. Usage: scripts/build-pgo.sh completed-games.pgn [...]
set -euo pipefail
if (($# == 0)); then echo "Usage: $0 completed-games.pgn [...]" >&2; exit 2; fi
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
pgns=()
for p in "$@"; do pgns+=("$(realpath "$p")"); done
cd "$repo"
target="$(rustc -vV | sed -n 's/^host: //p')"
tool="$(rustc --print sysroot)/lib/rustlib/$target/bin/llvm-profdata"
if [[ ! -x "$tool" ]]; then echo "Install matching tools: rustup component add llvm-tools" >&2; exit 1; fi
cpu="${PGO_CPU:-native}"
jobs="${PGO_JOBS:-1}"
python="${PYTHON:-python3}"
out="$repo/target/pgo"
mkdir -p "$out"
work="$(mktemp -d "$out/run.XXXXXXXX")"
export CARGO_TARGET_DIR="$work/build"
mkdir -p "$work/profiles"
RUSTFLAGS="-C target-cpu=$cpu -C profile-generate=$work/profiles" cargo build --locked --release --target "$target" --jobs "$jobs"
LLVM_PROFILE_FILE="$work/profiles/train-%p.profraw" "$python" "$repo/scripts/pgo-train.py" "$CARGO_TARGET_DIR/$target/release/seirawan-system" "${pgns[@]}"
"$tool" merge -o "$work/merged.profdata" "$work"/profiles/train-*.profraw
RUSTFLAGS="-C target-cpu=$cpu -C profile-use=$work/merged.profdata" cargo build --locked --release --target "$target" --jobs "$jobs"
cp "$CARGO_TARGET_DIR/$target/release/seirawan-system" "$out/seirawan-system.new"
mv "$out/seirawan-system.new" "$out/seirawan-system"
printf 'PGO binary: %s\nProfile directory: %s\n' "$out/seirawan-system" "$work"
