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

`News` is `Settings`, `Networks`, `Joining`, `JoinFailed`, `Homes`, `Waiting`, `Code`, `Paired`, `Unpaired`, `Stranger`, `Things`, `ListBegin`, `ListItem`, `ListEnd`, `ListAbort`, `Thing`, `Gone`, `Lost`, `Refused`, `Battery` and `Words`. `Face::read(json)` turns a thing of the portal into a `Thing`, and shares what repeats with the others. A list that comes thing by thing is `ListBegin`, a `ListItem` for each and `ListEnd`: the old things stay until the end, and `ListEnd` drops those that were not told again, keeps the holds and the place of the person, and a `ListAbort` leaves the old things as they were. `Things` takes a whole list at once, for the simulator and the tests.

A runtime with Wi-Fi and TLS has to bring:

- the Wi-Fi: scanning, joining and the password kept in flash
- the connection to the portal over TLS, finding homes, pairing with a key, and the reconnect that ends in `Lost`
- the stream of things as JSON, one `Thing` at a time, and `Refused` for an act that failed
- the language, the degrees and the brightness of the person as `Settings`, and the texts of plugins in that language as `Words`
- the battery, the keys with their repeat, and the screen with its backlight

## The client

`crates/home` is the client of Open Home for the face. The platform gives it ports (`ports.rs`): a TLS 1.3 connection that tells the SHA-256 of its own leaf and whether the chain is trusted for the name, kept data (the key of the device, the key of the home, the address), random bytes and time. The crate has P-256 and SHA-256 in pure Rust, a small HTTP/1.1 client with limits for every length and time, and a runtime of two threads: one for the stream of `/api/changes` and one for the rest, so there are at most two connections.

`Home` lives on the thread of the face and is not shared. It gets the wishes of the face and gives back news, and the threads pass owned data. The stream is read byte by byte, and each thing is cut out of the array and read with serde into `Told`, with only the fields that the face uses. A thing over 16 KiB, a thing that does not read and the things after the 300th are skipped, and the rest goes on.

The rules of Connections in `docs/devices.md` are kept for each request that carries a secret: its connection has to show a leaf of the last list that the home signed, or be trusted by the platform. A leaf that is not known gets a hello first, and a list without it closes the connection. The nonce of the device is drawn for each attempt of pairing, goes into the first step, and is consumed by the second one, which sends it in the clear, so no nonce that left can open a later commitment. A hello is checked for its signature before its home key is compared: a signature that does not fit is a failed attempt, and a right signature of another home key shows the screen `Stranger` while the device goes on trying with the backoff and comes back by itself, with nothing sent and nothing erased. During pairing another key is a failed attempt. The window of pairing and the code are shown only after the signature of the home fitted. The portal is found without mDNS by asking the private addresses of the own /24 on port 8443 with a hello, a few at a time, and a person may type an address. Retries wait 1, 2, 4 and up to 30 seconds, and a new session starts before the hour ends. Titles of plugins come through `POST /api/words`, only for what is shown.

`crates/host` has the ports of a computer, and its tests play each rule against a stub portal over real TLS. The stub is in `crates/host/tests/support`. A test that is ignored without `OPEN_HOME=<path>` starts the real portal on a free port and pairs, reads, acts and removes the device.

The heap of the client is measured by `crates/host/tests/memory.rs` with a connection in memory that plays 300 KB of things in pieces of 512 bytes, and with the stacks of the device (run it with `--release`, as a debug build needs larger stacks). The heap held is bytes allocated minus bytes freed, a sampler thread finds the peak, and the face alone (the same 100 things read into a new face) is taken off, so the numbers are of the client above the face. The stub and the rig are quiet and record nothing while it runs.

| What | Bytes | Limit |
| --- | --- | --- |
| The face holding the 100 things | 51,068 | |
| First list, peak above the face | 36,800 | 40,000 |
| At rest after 100 things, above the face | 9,048 | 12,000 |
| A reconnect with 100 things on the screen, peak | 23,000 | 40,000 |
| What a reconnect leaves behind | 0 | 2,000 |

TLS is not in these numbers: the firmware counts it. What the client keeps at rest, from what is over 1 KB:

| Part | Bytes |
| --- | --- |
| The queue of commands to the thread of requests: 16 places of 120 bytes | 1,900 |
| The connection of the stream: its buffer of 1 KiB and the buffer of one element, which grows to the size of the biggest thing and stays | 1,800 |
| The queue of the follow orders to the stream: 4 places of 168 bytes | 700 |
| The rest: the structures of `Home`, `Requests` and `Stream`, the key and the address kept, the lists of trusted leaves | about 4,600 |

The thread of requests lets its connection go after 5 seconds without a request, so its TLS is free at rest. The next request opens a new connection, and a token goes on it only when its leaf is in the last list that the home signed. The queues are bounded and take their space at once: an unbounded channel of the standard library allocates a block of 31 places on the first message, which was 9 KB for these two. The queue of things to the face holds one place, so the thread of the stream waits while the face builds a thing, and a thing is built into a `Thing` when it is heard, one at a time, so no raw list and no list of things are held together.

The first numbers of this file (127,000 at the peak, 53,000 at rest, 68,000 for the face) were counted twice for every `realloc`, and they were wrong. The stacks are 12, 16 and 12 KiB for the search, the requests and the stream. A computer cannot go below 16 KiB for a thread, and the client runs with every stack at 16 KiB in release, so the use is under 16 KiB each. How far under, and whether 12 KiB is enough for the search and the stream, has to be read on the device (the high water mark of each task).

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

`crates/simulator` is a window with the screen enlarged four times, the keys of a computer, and a made-up portal that answers wishes a little later, as a real one would. With `--home [address]` the made-up portal is replaced by the client and a real one, and the keys of the device are kept in `~/.config/open-cardputer/home.json` (mode 600) or in the file that `--keys` names. `shots` writes a picture of each screen without a window. `crates/face/tests/pictures.rs` compares the face with the pictures in `docs/screens`.

## Firmware

`firmware/` comes later, stays outside the workspace and depends on `crates/face`.
