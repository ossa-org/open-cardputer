//! The one module of the firmware with `unsafe` code. Everything here is a call into ESP-IDF that
//! the safe crates do not offer, and each function states what it relies on:
//!
//! - random bytes, the heap and the stack counters, the task watchdog and the erasing of NVS, which are plain C
//!   functions with no pointer that outlives the call;
//! - the look at which chips answer on the I2C bus, before the pins are given to a driver;
//! - one TLS connection through `esp-tls` that keeps the certificate of the server it spoke with.
//!
//! # Why the chain is not trusted for a self-made certificate
//!
//! A portal of Open Home is a box in a house and makes its own certificate, which no authority
//! has signed, so the chain can say nothing about it. What decides is the SHA-256 of the leaf that
//! was kept when the home was paired: [`Peer::leaf_sha256`] is the hash of the leaf of this very
//! connection, read from the handshake after it ended and not from a second connection, so
//! nobody can show one certificate to the check and another to the traffic. The handshake is
//! therefore asked to go on whatever the chain says (`MBEDTLS_SSL_VERIFY_OPTIONAL`), and
//! [`Peer::trusted`] only reports whether the bundle of the platform trusted it for the name, for
//! a portal that has a certificate of a real authority. A caller that wants safety compares the
//! hash and never reads `trusted` alone.

#![allow(unsafe_code)]

use core::ffi::{CStr, c_int, c_void};
use core::fmt;

use esp_idf_svc::hal::delay::TickType;
use esp_idf_svc::hal::gpio::{Gpio8, Gpio9};
use esp_idf_svc::hal::i2c::config::Config;
use esp_idf_svc::hal::i2c::{I2C0, I2cDriver};
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys;
use open_cardputer_board::pins::{I2C_HZ, KEYBOARD_ADDRESS, MOTION_ADDRESSES, SOUND_ADDRESS};
use sha2::{Digest, Sha256};

/// Fills a buffer with random bytes from the hardware generator. They are random in the sense
/// that a key may be made of them only while the radio of Wi-Fi is on, since the generator takes
/// its noise from it.
pub fn fill_random(buffer: &mut [u8]) {
    unsafe { sys::esp_fill_random(buffer.as_mut_ptr().cast::<c_void>(), buffer.len()) }
}

/// The bytes of heap that are free, the largest block that is free, and the least that were free
/// since the start.
pub fn heap() -> (usize, usize, usize) {
    unsafe {
        (
            sys::esp_get_free_heap_size() as usize,
            sys::heap_caps_get_largest_free_block(sys::MALLOC_CAP_8BIT) as usize,
            sys::esp_get_minimum_free_heap_size() as usize,
        )
    }
}

/// The bytes that the stack of the calling thread has never used, at its worst so far.
pub fn stack_left() -> usize {
    unsafe { sys::uxTaskGetStackHighWaterMark(core::ptr::null_mut()) as usize }
}

/// Whether any chip of the Cardputer ADV answers on its I2C bus. The sound and the motion chip are
/// asked too, so that an ADV with a broken keyboard is not taken for a Cardputer. The pins are lent
/// to a driver that is gone when this returns, so nobody else uses them at the same time.
pub fn bus_answers(
    i2c: &mut I2C0<'static>,
    sda: &mut Gpio8<'static>,
    scl: &mut Gpio9<'static>,
) -> Result<bool, sys::EspError> {
    let (i2c, sda, scl) = unsafe { (i2c.reborrow(), sda.reborrow(), scl.reborrow()) };
    let mut bus = I2cDriver::new(i2c, sda, scl, &Config::new().baudrate(I2C_HZ.Hz()))?;
    let ticks = TickType::new_millis(50).ticks();
    let chips = [
        KEYBOARD_ADDRESS,
        SOUND_ADDRESS,
        MOTION_ADDRESSES[0],
        MOTION_ADDRESSES[1],
    ];
    Ok((0..3).any(|_| {
        chips
            .iter()
            .any(|chip| bus.write(*chip, &[0], ticks).is_ok())
    }))
}

/// Puts the calling thread under the task watchdog. It has to call [`feed_watchdog`] more often
/// than the timeout of `sdkconfig.defaults`, or the chip restarts.
pub fn watch_this_thread() {
    unsafe {
        sys::esp_task_wdt_add(core::ptr::null_mut());
    }
}

