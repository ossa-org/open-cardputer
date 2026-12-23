# Architecture

Open Cardputer is a remote for Open Home. The device is an ESP32-S3 with 512 KB of RAM, no PSRAM, a screen of 240 by 135 pixels and 56 keys. It joins the Wi-Fi, pairs with a portal once with a code, and then shows the things of the home one at a time.

## The face and its runtime

`crates/face` is plain Rust with std. It has no network, no threads and no clock. A runtime, on the device or in the simulator, does the rest:

| The runtime gives | The face gives back |
| --- | --- |
| `press(Key, now)` for each key and each repeat | wishes |
| `hear(News, now)` for what happened outside | wishes |
| `tick(now)` as often as it draws | wishes |
| `draw(&mut Canvas)` when `changed()` is true | pixels in RGB565 |

`now` is in milliseconds, from any start. A wish is one of `Scan`, `Join { ssid, password }`, `Pair { home }`, `Act(Act)`, `Forget` and `Brightness(percent)`. An `Act` has the shape of an act of the Open Home protocol, and a test reads it with the SDK.

`News` is `Settings`, `Networks`, `Joining`, `JoinFailed`, `Homes`, `Waiting`, `Code`, `Paired`, `Things`, `Thing`, `Gone`, `Lost`, `Refused`, `Battery` and `Words`. `Face::read(json)` turns a thing of the portal into a `Thing`, and shares what repeats with the others.

A runtime with Wi-Fi and TLS has to bring:

- the Wi-Fi: scanning, joining and the password kept in flash
- the connection to the portal over TLS, finding homes, pairing with a key, and the reconnect that ends in `Lost`
- the stream of things as JSON, one `Thing` at a time, and `Refused` for an act that failed
- the language, the degrees and the brightness of the person as `Settings`, and the texts of plugins in that language as `Words`
- the battery, the keys with their repeat, and the screen with its backlight

## What the screen shows

One thing fills the screen. The facets of a thing are chosen from its meanings and schemas and not from its name: status, level with on and off, actions with a choice, colour, warmth, writable choices, writable numbers, actions without input, readings and the battery. Tab goes to the next facet. A status with the tone `warning` fills the screen orange and comes first. `weather.sky` and `weather.days` draw the sky and the next days. The device itself is the last card: battery, brightness and disconnect, which asks for OK twice.

A change is shown at once and sent. While a key is held at most five changes a second go out, and the last always does. News of a thing, one or a whole list, does not undo the change for two seconds, and then the last value that the home told is shown. A change that nobody answers is taken back after ten seconds, and a refusal takes it back however late it comes. A level or a number that a schema does not bound, or bounds the wrong way, is not changed, and an integer only gets whole numbers.

## Limits

What comes from outside is bounded by one rule, in `crates/face/src/model.rs`: of one thing the face keeps 64 properties, 32 actions, 64 choices of one property or action and 14 days of a forecast, and the rest is left out. Of the properties those with a meaning or that can be written come first, then the others, each in the order of their names. A text is cut to 256 bytes. A name that a request repeats, such as an id, a property or an action, and is longer than that is left out, or the thing is not read when it is the id of the thing. The Wi-Fi names, the homes and the translations are bounded the same way. A level that a schema asks for and the face does not know is out of reach for everybody, and the level of the caller that it does not know is `view`. The pool of shared specs forgets what no thing uses.

## Memory

| What | Bytes |
| --- | --- |
| The screen, one buffer | 64,800 |
| 100 things of Hue, with what they share | 53,900 |
| The same, with the cache of 160 glyphs, at most 24 KB | 62,800 |
| Fonts, three weights of Inter, in flash | about 171,000 |

The numbers come from `crates/face/tests/memory.rs` with a counting allocator, and the test fails above 70,000 bytes for the things and the glyphs. A thing holds its id, title and values. Its properties and actions point to specs that things of a kind share.

## Drawing

Text is Inter in subsets for Latin, Latin Extended and Cyrillic. `ttf-parser` reads the outlines, `ab_glyph_rasterizer` draws them with anti-aliasing, and a cache of at most 160 glyphs keeps the ones in use. Icons are strokes of the paths of the mockup. Nothing is drawn outside the screen, long names end with an ellipsis, and values shrink to fit.

## The simulator

`crates/simulator` is a window with the screen enlarged four times, the keys of a computer, and a made-up portal that answers wishes a little later, as a real one would. `shots` writes a picture of each screen without a window. `crates/face/tests/pictures.rs` compares the face with the pictures in `docs/screens`.

## Firmware

`firmware/` stays outside the workspace, because it builds for the chip in Docker with its own lock file, and depends on `crates/face` and `crates/board`. `crates/board` holds what needs no hardware and is tested on a computer: the map of pins, the decoding of the keyboard matrix, the layers and the repeat of keys, the dimming of the backlight, the battery percent, the retry of Wi-Fi, the ranking of networks, the line of memory, and the frame of the test build. `firmware/` is the glue: the panel over SPI, the keyboard over I2C, the backlight, the battery, Wi-Fi, NVS and TLS.

Three threads with fixed stacks. `ui` (32 KB, core 1) owns the face, which is not `Send`, the canvas and every part that touches the person, and it draws and sends a frame only when the face says that something changed. `net` (16 KB, core 0) owns the radio and talks to `ui` over two channels of plain data. The main thread (8 KB) logs the memory every ten seconds. The task watchdog is 15 seconds.

A frame goes to the panel in bands of 15 rows through one buffer of 7,200 bytes, because the panel wants the high byte of a pixel first and the canvas holds pixels in the order of the processor. The canvas stays the one screen buffer.

`firmware/src/raw.rs` is the only module with `unsafe`. It holds the random bytes, the heap counters, the watchdog and one TLS connection through `esp-tls`. A portal makes its own certificate, so the chain says nothing about it: the connection gives the SHA-256 of the leaf of that very handshake and the caller compares it with the one kept at pairing. The reason is in the documentation of the module.

Updates go over USB only. The test build, `--probe`, takes keys and gives the picture of the screen over the USB serial line, and is a cargo feature that no release has.

| What | Bytes |
| --- | --- |
| Image of the whole flash, merged | 1,641,056 |
| The program in its partition of 3,145,728 | 1,575,520 (50.1 %) |
| Code in flash | 1,058,260 |
| Read-only data in flash | 399,176 |
| Code in IRAM | 95,715 |
| Static data and bss in DRAM | 20,932 and 15,824 |
| Stacks | 32,768, 16,384 and 8,192 |

The sizes come from `scripts/build.sh`. How much heap is left at run time shows on the device in the line of the log; what was measured is in [docs/hardware.md](docs/hardware.md#seen-on-a-device).
