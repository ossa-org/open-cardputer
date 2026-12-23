#!/usr/bin/env bash
# Writes an image from dist/ to a Cardputer over USB. This is the only way an update gets onto the
# device. Back up the factory flash first (README.md), because this overwrites all of it.
#
#   scripts/flash.sh [image] [port]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
image="${1:-$ROOT/dist/open-cardputer.bin}"
port="${2:-}"

[ -f "$image" ] || { echo "no image at $image: run scripts/build.sh first" >&2; exit 2; }

if command -v espflash >/dev/null; then
  args=(write-bin --chip esp32s3 0x0 "$image")
  [ -n "$port" ] && args=(--port "$port" "${args[@]}")
  exec espflash "${args[@]}"
fi
if command -v esptool.py >/dev/null || command -v esptool >/dev/null; then
  tool="$(command -v esptool.py || command -v esptool)"
  args=(--chip esp32s3 write_flash 0x0 "$image")
  [ -n "$port" ] && args=(--port "$port" "${args[@]}")
  exec "$tool" "${args[@]}"
fi

cat >&2 <<EOF
Neither espflash nor esptool is installed. Install one, then run:

  espflash write-bin --chip esp32s3 0x0 $image
  esptool.py --chip esp32s3 write_flash 0x0 $image

Put the Cardputer in download mode first: hold the G0 button while you plug in the cable.
EOF
exit 3
