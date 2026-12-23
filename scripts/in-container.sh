#!/usr/bin/env bash
# Runs inside the build image, started by scripts/build.sh.
set -euo pipefail

source /home/esp/export-esp.sh
export PATH=/home/esp/.cargo/bin:$PATH RUSTUP_HOME=/home/esp/.rustup CARGO_HOME=/home/esp/.cargo
(cd / && git config --global --add safe.directory "*")

if [ ! -f Cargo.lock ]; then
  cargo generate-lockfile
  for rustix in 1.1.6 1.1.5 1.1.4; do
    cargo update -p rustix@1.1.7 --precise "$rustix" && break
  done
  cargo update -p libc --precise 0.2.191
fi
grep -A1 'name = "libc"' Cargo.lock | grep -q '0.2.191'

features=demo
defaults="sdkconfig.defaults"
target=target
name=open-cardputer
out=/work/dist
case "$MODE" in
  probe)
    features=demo,probe
    defaults="sdkconfig.defaults;sdkconfig.probe"
    target=target/probe
    name=open-cardputer-probe
    ;;
  secure)
    features=demo,secure-nvs
    defaults="sdkconfig.defaults;sdkconfig.secure"
    target=target/secure
    name=open-cardputer-secure
    out=/work/secure
    ;;
esac
export ESP_IDF_SDKCONFIG_DEFAULTS="$defaults"
export CARGO_TARGET_DIR="/work/firmware/$target"

if [ "$MODE" = check ]; then
  cargo clippy --release --locked --ignore-rust-version --features demo -- -D warnings
  cargo clippy --release --locked --ignore-rust-version --features demo,probe -- -D warnings
  exit 0
fi

partitions=partitions.csv
[ "$MODE" = secure ] && partitions=partitions.secure.csv

mkdir -p "$out"
cargo build --release --locked --ignore-rust-version --features "$features"
elf="$CARGO_TARGET_DIR/xtensa-esp32s3-espidf/release/open-cardputer"
espflash save-image --chip esp32s3 --flash-size 8mb --merge --skip-padding --partition-table "$partitions" \
  "$elf" "$out/$name.bin"
cp "$elf" "$out/$name.elf"

ls -l "$out/$name.bin"
xtensa-esp32s3-elf-size "$elf"
xtensa-esp32s3-elf-size -A "$elf" | grep -E "^\.(dram0|iram0|flash)" || true
