#!/usr/bin/env bash
# Builds the firmware in Docker and writes one merged image to dist/. Nothing is installed on this
# computer and nothing is flashed. The repository is mounted read-only, without .git, and only
# dist/ can be written.
#
#   scripts/build.sh                 the image that shows the real home, dist/open-cardputer.bin
#   scripts/build.sh --probe         the test build with the real home, dist/open-cardputer-probe.bin
#   scripts/build.sh --demo          the image with the made-up home (feature "demo"), dist/open-cardputer-demo.bin
#   scripts/build.sh --check         the clippy check for the chip, no image
set -euo pipefail

IMAGE="espressif/idf-rust@sha256:9eeecc8e2fa3ebf4cd78d1bf7de69c24af77d7e9ec0da3034c07471df0547178"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# Every checkout is mounted at /work and Cargo goes by the dates of files, so two checkouts that share
# one build folder would get parts of each other.
TARGET="open-cardputer-target-$(printf '%s' "$ROOT" | cksum | cut -d ' ' -f 1)"

mode=release
for argument in "$@"; do
  case "$argument" in
    --probe) mode=probe ;;
    --demo) mode=demo ;;
    --check) mode=check ;;
    *) echo "unknown option: $argument" >&2; exit 2 ;;
  esac
done

command -v docker >/dev/null || { echo "docker is needed" >&2; exit 4; }
mkdir -p "$ROOT/dist" "$ROOT/firmware/target" "$ROOT/firmware/.embuild"

git_mount=()
if [ -f "$ROOT/.git" ]; then
  git_mount=(-v /dev/null:/work/.git:ro)
elif [ -d "$ROOT/.git" ]; then
  git_mount=(--tmpfs /work/.git)
fi

exec docker run --rm --user root \
  -e "MODE=$mode" \
  -v "$ROOT:/work:ro" \
  "${git_mount[@]}" \
  -v "$ROOT/dist:/work/dist" \
  -v "$TARGET:/work/firmware/target" \
  -v open-cardputer-idf:/work/firmware/.embuild \
  -v open-cardputer-registry:/home/esp/.cargo/registry \
  -w /work/firmware \
  "$IMAGE" bash /work/scripts/in-container.sh
