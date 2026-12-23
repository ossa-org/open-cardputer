//! What the device keeps in flash: the Wi-Fi network and its password, the brightness and, later,
//! the keys of the home. It is NVS, one namespace, behind a lock so that every thread can use it.
//!
//! NVS is not encrypted unless the optional step in the section "Encrypted storage" of `firmware/README.md` was taken, which burns fuses
//! and cannot be undone. A normal build never does it.

use std::sync::{Arc, Mutex};

use esp_idf_svc::nvs::{EspNvs, EspNvsPartition};
use esp_idf_svc::sys::EspError;

#[cfg(not(feature = "secure-nvs"))]
pub type Kind = esp_idf_svc::nvs::NvsDefault;
#[cfg(feature = "secure-nvs")]
pub type Kind = esp_idf_svc::nvs::NvsEncrypted;

const NAMESPACE: &str = "cardputer";
const LONGEST: usize = 512;

/// Opens the partition of NVS.
pub fn take() -> Result<EspNvsPartition<Kind>, EspError> {
    #[cfg(not(feature = "secure-nvs"))]
    return EspNvsPartition::<Kind>::take();
    #[cfg(feature = "secure-nvs")]
    return EspNvsPartition::<Kind>::take("nvs", Some("nvs_keys"));
}

/// The keys and values, shared by clones.
#[derive(Clone)]
pub struct Store(Arc<Mutex<EspNvs<Kind>>>);

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Store")
    }
}

impl Store {
    pub fn open(partition: EspNvsPartition<Kind>) -> Result<Self, EspError> {
        Ok(Self(Arc::new(Mutex::new(EspNvs::new(
            partition, NAMESPACE, true,
        )?))))
    }

    fn nvs(&self) -> std::sync::MutexGuard<'_, EspNvs<Kind>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn text(&self, key: &str) -> Option<String> {
        let mut buffer = [0u8; LONGEST];
        self.nvs()
            .get_str(key, &mut buffer)
            .ok()
            .flatten()
            .map(str::to_owned)
    }

    pub fn set_text(&self, key: &str, value: &str) -> Result<(), EspError> {
        self.nvs().set_str(key, value)
    }

    #[allow(dead_code)]
    pub fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        let nvs = self.nvs();
        let length = nvs.blob_len(key).ok().flatten()?;
        let mut buffer = vec![0u8; length];
        nvs.get_blob(key, &mut buffer).ok().flatten()?;
        Some(buffer)
    }

    #[allow(dead_code)]
    pub fn set_bytes(&self, key: &str, value: &[u8]) -> Result<(), EspError> {
        self.nvs().set_blob(key, value)
    }

    pub fn number(&self, key: &str) -> Option<u8> {
        self.nvs().get_u8(key).ok().flatten()
    }

    pub fn set_number(&self, key: &str, value: u8) -> Result<(), EspError> {
        self.nvs().set_u8(key, value)
    }

    pub fn remove(&self, key: &str) -> Result<(), EspError> {
        self.nvs().remove(key).map(|_| ())
    }
}
