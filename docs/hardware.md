# Hardware

The M5Stack Cardputer and the Cardputer ADV (K132-Adv): an ESP32-S3FN8 with 8 MB of flash inside the chip, no PSRAM, a 1.14 inch screen, 56 keys, a battery, and an SD slot that this program does not use. For this program they differ in the keyboard only: the ADV has a TCA8418 on an I2C bus, and on the Cardputer the keys are wired to the pins. The label by the microphone tells them apart: `DataG46 ClkG43` is a Cardputer. Every number below was read from the source of M5Stack and not remembered. A wrong pin or a wrong register shows only on the device, so each line says how sure it is. What was seen on a device is under [Seen on a device](#seen-on-a-device); the ADV has not been tried.

How sure:

- **High**: stated in the board table of M5GFX for the Cardputer ADV, and the same number is used by two other sources.
- **Medium**: stated in one source, or worked out from a source by hand.
- **Low**: a guess that the source leaves open, to be seen on the device.

## Sources

| Short name | Address |
| --- | --- |
| `board data` | https://raw.githubusercontent.com/m5stack/M5GFX/master/src/board_detect/m5/generated/esp32s3_board_data.hpp (namespaces `cardputer` and `cardputer_adv`, with the same numbers for the screen) |
| `Panel_ST7789` | https://raw.githubusercontent.com/m5stack/M5GFX/master/src/lgfx/v1/panel/Panel_ST7789.hpp |
| `Panel_LCD` | https://raw.githubusercontent.com/m5stack/M5GFX/master/src/lgfx/v1/panel/Panel_LCD.hpp |
| `Light_PWM` | https://raw.githubusercontent.com/m5stack/M5GFX/master/src/lgfx/v1/platforms/esp32/Light_PWM.cpp |
| `Power_Class` | https://raw.githubusercontent.com/m5stack/M5Unified/master/src/utility/Power_Class.cpp |
| `M5Unified` | https://raw.githubusercontent.com/m5stack/M5Unified/master/src/M5Unified.cpp |
| `Keyboard.h` | https://raw.githubusercontent.com/m5stack/M5Cardputer/master/src/utility/Keyboard/Keyboard.h |
| `TCA8418` | https://raw.githubusercontent.com/m5stack/M5Cardputer/master/src/utility/Keyboard/KeyboardReader/TCA8418.cpp |
| `IOMatrix` | https://raw.githubusercontent.com/m5stack/M5Cardputer/master/src/utility/Keyboard/KeyboardReader/IOMatrix.cpp and `IOMatrix.h` |
| `Adafruit_TCA8418` | https://raw.githubusercontent.com/adafruit/Adafruit_TCA8418/main/Adafruit_TCA8418.cpp |

## Pins and chips

| What | Value | Source | Sure |
| --- | --- | --- | --- |
| Screen chip | ST7789V2, 135 by 240 | `board data` | High |
| SPI host | SPI3, write at 40 MHz, no read, 3 wire bus | `board data` | High |
| LCD clock | GPIO 36 | `board data` | High |
| LCD data out | GPIO 35 | `board data` | High |
| LCD data or command | GPIO 34 | `board data` | High |
| LCD chip select | GPIO 37 | `board data` | High |
| LCD reset | GPIO 33 | `board data` | High |
| Backlight | GPIO 38, PWM at 256 Hz, 9 bits | `board data`, `Light_PWM` | High |
| Backlight duty | the curve of `setBrightness` with offset 16, as `backlight::duty` counts it, clamped to the maximum of the timer | `Light_PWM` | Medium |
| Panel offset | column 52, row 40 in the panel memory, rotation offset 1 | `board data` | High |
| Window in rotation 1 | columns from 40, rows from 53 | worked out from `Panel_LCD` `setRotation` | Medium |
| Memory access (0x36) | 0x6C: row and column exchanged, mirrored, BGR | worked out from `Panel_LCD` and `Panel_ST7789` | Low |
| Inversion | on (0x21) | `board data`, `Panel_ST7789` | High |
| Reset timing | low for 8 ms, high, then 64 ms | `Panel_LCD` | Medium |
| Start of the panel | the list of registers in `lcd.rs`, as `Panel_ST7789` sends them, then sleep out with 130 ms, display on | `Panel_ST7789` | High |
| Which device it is | an ADV if the keyboard (0x34), the sound (0x18) or the motion chip (0x68, 0x69) answers on the bus, otherwise a Cardputer | seen on a Cardputer: no address answers | Medium |
| Keyboard of the ADV | TCA8418 at I2C address 0x34, 400 kHz | `board data`, `TCA8418` | High |
| I2C data and clock | GPIO 8 and GPIO 9 | `board data`, `TCA8418` | High |
| Keyboard interrupt | GPIO 11, low while events wait | `TCA8418`, `Adafruit_TCA8418` | High |
| Keyboard matrix | 7 rows by 8 columns, rows `KP_GPIO_1` 0x7F and columns `KP_GPIO_2` 0xFF | `TCA8418`, `Adafruit_TCA8418` | High |
| Order of setting up | directions, event mode, interrupt level, interrupt enable, matrix, flush, interrupts on | `Adafruit_TCA8418` | High |
| Key number to place | event `n - 1` is `row * 10 + column`, then `x = row * 2 + (column > 3)` and `y = column % 4` | `TCA8418` | Medium |
| Keyboard of the Cardputer | GPIO 8, 9 and 11 choose one of 8 lines, the lowest bit first; GPIO 13, 15, 3, 4, 5, 6 and 7 read it, low while pressed, with pull-ups | `IOMatrix` | High |
| Line and wire to place | `x = wire * 2 + (line < 4)` and `y = 3 - line % 4` | `IOMatrix` | High |
| Keys and layers | the table of 4 by 14 keys, with `fn` as a second layer for the arrows and `esc` | `Keyboard.h` | High |
| Battery pin | GPIO 10, ADC 1 channel 9, a divider of two, 12 dB | `Power_Class`, `M5Unified` | Medium |
| Battery percent | 3.30 V is 0 and 4.15 V is 100, linear | worked out from `Power_Class` | Low |
| Charging | cannot be read: neither has a power chip on I2C that M5Unified reads | `Power_Class` | Medium |
| Boot button | GPIO 0 | `board data` | High |
| Infra-red out | GPIO 44 | `board data` | High |
| SD slot | GPIO 40, 39, 14, 12. Not used | `board data` | High |
| USB | the USB Serial/JTAG of the chip, GPIO 19 and 20, which is also the console | datasheet of the chip | High |

GPIO 33 to 37 are free for the screen because the chip has no octal PSRAM. That is why the PSRAM is off.

## Seen on a device

On a Cardputer with a StampS3A, with the test build over USB:

| What | Seen |
| --- | --- |
| Which device it is | nothing answers on the bus, and the keyboard on the pins starts |
| Keys and colors | the owner typed a password, moved through the home and found both right |
| Wi-Fi | the list of networks comes, it joins, and joins again by itself after a restart |
| TLS 1.3 to a portal | works, three times in a row, with the SHA-256 of the leaf that the portal has. The certificate of the portal is marked as not trusted, as it should be. The screen thread of the test build waits 0.7 s for it |
| Heap with one TLS connection | 105 KB free, 49 KB in one block. It comes back after the connection |
| Search for a home | about 55 s for a whole network of 254 addresses, then `No home found`. It stops at the first home that answers, unless a person left the pairing with that one. 145 KB are free meanwhile, 107 KB at the lowest |
| Pairing | with a test portal on another port: the address typed with its port, the code, and the home with two made-up lamps |
| Acts | OK switches a lamp on and the arrow makes it brighter, and the portal has the new values |
| A portal that restarts | `No connection`, and the home again within 15 s |
| A restart of the device | the home again after 10 s, without a person |
| A device that is removed in the portal | it leaves the home within 25 s with Open Home 0.2.0, which looks every 15 s whether a stream is still allowed. Open Home 0.2.1 ends the stream at once, and the owner saw the device leave and added it again |
| Heap with a paired home of two things | 115 KB free with the stream open, 85 KB with both connections, 73 KB at the lowest. The largest block was 32 KB at the least |
| Heap with a real home, version 0.1.0 | 113 KB free with the stream open, 83 KB with both connections, 77 KB at the lowest in the first minute. The largest block was 32 KB |
| Changes in a real home, version 0.1.0 | the owner switched and dimmed lamps quickly and moved through the palette, and nothing jumped back |
| Stacks, bytes never used | `ui` 13,080, `net` 5,060, `home-requests` 5,504, `home-stream` 8,764, main 2,392, with version 0.1.0 and a real home |
| Battery pin | 2085 mV with the cable in, which is 4.17 V at the cell |
| Heap with the radio on and no connection | 136 KB free, 78 KB in one block. It was 80 KB and 38 KB before the code of Wi-Fi, FreeRTOS and the heap moved from RAM to flash and the data cache went to 16 KB |
| Longest round of the loop | 61 ms while a screen of the setup is drawn, up to 201 ms in the home. A very short press in that time can be missed |

## What is likely wrong first

1. The colours: if red and blue are swapped, flip bit 3 of `LCD_MADCTL` in `crates/board/src/pins.rs`.
2. The picture is moved by a pixel or two: the window is `LCD_COLUMN_START` and `LCD_ROW_START` in the same file.
3. The battery percent: the divider and the curve were read from M5Unified for a Cardputer and not measured.
4. A key that gives the wrong letter: the table is `MAP` in `crates/board/src/keyboard.rs`, and the place of a key is decoded in `matrix.rs`. Both have tests, but a test checks the code against the tables and not the tables against the real keys.
