<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.svg">
  <img src="docs/images/banner-light.svg" width="100%" alt="Open Cardputer. The things in your home, in your pocket. A lamp, the weather, a robot and Open Home let go of lines that lead far away, and connect to the Open Cardputer mark, a small computer with a round screen above its keys, instead.">
</picture>

A remote for [Open Home](https://github.com/ossa-org/open-home), on the M5Stack Cardputer.

[![CI](https://github.com/ossa-org/open-cardputer/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/ossa-org/open-cardputer/actions/workflows/ci.yml)
[![Licence](https://img.shields.io/badge/Licence-MIT%20or%20Apache--2.0-555?labelColor=333)](#license)

[Why](#why) · [How it works](#how-it-works) · [What it does](#what-it-does) · [Device](#device) · [Getting started](#getting-started) · [Contributing](#contributing)

</div>

> [!NOTE]
> This is an early version. It runs on a Cardputer v1.1 in a real home, with lamps, the weather and a router. Nobody has tried a Cardputer ADV yet, and a [report](https://github.com/ossa-org/open-cardputer/issues/new?template=device.yml) helps. It needs Open Home 0.2.0 or newer.

## Why

To dim a lamp you unlock a phone, look for the app and wait for it. A remote is quicker, but it usually belongs to one maker and knows only the things of that maker.

[Open Home](https://github.com/ossa-org/open-home) is a portal for the things in your home that runs on your own machine. Open Cardputer puts it on a computer the size of a card, with real keys. It shows whatever your plugins bring, and it needs no account and no cloud.

## How it works

<div align="center">
<img src="docs/images/device.png" width="560" alt="A drawing of the Cardputer: the screen shows the living room at 70 percent brightness, and the keys that move around are orange">
</div>

One thing fills the whole screen. There are no menus, and the same few keys work everywhere:

| Key | What it does |
| --- | --- |
| ↑ ↓ | The thing before, the next thing |
| ← → | Less or more, or another choice |
| OK | Switch, start, or set what you chose |
| Tab | More of the same thing: scenes, colors, readings |
| Any letter | Search for a thing by its name |
| Esc | Back |

It knows no plugin by name. Each thing says what it can do, and the screen is drawn from that, so a plugin that is made tomorrow works without a change here.

## What it does

| | | |
| :---: | :---: | :---: |
| <img src="docs/screens/room.png" width="240" alt="Living room, brightness 70 percent. The warm light fills 70 percent of the screen"> | <img src="docs/screens/scene.png" width="240" alt="Living room, the scene Relax, with an OK button"> | <img src="docs/screens/colours.png" width="240" alt="Sofa, the color purple, with eight colors to choose from"> |
| The light fills as much of the screen as it shines | Arrows choose a scene, OK sets it | Eight ready colors |
| <img src="docs/screens/palette.png" width="240" alt="A palette over the whole screen with a ring on a light purple"> | <img src="docs/screens/snow.png" width="240" alt="Outside, snow, minus 2 degrees, with a cloud and falling snow"> | <img src="docs/screens/days.png" width="240" alt="The weather of the next four days, each with its highest and lowest temperature"> |
| Or any color, with four arrows | The weather outside | The next days |
| <img src="docs/screens/robot-working.png" width="240" alt="Robot, battery 71 percent, cleaning, with a button to pause"> | <img src="docs/screens/robot-room.png" width="240" alt="Robot, clean a room, Kitchen, with an OK button"> | <img src="docs/screens/search.png" width="240" alt="Search for the letter s: Sofa, Christmas tree and Outside, each with its state"> |
| Start and pause a robot | Send it to one room | Type to find a thing |

A person may do on it only what they may do in Open Home. What they can only view has no buttons, and secrets are never shown.

It speaks English, German, Spanish, French, Italian, Dutch, Polish, Portuguese and Russian.

## Device

| | |
| --- | --- |
| Computer | M5Stack [Cardputer](https://docs.m5stack.com/en/core/Cardputer) or [Cardputer ADV](https://docs.m5stack.com/en/core/Cardputer-Adv), with an ESP32-S3 |
| Screen | 240 by 135 pixels |
| Keys | 56 |
| Memory | 512 KB, and 8 MB of flash |
| SD card | Not needed |

## Getting started

Try it in the simulator. It needs [Rust](https://rustup.rs) and no device.

```bash
git clone https://github.com/ossa-org/open-cardputer.git
cd open-cardputer
cargo run -p open-cardputer-simulator
```

A window opens with the screen, enlarged. It takes the arrows, Enter for OK, Tab, Escape, Backspace and letters.

1. Choose any Wi-Fi and type any password. Nothing is really connected.
2. Choose a home. The simulator pairs by itself.
3. Walk through the things with ↑ and ↓.

On Linux the window needs a few libraries. The [CI workflow](.github/workflows/ci.yml) has the line that installs them on Ubuntu.

To put it on a Cardputer, you need a USB cable and [uv](https://docs.astral.sh/uv/), `esptool` or `espflash`. The first flash overwrites everything on the device, so back up the factory flash first, as [firmware/README.md](firmware/README.md#before-the-first-flash) says. Then, in the folder of the repository, get the image of the [newest release](https://github.com/ossa-org/open-cardputer/releases/latest) and write it:

```bash
curl -fLO https://github.com/ossa-org/open-cardputer/releases/latest/download/open-cardputer.bin
scripts/flash.sh --first open-cardputer.bin
```

To update, get the new image and leave out `--first`. The Wi-Fi and the pairing stay:

```bash
scripts/flash.sh open-cardputer.bin
```

To build the image yourself, run `scripts/build.sh`. It needs [Docker](https://www.docker.com), and `scripts/flash.sh` takes its image when you name none.

To pair it with your Open Home:

1. Join your Wi-Fi on the device: choose the network and type the password.
2. The device finds the portals on the network. Choose yours. When none is found, press OK and type its address, with the port when it is not 8443, such as `192.168.1.20:9443`.
3. The device shows a short code. In Open Home, go to You, Devices, press Add device within 5 minutes, and type the code with your password.
4. The things of your home appear. Walk through them with ↑ and ↓.

To make the device forget the home, choose Disconnect on its last card. The Wi-Fi stays. `open-cardputer-demo.bin` of a release has a made-up home instead, to try the keys without a portal.

The Wi-Fi password and the key of the device are stored on it without encryption, and [this is why](docs/decisions/unencrypted-flash.md). Whoever holds the device can read them over USB. If you lose it, remove it in Open Home and change the Wi-Fi password. Before you give it away, erase its flash. [firmware/README.md](firmware/README.md#storage) says how.

## Contributing

Contributions are welcome, also from people without a Cardputer. This opens the screen in a window, with a made-up home:

```bash
cargo run -p open-cardputer-simulator
```

| Document | What it is for |
| --- | --- |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to report, change and review something |
| [ARCHITECTURE.md](ARCHITECTURE.md) | The parts, how they talk, and the memory they take |
| [AGENTS.md](AGENTS.md) | Rules for people and agents changing the repo |
| [firmware/README.md](firmware/README.md) | Back up, build and flash the device, and the test build |
| [docs/hardware.md](docs/hardware.md) | The pins and chips, each with its source and how sure it is |
| [docs/design/mockup.html](docs/design/mockup.html) | The look, as a page that you can click |
| [docs/screens/](docs/screens) | A picture of every screen |
| [docs/decisions/](docs/decisions/README.md) | Decisions that are hard to reverse |
| [MAINTAINERS.md](MAINTAINERS.md) | Who looks after what, and how decisions are made |
| [SECURITY.md](SECURITY.md) | How to report a vulnerability |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | How people treat each other here |

## Related projects

| Project | What it is |
| --- | --- |
| [Open Home](https://github.com/ossa-org/open-home) | The portal this remote is for |
| [Open Home SDK](https://github.com/ossa-org/open-home-sdk) | What a plugin is built with |
| [Open Robot](https://github.com/ossa-org/open-robot) | Roomba and Braava robots, as a desktop app and as a plugin |
| [Open Hue](https://github.com/ossa-org/open-hue) | Philips Hue lights, through the bridge at home |
| [Open Klarta](https://github.com/ossa-org/open-klarta) | Klarta humidifiers, not ready yet |
| [Open Weather](https://github.com/ossa-org/open-weather) | The weather and the air outside |
| [Open MikroTik](https://github.com/ossa-org/open-mikrotik) | The metrics of a MikroTik router |

## License

Open Cardputer is a project of [OSSA](https://github.com/ossa-org), Open Source Software Anything.

Licensed under either of

- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/license/mit>)
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)

at your option. SPDX: `MIT OR Apache-2.0`.

The font Inter is under the SIL Open Font License, in [crates/face/fonts/OFL.txt](crates/face/fonts/OFL.txt). Most icons are from [Lucide](https://lucide.dev), under the licences in [crates/face/LICENSE-ICONS.txt](crates/face/LICENSE-ICONS.txt).

The parts that the image for the device is built from keep their own licences. [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) lists them with their texts.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

### Trademarks

Open Cardputer is an independent project. It is not made, endorsed or supported by M5Stack. M5Stack and Cardputer are names of their owner and are used here only to say which device it runs on.
