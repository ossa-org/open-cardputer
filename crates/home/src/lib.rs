//! The client of Open Home for the Cardputer: it finds the portal, pairs with a code, gets in,
//! reads the things, follows their changes and acts, as `docs/devices.md` of Open Home says.
//!
//! The face is not `Send`, so the client works with the face on one thread, in [`Home`], and the
//! network on two others, [`Workers`], and passes owned data between them. Everything that comes
//! from outside is a port, in [`ports`].

pub mod crypto;
mod events;
mod find;
mod http;
mod link;
pub mod ports;
mod requests;
mod runtime;
#[cfg(test)]
mod scripted;
mod stream;
mod words;

pub use requests::Requests;
pub use runtime::{Config, Home, Running, Workers};
pub use stream::Stream;
