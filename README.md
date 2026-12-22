# Open Cardputer

A remote for [Open Home](https://github.com/ossa-org/open-home) on the M5Stack Cardputer ADV. One thing fills the whole screen: arrows change it, OK does it, and any letter searches.

This repository has the face, which is everything the screen shows and the keys do, and a simulator. The program for the device comes later.

```bash
cargo run -p open-cardputer-simulator
```

The window takes the keyboard of the computer: arrows, Enter, Tab, Escape, Backspace and letters. It pairs with a made-up home. `cargo run -p open-cardputer-simulator -- shots` writes a picture of every screen into `docs/screens`.

See [ARCHITECTURE.md](ARCHITECTURE.md) for how it is built, and [docs/design/mockup.html](docs/design/mockup.html) for the look.

## Licence

MIT or Apache 2.0, at your option. The font Inter is under the SIL Open Font License, in `crates/face/fonts/OFL.txt`.
