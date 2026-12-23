//! The Wi-Fi thread. It scans, joins the network the person chose, keeps the saved one and joins it
//! again when it is lost. It never blocks for longer than a scan, and it talks to the screen only
//! through two channels of plain data, so the face stays on its own thread.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::sys::EspError;
use esp_idf_svc::wifi::{AuthMethod, ClientConfiguration, Configuration, EspWifi};

use open_cardputer_board::link::{Next, Rejoin};
use open_cardputer_board::secret::Secret;
use open_cardputer_board::wifi::{Auth, Found, auth_for, rank};
use open_cardputer_face::Network;

use crate::clock;
use crate::random;
use crate::store::Store;

const JOIN_TIMEOUT_MS: u64 = 20_000;
const STEP: Duration = Duration::from_millis(250);

/// What the screen asks of the radio. A password in it never shows in a log.
#[derive(Debug)]
pub enum Order {
    Scan,
    Join {
        ssid: String,
        password: Secret,
        remember: bool,
    },
    Forget,
}

/// What the radio tells the screen.
#[derive(Debug)]
pub enum Heard {
    Networks(Vec<Network>),
    Joining(String),
    Joined(String),
    JoinFailed,
    Lost,
}

enum State {
    Idle,
    Joining {
        ssid: String,
        password: Secret,
        saved: bool,
        remember: bool,
        since: u64,
    },
    Up,
}

struct Radio {
    wifi: EspWifi<'static>,
    store: Store,
    tell: Sender<Heard>,
    state: State,
    rejoin: Rejoin,
    started: bool,
}

fn configuration(ssid: &str, password: &str) -> Option<Configuration> {
    Some(Configuration::Client(ClientConfiguration {
        ssid: ssid.try_into().ok()?,
        password: password.try_into().ok()?,
        auth_method: match auth_for(password) {
            Auth::Open => AuthMethod::None,
            Auth::Protected => AuthMethod::WPA2Personal,
        },
        ..Default::default()
    }))
}

impl Radio {
    fn start(&mut self) -> Result<(), EspError> {
        if !self.started {
            self.wifi
                .set_configuration(&Configuration::Client(ClientConfiguration::default()))?;
            self.wifi.start()?;
            self.started = true;
            random::radio(true);
        }
        Ok(())
    }

    fn scan(&mut self) {
        let found = self.start().and_then(|()| self.wifi.scan()).unwrap_or_default();
        let found = found
            .into_iter()
            .map(|point| Found {
                name: point.ssid.as_str().to_owned(),
                rssi: point.signal_strength,
                secured: !matches!(point.auth_method, None | Some(AuthMethod::None)),
            })
            .collect();
        let _ = self.tell.send(Heard::Networks(rank(found)));
    }

    fn begin(&mut self, ssid: String, password: Secret, saved: bool, remember: bool) {
        let Some(configuration) = configuration(&ssid, password.expose()) else {
            let _ = self.tell.send(Heard::JoinFailed);
            return;
        };
        let opened = self
            .start()
            .and_then(|()| {
                let _ = self.wifi.disconnect();
                self.wifi.set_configuration(&configuration)
            })
            .and_then(|()| self.wifi.connect());
        if opened.is_err() {
            self.failed(saved);
            return;
        }
        if !saved {
            let _ = self.tell.send(Heard::Joining(ssid.clone()));
        }
        self.state = State::Joining {
            ssid,
            password,
            saved,
            remember,
            since: clock::now(),
        };
    }

    fn failed(&mut self, saved: bool) {
        self.state = State::Idle;
        let now = clock::now();
        if saved {
            if self.rejoin.failed(now) == Next::GiveUp {
                self.scan();
            }
        } else {
            let _ = self.tell.send(Heard::JoinFailed);
        }
    }

    fn poll(&mut self) {
        let now = clock::now();
        match &self.state {
            State::Joining {
                ssid,
                password,
                saved,
                remember,
                since,
            } => {
                if self.wifi.is_up().unwrap_or(false) {
                    let (ssid, password, saved, remember) =
                        (ssid.clone(), password.clone(), *saved, *remember);
                    if !saved && remember {
                        let kept = self.store.set_text("ssid", &ssid).is_ok()
                            && self.store.set_text("pass", password.expose()).is_ok();
                        if !kept {
                            log::warn!("the network could not be saved");
                        }
                    }
                    self.rejoin.joined();
                    crate::WIFI_UP.store(true, std::sync::atomic::Ordering::Relaxed);
                    let _ = self.tell.send(Heard::Joined(ssid.clone()));
                    self.state = State::Up;
                } else if now.saturating_sub(*since) > JOIN_TIMEOUT_MS {
                    let saved = *saved;
                    let _ = self.wifi.disconnect();
                    self.failed(saved);
                }
            }
            State::Up => {
                if !self.wifi.is_up().unwrap_or(false) {
                    self.state = State::Idle;
                    self.rejoin = Rejoin::lost(now);
                    crate::WIFI_UP.store(false, std::sync::atomic::Ordering::Relaxed);
                    let _ = self.tell.send(Heard::Lost);
                }
            }
            State::Idle => {
                if self.rejoin.due(now) == Next::Try
                    && let Some(ssid) = self.store.text("ssid")
                {
                    let password = Secret::new(self.store.text("pass").unwrap_or_default());
                    self.begin(ssid, password, true, true);
                }
            }
        }
    }

    fn order(&mut self, order: Order) {
        match order {
            Order::Scan => {
                if matches!(self.state, State::Joining { .. }) {
                    let _ = self.wifi.disconnect();
                    self.state = State::Idle;
                }
                self.scan();
            }
            Order::Join {
                ssid,
                password,
                remember,
            } => self.begin(ssid, password, false, remember),
            Order::Forget => {
                if let Err(error) = self.store.wipe(&[crate::ui::BRIGHTNESS]) {
                    log::error!("forget: {error}");
                }
                let _ = self.wifi.disconnect();
                crate::WIFI_UP.store(false, std::sync::atomic::Ordering::Relaxed);
                self.state = State::Idle;
                self.rejoin = Rejoin::default();
                self.scan();
            }
        }
    }
}

/// Runs the Wi-Fi thread until the screen goes away.
pub fn run(
    modem: Modem<'static>,
    sysloop: EspSystemEventLoop,
    store: Store,
    orders: Receiver<Order>,
    tell: Sender<Heard>,
) {
    let wifi = match EspWifi::new(modem, sysloop, None) {
        Ok(wifi) => wifi,
        Err(error) => {
            log::error!("wifi: {error}");
            return;
        }
    };
    let saved = store.text("ssid").is_some();
    let mut radio = Radio {
        wifi,
        store,
        tell,
        state: State::Idle,
        rejoin: if saved {
            Rejoin::at_start(clock::now())
        } else {
            Rejoin::default()
        },
        started: false,
    };
    if !saved {
        radio.scan();
    }
    loop {
        match orders.recv_timeout(STEP) {
            Ok(order) => radio.order(order),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        radio.poll();
        crate::STACK_NET.store(crate::raw::stack_left(), std::sync::atomic::Ordering::Relaxed);
    }
}
