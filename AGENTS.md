# Open Cardputer

Open Cardputer is a remote for [Open Home](https://github.com/ossa-org/open-home) on the M5Stack Cardputer and the Cardputer ADV: a screen of 240 by 135 pixels, 56 keys and no touch. The map of the system is [ARCHITECTURE.md](ARCHITECTURE.md). The look is [docs/design/mockup.html](docs/design/mockup.html), and the pictures of the code are in `docs/screens`.

## Map

Nested `AGENTS.md` files hold area rules and the closest one wins. This repo has none.

| Path | What | Stack | Skill | Risk |
| --- | --- | --- | --- | --- |
| `crates/face` | What the screen shows and what the keys do. No network, no threads, no clock | Rust | | input |
| `crates/home` | The client of Open Home: finds the portal, pairs, signs in, reads things, acts. Ports for TLS, kept data, random bytes and time. Builds for the device | Rust | | auth, secrets |
| `crates/host` | The ports of a computer: rustls, a file with mode 600, the system clock. The tests of the client with a stub portal over TLS | Rust | | secrets |
| `crates/simulator` | The face in a window, with a made-up portal or with the client and a real one, and pictures of every screen | Rust | | |
| `docs` | The mockup, the pictures of the screens, decisions | HTML, PNG | | |
| `crates/board` | What the firmware needs that has no hardware in it: pins, keys, backlight, battery, Wi-Fi retry, the order of Wi-Fi events, the gate of the random bytes, TLS error mapping, the probe frame | Rust | | |
| `firmware` | The program for the device: panel, keys, Wi-Fi, TLS, and the two threads of the client of Open Home. Stays outside the workspace and builds in Docker | Rust | | secrets |
| `scripts` | Build, flash, the probe and its checks, the list of licences | Bash, Python | | |

## Commands

```bash
cargo run -p open-cardputer-simulator
cargo run -p open-cardputer-simulator -- shots
cargo run -p open-cardputer-simulator -- --home 192.168.1.20
OPEN_HOME=path/to/open-home-server cargo test -p open-cardputer-host --test real_portal -- --ignored
cargo test --release -p open-cardputer-host --test memory -- --nocapture
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo llvm-cov --workspace --fail-under-lines 93
scripts/build.sh
scripts/build.sh --probe
scripts/build.sh --demo
scripts/build.sh --check
scripts/check-no-probe.sh
python3 -I scripts/test_probe.py
python3 -I scripts/test_flash.py
python3 -I scripts/licenses.py --check
```

A tag `v*` on `main` that names the version in both `Cargo.toml` files publishes a release with the image. The steps are in [MAINTAINERS.md](MAINTAINERS.md#releases).

`shots` writes a picture of every screen into `docs/screens`. A test compares the face with them, so look at the new pictures when a screen changes, and keep them in the same change.

## Rules

**Know no plugin.** No name, type or branch for a kind of thing or a plugin. The screen follows the meanings and the schemas that the SDK defines. [Screens from meanings](docs/decisions/screens-from-meanings.md).

**Keep the face pure.** `crates/face` has no network, no threads and no clock. Time comes in as a parameter, and what the face wants done leaves as a wish for the runtime.

**Keep the client portable.** `crates/home` takes everything from the platform through the traits of `ports.rs`, and depends on nothing that does not build for `xtensa-esp32s3-espidf`: no `ring`, no `aws-lc`, no `tokio`. Only `crates/host` may use `rustls`.

**Check the connection before a secret.** A token, a ticket or a request for a session goes only on a connection whose leaf is in the last list that the paired home signed, or that the platform trusts for the name. Nothing secret goes into a log, an error or `Debug`. [docs/devices.md of Open Home](https://github.com/ossa-org/open-home/blob/main/docs/devices.md) is the protocol.

**Stay small.** The face fits 100 things of Hue in less than 70 KB, besides the 64,800 bytes of the screen. A test measures it, and the number is in [ARCHITECTURE.md](ARCHITECTURE.md). Read things with `Face::read`, so that what repeats is shared.

**Take random bytes only from the gate.** A key or a nonce comes from `raw::fill_random`, which asks the hardware generator only while the radio is on, and the radio thread shuts the gate when it stops. The call to the hardware is private to `raw.rs`, so no other code can reach it, and bytes that were drawn while the gate shut are wiped and drawn again.

**Never let the screen thread wait for the network.** The client runs on its own two threads (`home-requests`, `home-stream`) with the stacks of `Config`. The screen thread only hands it commands that do not block, and the watchdog watches only that thread.

**Keep the made-up home out of the real build.** It is the feature `demo`, off by default, and has its own image.

**Keep one screen buffer.** The canvas is one buffer of 240 by 135 pixels in RGB565. There is no second one.

**Deny by default.** A property or an action that the level of the caller does not reach is a reading or is left out. Secrets, free text and objects are never shown.

**Translate every word.** Words of the interface are in `crates/face/i18n`, with the English text as the key. A new one is added to every file, and a test finds what is missing.

**Name every part of the image.** After a dependency changes, `python3 -I scripts/licenses.py` writes `THIRD-PARTY-LICENSES.txt` again. A part that does not come through Cargo is added to the list in that script.

**Do not comment code.** Documentation comments on functions, types and modules are fine. Fields, variants and lines inside a body get none.

**Test what broke.** A fix comes with a test that fails without it. Coverage of the workspace holds at 93% of lines.

**Keep `unsafe` in one place.** Only `firmware/src/raw.rs` may hold `unsafe`, and its documentation says why. The firmware keeps `libc` at 0.2.191 and `rustix` at 1.1.6 until `esp-idf-sys` builds with a newer one.

**Never flash from a script that runs by itself.** An update goes over USB, started by a person with `scripts/flash.sh`. Nothing here burns an eFuse, and `flash.sh` refuses an image that uses flash encryption. [Unencrypted flash](docs/decisions/unencrypted-flash.md).

**Keep secrets out of the probe.** The test build never sends a key, a token or a Wi-Fi password, and the normal image must not hold the probe (`scripts/check-no-probe.sh`).

## Boundaries

Do not print or commit a password, a key or a token. Nothing personal goes into the repo.

## Git

Commit only when the person asks. Use a conventional commit subject.
