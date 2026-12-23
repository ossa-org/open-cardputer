//! Everything the firmware decides that needs no hardware, so that it runs and is tested on a
//! computer: the pins, the key matrix and its repeat, the dimming of the backlight, the battery,
//! the timing of reconnects, the list of Wi-Fi networks, the memory line of the log and the
//! picture of the test build. The firmware only moves bytes between these and the chips.

pub mod backlight;
pub mod battery;
pub mod entropy;
pub mod keyboard;
pub mod link;
pub mod matrix;
pub mod memory;
pub mod pins;
pub mod probe;
pub mod route;
pub mod secret;
pub mod tls;
pub mod uplink;
pub mod wifi;
