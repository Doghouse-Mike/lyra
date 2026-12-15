#!/usr/bin/env bash
# Mid-transition frames: replays each input script and snaps partway through its motion.
set -euo pipefail
bin=${LYRA_BIN:-${CARGO_TARGET_DIR:-target}/debug/lyra}
out=crates/lyra-app/snaps
s=crates/lyra-app/scripts
snap() { "$bin" --scene "$1" --script "$s/$2.json" --snap "$out/mid-$2-$3.png" --at "$3" --size 1440x900 --scale 1 >/dev/null 2>&1 && echo "ok $2 $3" || echo "FAIL $2 $3"; }
snap home-playing collapse-sidebar 0.42
snap home-playing open-now-playing 0.45
snap home open-album 0.48
snap home nav-albums 0.42
