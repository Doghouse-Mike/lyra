#!/usr/bin/env bash
# Removes build output. Never touches sources or saved sessions under ~/.config/lyra.
#
#   scripts/clean.sh            the built Android stubs and installer staging
#   scripts/clean.sh --dist     also dist/
#   scripts/clean.sh --all      also dist/ and target/
#   scripts/clean.sh --dry-run  only list what would go (combines with the others)
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
dry=false
paths=(android/stubs/out .installer-stage)
for arg in "$@"; do
    case "$arg" in
        -n | --dry-run) dry=true ;;
        --dist) paths+=(dist) ;;
        --all) paths+=(dist target) ;;
        -h | --help) sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "clean.sh: unknown option $arg (see --help)" >&2; exit 2 ;;
    esac
done

removed=0
for rel in $(printf '%s\n' "${paths[@]}" | sort -u); do
    [ -e "$root/$rel" ] || continue
    size="$(du -sh "$root/$rel" 2>/dev/null | cut -f1)"
    if $dry; then
        echo "would remove $rel ($size)"
    else
        rm -rf "${root:?}/$rel"
        echo "removed $rel ($size)"
    fi
    removed=$((removed + 1))
done
[ "$removed" -gt 0 ] || echo "nothing to clean"
