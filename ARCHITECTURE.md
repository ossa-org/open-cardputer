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

`News` is `Settings`, `Networks`, `Joining`, `JoinFailed`, `Online`, `Searching`, `Homes`, `Waiting`, `Code`, `Paired`, `Unpaired`, `Stranger`, `Things`, `ListBegin`, `ListItem`, `ListEnd`, `ListAbort`, `Thing`, `Gone`, `Lost`, `Done`, `Refused`, `Battery` and `Words`. `Face::read(json)` turns a thing of the portal into a `Thing`, and shares what repeats with the others. A list that comes thing by thing is `ListBegin`, a `ListItem` for each and `ListEnd`: the old things stay until the end, and `ListEnd` drops those that were not told again, keeps the holds and the place of the person, and a `ListAbort` leaves the old things as they were. `Things` takes a whole list at once, for the simulator and the tests.

A runtime with Wi-Fi and TLS has to bring:

- the Wi-Fi: scanning, joining and the password kept in flash
- the connection to the portal over TLS, finding homes, pairing with a key, and the reconnect that ends in `Lost`
- the stream of things as JSON, one `Thing` at a time, and for every act an answer: `Done`, or `Refused` when it failed
- the language, the degrees and the brightness of the person as `Settings`, and the texts of plugins in that language as `Words`
- the battery, the keys with their repeat, and the screen with its backlight

## The client

`crates/home` is the client of Open Home for the face. The platform gives it ports (`ports.rs`): a TLS 1.3 connection that tells the SHA-256 of its own leaf and whether the chain is trusted for the name, kept data (the key of the device, the key of the home, the address), random bytes and time. The crate has P-256 and SHA-256 in pure Rust, a small HTTP/1.1 client with limits for every length and time, and a runtime of two threads: one for the stream of `/api/changes` and one for the rest, so there are at most two connections.

`Home` lives on the thread of the face and is not shared. It gets the wishes of the face and gives back news, and the threads pass owned data. The stream is read byte by byte, and each thing is read out of the array by serde straight from the bytes, into `Told`, with only the fields that the face uses. No text of a whole thing is held, so the size of a thing does not set the heap. A thing over 32 KiB (it bounds the time of a thing, not the memory), a thing that does not read and the things after the 300th are skipped, and the rest goes on. A name of a field is bounded to 256 bytes. A schema is read two levels deep (`Schema<Flat>`, then `Flat`, then `Skipped`): what is below the properties of a property is dropped as it is read, so the stack does not follow the depth of what comes in. `crates/face/tests/deep.rs` reads the deepest JSON that serde allows in eight places and measures what each takes of the stack against a thread that reads nothing: at most 7.9 KB in a release build on a computer, the same at every depth. A list that comes is given to the face piece by piece (`ListBegin`, `ListItem`, `ListEnd`, `ListAbort`), and the face keeps the place of the person while it grows.

The rules of Connections in `docs/devices.md` are kept for each request that carries a secret: its connection has to show a leaf of the last list that the home signed, or be trusted by the platform. A leaf that is not known gets a hello first, and a list without it closes the connection. The nonce of the device is drawn for each attempt of pairing, goes into the first step, and is consumed by the second one, which sends it in the clear, so no nonce that left can open a later commitment. A hello is checked for its signature before its home key is compared: a signature that does not fit is a failed attempt, and a right signature of another home key shows the screen `Stranger` while the device goes on trying with the backoff and comes back by itself, with nothing sent and nothing erased. During pairing another key is a failed attempt. The window of pairing and the code are shown only after the signature of the home fitted. The portal is found without mDNS by asking the private addresses of the own /24 on port 8443 with a hello, a few at a time, and a person may type an address. Retries wait 1, 2, 4 and up to 30 seconds, and the wait starts again from 1 only after a stream that lived for 30 seconds, so a portal that admits and then drops the stream is not hit every second. A new session starts before the hour ends (nine tenths of the time it was given, between a second and a day). The search asks 2 addresses at a time. An act is sent once: it goes again only when it surely never reached the portal (the connection or the write failed before the last byte) or after a 401, and otherwise the face is told `Refused`. Words are idempotent and go again; a text counts as asked only after the answer, and a new language asks for the titles again. The key, the address and the home are written with three tries each, the home last, and what still fails is written again with the next session. A pairing starts with a new key when no home is kept, so a key that was saved by half, which the portal may know already, is not used again. Titles of plugins come through `POST /api/words`, only for what is shown.

`crates/host` has the ports of a computer, and its tests play each rule against a stub portal over real TLS. The stub is in `crates/host/tests/support`. A test that is ignored without `OPEN_HOME=<path>` starts the real portal on a free port and pairs, reads, acts and removes the device.

