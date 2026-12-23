# Hardware

The M5Stack Cardputer ADV (K132-Adv): an ESP32-S3FN8 with 8 MB of flash inside the chip, no PSRAM, a 1.14 inch screen, a keyboard behind a TCA8418, a battery, and an SD slot that this program does not use. Every number below was read from the source of M5Stack and not remembered. A wrong pin or a wrong register shows only on the device, so each line says how sure it is. Nothing here has run on a device yet.

How sure:

- **High**: stated in the board table of M5GFX for the Cardputer ADV, and the same number is used by two other sources.
- **Medium**: stated in one source, or worked out from a source by hand.
- **Low**: a guess that the source leaves open, to be seen on the device.

## Sources

| Short name | Address |
| --- | --- |
| `board data` | https://raw.githubusercontent.com/m5stack/M5GFX/master/src/board_detect/m5/generated/esp32s3_board_data.hpp (namespace `cardputer_adv`) |
| `Panel_ST7789` | https://raw.githubusercontent.com/m5stack/M5GFX/master/src/lgfx/v1/panel/Panel_ST7789.hpp |
| `Panel_LCD` | https://raw.githubusercontent.com/m5stack/M5GFX/master/src/lgfx/v1/panel/Panel_LCD.hpp |
| `Light_PWM` | https://raw.githubusercontent.com/m5stack/M5GFX/master/src/lgfx/v1/platforms/esp32/Light_PWM.cpp |
| `Power_Class` | https://raw.githubusercontent.com/m5stack/M5Unified/master/src/utility/Power_Class.cpp |
| `M5Unified` | https://raw.githubusercontent.com/m5stack/M5Unified/master/src/M5Unified.cpp |
| `Keyboard.h` | https://raw.githubusercontent.com/m5stack/M5Cardputer/master/src/utility/Keyboard/Keyboard.h |
| `TCA8418` | https://raw.githubusercontent.com/m5stack/M5Cardputer/master/src/utility/Keyboard/KeyboardReader/TCA8418.cpp |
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
| Keyboard chip | TCA8418 at I2C address 0x34, 400 kHz | `board data`, `TCA8418` | High |
| I2C data and clock | GPIO 8 and GPIO 9 | `board data`, `TCA8418` | High |
| Keyboard interrupt | GPIO 11, low while events wait | `TCA8418`, `Adafruit_TCA8418` | High |
| Keyboard matrix | 7 rows by 8 columns, rows `KP_GPIO_1` 0x7F and columns `KP_GPIO_2` 0xFF | `TCA8418`, `Adafruit_TCA8418` | High |
| Order of setting up | directions, event mode, interrupt level, interrupt enable, matrix, flush, interrupts on | `Adafruit_TCA8418` | High |
| Key number to place | event `n - 1` is `row * 10 + column`, then `x = row * 2 + (column > 3)` and `y = column % 4` | `TCA8418` | Medium |
| Keys and layers | the table of 4 by 14 keys, with `fn` as a second layer for the arrows and `esc` | `Keyboard.h` | High |
| Battery pin | GPIO 10, ADC 1 channel 9, a divider of two, 12 dB | `Power_Class`, `M5Unified` | Medium |
| Battery percent | 3.30 V is 0 and 4.15 V is 100, linear | worked out from `Power_Class` | Low |
| Charging | cannot be read: the ADV has no power chip on I2C that M5Unified reads | `Power_Class` | Medium |
| Boot button | GPIO 0 | `board data` | High |
| Infra-red out | GPIO 44 | `board data` | High |
| SD slot | GPIO 40, 39, 14, 12. Not used | `board data` | High |
| USB | the USB Serial/JTAG of the chip, GPIO 19 and 20, which is also the console | datasheet of the chip | High |

GPIO 33 to 37 are free for the screen because the chip has no octal PSRAM. That is why the PSRAM is off.

## What is likely wrong first

1. The colours: if red and blue are swapped, flip bit 3 of `LCD_MADCTL` in `crates/board/src/pins.rs`.
2. The picture is moved by a pixel or two: the window is `LCD_COLUMN_START` and `LCD_ROW_START` in the same file.
3. The battery percent: the divider and the curve were read from M5Unified for a Cardputer and not measured.
4. A key that gives the wrong letter: the table is `MAP` in `crates/board/src/keyboard.rs`, and the place of a key is decoded in `matrix.rs`. Both have tests, but a test checks the code against the tables and not the tables against the real keys.
