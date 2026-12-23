//! The pins and the chip addresses of the Cardputer ADV (K132-Adv), as `docs/hardware.md` lists
//! them with their sources. A test keeps two roles from sharing a pin.

pub const LCD_SCLK: u8 = 36;
pub const LCD_MOSI: u8 = 35;
pub const LCD_DC: u8 = 34;
pub const LCD_CS: u8 = 37;
pub const LCD_RST: u8 = 33;
pub const BACKLIGHT: u8 = 38;

pub const I2C_SDA: u8 = 8;
pub const I2C_SCL: u8 = 9;
pub const KEYBOARD_INT: u8 = 11;
pub const KEYBOARD_ADDRESS: u8 = 0x34;
pub const I2C_HZ: u32 = 400_000;

pub const BATTERY: u8 = 10;
pub const BATTERY_DIVIDER: u32 = 2;

pub const LCD_HZ: u32 = 40_000_000;
pub const LCD_COLUMN_START: u16 = 40;
pub const LCD_ROW_START: u16 = 53;
pub const LCD_MADCTL: u8 = 0x6C;
pub const BACKLIGHT_HZ: u32 = 256;
pub const BACKLIGHT_BITS: u8 = 9;
pub const BACKLIGHT_OFFSET: u32 = 16;

/// Every pin with its role, to check that none is used twice.
pub const ROLES: [(&str, u8); 10] = [
    ("lcd sclk", LCD_SCLK),
    ("lcd mosi", LCD_MOSI),
    ("lcd dc", LCD_DC),
    ("lcd cs", LCD_CS),
    ("lcd rst", LCD_RST),
    ("backlight", BACKLIGHT),
    ("i2c sda", I2C_SDA),
    ("i2c scl", I2C_SCL),
    ("keyboard int", KEYBOARD_INT),
    ("battery", BATTERY),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_pin_has_two_roles() {
        for (i, (a, pin)) in ROLES.iter().enumerate() {
            for (b, other) in &ROLES[i + 1..] {
                assert_ne!(pin, other, "{a} and {b}");
            }
        }
    }

    #[test]
    fn pins_exist_on_the_chip_and_are_not_the_usb_or_the_boot_pin() {
        for (name, pin) in ROLES {
            assert!(pin <= 48, "{name}");
            assert!(![0, 19, 20].contains(&pin), "{name}");
        }
    }

    #[test]
    fn the_window_of_the_panel_follows_the_rotation_of_m5gfx() {
        let (memory_width, memory_height, offset_x, offset_y, height) =
            (320u16, 240u16, 40u16, 52u16, 135u16);
        assert_eq!(LCD_COLUMN_START, offset_x);
        assert_eq!(LCD_ROW_START, memory_height - (height + offset_y));
        assert!(LCD_COLUMN_START + 240 <= memory_width);
        assert_eq!(LCD_MADCTL, 0x20 | 0x40 | 0x04 | 0x08);
    }
}