The heap of the client is measured by `crates/host/tests/memory.rs` with a connection in memory that plays 300 KB of things in pieces of 512 bytes, and with the stacks of the device (run it with `--release`, as a debug build needs larger stacks). The heap held is bytes allocated minus bytes freed, a sampler thread finds the peak, and the face alone (the same 100 things read into a new face) is taken off, so the numbers are of the client above the face. The stub and the rig are quiet and record nothing while it runs.

| What | Bytes | Limit |
| --- | --- | --- |
| The face holding the 100 things | 51,068 | |
| First list, 100 things of 3 KB, peak above the face | 31,700 | 40,000 |
| The same, at rest | 7,700 | 12,000 |
| A reconnect with 100 things on the screen, peak | 20,000 | 40,000 |
| First list, 100 things of 31 KB (the largest allowed), peak above the face | 31,700 | 40,000 |
| A reconnect of those, peak | 20,000 | 40,000 |
| 100 things, one of them with 64 scenes of 190 bytes, peak | 31,700 | 40,000 |
| A reconnect of those, peak, by how the threads meet | 31,400 to 41,300 | 48,000 |
| What a reconnect leaves behind | 0 | 2,000 |

TLS is not in these numbers: the firmware counts it. What the client keeps at rest, from what is over 1 KB:

| Part | Bytes |
| --- | --- |
| The queue of commands to the thread of requests: 16 places of 120 bytes | 1,900 |
| The connection of the stream: its buffer of 1 KiB and no buffer of an element | 1,800 |
| The order to follow for the stream: one place that a newer order replaces | 200 |
| The rest: the structures of `Home`, `Requests` and `Stream`, the key and the address kept, the lists of trusted leaves | about 4,600 |

The thread of requests lets its connection go after 5 seconds without a request, so its TLS is free at rest. The next request opens a new connection, and a token goes on it only when its leaf is in the last list that the home signed. The same test plays the largest things that are allowed (100 things of 31 KB, a 3 MB event) and a thing of 64 choices. The peak does not follow the size of a thing. The test also checks that the client shows the same things, with the same rights and choices, as a face that reads them from a text. The queues are bounded and take their space at once: an unbounded channel of the standard library allocates a block of 31 places on the first message, which was 9 KB for these two. The queue of things to the face holds one place, so the thread of the stream waits (with an escape on stop) while the face builds a thing, and a thing is built into a `Thing` when it is heard, one at a time, so no raw list and no list of things are held together.

The stacks are 12, 16 and 16 KiB for the search, the requests and the stream. The stream has the 16 because reading a thing takes up to 7.9 KB, and the TLS of the connection reads below that. A computer cannot go below 16 KiB for a thread, so what each really needs has to be read on the device (the high water mark of each task).

### Who may wait for whom

The face thread never waits: `Home` sends with `try_send`. A command that is state (online, offline, pair, forget, cancel) that does not fit is kept and sent again in order at the next `poll`, so it is never lost. The list holds the last one of each kind (online, offline, pair, cancel, forget) in the order of their last asking, which ends the same as all of them, so it never passes five and nothing is dropped. The acts that are refused between two polls are told once for each thing and property (64 at most). An act that does not fit is answered with `Refused` at once, and words that do not fit are asked again later. The requests thread may wait for the face (the news queue) and for the stream thread never: the order to follow is a slot, not a queue. The stream thread may wait for the face and for requests (its reports). Every wait of a worker is a loop with `try_send`, a pause of 1 ms and a look at the stop flag, so dropping `Home` ends all of them, and no wait lasts for ever. Nothing holds a lock while it waits.

## What the screen shows

One thing fills the screen. The facets of a thing are chosen from its meanings and schemas and not from its name: status, level with on and off, actions with a choice, colour, warmth, writable choices, writable numbers, actions without input, readings and the battery. Tab goes to the next facet. A status with the tone `warning` fills the screen orange and comes first. `weather.sky` and `weather.days` draw the sky and the next days. The device itself is the last card: battery, brightness and disconnect, which asks for OK twice.

A change is shown at once and sent. Each thing has one act on its way at a time (`outbox.rs`), and the next one leaves when the home has answered, at most five values of a property in a second. A newer value takes the place of the one that waits, so a slow room is never asked for a line of old values, and the last one always goes out. News of a thing, one or a whole list, does not undo a change until the home has answered it and two seconds have passed, and then the last value that the home told is shown. The colour is held for as long as the palette is open. A change that nobody answers is taken back after ten seconds, and a refusal takes it back unless a newer value is behind it. A level or a number that a schema does not bound, or bounds the wrong way, is not changed, and an integer only gets whole numbers.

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

