//! The thread of the screen. It owns the face, the canvas and every part that touches the person:
//! the panel, the keys, the backlight and the battery. The face is not `Send`, so it is made here
//! and never leaves. The loop reads the keys, hears the Wi-Fi thread, lets the face tick, and draws
//! and sends a frame only when the face says that something changed.
//!
//! A part that fails to start is logged and left out: the thread stays up and goes on with the
//! others, so that the chip does not restart in a loop, the test build can still tell which part
//! failed, and the panel, if it works, shows a mark for each failed part.

use std::fmt::Display;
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
use open_cardputer_board::secret::Secret;
use open_cardputer_face::{Canvas, Colour, Face, HEIGHT, News, Settings, WIDTH, Wish};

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
pub const BRIGHTNESS: &str = "bright";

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

fn start<T, E: Display>(
    name: &'static str,
    failed: &mut Vec<&'static str>,
    result: Result<T, E>,
) -> Option<T> {
    match result {
        Ok(part) => Some(part),
        Err(error) => {
            log::error!("{name}: {error}");
            failed.push(name);
            None
        }
    }
}

/// What the thread does with the wishes of the face.
struct Hands {
    orders: Sender<Order>,
    store: Store,
    dimmer: Dimmer,
    #[cfg(feature = "demo")]
    portal: crate::portal::Portal,
}

