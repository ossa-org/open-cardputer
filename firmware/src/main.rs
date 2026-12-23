//! The program of the Cardputer and the Cardputer ADV. `main` starts the threads with fixed stacks and then only
//! watches: the screen thread owns the face, the keys, the panel and the battery, the Wi-Fi thread
//! owns the radio, the two threads of the client of Open Home own the network, and this one logs
//! how much memory is left. Updates go over USB only. With the feature `demo` there is no client:
//! a made-up portal answers the face instead.

#![deny(unsafe_code)]
#![cfg_attr(feature = "demo", allow(dead_code))]

mod backend;
mod clock;
mod keypad;
mod lcd;
mod light;
mod link;
#[cfg(not(feature = "demo"))]
mod ports;
mod power;
#[cfg(feature = "probe")]
mod probe;
#[cfg(feature = "demo")]
#[path = "../../crates/simulator/src/portal.rs"]
mod portal;
mod random;
#[allow(dead_code)]
mod raw;
mod store;
mod ui;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::thread::{Builder, sleep};
use std::time::Duration;

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::task::thread::ThreadSpawnConfiguration;
use esp_idf_svc::log::EspLogger;

use open_cardputer_board::memory::Memory;
use open_cardputer_face::Settings;
#[cfg(not(feature = "demo"))]
use open_cardputer_home::{Config, Home, Workers};

use crate::backend::Backend;

const UI_STACK: usize = 32 * 1024;
const NET_STACK: usize = 16 * 1024;
const UI_PRIORITY: u8 = 5;
const RADIO_PRIORITY: u8 = 5;
const NETWORK_PRIORITY: u8 = 4;
const REPORT_EVERY: Duration = Duration::from_secs(10);

pub static STACK_UI: AtomicUsize = AtomicUsize::new(0);
pub static STACK_NET: AtomicUsize = AtomicUsize::new(0);
pub static STACK_MAIN: AtomicUsize = AtomicUsize::new(0);
pub static WIFI_UP: AtomicBool = AtomicBool::new(false);

/// The heap and the stacks as they are now.
pub fn memory() -> Memory {
    let (free, largest, lowest) = raw::heap();
    Memory {
        free,
        largest,
        lowest,
        stacks: vec![
            ("ui", STACK_UI.load(Ordering::Relaxed)),
            ("net", STACK_NET.load(Ordering::Relaxed)),
            ("main", STACK_MAIN.load(Ordering::Relaxed)),
            ("requests", raw::stack_left_of(c"home-requests")),
            ("stream", raw::stack_left_of(c"home-stream")),
        ],
    }
}

/// Whether Wi-Fi has an address.
#[allow(dead_code)]
pub fn wifi_up() -> bool {
    WIFI_UP.load(Ordering::Relaxed)
}

fn spawn<F>(
    name: &'static std::ffi::CStr,
    stack: usize,
    core: Core,
    priority: u8,
    work: F,
) -> Result<(), String>
where
    F: FnOnce() + Send + 'static,
{
    let configuration = ThreadSpawnConfiguration {
        name: Some(name),
        stack_size: stack,
        priority,
        pin_to_core: Some(core),
        ..Default::default()
    };
    if let Err(error) = configuration.set() {
        log::error!("thread {name:?}: {error}");
    }
    let started = Builder::new().stack_size(stack).spawn(work);
    let _ = ThreadSpawnConfiguration::default().set();
    match started {
        Ok(_) => Ok(()),
        Err(error) => {
            log::error!("thread {name:?}: {error}");
            Err(error.to_string())
        }
    }
}

/// Opens NVS. A partition that cannot be opened, such as one that a cut of the power left half
/// erased, is erased and opened again, so that the device always starts.
fn open_store() -> store::Store {
    let open = || store::take().and_then(store::Store::open);
    match open() {
        Ok(store) => store,
        Err(error) => {
            log::error!("nvs: {error}");
            let _ = raw::erase_nvs();
            open().expect("nvs opens after it was erased")
        }
    }
}

/// Starts the two threads of the client, away from the screen, and gives the side of the face.
/// A thread that cannot start is a failed part, the same as the panel or the keys.
#[cfg(not(feature = "demo"))]
fn client(
    store: &store::Store,
    settings: Settings,
    failed: &mut Vec<&'static str>,
) -> impl FnOnce(u64) -> Backend + Send + 'static {
    let config = Config::default();
    let (home, workers) = Home::new(ports::ports(store.clone()), config.clone(), settings);
    let Workers {
        requests, stream, ..
    } = workers;
    let search = ThreadSpawnConfiguration {
        name: Some(c"home-search"),
        stack_size: config.search_stack,
        priority: NETWORK_PRIORITY,
        pin_to_core: Some(Core::Core0),
        ..Default::default()
    };
    let first = spawn(
        c"home-requests",
        config.requests_stack,
        Core::Core0,
        NETWORK_PRIORITY,
        move || {
            if let Err(error) = search.set() {
                log::error!("search threads: {error}");
            }
            requests.run();
        },
    );
    if first.is_err() {
        failed.push("requests");
    }
    let second = spawn(
        c"home-stream",
        config.stream_stack,
        Core::Core0,
        NETWORK_PRIORITY,
        move || stream.run(),
    );
    if second.is_err() {
        failed.push("stream");
    }
    move |_| Backend::new(home)
}

#[cfg(feature = "demo")]
fn client(
    _store: &store::Store,
    _settings: Settings,
    _failed: &mut Vec<&'static str>,
) -> impl FnOnce(u64) -> Backend + Send + 'static {
    Backend::new
}

fn main() {
    esp_idf_svc::sys::link_patches();
    EspLogger::initialize_default();
    #[cfg(feature = "probe")]
    log::set_max_level(log::LevelFilter::Off);
    clock::start();

    let peripherals = Peripherals::take().expect("peripherals are taken once");
    let modem = peripherals.modem;
    let sysloop = EspSystemEventLoop::take().expect("event loop");
    let store = open_store();

    let (orders, orders_in) = channel();
    let (tell, heard) = channel();

    let mut failed = Vec::new();
    let brightness = store
        .number(ui::BRIGHTNESS)
        .unwrap_or(Settings::default().brightness);
    let settings = Settings {
        brightness,
        ..Settings::default()
    };
    let backend = client(&store, settings, &mut failed);

    let ui_store = store.clone();
    let started = spawn(c"ui", UI_STACK, Core::Core1, UI_PRIORITY, move || {
        let parts = ui::Parts {
            pins: peripherals.pins,
            spi3: peripherals.spi3,
            ledc: peripherals.ledc,
            i2c0: peripherals.i2c0,
            adc1: peripherals.adc1,
            #[cfg(feature = "probe")]
            usb_serial: peripherals.usb_serial,
        };
        ui::run(parts, ui_store, backend, failed, orders, heard);
    });
    if started.is_err() {
        log::error!("the screen thread did not start");
    }
    let net = spawn(c"net", NET_STACK, Core::Core0, RADIO_PRIORITY, move || {
        link::run(modem, sysloop, store, orders_in, tell);
        STACK_NET.store(raw::stack_left(), Ordering::Relaxed);
    });
    if net.is_err() {
        log::error!("the Wi-Fi thread did not start");
    }

    loop {
        STACK_MAIN.store(raw::stack_left(), Ordering::Relaxed);
        sleep(REPORT_EVERY);
        let memory = memory();
        log::info!("{}", memory.line());
    }
}