`firmware/` stays outside the workspace, because it builds for the chip in Docker with its own lock file, and depends on `crates/face`, `crates/board` and `crates/home`. `crates/board` holds what needs no hardware and is tested on a computer: the map of pins, the decoding of the keyboard matrix, the layers and the repeat of keys, the dimming of the backlight, the battery percent, the retry of Wi-Fi, the ranking of networks, the order of what Wi-Fi tells (an address comes once, a new address comes again, a lost one goes), what a wish is for (the client or the platform), the gate of random bytes, the meaning of a TLS error code, the line of memory, and the frame of the test build. `firmware/` is the glue: the panel over SPI, the keyboard over I2C, the backlight, the battery, Wi-Fi, NVS and TLS.

Threads with fixed stacks. `ui` (24 KB, core 1) owns the face, which is not `Send`, the canvas and every part that touches the person, and it draws and sends a frame only when the face says that something changed. `net` (8 KB, core 0) owns the radio and talks to `ui` over two channels of plain data. The client of Open Home has two threads of its own, `home-requests` and `home-stream` (16 KB each, core 0, priority 4, the stacks of `Config`), and each search thread (12 KB, at most two at a time) takes its stack from the same configuration. A thread that cannot start is a failed part: the device stays up and shows it. The main thread (8 KB) logs the memory every ten seconds. The task watchdog is 15 seconds and watches only `ui`, which never waits for the network: it hands the client commands that do not block.

What the screen thread does with a wish: the client takes it first, and what it gives back is for the platform, which is a scan, a join of a Wi-Fi or a brightness. Wi-Fi tells the client when it is up with an address (`online`, again when the address is new) and when it is down (`offline`), and tells the face `Online` so that the screen of joining goes on to the search. A thread of the client does what takes time, so the screen never stops for a name, a connection or a handshake.

Forget means the home and not the Wi-Fi: the words on the screen are Disconnect and "Esc to forget it", and the person has not asked to leave the network. The client says goodbye to the portal if it can, erases its three slots, and then the NVS pages are erased and only the brightness and the Wi-Fi are written again. The wipe runs on the one thread that writes the store, after its last write, and holds the lock of NVS, so it never meets a write. A lost connection never stops it. A power cut after the erase and before the rewrite loses the Wi-Fi and leaves a device that starts, because a partition that cannot be opened is erased at the start. The key is not encrypted in flash (see `firmware/README.md`).

Random bytes are good on this chip only while the radio is on. `raw::fill_random` is the one way to the hardware generator, which is private to `raw.rs`, and it draws only while a gate is open. The radio thread opens it with the radio and shuts it when it stops, and bytes drawn while it shut are wiped and drawn again, so no key or nonce can come from the weak source. `crates/board/src/entropy.rs` is the gate and its tests.

A frame goes to the panel in bands of 15 rows through one buffer of 7,200 bytes, because the panel wants the high byte of a pixel first and the canvas holds pixels in the order of the processor. The canvas stays the one screen buffer.

`firmware/src/raw.rs` is the only module with `unsafe`. It holds the random bytes, the heap counters, the watchdog and TLS through `esp-tls`. A portal makes its own certificate, so the chain says nothing about it: the connection gives the SHA-256 of the leaf of that very handshake and the client compares it with the one kept at pairing. A name that a certificate authority signed is trusted by the bundle. The check of ESP-IDF against that bundle ends a handshake with a chain of no known authority even when the check is optional, so a function of ours stands before it (`judge`), lets the handshake go on, and leaves the chain marked as not trusted. The deadline of a connection (`Within`) covers the name, the TCP connection and the handshake together, and the first two have a shorter one of their own: the socket is made here, not by `esp-tls`, and is given to it, and the handshake is driven by steps with a clock of its own, because `esp-tls` bounds only each stall. A timeout is `TimedOut` and never looks like the end of a stream. The reason is in the documentation of the module.

Updates go over USB only. The test build, `--probe`, takes keys and gives the picture of the screen over the USB serial line, and is a cargo feature that no release has.

| What | Normal | Probe | Demo |
| --- | --- | --- | --- |
| Image of the whole flash, merged | 1,938,464 | 1,862,864 | 1,648,320 |
| The program in its partition of 3,145,728 | 1,872,928 (59.5 %) | 1,797,328 (57.1 %) | 1,582,784 (50.3 %) |

The sizes come from `scripts/build.sh`, `scripts/build.sh --probe` and `scripts/build.sh --demo`. The normal image shows the real home. The demo image shows the made-up home of the simulator and has no client, and the probe image is the normal one with the serial line.

### Memory budget

