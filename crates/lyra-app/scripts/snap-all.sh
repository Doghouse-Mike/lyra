#!/usr/bin/env bash
# Renders every reference scene into crates/lyra-app/snaps/ (run from the workspace root after
# `cargo build -p lyra-app`). Usage: snap-all.sh [scene...]
set -euo pipefail
bin=${LYRA_BIN:-${CARGO_TARGET_DIR:-target}/debug/lyra}
out=crates/lyra-app/snaps
mkdir -p "$out"
scenes=("$@")
if [ ${#scenes[@]} -eq 0 ]; then
  mapfile -t scenes < <("$bin" --list-scenes | awk '{print $1}')
fi
for sc in "${scenes[@]}"; do
  "$bin" --scene "$sc" --snap "$out/$sc.png" --size 1440x900 --scale 1 --settle >/dev/null 2>&1 \
    && echo "ok $sc" || echo "FAIL $sc"
done
