//! Transports (BLE, USB serial) and RPC client.
//!
//! BLE: the ZMK Studio GATT service exposes a single characteristic: requests are
//! written to it (with response) and responses / notifications come back as
//! indications.
//! USB: the `studio-rpc-usb-uart` snippet exposes a CDC ACM serial port.
//! Both carry a framed byte stream (see [`crate::framing`]), not one message per packet.
//!
//! Over BLE, Studio responses share the keyboard's radio and buffers with HID reports;
//! big responses can make the firmware drop key reports (e.g. a Shift release, leaving
//! Shift "stuck" on the host). Prefer USB; over BLE, requests are paced.

use std::collections::BTreeMap;
use std::pin::Pin;
use std::io::{Read, Write};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use bluer::gatt::WriteOp;
use bluer::gatt::remote::{Characteristic, CharacteristicWriteRequest};
use futures::{Stream, StreamExt};
use prost::Message;

use crate::framing;
use crate::proto::zmk::{behaviors, core, keymap, meta, studio};
use crate::{Binding, KeyGeometry, KeymapSnapshot, Layer, labels};

/// `00000000-0196-6107-c967-c5cfb1c2482a`
pub const SERVICE_UUID: bluer::Uuid =
    bluer::Uuid::from_u128(0x00000000_0196_6107_c967_c5cfb1c2482a);
/// `00000001-0196-6107-c967-c5cfb1c2482a` (write + indicate).
pub const RPC_CHRC_UUID: bluer::Uuid =
    bluer::Uuid::from_u128(0x00000001_0196_6107_c967_c5cfb1c2482a);

/// Writes are split into chunks this small. The firmware characteristic does
/// not support prepared (long) writes and its RX ring buffer is only 30 bytes
/// by default, so stay within the minimum ATT MTU payload.
const WRITE_CHUNK: usize = 20;
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(8);
/// Pause between two requests over BLE, to leave room for HID reports.
pub const BLE_PACING: Duration = Duration::from_millis(250);

/// USB vendor/product id of ZMK devices (OpenMoko-assigned).
pub const ZMK_USB_VID: u16 = 0x1d50;
pub const ZMK_USB_PID: u16 = 0x615e;

type ByteStream = Pin<Box<dyn Stream<Item = Vec<u8>> + Send>>;

/// The only requests this client is able to send. Everything here is a
/// read-only "get"/"list" RPC; nothing that sets, saves, discards, resets or
/// changes layers or bindings can be expressed.
#[derive(Debug, Clone, Copy)]
enum ReadOnlyRequest {
    GetDeviceInfo,
    GetLockState,
    GetPhysicalLayouts,
    GetKeymap,
    ListAllBehaviors,
    GetBehaviorDetails(u32),
}

impl ReadOnlyRequest {
    fn into_subsystem(self) -> studio::request::Subsystem {
        use studio::request::Subsystem;
        match self {
            Self::GetDeviceInfo => Subsystem::Core(core::Request {
                request_type: Some(core::request::RequestType::GetDeviceInfo(true)),
            }),
            Self::GetLockState => Subsystem::Core(core::Request {
                request_type: Some(core::request::RequestType::GetLockState(true)),
            }),
            Self::GetPhysicalLayouts => Subsystem::Keymap(keymap::Request {
                request_type: Some(keymap::request::RequestType::GetPhysicalLayouts(true)),
            }),
            Self::GetKeymap => Subsystem::Keymap(keymap::Request {
                request_type: Some(keymap::request::RequestType::GetKeymap(true)),
            }),
            Self::ListAllBehaviors => Subsystem::Behaviors(behaviors::Request {
                request_type: Some(behaviors::request::RequestType::ListAllBehaviors(true)),
            }),
            Self::GetBehaviorDetails(id) => Subsystem::Behaviors(behaviors::Request {
                request_type: Some(behaviors::request::RequestType::GetBehaviorDetails(
                    behaviors::GetBehaviorDetailsRequest { behavior_id: id },
                )),
            }),
        }
    }
}

enum Tx {
    Ble(Characteristic),
    /// Blocking serial port; writes run on the blocking pool.
    Serial(std::sync::Arc<std::sync::Mutex<Box<dyn serialport::SerialPort>>>),
}

/// A ZMK Studio RPC session (BLE or USB serial).
pub struct StudioClient {
    tx: Tx,
    rx: ByteStream,
    decoder: framing::Decoder,
    next_id: u32,
    /// Minimum delay between two requests.
    pacing: Duration,
    last_call: Option<tokio::time::Instant>,
}

