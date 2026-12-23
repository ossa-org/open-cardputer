//! The program of the Cardputer and the Cardputer ADV. `main` starts three threads with fixed stacks and then only
//! watches: the screen thread owns the face, the keys, the panel and the battery, the Wi-Fi thread
//! owns the radio, and this one logs how much memory is left. Updates go over USB only.

#![deny(unsafe_code)]

mod clock;
mod keypad;
mod lcd;
mod light;
mod link;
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

const UI_STACK: usize = 32 * 1024;
const NET_STACK: usize = 16 * 1024;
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
        ],
    }
}

/// Whether Wi-Fi has an address.
#[allow(dead_code)]
pub fn wifi_up() -> bool {
    WIFI_UP.load(Ordering::Relaxed)
}

fn spawn<F>(name: &'static std::ffi::CStr, stack: usize, core: Core, work: F)
where
    F: FnOnce() + Send + 'static,
{
    let configuration = ThreadSpawnConfiguration {
        name: Some(name),
        stack_size: stack,
        priority: 5,
        pin_to_core: Some(core),
        ..Default::default()
    };
    if let Err(error) = configuration.set() {
        log::error!("thread {name:?}: {error}");
    }
    let started = Builder::new().stack_size(stack).spawn(work);
    if let Err(error) = started {
        log::error!("thread {name:?}: {error}");
    }
    let _ = ThreadSpawnConfiguration::default().set();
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
    let store = store::Store::open(store::take().expect("nvs")).expect("store");

    let (orders, orders_in) = channel();
    let (tell, heard) = channel();

    let ui_store = store.clone();
    spawn(c"ui", UI_STACK, Core::Core1, move || {
        let parts = ui::Parts {
            pins: peripherals.pins,
            spi3: peripherals.spi3,
            ledc: peripherals.ledc,
            i2c0: peripherals.i2c0,
            adc1: peripherals.adc1,
            #[cfg(feature = "probe")]
            usb_serial: peripherals.usb_serial,
        };
        ui::run(parts, ui_store, orders, heard);
    });
    spawn(c"net", NET_STACK, Core::Core0, move || {
        link::run(modem, sysloop, store, orders_in, tell);
        STACK_NET.store(raw::stack_left(), Ordering::Relaxed);
    });

    loop {
        STACK_MAIN.store(raw::stack_left(), Ordering::Relaxed);
        sleep(REPORT_EVERY);
        let memory = memory();
        log::info!("{}", memory.line());
    }
}
