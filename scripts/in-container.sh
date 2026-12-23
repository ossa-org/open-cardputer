#!/usr/bin/env bash
# Runs inside the build image, started by scripts/build.sh.
set -euo pipefail

source /home/esp/export-esp.sh
export PATH=/home/esp/.cargo/bin:$PATH RUSTUP_HOME=/home/esp/.rustup CARGO_HOME=/home/esp/.cargo
(cd / && git config --global --add safe.directory "*")

[ -f Cargo.lock ] || { echo "firmware/Cargo.lock is missing: the build is locked" >&2; exit 2; }
grep -A1 'name = "libc"' Cargo.lock | grep -q '0.2.191'

features=""
defaults="sdkconfig.defaults"
target=target
name=open-cardputer
out=/work/dist
case "$MODE" in
  probe)
    features=probe
    defaults="sdkconfig.defaults;sdkconfig.probe"
    target=target/probe
    name=open-cardputer-probe
    ;;
  demo)
    features=demo
    target=target/demo
    name=open-cardputer-demo
    ;;
esac
export ESP_IDF_SDKCONFIG_DEFAULTS="$defaults"
export CARGO_TARGET_DIR="/work/firmware/$target"

if [ "$MODE" = check ]; then
  for set in "" probe demo; do
    cargo clippy --release --locked --ignore-rust-version --features "$set" -- -D warnings
  done
  exit 0
fi

partitions=partitions.csv

cargo build --release --locked --ignore-rust-version --features "$features"
elf="$CARGO_TARGET_DIR/xtensa-esp32s3-espidf/release/open-cardputer"
espflash save-image --chip esp32s3 --flash-size 8mb --merge --skip-padding --partition-table "$partitions" \
  "$elf" "$out/$name.bin"
cp "$elf" "$out/$name.elf"

ls -l "$out/$name.bin"
xtensa-esp32s3-elf-size "$elf"
xtensa-esp32s3-elf-size -A "$elf" | grep -E "^\.(dram0|iram0|flash)" || true
