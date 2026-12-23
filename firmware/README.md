# Firmware

The program of the Cardputer ADV. It puts `crates/face` on the screen, reads the keyboard, joins Wi-Fi and has a TLS connection that tells the SHA-256 of the certificate it spoke with. The logic that needs no hardware is in `crates/board` and is tested on a computer. This folder is only the glue to the chip, and it is built in Docker, so nothing is installed on the computer.

In this stage the screen shows the made-up home of the face, and the real Wi-Fi flow runs under it: scan, pick a network, type the password on the device.

## Before the first flash

Back up the factory flash of the device, all 8 MB of it. Writing the first image overwrites all of it. Put the device in download mode (hold the G0 button while you plug in the cable), then use `esptool`, or `uvx` if you have uv and no esptool:

```bash
esptool.py --chip esp32s3 --port PORT read_flash 0 0x800000 factory-backup.bin
uvx --from esptool esptool --chip esp32s3 --port PORT read_flash 0 0x800000 factory-backup.bin
```

Keep `factory-backup.bin` somewhere safe, and do not commit it. To go back to it, which overwrites everything including the Wi-Fi and the pairing:

```bash
esptool.py --chip esp32s3 --port PORT write_flash 0 factory-backup.bin
uvx --from esptool esptool --chip esp32s3 --port PORT write_flash 0 factory-backup.bin
```

Nothing in this repository does this for you.

## Build

```bash
scripts/build.sh            # dist/open-cardputer.bin, the image with the made-up home
scripts/build.sh --probe    # dist/open-cardputer-probe.bin, the test build
scripts/build.sh --check    # clippy for the chip
scripts/check-no-probe.sh   # the normal image holds nothing of the probe
```

It needs Docker. The image is `espressif/idf-rust` pinned by its digest in `scripts/build.sh` (rustc 1.93 nightly of the Espressif fork, ESP-IDF v5.5.1). The first build fetches ESP-IDF into the volume `open-cardputer-idf` and the crates into `open-cardputer-registry`, and takes about ten minutes. The build runs with `--ignore-rust-version`, because the workspace asks for Rust 1.94 and the container has 1.93.

`Cargo.lock` of the firmware keeps `libc` at 0.2.191 and `rustix` at 1.1.6. `libc` 0.2.192 does not build with `esp-idf-sys` 0.39.0 (`flock`), and `.github/dependabot.yml` tells Dependabot not to move them. Move them when `esp-idf-sys` builds with a newer `libc`.

The image is one merged file for the whole flash, from 0x0: bootloader, partition table and the program.

## Flash

```bash
scripts/flash.sh --first [image] [port]   # a new device: the whole flash from 0x0
scripts/flash.sh [image] [port]           # an update: bootloader, partition table and program
```

The image is `dist/open-cardputer.bin` unless you name another. The first flash writes all of the flash, so it **erases the Wi-Fi and the pairing**, and says so. An update writes three parts and nothing in NVS (0x9000 to 0xF000): the bootloader at 0x0, the partition table at 0x8000 and the program at 0x10000. `scripts/image.py` cuts the merged image into them and refuses a cut that would touch NVS, and `scripts/test_flash.py` proves it.

It uses `espflash`, then `esptool`, then `uvx --from esptool esptool`, whichever is there first, and says what to do if none is. An update goes over USB and nowhere else: the program has no way to take code from the network.

An image built with flash encryption is refused, whatever it is called, unless `OPEN_CARDPUTER_SECURE=burn-fuses-i-understand` is set. The script finds it by the partition table inside the image, where such a build marks a partition as encrypted. It cannot see an image that was made some other way, so flash only images that `scripts/build.sh` made.

## The test build

`--probe` adds a serial line on the USB port that takes keys and sends the picture of the screen, so that the face can be looked at on the real panel without a person pressing keys. It is a cargo feature, never in a release, and the marker `open-cardputer-probe` is in its image and in no other.

```bash
scripts/probe.py --port PORT ping
scripts/probe.py --port PORT key down
scripts/probe.py --port PORT type "text"
scripts/probe.py --port PORT shot screen.png
scripts/probe.py --port PORT mem
scripts/probe.py --port PORT tls home.local:8443
```

`mem` tells the line of memory (free, largest, lowest, what each stack has left) and whether Wi-Fi is up, so ask it before and after joining. `tls` tells the SHA-256 of the leaf certificate of that very connection, whether the chain was trusted, and the same line of memory while the connection is open. The probe never gives out a key, a token or a Wi-Fi password: the picture of the screen where a password is typed is a grey one, and keys typed over the line are not stored. `python3 -I scripts/test_probe.py` tests the script without a port.

## Memory and threads

| Thread | Stack | Core | Does |
| --- | --- | --- | --- |
| `ui` | 32 KB | 1 | the face, the canvas, the panel, the keys, the backlight, the battery |
| `net` | 16 KB | 0 | Wi-Fi scan, join and rejoin |
| main | 8 KB | any | logs the memory every 10 seconds, with the stack left of each thread |

The face is not `Send`, so it lives on `ui`. The task watchdog is 15 seconds and watches `ui`. The log line is `mem free=.. largest=.. lowest=.. ui=.. net=.. main=..`.

## Encrypted storage

By default the Wi-Fi password and the keys are in NVS, which is not encrypted, and the flash is not. `scripts/build.sh --secure` builds an image with encrypted NVS and flash encryption in development mode (`sdkconfig.secure`, `partitions.secure.csv`, cargo feature `secure-nvs`). Its image goes to `secure/`, never to `dist/`. Flashing it **burns eFuses and cannot be undone**, so both `build.sh` and `flash.sh` refuse unless `OPEN_CARDPUTER_SECURE=burn-fuses-i-understand` is set, and no normal flash does any of it. This step was built but never run on a device.
