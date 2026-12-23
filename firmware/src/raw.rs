//! The one module of the firmware with `unsafe` code. Everything here is a call into ESP-IDF that
//! the safe crates do not offer, and each function states what it relies on:
//!
//! - random bytes, the heap and the stack counters, the task watchdog and the erasing of NVS, which are plain C
//!   functions with no pointer that outlives the call;
//! - the look at which chips answer on the I2C bus, before the pins are given to a driver;
//! - one TLS connection through `esp-tls` that keeps the certificate of the server it spoke with.
//!
//! Random bytes leave this module only through a [`Gate`] of the radio: the call into the hardware
//! generator is private, so no caller can draw a byte while the radio is off.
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
use std::ffi::CString;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::os::fd::IntoRawFd;
use std::sync::mpsc::channel;
use std::thread::{Builder, sleep};
use std::time::{Duration, Instant};

use esp_idf_svc::hal::delay::TickType;
use esp_idf_svc::hal::gpio::{Gpio8, Gpio9};
use esp_idf_svc::hal::i2c::config::Config;
use esp_idf_svc::hal::i2c::{I2C0, I2cDriver};
use esp_idf_svc::hal::units::FromValueType;
use esp_idf_svc::sys;
use open_cardputer_board::entropy::Gate;
use open_cardputer_board::pins::{I2C_HZ, KEYBOARD_ADDRESS, MOTION_ADDRESSES, SOUND_ADDRESS};
use open_cardputer_home::ports::Within;
use sha2::{Digest, Sha256};

const WAIT_FOR_RADIO: Duration = Duration::from_millis(20);
const RESOLVER_STACK: usize = 6 * 1024;
const LONGEST_SLICE_MS: u64 = 100;
const TIMED_OUT: i32 = -1;

fn hardware_random(buffer: &mut [u8]) {
    unsafe { sys::esp_fill_random(buffer.as_mut_ptr().cast::<c_void>(), buffer.len()) }
}

/// Fills a buffer with random bytes from the hardware generator. They are random only while the
/// radio of Wi-Fi is on, since the generator takes its noise from it, so the bytes come through
/// the `gate` of the radio: the generator is not called while the gate is shut, and bytes drawn
/// while it shut are thrown away. The call waits for the radio and cannot fail.
pub fn fill_random(gate: &Gate, buffer: &mut [u8]) {
    gate.fill(buffer, hardware_random, || sleep(WAIT_FOR_RADIO));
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

/// The bytes that the stack of the task named `name` has never used, at its worst so far, or 0 when
/// no such task runs.
pub fn stack_left_of(name: &CStr) -> usize {
    unsafe {
        let task = sys::xTaskGetHandle(name.as_ptr());
        if task.is_null() {
            0
        } else {
            sys::uxTaskGetStackHighWaterMark(task) as usize
        }
    }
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
        let ready = sys::nvs_flash_init();
        if erased == 0 { ready } else { erased }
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

impl TlsError {
    /// Whether the deadline of a connect ran out, in the name, the TCP connection or the handshake.
    pub fn is_timeout(&self) -> bool {
        self.code == TIMED_OUT
    }
}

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

fn os_code(error: &std::io::Error) -> i32 {
    error.raw_os_error().unwrap_or(0)
}

/// The IPv4 address of `host`: an address as text is taken as it is, a name is asked for in a
/// thread of its own so that the wait ends at the deadline however long the resolver takes.
fn resolve(host: &str, port: u16, within: Duration) -> Result<SocketAddr, TlsError> {
    if let Ok(address) = host.parse::<IpAddr>() {
        return Ok(SocketAddr::new(address, port));
    }
    let (send, receive) = channel();
    let name = host.to_owned();
    let started = Builder::new().stack_size(RESOLVER_STACK).spawn(move || {
        let found = (name.as_str(), port)
            .to_socket_addrs()
            .ok()
            .and_then(|mut list| list.find(SocketAddr::is_ipv4));
        let _ = send.send(found);
    });
    if started.is_err() {
        return Err(TlsError {
            stage: "name",
            code: sys::ESP_ERR_NO_MEM,
        });
    }
    match receive.recv_timeout(within) {
        Ok(Some(address)) => Ok(address),
        Ok(None) => Err(TlsError {
            stage: "name",
            code: 0,
        }),
        Err(_) => Err(TlsError {
            stage: "name",
            code: TIMED_OUT,
        }),
    }
}

fn left(deadline: Instant, stage: &'static str) -> Result<Duration, TlsError> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or(TlsError {
            stage,
            code: TIMED_OUT,
        })
}

fn wait_readable(socket: i32, most: Duration) {
    let slice = most.as_millis().min(u128::from(LONGEST_SLICE_MS)) as i32;
    let mut watched = sys::pollfd {
        fd: socket,
        events: sys::POLLIN as i16,
        revents: 0,
    };
    unsafe {
        sys::lwip_poll(&mut watched, 1, slice.max(1));
    }
}

