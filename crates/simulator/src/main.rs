//! `open-cardputer-simulator` opens the window. `open-cardputer-simulator shots [dir] [scale]`
//! writes a picture of each screen instead. `open-cardputer-simulator --home [address]` opens the
//! window with the client of Open Home: the address is the portal to pair with, and the keys of the
//! device are kept in a file with mode 600 that `--keys <file>` may name.

use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("shots") {
        let dir = args
            .get(1)
            .map_or_else(|| PathBuf::from("docs/screens"), PathBuf::from);
        let scale = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
        open_cardputer_simulator::shots::write_all(&dir, scale).map(|_| ())
    } else if let Some(at) = args.iter().position(|arg| arg == "--home") {
        let address = args
            .get(at + 1)
            .filter(|arg| !arg.starts_with("--"))
            .cloned();
        let keys = match args.iter().position(|arg| arg == "--keys") {
            Some(at) => args.get(at + 1).map(PathBuf::from).ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::InvalidInput, "--keys needs a file")
            })?,
            None => open_cardputer_simulator::session::keys_path()?,
        };
        open_cardputer_simulator::window::run_home(keys, address)
    } else {
        open_cardputer_simulator::window::run()
    }
}