Every number is marked: **built** is read from the image or the sdkconfig, **calculated** comes from the configuration and the sources by hand, and **measured** comes from a test on a computer. What was measured on the chip is in [docs/hardware.md](docs/hardware.md#seen-on-a-device): with the made-up home and the radio on, 136 KB of heap are free, 78 KB of them in one block. With one TLS connection open 105 KB are free. With a paired home of two things 85 KB are free while both connections are open, and 73 KB at the lowest. A home of a hundred things was not tried on the chip.

| What | Bytes | How |
| --- | --- | --- |
| Internal RAM of the chip | 524,288 | the data sheet |
| Code in IRAM | 96,007 | built |
| Static data and bss in DRAM | 20,932 and 17,768 | built |
| The screen, one buffer | 64,800 | measured |
| The band buffer of the panel | 7,200 | built |
| The face with 100 things and the glyph cache | 62,800 | measured |
| Stack of `ui` | 24,576 | built |
| Stack of `net` | 8,192 | built |
| Stack of `home-requests` and of `home-stream` | 16,384 each | built |
| Stack of the main thread | 8,192 | built |
| Stacks of two search threads, only while it searches | 24,576 | built |
| Wi-Fi: 6 static buffers of 1,600 for receiving | 9,600 | calculated |
| Wi-Fi: up to 16 dynamic buffers to receive and 16 to send, of about 1,600 each, only while data waits | up to 51,200 | calculated |
| The client at rest | about 8,500 | measured |
| The client, the peak of the largest list above the face | 31,700 | measured |
| TLS of one connection, in the handshake | about 40,000 | calculated |
| TLS of one connection, right after the handshake | 33,000 | read on the chip |
| TLS of two connections | about 66,000 to 80,000 | calculated |

What is resident adds up to about 353,000 bytes (96,007 of IRAM, 38,700 of data, 64,800 of the screen, 7,200 of the band, 62,800 of the face, 73,728 of the stacks and 9,600 of Wi-Fi), which leaves about 171,000 of the 524,288 for the heap that Wi-Fi, lwIP, the client and TLS share. The client takes about 8,500 at rest. **Calculated: about 122,000 to 130,000 bytes left with one connection open, about 82,000 to 97,000 with two, and 51,000 less while the dynamic buffers of Wi-Fi are full.** The chip keeps a part of the 512 KB for the cache and the boot, so the real number is lower. The heap that the driver of Wi-Fi, lwIP and the tasks of the system take for themselves is not counted either, and may be tens of kilobytes. A large home has to prove it with the line `mem` of the probe.

The TLS numbers come from the sdkconfig: the buffer for a record that is read is of 16,384 bytes, and the one for a record that is sent is of 4,096 (`ASYMMETRIC_CONTENT_LEN`), with their headers about 16.8 KB and 4.5 KB, and the rest is the context, the transcript hashes, the key of the exchange and the leaf kept for its fingerprint, about 4 KB at rest and about 18 KB more in the handshake. Both buffers are held as long as the connection is open. `MBEDTLS_DYNAMIC_BUFFER`, which frees them between records, stays off: with ESP-IDF 5.5.1 and TLS 1.3 the chip crashed in every handshake with it (`mbedtls_ssl_decrypt_buf`), and does not without it. Two connections are the stream and the requests, and the requests thread lets its own go after 5 seconds without a request, so two together are the exception and not the rule. The search asks two addresses at once, and each one is a TCP connection and a handshake, so two handshakes can run together (about 80,000 bytes of TLS and 24,576 of stacks, calculated), while the stream is not yet open.

The records of the portal fit: its `rustls` has no limit for the size of a fragment, so a record carries up to 16,384 bytes of text, which is what `MBEDTLS_SSL_IN_CONTENT_LEN` takes. A smaller value would break a long list for the portal. The client reads in pieces of at most 7.9 KB and so never needs the whole record in a buffer of its own.

The mbedTLS configuration, in `firmware/sdkconfig.defaults`: client only; TLS 1.3 only (no 1.2, no renegotiation, no tickets); only the exchange `ephemeral`; only the curves `secp256r1`, `secp384r1` and `x25519` (the portal offers `X25519MLKEM768`, `X25519` and `secp256r1`, and the client uses the last two, `secp384r1` stays for the certificates of the bundle); AES, SHA and the big numbers on the hardware. The bundle of certificates of the authorities stays, because a name that an authority signed is trusted by it (`trusted`, as the order of the portal says), and it costs flash and no RAM until a name is checked: the ESP-IDF documentation says about 35 KB for the small bundle, which the sizes above already hold, and it was not measured by itself. A portal at an address of a home network never uses it. Without it `trusted` would be always false, and a home that a person reaches by a public name would only work by its fingerprint.

The search gives an address 400 ms to answer at all and 4 s for everything with the handshake (`find::CONNECT`), because an elliptic key exchange takes a good part of a second on the chip while an address where nobody is should cost little. The probe command `tls` measures the handshake on the device.
