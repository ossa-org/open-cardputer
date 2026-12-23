//! What the Cardputer draws and what its keys do, with no network, no threads and no clock. A
//! runtime gives it keys and news with the time, draws it into a [`Canvas`], and does what it
//! wishes. See `ARCHITECTURE.md`.

mod canvas;
mod colour;
mod draw;
mod face;
mod facet;
mod icons;
mod look;
mod model;
mod outbox;
mod text;
mod words;

#[cfg(feature = "demo")]
pub mod demo;

pub use canvas::{Canvas, HEIGHT, WIDTH};
pub use colour::Colour;
pub use face::{Act, Do, Face, Footprint, Home, Key, Network, News, Settings, Wish};
pub use model::{Level, Thing, Told};
pub use words::Language;
