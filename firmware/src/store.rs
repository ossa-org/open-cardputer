//! What the device keeps in flash: the Wi-Fi network and its password, the brightness and the keys
//! of the home. It is NVS, one namespace, behind a lock so that every thread can use it.
//!
//! NVS is not encrypted, and neither is the flash, so whoever holds the device can read all of it
//! over USB (`firmware/README.md`, "Storage"). [`Store::wipe`] is the way to forget a home: it erases
//! the pages of NVS and not only the keys, because a key that is removed leaves its old text in
//! flash.

use std::sync::{Arc, Mutex, MutexGuard};

use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys::EspError;

use crate::raw;

const NAMESPACE: &str = "cardputer";
const LONGEST: usize = 512;
const WIPES: usize = 3;

/// Opens the partition of NVS.
pub fn take() -> Result<EspDefaultNvsPartition, EspError> {
    EspDefaultNvsPartition::take()
}

struct Inner {
    nvs: Mutex<Option<EspNvs<NvsDefault>>>,
    partition: EspDefaultNvsPartition,
}

/// The keys and values, shared by clones.
#[derive(Clone)]
pub struct Store(Arc<Inner>);

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Store")
    }
}

impl Store {
    pub fn open(partition: EspDefaultNvsPartition) -> Result<Self, EspError> {
        let nvs = EspNvs::new(partition.clone(), NAMESPACE, true)?;
        Ok(Self(Arc::new(Inner {
            nvs: Mutex::new(Some(nvs)),
            partition,
        })))
    }

    fn lock(&self) -> MutexGuard<'_, Option<EspNvs<NvsDefault>>> {
        self.0
            .nvs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn with<T>(
        &self,
        work: impl FnOnce(&mut EspNvs<NvsDefault>) -> Result<T, EspError>,
    ) -> Result<T, EspError> {
        match self.lock().as_mut() {
            Some(nvs) => work(nvs),
            None => Err(EspError::from_infallible::<{ esp_idf_svc::sys::ESP_FAIL }>()),
        }
    }

    pub fn text(&self, key: &str) -> Option<String> {
        let mut buffer = [0u8; LONGEST];
        self.with(|nvs| nvs.get_str(key, &mut buffer).map(|value| value.map(str::to_owned)))
            .ok()
            .flatten()
    }

    pub fn set_text(&self, key: &str, value: &str) -> Result<(), EspError> {
        self.with(|nvs| nvs.set_str(key, value))
    }

    /// What is kept under `key`, nothing if it is not there, and an error if NVS could not be read,
    /// which is not the same as nothing.
    pub fn bytes(&self, key: &str) -> Result<Option<Vec<u8>>, EspError> {
        self.with(|nvs| {
            let Some(length) = nvs.blob_len(key)? else {
                return Ok(None);
            };
            let mut buffer = vec![0u8; length];
            let read = nvs.get_blob(key, &mut buffer)?.map(<[u8]>::len);
            Ok(read.map(|read| {
                buffer.truncate(read);
                buffer
            }))
        })
    }

    pub fn set_bytes(&self, key: &str, value: &[u8]) -> Result<(), EspError> {
        self.with(|nvs| nvs.set_blob(key, value))
    }

    /// Removes a key of any kind. It is not an error that it is not there.
    pub fn remove(&self, key: &str) -> Result<(), EspError> {
        self.with(|nvs| nvs.remove(key).map(|_| ()))
    }

    pub fn number(&self, key: &str) -> Option<u8> {
        self.with(|nvs| nvs.get_u8(key)).ok().flatten()
    }

    pub fn set_number(&self, key: &str, value: u8) -> Result<(), EspError> {
        self.with(|nvs| nvs.set_u8(key, value))
    }

    /// Erases everything that is kept, for real: the pages of NVS are erased and made again, so
    /// that no old text is left in flash. The numbers named in `numbers` and the texts named in
    /// `texts`, such as the brightness and the Wi-Fi network, are written back. A cut of the power
    /// after the erase and before the write back loses them and leaves an empty NVS that the next
    /// start opens, since an empty partition is made again by [`take`]. An erase that fails is tried
    /// again, and when it never works the store goes on with what it has and the error is given. The lock is held for the
    /// whole of it, so nothing else of the program writes meanwhile.
    pub fn wipe(&self, numbers: &[&str], texts: &[&str]) -> Result<(), EspError> {
        let mut guard = self.lock();
        let kept_numbers: Vec<(&str, u8)> = numbers
            .iter()
            .filter_map(|key| {
                let value = guard.as_ref()?.get_u8(key).ok().flatten()?;
                Some((*key, value))
            })
            .collect();
        let kept_texts: Vec<(&str, String)> = texts
            .iter()
            .filter_map(|key| {
                let mut buffer = [0u8; LONGEST];
                let value = guard.as_ref()?.get_str(key, &mut buffer).ok().flatten()?;
                Some((*key, value.to_owned()))
            })
            .collect();
        drop(guard.take());
        let mut erased = raw::erase_nvs();
        for _ in 1..WIPES {
            if erased == 0 {
                break;
            }
            erased = raw::erase_nvs();
        }
        let nvs = EspNvs::new(self.0.partition.clone(), NAMESPACE, true)?;
        for (key, value) in kept_numbers {
            let _ = nvs.set_u8(key, value);
        }
        for (key, value) in &kept_texts {
            let _ = nvs.set_str(key, value);
        }
        *guard = Some(nvs);
        EspError::from(erased).map_or(Ok(()), Err)
    }
}
