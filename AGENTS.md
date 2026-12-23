# Open Cardputer

Open Cardputer is a remote for [Open Home](https://github.com/ossa-org/open-home) on the M5Stack Cardputer and the Cardputer ADV: a screen of 240 by 135 pixels, 56 keys and no touch. The map of the system is [ARCHITECTURE.md](ARCHITECTURE.md). The look is [docs/design/mockup.html](docs/design/mockup.html), and the pictures of the code are in `docs/screens`.

## Map

Nested `AGENTS.md` files hold area rules and the closest one wins. This repo has none.

| Path | What | Stack | Skill | Risk |
| --- | --- | --- | --- | --- |
| `crates/face` | What the screen shows and what the keys do. No network, no threads, no clock | Rust | | input |
| `crates/simulator` | The face in a window, a made-up portal, and pictures of every screen | Rust | | |
| `docs` | The mockup, the pictures of the screens, decisions | HTML, PNG | | |
| `crates/board` | What the firmware needs that has no hardware in it: pins, keys, backlight, battery, Wi-Fi retry, the probe frame | Rust | | |
| `firmware` | The program for the device: panel, keys, Wi-Fi, TLS. Stays outside the workspace and builds in Docker | Rust | | secrets |
| `scripts` | Build, flash, the probe and its checks | Bash, Python | | |

## Commands

```bash
cargo run -p open-cardputer-simulator
cargo run -p open-cardputer-simulator -- shots
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo llvm-cov --workspace --fail-under-lines 92
scripts/build.sh
scripts/build.sh --probe
scripts/build.sh --check
scripts/check-no-probe.sh
python3 -I scripts/test_probe.py
python3 -I scripts/test_flash.py
```

`shots` writes a picture of every screen into `docs/screens`. A test compares the face with them, so look at the new pictures when a screen changes, and keep them in the same change.

## Rules

**Know no plugin.** No name, type or branch for a kind of thing or a plugin. The screen follows the meanings and the schemas that the SDK defines.

**Keep the face pure.** `crates/face` has no network, no threads and no clock. Time comes in as a parameter, and what the face wants done leaves as a wish for the runtime.

**Stay small.** The face fits 100 things of Hue in less than 70 KB, besides the 64,800 bytes of the screen. A test measures it, and the number is in [ARCHITECTURE.md](ARCHITECTURE.md). Read things with `Face::read`, so that what repeats is shared.

**Keep one screen buffer.** The canvas is one buffer of 240 by 135 pixels in RGB565. There is no second one.

**Deny by default.** A property or an action that the level of the caller does not reach is a reading or is left out. Secrets, free text and objects are never shown.

**Translate every word.** Words of the interface are in `crates/face/i18n`, with the English text as the key. A new one is added to every file, and a test finds what is missing.

**Do not comment code.** Documentation comments on functions, types and modules are fine. Fields, variants and lines inside a body get none.

**Test what broke.** A fix comes with a test that fails without it. Coverage of the workspace holds at 92% of lines.

**Keep `unsafe` in one place.** Only `firmware/src/raw.rs` may hold `unsafe`, and its documentation says why. The firmware keeps `libc` at 0.2.191 and `rustix` at 1.1.6 until `esp-idf-sys` builds with a newer one.

**Never flash from a script that runs by itself.** An update goes over USB, started by a person with `scripts/flash.sh`. Nothing here burns an eFuse, and `flash.sh` refuses an image that uses flash encryption.

**Keep secrets out of the probe.** The test build never sends a key, a token or a Wi-Fi password, and the normal image must not hold the probe (`scripts/check-no-probe.sh`).

## Boundaries

Do not print or commit a password, a key or a token. Nothing personal goes into the repo.

## Git

Commit only when the person asks. Use a conventional commit subject.