impl Hands {
    /// Does what the face wished. `keep` is false for a join whose password came over the line of
    /// the test build: it is used once and never stored.
    fn grant(&mut self, wishes: Vec<Wish>, now: u64, keep: bool) {
        for wish in wishes {
            match wish {
                Wish::Scan => {
                    let _ = self.orders.send(Order::Scan);
                }
                Wish::Join { ssid, password } => {
                    let _ = self.orders.send(Order::Join {
                        ssid,
                        password: Secret::new(password),
                        remember: keep,
                    });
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
        #[cfg(not(feature = "demo"))]
        let _ = now;
    }
}

fn mark_failures(canvas: &mut Canvas, failed: usize) {
    if failed == 0 {
        return;
    }
    canvas.rect(0.0, 0.0, WIDTH as f32, 3.0, Colour::ORANGE);
    for index in 0..failed {
        let left = 4.0 + index as f32 * 10.0;
        canvas.rect(left, HEIGHT as f32 - 8.0, 6.0, 6.0, Colour::ORANGE);
    }
}

/// Runs the screen thread for ever.
pub fn run(parts: Parts, store: Store, orders: Sender<Order>, heard: Receiver<Heard>) {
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
    let mut failed: Vec<&'static str> = Vec::new();

    #[cfg(feature = "probe")]
    let mut probe = crate::probe::Probe::new(usb_serial, pins.gpio19, pins.gpio20);
    #[cfg(feature = "probe")]
    let mut typed = open_cardputer_board::probe::Typed::default();
    #[cfg(feature = "probe")]
    if probe.is_none() {
        failed.push("probe");
    }

    let mut lcd = start(
        "lcd",
        &mut failed,
        Lcd::new(
            spi3,
            pins.gpio36,
            pins.gpio35,
            pins.gpio37,
            pins.gpio34,
            pins.gpio33,
        ),
    );
    let mut light = start("light", &mut failed, Light::new(ledc, pins.gpio38));
    let mut keypad = start(
        "keys",
        &mut failed,
        Keypad::new(
            i2c0,
            pins.gpio8,
            pins.gpio9,
            pins.gpio11,
            [
                pins.gpio13.degrade_input(),
                pins.gpio15.degrade_input(),
                pins.gpio3.degrade_input(),
                pins.gpio4.degrade_input(),
                pins.gpio5.degrade_input(),
                pins.gpio6.degrade_input(),
                pins.gpio7.degrade_input(),
            ],
        ),
    );
    let mut battery = start("battery", &mut failed, Battery::new(adc1, pins.gpio10));

    let brightness = store
        .number(BRIGHTNESS)
        .unwrap_or(Settings::default().brightness);
    let settings = Settings {
        brightness,
        ..Settings::default()
    };
    let now = clock::now();
    let mut keyboard = Keyboard::new();
    let mut gauge = Gauge::new();
    let mut face = Face::new(settings);
    let mut canvas = Canvas::new();
    let mut hands = Hands {
        orders,
        store,
        dimmer: Dimmer::new(now, brightness),
        #[cfg(feature = "demo")]
        portal: {
            let mut portal = crate::portal::Portal::new(now);
            portal.due(u64::MAX);
            portal
        },
    };
    let mut next_battery = now;
    let mut drawn = false;
    #[cfg(feature = "probe")]
    let mut health = open_cardputer_board::probe::Health::default();

    loop {
        raw::feed_watchdog();
        let now = clock::now();
        let mut wishes = Vec::new();
        let typing = face.screen() == "password";

        if let Some(keypad) = keypad.as_mut() {
            let polled = keypad.poll();
            for event in polled.events {
                let pressed = matches!(event, Event::Press(_));
                let woken = pressed && hands.dimmer.touch(now) == Wake::Woken;
                let key = keyboard.feed(event, now, typing);
                if woken {
                    keyboard.cancel();
                } else if let Some(key) = key {
                    wishes.extend(face.press(key, now));
                }
            }
            if polled.lost {
                keyboard.reset();
            }
        }
        if let Some(key) = keyboard.repeat(now) {
            hands.dimmer.touch(now);
            wishes.extend(face.press(key, now));
        }

        while let Ok(item) = heard.try_recv() {
            #[cfg(feature = "demo")]
            if let Heard::Joined(ssid) = &item {
                hands.portal.wish(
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
        for news in hands.portal.due(now) {
            if !matches!(news, News::Joining(_)) {
                wishes.extend(face.hear(news, now));
            }
        }

        if now >= next_battery {
            next_battery = now + BATTERY_EVERY_MS;
            let millivolts = battery.as_mut().and_then(Battery::millivolts);
            #[cfg(feature = "probe")]
            {
                health.millivolts = millivolts;
            }
            if let Some(percent) = millivolts.and_then(|millivolts| gauge.push(millivolts)) {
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

        #[cfg(feature = "probe")]
        let mut keep = typed.may_keep();
        #[cfg(not(feature = "probe"))]
        let keep = true;
        #[cfg(feature = "probe")]
        if let Some(probe) = probe.as_mut() {
            use open_cardputer_board::probe::Command;
            while let Some(command) = probe.next() {
                match command {
                    Ok(Command::Ping) => probe.pong(&failed),
                    Ok(Command::Mem) => {
                        probe.mem(health, &failed);
                        health.longest_ms = 0;
                    }
                    Ok(Command::Shot) => {
                        face.draw(&mut canvas);
                        drawn = true;
                        mark_failures(&mut canvas, failed.len());
                        if let Some(lcd) = lcd.as_mut() {
                            let _ = lcd.flush(canvas.pixels());
                        }
                        probe.shot(&canvas, face.screen(), &failed);
                    }
                    Ok(Command::Key(key)) => {
                        hands.dimmer.touch(now);
                        wishes.extend(face.press(key, now));
                        probe.pong(&failed);
                    }
                    Ok(Command::Type(text)) => {
                        hands.dimmer.touch(now);
                        typed.typed(face.screen());
                        for character in text.chars() {
                            wishes.extend(face.press(open_cardputer_face::Key::Char(character), now));
                        }
                        probe.pong(&failed);
                    }
                    Ok(Command::Tls { host, port }) => probe.tls(&host, port),
                    Err(word) => probe.error(word),
                }
            }
            keep = typed.may_keep();
        }

        hands.grant(wishes, now, keep);
        #[cfg(feature = "probe")]
        typed.settle(face.screen());

        if let Some(light) = light.as_mut() {
            let _ = light.set(hands.dimmer.percent(now));
        }
        if face.changed() || !drawn {
            face.draw(&mut canvas);
            drawn = true;
            mark_failures(&mut canvas, failed.len());
            if let Some(lcd) = lcd.as_mut()
                && let Err(error) = lcd.flush(canvas.pixels())
            {
                log::warn!("lcd: {error}");
            }
        }

        #[cfg(feature = "probe")]
        {
            health.longest_ms = health.longest_ms.max(clock::now() - now);
        }
        crate::STACK_UI.store(raw::stack_left(), Ordering::Relaxed);
        sleep(Duration::from_millis(LOOP_MS));
    }
}
