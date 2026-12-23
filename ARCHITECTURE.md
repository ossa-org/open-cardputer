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

`firmware/` comes later, stays outside the workspace and depends on `crates/face`.
