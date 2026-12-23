#!/usr/bin/env bash
# Proves that the normal image holds nothing of the test build. The marker text is in the code of
# the probe and nowhere else, so it must be in the probe image and not in the normal one.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
marker="open-cardputer-probe"
normal="$ROOT/dist/open-cardputer.bin"
probe="$ROOT/dist/open-cardputer-probe.bin"

for file in "$normal" "$probe" "${normal%.bin}.elf" "${probe%.bin}.elf"; do
  [ -f "$file" ] || { echo "missing $file: build both images first" >&2; exit 2; }
done

status=0
for file in "$normal" "${normal%.bin}.elf"; do
  if grep -aq -- "$marker" "$file"; then
    echo "FAIL: the normal build holds the probe: $file" >&2
    status=1
  else
    echo "ok: no probe in $(basename "$file")"
  fi
done
for file in "$probe" "${probe%.bin}.elf"; do
  if grep -aq -- "$marker" "$file"; then
    echo "ok: probe in $(basename "$file")"
  else
    echo "FAIL: the probe build lacks its marker: $file" >&2
    status=1
  fi
done
exit $status