/// Takes the calling thread out of the task watchdog, for a call that may block for long. Put it
/// back with [`watch_this_thread`].
pub fn leave_watchdog() {
    unsafe {
        sys::esp_task_wdt_delete(core::ptr::null_mut());
    }
}

/// Erases the whole partition of NVS and starts it again empty, which is the only way to take old
/// text out of flash. Nobody may use NVS meanwhile: close every handle first. It gives an
/// `esp_err_t`, 0 for success.
pub fn erase_nvs() -> i32 {
    unsafe {
        let closed = sys::nvs_flash_deinit();
        if closed != 0 && closed != sys::ESP_ERR_NVS_NOT_INITIALIZED {
            return closed;
        }
        let erased = sys::nvs_flash_erase();
        if erased != 0 {
            return erased;
        }
        sys::nvs_flash_init()
    }
}

/// Tells the task watchdog that the calling thread is alive.
pub fn feed_watchdog() {
    unsafe {
        sys::esp_task_wdt_reset();
    }
}

/// What a TLS call failed at and the code of ESP-IDF, with nothing of the traffic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TlsError {
    pub stage: &'static str,
    pub code: i32,
}

impl fmt::Display for TlsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "tls {} failed ({})", self.stage, self.code)
    }
}

impl std::error::Error for TlsError {}

/// What the server showed in the handshake of one connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peer {
    pub leaf_sha256: [u8; 32],
    pub trusted: bool,
}

const TLS_1_3: sys::mbedtls_ssl_protocol_version = sys::mbedtls_ssl_protocol_version_MBEDTLS_SSL_VERSION_TLS1_3;

unsafe extern "C" {
    /// The check of ESP-IDF that looks for the authority of a chain in the bundle. No header of
    /// ESP-IDF declares it, so the bindings do not hold it.
    fn esp_crt_verify_callback(
        context: *mut c_void,
        certificate: *mut sys::mbedtls_x509_crt,
        depth: c_int,
        flags: *mut u32,
    ) -> c_int;
}

/// Judges one certificate of a chain. The check of ESP-IDF answers `CERT_VERIFY_FAILED` for a chain
/// of no known authority, and mbedTLS takes any error of this function for a fatal one that ends
/// the handshake, also when the check is optional. A portal at home always has such a chain, so that
/// answer becomes "go on" here. The flags stay as they were, and so the chain is not trusted.
unsafe extern "C" fn judge(
    context: *mut c_void,
    certificate: *mut sys::mbedtls_x509_crt,
    depth: c_int,
    flags: *mut u32,
) -> c_int {
    match unsafe { esp_crt_verify_callback(context, certificate, depth, flags) } {
        sys::MBEDTLS_ERR_X509_CERT_VERIFY_FAILED => 0,
        other => other,
    }
}

/// Called by `esp-tls` while it prepares the configuration of mbedTLS, after it has set the
/// strictest check. It loads the bundle of authorities of the platform, so that a certificate of
/// a real authority is recognised, then lets the handshake go on whatever the chain says, and
/// allows nothing older than TLS 1.3. The setter of the minimum version is an inline function that
/// the bindings do not hold, so the field of the configuration is set instead.
unsafe extern "C" fn attach(conf: *mut c_void) -> sys::esp_err_t {
    let conf = conf.cast::<sys::mbedtls_ssl_config>();
    let result = unsafe { sys::esp_crt_bundle_attach(conf.cast::<c_void>()) };
    unsafe {
        sys::mbedtls_ssl_conf_verify(conf, Some(judge), core::ptr::null_mut());
        sys::mbedtls_ssl_conf_authmode(conf, sys::MBEDTLS_SSL_VERIFY_OPTIONAL as i32);
        (*conf).private_min_tls_version = TLS_1_3;
    }
    result
}

/// One TLS connection. It is closed when dropped.
#[derive(Debug)]
pub struct Tls {
    raw: *mut sys::esp_tls,
}

unsafe impl Send for Tls {}