/// Serial ports (`/dev/ttyACM*`) that belong to a ZMK keyboard, matched strictly on the
/// USB vendor/product id so that no other device is ever written to.
pub fn find_usb_ports() -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/sys/class/tty") else { return out };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with("ttyACM") {
            continue;
        }
        // /sys/class/tty/ttyACMx/device -> USB interface; its parent is the USB device.
        let Ok(iface) = std::fs::canonicalize(e.path().join("device")) else { continue };
        let Some(dev) = iface.parent() else { continue };
        let read_hex = |f: &str| {
            std::fs::read_to_string(dev.join(f)).ok().and_then(|s| u16::from_str_radix(s.trim(), 16).ok())
        };
        if read_hex("idVendor") == Some(ZMK_USB_VID) && read_hex("idProduct") == Some(ZMK_USB_PID) {
            out.push(std::path::Path::new("/dev").join(&name));
        }
    }
    out.sort();
    out
}

impl StudioClient {
    /// Open the Studio RPC channel on an already-connected bonded device.
    pub async fn connect_ble(device: &bluer::Device) -> Result<Self> {
        if !device.is_connected().await? {
            bail!("device {} is not connected", device.address());
        }
        // GATT discovery may still be in progress right after connecting.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while !device.is_services_resolved().await? {
            if tokio::time::Instant::now() > deadline {
                bail!("GATT services of {} not resolved", device.address());
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }

        let mut chrc = None;
        for svc in device.services().await? {
            if svc.uuid().await? != SERVICE_UUID {
                continue;
            }
            for c in svc.characteristics().await? {
                if c.uuid().await? == RPC_CHRC_UUID {
                    chrc = Some(c);
                }
            }
        }
        let chrc = chrc.ok_or_else(|| {
            anyhow!(
                "ZMK Studio RPC characteristic not found on {} (firmware built without \
                 CONFIG_ZMK_STUDIO / studio-rpc snippet?)",
                device.address()
            )
        })?;

        // StartNotify subscribes to indications when the characteristic only
        // supports those.
        let rx = chrc
            .notify()
            .await
            .context("subscribing to Studio RPC indications")?;
        Ok(StudioClient {
            tx: Tx::Ble(chrc),
            rx: Box::pin(rx),
            decoder: framing::Decoder::new(),
            next_id: 1,
            pacing: BLE_PACING,
            last_call: None,
        })
    }

