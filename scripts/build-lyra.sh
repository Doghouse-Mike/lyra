#!/usr/bin/env bash
# build-lyra.sh — end-to-end build of Lyra into dist/lyra/:
#   1. libhybris (the Android linker), its linker shim and the Android stubs
#   2. Rust desktop client and sign-in helper (dist/lyra/lyra, dist/lyra/lyra-signin)
#
# Usage: scripts/build-lyra.sh [OUT_DIR]

set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$REPO/dist/lyra}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"

# ── 0. Verify Android linker binaries ────────────────────────────────────────
verify_real_elf() {
    local f="$1"
    if [ ! -f "$f" ]; then
        echo "error: required Android binary missing: $f" >&2
        exit 1
    fi
    local magic
    magic=$(od -An -t x1 -N 4 "$f" | tr -d ' \n')
    if [ "$magic" != "7f454c46" ]; then
        echo "error: $f is not an ELF binary." >&2
        exit 1
    fi
}
verify_real_elf "$REPO/android/libhybris-core.so"
verify_real_elf "$REPO/android/hybris-linker/q.so"

# ── 1. Stage libhybris & build the Android stubs ────────────────────────────
echo "==> Staging libhybris and building the Android stubs..."
install -m 755 "$REPO/android/libhybris-core.so" "$OUT/libhybris-core.so"
install -m 644 "$REPO/android/NOTICE" "$OUT/NOTICE.libhybris"
mkdir -p "$OUT/hybris-linker"
install -m 644 "$REPO/android/hybris-linker/q.so" "$OUT/hybris-linker/q.so"
# Installed layouts have no compiler, so the stubs ship in android-stubs/ for
# fetch-fairplay-libs.sh to copy next to Apple's libraries. The app's first-run setup
# runs that helper from beside itself, with the pinned list beside it too.
"$REPO/android/build-stubs.sh" "$OUT/android-stubs"
install -m 755 "$REPO/scripts/fetch-fairplay-libs.sh" "$OUT/fetch-fairplay-libs.sh"
install -m 644 "$REPO/android/fairplay-libs.lock" "$OUT/fairplay-libs.lock"

# ── 2. Build Rust binaries (lyra + lyra-signin) ──────────────────────────────
echo "==> Building Rust release binaries (lyra-app, lyra-signin)..."
CARGO_ARGS=(build --release --manifest-path "$REPO/Cargo.toml" -p lyra-app -p lyra-signin)
if [ -n "${CARGO_BUILD_JOBS:-}" ]; then
    CARGO_ARGS+=(-j "$CARGO_BUILD_JOBS")
fi
cargo "${CARGO_ARGS[@]}"

TARGET_DIR="${CARGO_TARGET_DIR:-$REPO/target}"
cp "$TARGET_DIR/release/lyra" "$OUT/lyra"
cp "$TARGET_DIR/release/lyra-signin" "$OUT/lyra-signin"
chmod +x "$OUT/lyra" "$OUT/lyra-signin"

echo "==> Lyra build complete → $OUT"
ls -lh "$OUT/lyra" "$OUT/lyra-signin" "$OUT/libhybris-core.so"
