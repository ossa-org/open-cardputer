//! The thread of the screen. It owns the face, the canvas and every part that touches the person:
//! the panel, the keys, the backlight and the battery. The face is not `Send`, so it is made here
//! and never leaves. The loop reads the keys, hears the Wi-Fi thread, lets the face tick, and draws
//! and sends a frame only when the face says that something changed.

use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::sleep;
use std::time::Duration;

use esp_idf_svc::hal::adc::ADC1;
use esp_idf_svc::hal::gpio::Pins;
use esp_idf_svc::hal::i2c::I2C0;
use esp_idf_svc::hal::ledc::LEDC;
use esp_idf_svc::hal::spi::SPI3;
#[cfg(feature = "probe")]
use esp_idf_svc::hal::usb_serial::USB_SERIAL;

use open_cardputer_board::backlight::{Dimmer, Wake};
use open_cardputer_board::battery::Gauge;
use open_cardputer_board::keyboard::Keyboard;
use open_cardputer_board::matrix::Event;
use open_cardputer_face::{Canvas, Face, News, Settings, Wish};

use crate::clock;
use crate::keypad::Keypad;
use crate::lcd::Lcd;
use crate::light::Light;
use crate::link::{Heard, Order};
use crate::power::Battery;
use crate::raw;
use crate::store::Store;

const LOOP_MS: u64 = 10;
const BATTERY_EVERY_MS: u64 = 10_000;
const BRIGHTNESS: &str = "bright";

/// The parts of the chip that the screen thread takes.
pub struct Parts {
    pub pins: Pins,
    pub spi3: SPI3<'static>,
    pub ledc: LEDC,
    pub i2c0: I2C0<'static>,
    pub adc1: ADC1<'static>,
    #[cfg(feature = "probe")]
    pub usb_serial: USB_SERIAL<'static>,
}

fn news_of(heard: Heard) -> Vec<News> {
    match heard {
        Heard::Networks(networks) => vec![News::Networks(networks)],
        Heard::Joining(name) => vec![News::Joining(name)],
        Heard::Joined(_) => vec![News::Homes(Vec::new())],
        Heard::JoinFailed => vec![News::JoinFailed],
        Heard::Lost => vec![News::Lost],
    }
}

/// What the thread does with the wishes of the face.
struct Wishes<'a> {
    orders: &'a Sender<Order>,
    store: &'a Store,
    dimmer: &'a mut Dimmer,
    #[cfg(feature = "demo")]
    portal: &'a mut crate::portal::Portal,
}

impl Wishes<'_> {
    fn grant(&mut self, wishes: Vec<Wish>, now: u64) {
        for wish in wishes {
            match wish {
                Wish::Scan => {
                    let _ = self.orders.send(Order::Scan);
                }
                Wish::Join { ssid, password } => {
                    let _ = self.orders.send(Order::Join { ssid, password });
                }
                Wish::Forget => {
                    let _ = self.orders.send(Order::Forget);
                    #[cfg(feature = "demo")]
                    self.portal.wish(Wish::Forget, now);
                }
                Wish::Brightness(percent) => {
                    self.dimmer.set(percent);
                    let _ = self.store.set_number(BRIGHTNESS, percent);
                }
                #[cfg(feature = "demo")]
                other => self.portal.wish(other, now),
                #[cfg(not(feature = "demo"))]
                other => log::warn!("no home yet for {other:?}"),
            }
        }
        let _ = now;
    }
}