    /// Open the Studio RPC channel on a ZMK USB serial port (see [`find_usb_ports`]).
    /// Refuses ports that are not a ZMK device.
    pub fn connect_usb(path: &std::path::Path) -> Result<Self> {
        if !find_usb_ports().iter().any(|p| p == path) {
            bail!("{} is not a ZMK USB serial port", path.display());
        }
        let port = serialport::new(path.to_string_lossy(), 115_200)
            .timeout(Duration::from_millis(100))
            .open()
            .map_err(|e| {
                let hint = if e.kind() == serialport::ErrorKind::Io(std::io::ErrorKind::PermissionDenied) {
                    " (permission denied: add yourself to the `dialout` group, or add a udev rule \
                     `SUBSYSTEM==\"tty\", ATTRS{idVendor}==\"1d50\", ATTRS{idProduct}==\"615e\", TAG+=\"uaccess\"`)"
                } else {
                    ""
                };
                anyhow!("opening {}: {e}{hint}", path.display())
            })?;
        let mut reader = port.try_clone().context("cloning serial port")?;
        let (tx, rx) = futures::channel::mpsc::unbounded::<Vec<u8>>();
        // Reader thread: ends when the client (and its receiver) is dropped or the port fails.
        std::thread::spawn(move || {
            let mut buf = [0u8; 512];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => continue,
                    Ok(n) => {
                        if tx.unbounded_send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {
                        if tx.is_closed() {
                            break;
                        }
                    }
                    Err(e) => {
                        log::debug!("serial read ended: {e}");
                        break;
                    }
                }
            }
        });
        Ok(StudioClient {
            tx: Tx::Serial(std::sync::Arc::new(std::sync::Mutex::new(port))),
            rx: Box::pin(rx),
            decoder: framing::Decoder::new(),
            next_id: 1,
            pacing: Duration::ZERO,
            last_call: None,
        })
    }

    /// Overrides the delay between requests.
    pub fn set_pacing(&mut self, pacing: Duration) {
        self.pacing = pacing;
    }

    async fn send(&self, frame: Vec<u8>, req: ReadOnlyRequest) -> Result<()> {
        match &self.tx {
            Tx::Ble(chrc) => {
                let wr = CharacteristicWriteRequest {
                    op_type: WriteOp::Request,
                    ..Default::default()
                };
                for chunk in frame.chunks(WRITE_CHUNK) {
                    chrc.write_ext(chunk, &wr)
                        .await
                        .with_context(|| format!("writing {req:?} request"))?;
                }
            }
            Tx::Serial(port) => {
                let port = port.clone();
                tokio::task::spawn_blocking(move || -> std::io::Result<()> {
                    let mut p = port.lock().expect("serial port lock");
                    p.write_all(&frame)?;
                    p.flush()
                })
                .await?
                .with_context(|| format!("writing {req:?} request"))?;
            }
        }
        Ok(())
    }

    async fn call(&mut self, req: ReadOnlyRequest) -> Result<studio::request_response::Subsystem> {
        let request_id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let msg = studio::Request {
            request_id,
            subsystem: Some(req.into_subsystem()),
        };
        if let Some(last) = self.last_call {
            tokio::time::sleep_until(last + self.pacing).await;
        }
        let frame = framing::encode(&msg.encode_to_vec());
        self.send(frame, req).await?;

        let deadline = tokio::time::Instant::now() + RESPONSE_TIMEOUT;
        let result = self.wait_response(request_id, req, deadline).await;
        self.last_call = Some(tokio::time::Instant::now());
        result
    }

    async fn wait_response(
        &mut self,
        request_id: u32,
        req: ReadOnlyRequest,
        deadline: tokio::time::Instant,
    ) -> Result<studio::request_response::Subsystem> {
        loop {
            let data = match tokio::time::timeout_at(deadline, self.rx.next()).await {
                Ok(Some(d)) => d,
                Ok(None) => bail!("indication stream closed (device disconnected?)"),
                Err(_) => bail!(
                    "timeout waiting for the response to {req:?}; over BLE, Studio only answers \
                     when BLE is the keyboard's selected output (over USB, when USB is)"
                ),
            };
            for payload in self.decoder.push(&data) {
                let resp = match studio::Response::decode(payload.as_slice()) {
                    Ok(r) => r,
                    Err(e) => {
                        log::warn!("undecodable Studio frame ({} bytes): {e}", payload.len());
                        continue;
                    }
                };
                match resp.r#type {
                    Some(studio::response::Type::RequestResponse(rr)) => {
                        if rr.request_id != request_id {
                            log::debug!(
                                "ignoring response to stale request {} (waiting for {request_id})",
                                rr.request_id
                            );
                            continue;
                        }
                        return match rr.subsystem {
                            Some(studio::request_response::Subsystem::Meta(m)) => {
                                Err(meta_error(m, req))
                            }
                            Some(s) => Ok(s),
                            None => bail!("empty response to {req:?}"),
                        };
                    }
                    Some(studio::response::Type::Notification(n)) => {
                        log::debug!("ignoring Studio notification: {n:?}");
                    }
                    None => log::debug!("ignoring empty Studio response"),
                }
            }
        }
    }

    pub async fn device_info(&mut self) -> Result<core::GetDeviceInfoResponse> {
        match self.call(ReadOnlyRequest::GetDeviceInfo).await? {
            studio::request_response::Subsystem::Core(core::Response {
                response_type: Some(core::response::ResponseType::GetDeviceInfo(i)),
            }) => Ok(i),
            other => bail!("unexpected response to get_device_info: {other:?}"),
        }
    }

    pub async fn lock_state(&mut self) -> Result<core::LockState> {
        match self.call(ReadOnlyRequest::GetLockState).await? {
            studio::request_response::Subsystem::Core(core::Response {
                response_type: Some(core::response::ResponseType::GetLockState(s)),
            }) => Ok(core::LockState::try_from(s)
                .unwrap_or(core::LockState::ZmkStudioCoreLockStateLocked)),
            other => bail!("unexpected response to get_lock_state: {other:?}"),
        }
    }

    pub async fn physical_layouts(&mut self) -> Result<keymap::PhysicalLayouts> {
        match self.call(ReadOnlyRequest::GetPhysicalLayouts).await? {
            studio::request_response::Subsystem::Keymap(keymap::Response {
                response_type: Some(keymap::response::ResponseType::GetPhysicalLayouts(l)),
            }) => Ok(l),
            other => bail!("unexpected response to get_physical_layouts: {other:?}"),
        }
    }

    pub async fn keymap(&mut self) -> Result<keymap::Keymap> {
        match self.call(ReadOnlyRequest::GetKeymap).await? {
            studio::request_response::Subsystem::Keymap(keymap::Response {
                response_type: Some(keymap::response::ResponseType::GetKeymap(k)),
            }) => Ok(k),
            other => bail!("unexpected response to get_keymap: {other:?}"),
        }
    }

    pub async fn list_behaviors(&mut self) -> Result<Vec<u32>> {
        match self.call(ReadOnlyRequest::ListAllBehaviors).await? {
            studio::request_response::Subsystem::Behaviors(behaviors::Response {
                response_type: Some(behaviors::response::ResponseType::ListAllBehaviors(l)),
            }) => Ok(l.behaviors),
            other => bail!("unexpected response to list_all_behaviors: {other:?}"),
        }
    }

    pub async fn behavior_details(
        &mut self,
        id: u32,
    ) -> Result<behaviors::GetBehaviorDetailsResponse> {
        match self.call(ReadOnlyRequest::GetBehaviorDetails(id)).await? {
            studio::request_response::Subsystem::Behaviors(behaviors::Response {
                response_type: Some(behaviors::response::ResponseType::GetBehaviorDetails(d)),
            }) => Ok(d),
            other => bail!("unexpected response to get_behavior_details: {other:?}"),
        }
    }

    /// Fetch everything needed to render the keymap offline.
    pub async fn snapshot(&mut self) -> Result<KeymapSnapshot> {
        let info = self.device_info().await?;
        let lock = self.lock_state().await?;
        if lock != core::LockState::ZmkStudioCoreLockStateUnlocked {
            log::info!("Studio is locked; keymap RPCs may require unlocking on the keyboard");
        }
        let layouts = self.physical_layouts().await?;
        let km = self.keymap().await?;
        let mut behaviors = BTreeMap::new();
        for id in self.list_behaviors().await? {
            let d = self.behavior_details(id).await?;
            behaviors.insert(id, d.display_name);
        }

        let active = layouts.active_layout_index as usize;
        let layout = layouts
            .layouts
            .get(active)
            .ok_or_else(|| anyhow!("active physical layout {active} not reported"))?;
        let keys = layout
            .keys
            .iter()
            .map(|k| KeyGeometry {
                x: k.x,
                y: k.y,
                w: k.width,
                h: k.height,
                r: k.r,
                rx: k.rx,
                ry: k.ry,
            })
            .collect();

        let layer_names: Vec<(u32, String)> = km
            .layers
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let name = if l.name.is_empty() {
                    format!("Layer {i}")
                } else {
                    l.name.clone()
                };
                (l.id, name)
            })
            .collect();

        let layers = km
            .layers
            .iter()
            .zip(&layer_names)
            .map(|(l, (_, name))| Layer {
                id: l.id,
                name: name.clone(),
                bindings: l
                    .bindings
                    .iter()
                    .map(|b| {
                        let behavior = u32::try_from(b.behavior_id)
                            .ok()
                            .and_then(|id| behaviors.get(&id).cloned())
                            .unwrap_or_else(|| format!("#{}", b.behavior_id));
                        let (label_us, label_fr) =
                            labels::both(&behavior, b.param1, b.param2, &layer_names);
                        Binding {
                            behavior_id: b.behavior_id,
                            behavior,
                            param1: b.param1,
                            param2: b.param2,
                            label_us,
                            label_fr,
                        }
                    })
                    .collect(),
            })
            .collect();

        Ok(KeymapSnapshot {
            device_name: info.name,
            serial_number: info
                .serial_number
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            unlocked: lock == core::LockState::ZmkStudioCoreLockStateUnlocked,
            layout_name: layout.name.clone(),
            keys,
            layers,
            available_layers: km.available_layers,
            behaviors,
        })
    }
}

fn meta_error(m: meta::Response, req: ReadOnlyRequest) -> anyhow::Error {
    match m.response_type {
        Some(meta::response::ResponseType::SimpleError(e)) => {
            let cond = meta::ErrorConditions::try_from(e)
                .map(|c| c.as_str_name().to_string())
                .unwrap_or_else(|_| e.to_string());
            anyhow!("keyboard returned error {cond} for {req:?}")
        }
        Some(meta::response::ResponseType::NoResponse(_)) => {
            anyhow!("keyboard returned no response for {req:?}")
        }
        None => anyhow!("keyboard returned an empty meta response for {req:?}"),
    }
}

// The client is meant to be moved into tokio tasks.
const _: () = {
    const fn assert_send<T: Send>() {}
    assert_send::<StudioClient>();
};
