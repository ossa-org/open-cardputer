//! Kept data on a computer: in memory, or in one file that only its owner can read.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::Mutex;

use open_cardputer_home::ports::{Slot, Store};

fn name(slot: Slot) -> &'static str {
    match slot {
        Slot::Key => "key",
        Slot::Home => "home",
        Slot::Address => "address",
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    (0..text.len() / 2)
        .map(|at| u8::from_str_radix(text.get(at * 2..at * 2 + 2)?, 16).ok())
        .collect()
}

/// Kept data that is gone with the process.
#[derive(Debug, Default)]
pub struct MemoryStore {
    slots: Mutex<BTreeMap<&'static str, Vec<u8>>>,
    refusing: Mutex<usize>,
    unreadable: Mutex<usize>,
    swept: Mutex<Vec<usize>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// How many slots were held at each call of `sweep`.
    pub fn swept(&self) -> Vec<usize> {
        self.swept
            .lock()
            .map(|list| list.clone())
            .unwrap_or_default()
    }

    /// Makes the next `count` writes fail, like a flash that is full for a while.
    pub fn refuse_writes(&self, count: usize) {
        if let Ok(mut left) = self.refusing.lock() {
            *left = count;
        }
    }

    /// Makes the next `count` reads fail, like a store that is busy for a while.
    pub fn refuse_reads(&self, count: usize) {
        if let Ok(mut left) = self.unreadable.lock() {
            *left = count;
        }
    }
}

impl Store for MemoryStore {
    fn read(&self, slot: Slot) -> io::Result<Option<Vec<u8>>> {
        let mut left = self
            .unreadable
            .lock()
            .map_err(|_| io::Error::other("lock"))?;
        if *left > 0 {
            *left -= 1;
            return Err(io::Error::other("busy"));
        }
        drop(left);
        let slots = self.slots.lock().map_err(|_| io::Error::other("lock"))?;
        Ok(slots.get(name(slot)).cloned())
    }

    fn write(&self, slot: Slot, bytes: &[u8]) -> io::Result<()> {
        let mut left = self.refusing.lock().map_err(|_| io::Error::other("lock"))?;
        if *left > 0 {
            *left -= 1;
            return Err(io::Error::other("full"));
        }
        drop(left);
        let mut slots = self.slots.lock().map_err(|_| io::Error::other("lock"))?;
        slots.insert(name(slot), bytes.to_vec());
        Ok(())
    }

    fn erase(&self, slot: Slot) -> io::Result<()> {
        let mut slots = self.slots.lock().map_err(|_| io::Error::other("lock"))?;
        slots.remove(name(slot));
        Ok(())
    }

    fn sweep(&self) -> io::Result<()> {
        let held = self
            .slots
            .lock()
            .map_err(|_| io::Error::other("lock"))?
            .len();
        self.swept
            .lock()
            .map_err(|_| io::Error::other("lock"))?
            .push(held);
        Ok(())
    }
}

/// Kept data in one JSON file with mode 600, in a folder with mode 700. It is written to a new file
/// that replaces the old one, so that a cut in the middle keeps the old one.
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl FileStore {
    /// A store in this file. It is made at the first write.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lock: Mutex::new(()),
        }
    }

    /// The default place: `$XDG_CONFIG_HOME/open-cardputer/home.json`, or under `~/.config`.
    pub fn default_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(base.join("open-cardputer").join("home.json"))
    }

    fn load(&self) -> BTreeMap<String, String> {
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn save(&self, all: &BTreeMap<String, String>) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(folder)?;
        }
        let temporary = self.path.with_extension("json.new");
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(serde_json::to_string(all)?.as_bytes())?;
        file.sync_all()?;
        fs::rename(temporary, &self.path)
    }
}

impl Store for FileStore {
    fn read(&self, slot: Slot) -> io::Result<Option<Vec<u8>>> {
        let _held = self.lock.lock().map_err(|_| io::Error::other("lock"))?;
        Ok(self.load().get(name(slot)).and_then(|text| unhex(text)))
    }

    fn write(&self, slot: Slot, bytes: &[u8]) -> io::Result<()> {
        let _held = self.lock.lock().map_err(|_| io::Error::other("lock"))?;
        let mut all = self.load();
        all.insert(name(slot).to_owned(), hex(bytes));
        self.save(&all)
    }

    fn erase(&self, slot: Slot) -> io::Result<()> {
        let _held = self.lock.lock().map_err(|_| io::Error::other("lock"))?;
        let mut all = self.load();
        if all.remove(name(slot)).is_some() {
            self.save(&all)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_file_store_keeps_what_it_was_given_and_only_for_its_owner() {
        let folder =
            std::env::temp_dir().join(format!("open-cardputer-files-{}", std::process::id()));
        let path = folder.join("inner").join("home.json");
        let store = FileStore::new(&path);
        assert_eq!(store.read(Slot::Key).expect("read"), None);
        store.write(Slot::Key, &[1, 2, 255]).expect("write");
        store.write(Slot::Address, b"10.0.0.2:8443").expect("write");
        assert_eq!(store.read(Slot::Key).expect("read"), Some(vec![1, 2, 255]));
        let again = FileStore::new(&path);
        assert_eq!(
            again.read(Slot::Address).expect("read"),
            Some(b"10.0.0.2:8443".to_vec())
        );
        again.erase(Slot::Key).expect("erase");
        assert_eq!(store.read(Slot::Key).expect("read"), None);
        let mode = fs::metadata(&path).expect("file").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let folder_mode = fs::metadata(path.parent().expect("folder"))
            .expect("folder")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(folder_mode, 0o700);
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_memory_store_forgets_on_erase() {
        let store = MemoryStore::new();
        store.write(Slot::Home, &[7]).expect("write");
        assert_eq!(store.read(Slot::Home).expect("read"), Some(vec![7]));
        store.erase(Slot::Home).expect("erase");
        assert_eq!(store.read(Slot::Home).expect("read"), None);
    }
}