/// Runs the screen thread for ever.
pub fn run(
    parts: Parts,
    store: Store,
    orders: Sender<Order>,
    heard: Receiver<Heard>,
) {
    raw::watch_this_thread();
    let Parts {
        pins,
        spi3,
        ledc,
        i2c0,
        adc1,
        #[cfg(feature = "probe")]
        usb_serial,
    } = parts;
    let mut lcd = match Lcd::new(
        spi3,
        pins.gpio36,
        pins.gpio35,
        pins.gpio37,
        pins.gpio34,
        pins.gpio33,
    ) {
        Ok(lcd) => lcd,
        Err(error) => return log::error!("lcd: {error}"),
    };
    let mut light = match Light::new(ledc, pins.gpio38) {
        Ok(light) => light,
        Err(error) => return log::error!("light: {error}"),
    };
    let mut keypad = match Keypad::new(i2c0, pins.gpio8, pins.gpio9, pins.gpio11) {
        Ok(keypad) => keypad,
        Err(error) => return log::error!("keys: {error}"),
    };
    let mut battery = Battery::new(adc1, pins.gpio10).ok();
    #[cfg(feature = "probe")]
    let mut probe =
        crate::probe::Probe::new(usb_serial, pins.gpio19, pins.gpio20);

    let settings = Settings {
        brightness: store.number(BRIGHTNESS).unwrap_or(Settings::default().brightness),
        ..Settings::default()
    };
    let now = clock::now();
    let mut dimmer = Dimmer::new(now, settings.brightness);
    let mut keyboard = Keyboard::new();
    let mut gauge = Gauge::new();
    let mut face = Face::new(settings);
    let mut canvas = Canvas::new();
    #[cfg(feature = "demo")]
    let mut portal = {
        let mut portal = crate::portal::Portal::new(now);
        portal.due(u64::MAX);
        portal
    };
    let mut next_battery = now;
    let mut drawn = false;

    loop {
        raw::feed_watchdog();
        let now = clock::now();
        let mut wishes = Vec::new();
        let typing = face.screen() == "password";

        for event in keypad.poll().unwrap_or_default() {
            let pressed = matches!(event, Event::Press(_));
            let woken = pressed && dimmer.touch(now) == Wake::Woken;
            let key = keyboard.feed(event, now, typing);
            if woken {
                keyboard.cancel();
            } else if let Some(key) = key {
                wishes.extend(face.press(key, now));
            }
        }
        if let Some(key) = keyboard.repeat(now) {
            dimmer.touch(now);
            wishes.extend(face.press(key, now));
        }

        while let Ok(item) = heard.try_recv() {
            #[cfg(feature = "demo")]
            if let Heard::Joined(ssid) = &item {
                portal.wish(
                    Wish::Join {
                        ssid: ssid.clone(),
                        password: String::new(),
                    },
                    now,
                );
                continue;
            }
            for news in news_of(item) {
                wishes.extend(face.hear(news, now));
            }
        }
        #[cfg(feature = "demo")]
        for news in portal.due(now) {
            if !matches!(news, News::Joining(_)) {
                wishes.extend(face.hear(news, now));
            }
        }

        if now >= next_battery {
            next_battery = now + BATTERY_EVERY_MS;
            if let Some(percent) = battery
                .as_mut()
                .and_then(Battery::millivolts)
                .and_then(|millivolts| gauge.push(millivolts))
            {
                wishes.extend(face.hear(
                    News::Battery {
                        percent,
                        charging: false,
                    },
                    now,
                ));
            }
        }
        wishes.extend(face.tick(now));

        #[cfg(feature = "demo")]
        let mut granting = Wishes {
            orders: &orders,
            store: &store,
            dimmer: &mut dimmer,
            portal: &mut portal,
        };
        #[cfg(not(feature = "demo"))]
        let mut granting = Wishes {
            orders: &orders,
            store: &store,
            dimmer: &mut dimmer,
        };
        granting.grant(wishes, now);

        let _ = light.set(dimmer.percent(now));
        if face.changed() || !drawn {
            face.draw(&mut canvas);
            drawn = true;
            if let Err(error) = lcd.flush(canvas.pixels()) {
                log::warn!("lcd: {error}");
            }
        }

        #[cfg(feature = "probe")]
        if let Some(probe) = probe.as_mut() {
            while let Some(command) = probe.next() {
                use open_cardputer_board::probe::Command;
                match command {
                    Ok(Command::Ping) => probe.pong(),
                    Ok(Command::Shot) => probe.shot(&canvas, face.screen()),
                    Ok(Command::Mem) => probe.mem(),
                    Ok(Command::Key(key)) => {
                        dimmer.touch(now);
                        let _ = face.press(key, now);
                        probe.pong();
                    }
                    Ok(Command::Type(text)) => {
                        dimmer.touch(now);
                        for character in text.chars() {
                            let _ = face.press(open_cardputer_face::Key::Char(character), now);
                        }
                        probe.pong();
                    }
                    Ok(Command::Tls { host, port }) => probe.tls(&host, port),
                    Err(word) => probe.error(word),
                }
            }
        }

        crate::STACK_UI.store(raw::stack_left(), Ordering::Relaxed);
        sleep(Duration::from_millis(LOOP_MS));
    }
}
