#!/usr/bin/env bash
# Builds the firmware in Docker and writes one merged image to dist/. Nothing is installed on this
# computer and nothing is flashed.
#
#   scripts/build.sh                 the image with the made-up home (feature "demo")
#   scripts/build.sh --probe         the test build, image dist/open-cardputer-probe.bin
#   scripts/build.sh --secure        image in secure/, never in dist/; refused unless OPEN_CARDPUTER_SECURE=burn-fuses-i-understand
#   scripts/build.sh --check         the clippy check for the chip, no image
set -euo pipefail

IMAGE="espressif/idf-rust@sha256:9eeecc8e2fa3ebf4cd78d1bf7de69c24af77d7e9ec0da3034c07471df0547178"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

mode=release
for argument in "$@"; do
  case "$argument" in
    --probe) mode=probe ;;
    --secure) mode=secure ;;
    --check) mode=check ;;
    *) echo "unknown option: $argument" >&2; exit 2 ;;
  esac
done

if [ "$mode" = secure ] && [ "${OPEN_CARDPUTER_SECURE:-}" != "burn-fuses-i-understand" ]; then
  echo "refused: --secure sets up flash encryption, which burns fuses and cannot be undone." >&2
  echo "Read firmware/README.md, then set OPEN_CARDPUTER_SECURE=burn-fuses-i-understand." >&2
  exit 3
fi

command -v docker >/dev/null || { echo "docker is needed" >&2; exit 4; }
mkdir -p "$ROOT/dist"

exec docker run --rm --user root \
  -e "MODE=$mode" \
  -v "$ROOT:/work" \
  -v open-cardputer-target:/work/firmware/target \
  -v open-cardputer-idf:/work/firmware/.embuild \
  -v open-cardputer-registry:/home/esp/.cargo/registry \
  -w /work/firmware \
  "$IMAGE" bash /work/scripts/in-container.sh
