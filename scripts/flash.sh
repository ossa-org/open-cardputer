#!/usr/bin/env bash
# Writes the firmware to a Cardputer over USB. This is the only way an update gets onto the device.
#
#   scripts/flash.sh [IMAGE] [PORT]          update: bootloader, partition table and program only
#   scripts/flash.sh --first [IMAGE] [PORT]  first flash of a new device: the whole flash from 0x0
#
# An update leaves NVS alone (0x9000 to 0xF000), so the Wi-Fi and the pairing stay. --first writes
# all of the flash and so ERASES them. Back up the factory flash before the first flash (README.md).
# An image built with flash encryption is refused unless OPEN_CARDPUTER_SECURE is set, because
# flashing it burns eFuses.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
first=0
if [ "${1:-}" = "--first" ]; then first=1; shift; fi
image="${1:-$ROOT/dist/open-cardputer.bin}"
port="${2:-}"

[ -f "$image" ] || { echo "no image at $image: run scripts/build.sh first" >&2; exit 2; }

kind="$(python3 -I "$ROOT/scripts/image.py" info "$image")" || exit 2
if [ "$kind" = encrypted ] && [ "${OPEN_CARDPUTER_SECURE:-}" != "burn-fuses-i-understand" ]; then
  echo "refused: $image was built with flash encryption, and flashing it burns eFuses for good." >&2
  echo "Read firmware/README.md, then set OPEN_CARDPUTER_SECURE=burn-fuses-i-understand." >&2
  exit 3
fi

if [ "$first" = 1 ]; then
  echo "FIRST FLASH: all of the flash is written, and the Wi-Fi and the pairing on the device are erased." >&2
  pairs=(0x0 "$image")
else
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  cut="$(python3 -I "$ROOT/scripts/image.py" cut "$image" "$work")" || exit 2
  pairs=()
  while read -r address file; do pairs+=("$address" "$file"); done <<<"$cut"
  echo "update: NVS (0x9000 to 0xF000) is not touched" >&2
fi

if command -v espflash >/dev/null; then
  for ((i = 0; i < ${#pairs[@]}; i += 2)); do
    args=(write-bin --chip esp32s3)
    [ -n "$port" ] && args+=(--port "$port")
    espflash "${args[@]}" "${pairs[i]}" "${pairs[i + 1]}"
  done
  exit 0
fi

tool=()
if command -v esptool.py >/dev/null; then tool=(esptool.py)
elif command -v esptool >/dev/null; then tool=(esptool)
elif command -v uvx >/dev/null; then tool=(uvx --from esptool esptool)
fi
if [ "${#tool[@]}" -gt 0 ]; then
  args=(--chip esp32s3)
  [ -n "$port" ] && args+=(--port "$port")
  exec "${tool[@]}" "${args[@]}" write_flash "${pairs[@]}"
fi

cat >&2 <<EOF
None of espflash, esptool or uvx is installed. Install one of them, for example uv, and run this again.
Put the Cardputer in download mode first: hold the G0 button while you plug in the cable.
EOF
exit 3