impl Tls {
    /// Connects to `host` and `port` and finishes the handshake within `timeout_ms`.
    pub fn connect(host: &str, port: u16, timeout_ms: u32) -> Result<(Self, Peer), TlsError> {
        let raw = unsafe { sys::esp_tls_init() };
        if raw.is_null() {
            return Err(TlsError {
                stage: "init",
                code: sys::ESP_ERR_NO_MEM,
            });
        }
        let this = Self { raw };
        let config = sys::esp_tls_cfg {
            crt_bundle_attach: Some(attach),
            timeout_ms: timeout_ms as i32,
            ..Default::default()
        };
        let done = unsafe {
            sys::esp_tls_conn_new_sync(
                host.as_ptr().cast(),
                host.len() as i32,
                i32::from(port),
                &config,
                this.raw,
            )
        };
        if done != 1 {
            return Err(TlsError {
                stage: "handshake",
                code: done,
            });
        }
        let peer = this.peer()?;
        Ok((this, peer))
    }

    fn peer(&self) -> Result<Peer, TlsError> {
        let ssl = unsafe { sys::esp_tls_get_ssl_context(self.raw) }.cast::<sys::mbedtls_ssl_context>();
        if ssl.is_null() {
            return Err(TlsError {
                stage: "context",
                code: 0,
            });
        }
        let leaf = unsafe { sys::mbedtls_ssl_get_peer_cert(ssl) };
        if leaf.is_null() {
            return Err(TlsError {
                stage: "certificate",
                code: 0,
            });
        }
        let (der, length) = unsafe { ((*leaf).raw.p, (*leaf).raw.len) };
        if der.is_null() || length == 0 {
            return Err(TlsError {
                stage: "certificate",
                code: 1,
            });
        }
        let bytes = unsafe { core::slice::from_raw_parts(der, length) };
        let flags = unsafe { sys::mbedtls_ssl_get_verify_result(ssl) };
        Ok(Peer {
            leaf_sha256: Sha256::digest(bytes).into(),
            trusted: flags == 0,
        })
    }

    /// Sets how long a read may wait, in milliseconds. 0 waits for ever.
    pub fn set_read_timeout(&mut self, milliseconds: u32) -> Result<(), TlsError> {
        let mut socket = -1;
        let result = unsafe { sys::esp_tls_get_conn_sockfd(self.raw, &mut socket) };
        if result != sys::ESP_OK || socket < 0 {
            return Err(TlsError {
                stage: "socket",
                code: result,
            });
        }
        let timeout = sys::timeval {
            tv_sec: (milliseconds / 1000) as _,
            tv_usec: ((milliseconds % 1000) * 1000) as _,
        };
        let set = unsafe {
            sys::lwip_setsockopt(
                socket,
                sys::SOL_SOCKET as i32,
                sys::SO_RCVTIMEO as i32,
                (&raw const timeout).cast::<c_void>(),
                core::mem::size_of::<sys::timeval>() as u32,
            )
        };
        if set == 0 {
            Ok(())
        } else {
            Err(TlsError {
                stage: "timeout",
                code: set,
            })
        }
    }

    /// Reads what is there, at most `buffer.len()` bytes. 0 is the end of the connection.
    pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, TlsError> {
        let got = unsafe {
            sys::esp_tls_conn_read(self.raw, buffer.as_mut_ptr().cast::<c_void>(), buffer.len())
        };
        usize::try_from(got).map_err(|_| TlsError {
            stage: "read",
            code: got as i32,
        })
    }

    /// Writes some of the bytes and tells how many.
    pub fn write(&mut self, buffer: &[u8]) -> Result<usize, TlsError> {
        let put = unsafe {
            sys::esp_tls_conn_write(self.raw, buffer.as_ptr().cast::<c_void>(), buffer.len())
        };
        usize::try_from(put).map_err(|_| TlsError {
            stage: "write",
            code: put as i32,
        })
    }
}

impl Drop for Tls {
    fn drop(&mut self) {
        unsafe {
            sys::esp_tls_conn_destroy(self.raw);
        }
    }
}

/// The text of an `esp_err_t`, for the log.
pub fn error_name(code: i32) -> &'static str {
    let name = unsafe { CStr::from_ptr(sys::esp_err_to_name(code)) };
    name.to_str().unwrap_or("unknown")
}
