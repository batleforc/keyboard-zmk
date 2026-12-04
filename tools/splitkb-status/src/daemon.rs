//! The monitor: owns the BLE link, keeps [`KeyboardState`] up to date from GATT
//! notifications (plus a periodic full read), and fans it out to the tray, the IPC
//! socket, alerts and history.

use std::time::Duration;

use anyhow::{Context, Result};
use bluer::Address;
use futures::{StreamExt, stream::BoxStream};
use ksni::TrayMethods;
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::{mpsc, watch},
};

use crate::{
    alerts::Alerts,
    ble::{self, Event},
    config::Config,
    history::History,
    ipc,
    state::{KeyboardState, Status},
    tray::{Command, ZmkTray},
};

/// Active notify session: device and its event stream.
type Notifications = Option<(Address, BoxStream<'static, Event>)>;

pub async fn run(with_tray: bool) -> Result<()> {
    let mut config = Config::load();
    let session = bluer::Session::new().await.context("cannot reach BlueZ over D-Bus")?;
    let adapter = session.default_adapter().await.context("no Bluetooth adapter")?;
    log::info!("using adapter {}", adapter.name());

    let listener = ipc::bind().await?;
    let (state_tx, state_rx) = watch::channel(KeyboardState::default());
    let ipc_task = tokio::spawn(ipc::serve(listener, state_rx));

    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let tray = if with_tray {
        let tray = ZmkTray {
            devices: Vec::new(),
            configured: config.device_address(),
            state: KeyboardState::default(),
            tx: cmd_tx.clone(),
        };
        match tray.spawn().await {
            Ok(h) => Some(h),
            Err(e) => {
                log::warn!("no tray icon ({e}); running headless");
                None
            }
        }
    } else {
        None
    };

    let mut alerts = Alerts::new(config.notifications, config.low_threshold, config.critical_threshold);
    let mut history = config.history.then(History::load);
    let mut state = KeyboardState::default();
    let mut notifications: Notifications = None;
    let mut sigterm = signal(SignalKind::terminate())?;
    let mut ticker = tokio::time::interval(config.interval());

    loop {
        tokio::select! {
            _ = ticker.tick() => {}
            ev = next_event(&mut notifications) => match ev {
                Some(Event::Battery(idx, level)) => {
                    if let Some(b) = state.batteries.get_mut(idx) {
                        // Reads by other clients echo the value too; only log real changes.
                        if b.level != level {
                            log::info!("notification: {}={level}%", b.label);
                        }
                        b.level = level;
                    }
                    publish(&mut state, &state_tx, &tray, &mut alerts, &mut history, None).await;
                    continue;
                }
                Some(Event::Layer(layer)) => {
                    log::debug!("layer: {layer:?}");
                    state.layer = Some(layer);
                    publish(&mut state, &state_tx, &tray, &mut alerts, &mut history, None).await;
                    continue;
                }
                None => {
                    // Keyboard went away (sleep, out of range…): re-poll shortly.
                    log::info!("notifications ended, re-polling");
                    notifications = None;
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    ticker.reset();
                }
            },
            cmd = cmd_rx.recv() => match cmd {
                Some(Command::Select(addr)) => {
                    config.device = addr.map(|a| a.to_string());
                    if let Err(e) = config.save() {
                        log::warn!("cannot save config: {e:#}");
                    }
                    notifications = None;
                    state = KeyboardState::default();
                    publish(&mut state, &state_tx, &tray, &mut alerts, &mut history, None).await;
                    ticker.reset();
                }
                Some(Command::Refresh) => ticker.reset(),
                Some(Command::ShowKeymap) => {
                    spawn_self(&["keymap", "show"]);
                    continue;
                }
                Some(Command::Quit) | None => break,
            },
            _ = tokio::signal::ctrl_c() => break,
            _ = sigterm.recv() => break,
        }

        // Full read.
        let configured = config.device_address();
        let devices = ble::paired_devices(&adapter).await.unwrap_or_else(|e| {
            log::warn!("cannot list devices: {e:#}");
            Vec::new()
        });
        let target = match configured {
            Some(a) => Some(a),
            None => ble::autodetect(&adapter, &devices).await,
        };
        state = KeyboardState::default();
        if let Some(addr) = target {
            state.address = Some(addr.to_string());
            state.name = devices.iter().find(|d| d.address == addr).map(|d| d.name.clone());
            match ble::read_status(&adapter, addr).await {
                Ok(reading) => {
                    log::info!(
                        "{addr}: {}{}",
                        reading
                            .batteries
                            .iter()
                            .map(|b| format!("{}={}%", b.label, b.level))
                            .collect::<Vec<_>>()
                            .join(", "),
                        reading.layer.as_ref().map_or(String::new(), |l| format!(", layer {}", l.index)),
                    );
                    state.status = Status::Connected;
                    state.batteries = reading.batteries.clone();
                    state.layer = reading.layer.clone();
                    resubscribe(&mut notifications, addr, &reading).await;
                }
                Err(e) => {
                    log::warn!("{addr}: {e:#}");
                    state.status = Status::Error(format!("Unavailable: {e}"));
                    notifications = None;
                }
            }
        } else {
            notifications = None;
        }
        publish(&mut state, &state_tx, &tray, &mut alerts, &mut history, Some((devices, configured))).await;
    }

    if let Some(t) = tray {
        t.shutdown().await;
    }
    ipc_task.abort();
    ipc::cleanup();
    Ok(())
}

/// (Re)subscribe when the target changed, the link was re-established, or no session is live.
async fn resubscribe(notifications: &mut Notifications, addr: Address, reading: &ble::Reading) {
    let live = matches!(notifications, Some((a, _)) if *a == addr);
    if live && !reading.reconnected {
        return;
    }
    *notifications = match ble::subscribe(reading).await {
        Ok(s) => {
            log::info!(
                "{addr}: subscribed to {} battery notifications{}",
                reading.battery_chars.len(),
                if reading.layer_char.is_some() { " + layer" } else { "" }
            );
            Some((addr, s))
        }
        Err(e) => {
            log::warn!("{addr}: notifications unavailable, polling only: {e:#}");
            None
        }
    };
}

/// Adds estimates, then pushes the state to every consumer.
async fn publish(
    state: &mut KeyboardState,
    state_tx: &watch::Sender<KeyboardState>,
    tray: &Option<ksni::Handle<ZmkTray>>,
    alerts: &mut Alerts,
    history: &mut Option<History>,
    devices: Option<(Vec<ble::DeviceEntry>, Option<Address>)>,
) {
    if let (Some(h), Some(addr), Status::Connected) = (history.as_mut(), state.address.clone(), &state.status) {
        for b in &mut state.batteries {
            h.record(&addr, &b.label, b.level);
            b.hours_left = (b.level > 0).then(|| h.hours_left(&addr, &b.label, b.level)).flatten();
        }
    }
    alerts.check(state);
    state_tx.send_if_modified(|s| {
        let changed = s != state;
        *s = state.clone();
        changed
    });
    if let Some(t) = tray {
        let snapshot = state.clone();
        t.update(move |t| {
            t.state = snapshot;
            if let Some((devices, configured)) = devices {
                t.devices = devices;
                t.configured = configured;
            }
        })
        .await;
    }
}

async fn next_event(n: &mut Notifications) -> Option<Event> {
    match n {
        Some((_, stream)) => stream.next().await,
        None => std::future::pending().await,
    }
}

/// Runs another subcommand of this binary without blocking the daemon.
fn spawn_self(args: &[&str]) {
    match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(args).spawn()) {
        // Reap it in the background so it doesn't linger as a zombie.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(e) => log::warn!("cannot run {args:?}: {e}"),
    }
}
