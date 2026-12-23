//! The ports of the client of Open Home on a computer: TLS with rustls that keeps the hash of the
//! leaf, kept data in a file with mode 600, the system generator and the system clock. The simulator
//! and the tests use them. The firmware has its own.

mod files;
mod system;
mod tls;

pub use files::{FileStore, MemoryStore};
pub use system::{Os, Scaled, System};
pub use tls::Rustls;

use std::sync::Arc;

use open_cardputer_home::ports::{Ports, Store};

/// The ports of a computer, with kept data in `store`.
pub fn ports(store: Arc<dyn Store>) -> Ports {
    Ports {
        dial: Arc::new(Rustls::new()),
        store,
        random: Arc::new(Os),
        clock: Arc::new(System::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ports_of_a_computer_hold_what_is_kept_and_do_not_show_it() {
        let store = Arc::new(MemoryStore::new());
        let ports = ports(store.clone());
        ports
            .store
            .write(open_cardputer_home::ports::Slot::Address, b"pocket")
            .expect("write");
        assert_eq!(
            store
                .read(open_cardputer_home::ports::Slot::Address)
                .expect("read"),
            Some(b"pocket".to_vec())
        );
        assert!(!format!("{ports:?}").contains("pocket"));
        assert!(ports.clock.now() < 1000);
    }
}
