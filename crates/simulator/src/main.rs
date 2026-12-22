//! `open-cardputer-simulator` opens the window. `open-cardputer-simulator shots [dir] [scale]`
//! writes a picture of each screen instead.

use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("shots") {
        let dir = args
            .get(1)
            .map_or_else(|| PathBuf::from("docs/screens"), PathBuf::from);
        let scale = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
        open_cardputer_simulator::shots::write_all(&dir, scale).map(|_| ())
    } else {
        open_cardputer_simulator::window::run()
    }
}
