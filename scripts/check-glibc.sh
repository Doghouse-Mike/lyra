#!/usr/bin/env bash
# Fails when an ELF file under DIR needs a glibc newer than MAX (default 2.35, Ubuntu 22.04).
# AppImages run on the host's glibc, so a binary built on a newer system will not start on
# an older one. GLIBC_ABI_DT_RELR (emitted by recent linkers) counts as too new.
# The hybris linker shim is skipped: it is loaded by the Android linker, not glibc.
#
# Usage: scripts/check-glibc.sh DIR [MAX]
set -euo pipefail

dir="${1:?usage: check-glibc.sh DIR [MAX]}"
max="${2:-2.35}"
command -v objdump >/dev/null || { echo "check-glibc: objdump (binutils) is required" >&2; exit 2; }

is_elf() { [ "$(od -An -tx1 -N4 "$1" 2>/dev/null | tr -d ' \n')" = 7f454c46 ]; }
# Highest GLIBC_x.y a file imports, or GLIBC_ABI_DT_RELR, or nothing.
needs() {
    objdump -T "$1" 2>/dev/null | grep -oE 'GLIBC_(ABI_DT_RELR|[0-9]+(\.[0-9]+)*)' | sort -u |
        awk '/DT_RELR/ { relr = 1 } !/DT_RELR/ { v[++n] = substr($0, 7) }
             END { if (relr) { print "GLIBC_ABI_DT_RELR"; exit }
                   if (n) { cmd = "sort -V | tail -1"; for (i = 1; i <= n; i++) print v[i] | cmd } }'
}

checked=0
bad=0
while IFS= read -r -d '' f; do
    is_elf "$f" || continue
    checked=$((checked + 1))
    need="$(needs "$f" || true)"
    case "$need" in
        "") ;;
        GLIBC_ABI_DT_RELR)
            echo "FAIL ${f#"$dir"/}: needs GLIBC_ABI_DT_RELR (linked by a too-new toolchain)"
            bad=$((bad + 1)) ;;
        *)
            if [ "$(printf '%s\n%s\n' "$need" "$max" | sort -V | tail -1)" != "$max" ]; then
                echo "FAIL ${f#"$dir"/}: needs GLIBC_$need (newer than $max)"
                bad=$((bad + 1))
            fi ;;
    esac
done < <(find "$dir" -type f -not -path '*/hybris-linker/*' -print0)

echo "check-glibc: $checked ELF files, $bad need a glibc newer than $max"
[ "$bad" -eq 0 ]