impl Tls {
    /// Connects to `host` and `port`, and finishes the handshake, all within `within.all`: the
    /// name, the TCP connection and the handshake share one deadline, and the first two also have the
    /// shorter one of `within.reach`. The connection is made by the standard
    /// library so that a closed port or a silent host fails on time and costs no TLS, and the
    /// handshake runs on a socket that does not block, so that a server that sends a byte now and
    /// then cannot hold it past the deadline. The chain is checked against the name only when
    /// `host` is a name: a bare address cannot be trusted by a chain, so `trusted` is then false.
    pub fn connect(host: &str, port: u16, within: Within) -> Result<(Self, Peer), TlsError> {
        let start = Instant::now();
        let (reach, deadline) = (start + within.reach.min(within.all), start + within.all);
        let address = resolve(host, port, within.reach.min(within.all))?;
        let stream = TcpStream::connect_timeout(&address, left(reach, "tcp")?).map_err(|error| TlsError {
            stage: "tcp",
            code: if error.kind() == std::io::ErrorKind::TimedOut {
                TIMED_OUT
            } else {
                os_code(&error)
            },
        })?;
        stream.set_nonblocking(true).map_err(|error| TlsError {
            stage: "socket",
            code: os_code(&error),
        })?;
        let _ = stream.set_nodelay(true);
        let socket = stream.into_raw_fd();
        let raw = unsafe { sys::esp_tls_init() };
        if raw.is_null() {
            unsafe { sys::lwip_close(socket) };
            return Err(TlsError {
                stage: "init",
                code: sys::ESP_ERR_NO_MEM,
            });
        }
        let this = Self { raw };
        let set = unsafe { sys::esp_tls_set_conn_sockfd(raw, socket) };
        if set != sys::ESP_OK {
            unsafe { sys::lwip_close(socket) };
            return Err(TlsError {
                stage: "socket",
                code: set,
            });
        }
        let named = host.parse::<IpAddr>().is_err();
        let name = CString::new(host).map_err(|_| TlsError {
            stage: "name",
            code: 0,
        })?;
        let config = sys::esp_tls_cfg {
            crt_bundle_attach: Some(attach),
            common_name: name.as_ptr(),
            skip_common_name: !named,
            ..Default::default()
        };
        unsafe { sys::esp_tls_set_conn_state(raw, sys::esp_tls_conn_state_ESP_TLS_CONNECTING) };
        loop {
            let step = unsafe {
                sys::esp_tls_conn_new_async(
                    host.as_ptr().cast(),
                    host.len() as i32,
                    i32::from(port),
                    &config,
                    raw,
                )
            };
            match step {
                1 => break,
                0 => wait_readable(socket, left(deadline, "handshake")?),
                _ => {
                    return Err(TlsError {
                        stage: "handshake",
                        code: this.last_code(),
                    });
                }
            }
        }
        this.block(socket)?;
        let peer = this.peer(named)?;
        Ok((this, peer))
    }

    fn last_code(&self) -> i32 {
        let mut handle: sys::esp_tls_error_handle_t = core::ptr::null_mut();
        let (mut code, mut flags) = (0, 0);
        unsafe {
            if sys::esp_tls_get_error_handle(self.raw, &mut handle) == sys::ESP_OK
                && !handle.is_null()
                && sys::esp_tls_get_and_clear_last_error(handle, &mut code, &mut flags) == sys::ESP_OK
            {
                return code;
            }
        }
        0
    }

    fn block(&self, socket: i32) -> Result<(), TlsError> {
        let flags = unsafe { sys::lwip_fcntl(socket, sys::F_GETFL as i32, 0) };
        let set = unsafe {
            sys::lwip_fcntl(socket, sys::F_SETFL as i32, flags & !(sys::O_NONBLOCK as i32))
        };
        if flags < 0 || set < 0 {
            return Err(TlsError {
                stage: "socket",
                code: set,
            });
        }
        Ok(())
    }

    fn peer(&self, named: bool) -> Result<Peer, TlsError> {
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
            trusted: named && flags == 0,
        })
    }

    /// Sets how long a read or a write may wait, in milliseconds. A wait that runs out is an error
    /// of the call and not the end of the connection. 0 would wait for ever, so it is made 1.
    pub fn set_timeout(&mut self, milliseconds: u32) -> Result<(), TlsError> {
        let mut socket = -1;
        let result = unsafe { sys::esp_tls_get_conn_sockfd(self.raw, &mut socket) };
        if result != sys::ESP_OK || socket < 0 {
            return Err(TlsError {
                stage: "socket",
                code: result,
            });
        }
        let milliseconds = milliseconds.max(1);
        let timeout = sys::timeval {
            tv_sec: (milliseconds / 1000) as _,
            tv_usec: ((milliseconds % 1000) * 1000) as _,
        };
        for option in [sys::SO_RCVTIMEO, sys::SO_SNDTIMEO] {
            let set = unsafe {
                sys::lwip_setsockopt(
                    socket,
                    sys::SOL_SOCKET as i32,
                    option as i32,
                    (&raw const timeout).cast::<c_void>(),
                    core::mem::size_of::<sys::timeval>() as u32,
                )
            };
            if set != 0 {
                return Err(TlsError {
                    stage: "timeout",
                    code: set,
                });
            }
        }
        Ok(())
    }

    /// Reads what is there, at most `buffer.len()` bytes, and gives the number, or the code of
    /// ESP-TLS as a negative number. 0 is the end of the connection.
    pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, i32> {
        let got = unsafe {
            sys::esp_tls_conn_read(self.raw, buffer.as_mut_ptr().cast::<c_void>(), buffer.len())
        };
        usize::try_from(got).map_err(|_| got as i32)
    }

    /// Writes some of the bytes and tells how many, or the code of ESP-TLS as a negative number.
    pub fn write(&mut self, buffer: &[u8]) -> Result<usize, i32> {
        let put = unsafe {
            sys::esp_tls_conn_write(self.raw, buffer.as_ptr().cast::<c_void>(), buffer.len())
        };
        usize::try_from(put).map_err(|_| put as i32)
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
