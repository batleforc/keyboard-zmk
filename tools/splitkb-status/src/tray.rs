//! StatusNotifierItem tray icon (works with KDE, waybar, GNOME + AppIndicator…).

use std::sync::LazyLock;

use bluer::Address;
use ksni::menu::{MenuItem, RadioGroup, RadioItem, StandardItem, SubMenu};
use tokio::sync::mpsc::UnboundedSender;

use crate::{ble::DeviceEntry, state::KeyboardState};

/// Requests sent from menu clicks to the daemon loop.
#[derive(Debug, Clone)]
pub enum Command {
    /// `None` = auto-detect.
    Select(Option<Address>),
    Refresh,
    ShowKeymap,
    Quit,
}

pub struct ZmkTray {
    pub devices: Vec<DeviceEntry>,
    /// Device chosen by the user (`None` = auto-detect).
    pub configured: Option<Address>,
    pub state: KeyboardState,
    pub tx: UnboundedSender<Command>,
}

impl ksni::Tray for ZmkTray {
    fn id(&self) -> String {
        "splitkb-status".into()
    }

    fn title(&self) -> String {
        "splitkb-status".into()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::Hardware
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let icon = match self.state.lowest_level() {
            None => &*ICON_MAIN,
            Some(75..) => &*ICON_FULL,
            Some(50..=74) => &*ICON_75,
            Some(30..=49) => &*ICON_HALF,
            Some(_) => &*ICON_LOW,
        };
        vec![icon.clone()]
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.state.name.clone().unwrap_or_else(|| "splitkb-status".into()),
            description: self.state.summary_lines().join("\n"),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let mut items: Vec<MenuItem<Self>> = Vec::new();

        if let Some(name) = &self.state.name {
            items.push(disabled(name.clone()));
        }
        for line in self.state.summary_lines() {
            items.push(disabled(line));
        }
        items.push(MenuItem::Separator);

        // Device selection: "Auto-detect" + every paired device.
        let mut options = vec![RadioItem { label: "Auto-detect".into(), ..Default::default() }];
        options.extend(self.devices.iter().map(|d| RadioItem {
            label: format!("{} [{}]{}", d.name, d.address, if d.connected { "" } else { " (disconnected)" }),
            ..Default::default()
        }));
        let selected = self
            .configured
            .and_then(|a| self.devices.iter().position(|d| d.address == a))
            .map_or(0, |i| i + 1);
        items.push(
            SubMenu {
                label: "Device".into(),
                submenu: vec![
                    RadioGroup {
                        selected,
                        select: Box::new(|this: &mut Self, idx| {
                            let addr = idx.checked_sub(1).and_then(|i| this.devices.get(i)).map(|d| d.address);
                            this.configured = addr;
                            let _ = this.tx.send(Command::Select(addr));
                        }),
                        options,
                    }
                    .into(),
                ],
                ..Default::default()
            }
            .into(),
        );
        items.push(action("Show keymap", "input-keyboard", Command::ShowKeymap));
        items.push(action("Refresh", "view-refresh", Command::Refresh));
        items.push(MenuItem::Separator);
        items.push(action("Quit", "application-exit", Command::Quit));
        items
    }
}

fn action(label: &str, icon: &str, cmd: Command) -> MenuItem<ZmkTray> {
    StandardItem {
        label: label.into(),
        icon_name: icon.into(),
        activate: Box::new(move |this: &mut ZmkTray| {
            let _ = this.tx.send(cmd.clone());
        }),
        ..Default::default()
    }
    .into()
}

fn disabled(label: String) -> MenuItem<ZmkTray> {
    StandardItem { label, enabled: false, ..Default::default() }.into()
}

fn load_icon(png: &[u8]) -> ksni::Icon {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .expect("embedded icon is a valid PNG")
        .into_rgba8();
    let (width, height) = img.dimensions();
    let mut data = img.into_vec();
    for px in data.chunks_exact_mut(4) {
        px.rotate_right(1); // RGBA -> ARGB
    }
    ksni::Icon { width: width as i32, height: height as i32, data }
}

static ICON_MAIN: LazyLock<ksni::Icon> = LazyLock::new(|| load_icon(include_bytes!("../icons/main.png")));
static ICON_FULL: LazyLock<ksni::Icon> = LazyLock::new(|| load_icon(include_bytes!("../icons/full-battery.png")));
static ICON_75: LazyLock<ksni::Icon> = LazyLock::new(|| load_icon(include_bytes!("../icons/m-battery.png")));
static ICON_HALF: LazyLock<ksni::Icon> = LazyLock::new(|| load_icon(include_bytes!("../icons/half-battery.png")));
static ICON_LOW: LazyLock<ksni::Icon> = LazyLock::new(|| load_icon(include_bytes!("../icons/low-battery.png")));
