# Open Cardputer

Open Cardputer is a remote for [Open Home](https://github.com/ossa-org/open-home) on the M5Stack Cardputer ADV: a screen of 240 by 135 pixels, 56 keys and no touch. The map of the system is [ARCHITECTURE.md](ARCHITECTURE.md). The look is [docs/design/mockup.html](docs/design/mockup.html), and the pictures of the code are in `docs/screens`.

## Map

Nested `AGENTS.md` files hold area rules and the closest one wins. This repo has none.

| Path | What | Stack | Skill | Risk |
| --- | --- | --- | --- | --- |
| `crates/face` | What the screen shows and what the keys do. No network, no threads, no clock | Rust | | input |
| `crates/home` | The client of Open Home: finds the portal, pairs, signs in, reads things, acts. Ports for TLS, kept data, random bytes and time. Builds for the device | Rust | | auth, secrets |
| `crates/host` | The ports of a computer: rustls, a file with mode 600, the system clock. The tests of the client with a stub portal over TLS | Rust | | secrets |
| `crates/simulator` | The face in a window, with a made-up portal or with the client and a real one, and pictures of every screen | Rust | | |
| `docs` | The mockup, the pictures of the screens, decisions | HTML, PNG | | |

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
cargo llvm-cov --workspace --fail-under-lines 92
```

`shots` writes a picture of every screen into `docs/screens`. A test compares the face with them, so look at the new pictures when a screen changes, and keep them in the same change.

## Rules

**Know no plugin.** No name, type or branch for a kind of thing or a plugin. The screen follows the meanings and the schemas that the SDK defines.

**Keep the face pure.** `crates/face` has no network, no threads and no clock. Time comes in as a parameter, and what the face wants done leaves as a wish for the runtime.

**Keep the client portable.** `crates/home` takes everything from the platform through the traits of `ports.rs`, and depends on nothing that does not build for `xtensa-esp32s3-espidf`: no `ring`, no `aws-lc`, no `tokio`. Only `crates/host` may use `rustls`.

**Check the connection before a secret.** A token, a ticket or a request for a session goes only on a connection whose leaf is in the last list that the paired home signed, or that the platform trusts for the name. Nothing secret goes into a log, an error or `Debug`. [docs/devices.md of Open Home](https://github.com/ossa-org/open-home/blob/main/docs/devices.md) is the protocol.

**Stay small.** The face fits 100 things of Hue in less than 70 KB, besides the 64,800 bytes of the screen. A test measures it, and the number is in [ARCHITECTURE.md](ARCHITECTURE.md). Read things with `Face::read`, so that what repeats is shared.

**Keep one screen buffer.** The canvas is one buffer of 240 by 135 pixels in RGB565. There is no second one.

**Deny by default.** A property or an action that the level of the caller does not reach is a reading or is left out. Secrets, free text and objects are never shown.

**Translate every word.** Words of the interface are in `crates/face/i18n`, with the English text as the key. A new one is added to every file, and a test finds what is missing.

**Do not comment code.** Documentation comments on functions, types and modules are fine. Fields, variants and lines inside a body get none.

**Test what broke.** A fix comes with a test that fails without it. Coverage of the workspace holds at 92% of lines.

## Boundaries

Do not print or commit a password, a key or a token. Nothing personal goes into the repo.

## Git

Commit only when the person asks. Use a conventional commit subject.
