//! Find the QEMU host controller and map its registers.
//!
//! A run against named hardware passes the device's address. The device must carry the class code
//! of the controller family it is taken for, and anything else is refused before it is touched. A
//! kernel driver that holds an accepted controller is unbound, and the run then takes the
//! controller. Two families are accepted: QEMU's Extensible Host Controller Interface (xHCI)
//! controller and QEMU's Intel ICH9 Enhanced Host Controller Interface (EHCI) function.

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::memory::Registers;

/// The vendor and device identifiers of QEMU's `qemu-xhci` controller.
const QEMU_XHCI_VENDOR: u16 = 0x1b36;
const QEMU_XHCI_DEVICE: u16 = 0x000d;

/// The vendor and device identifiers of QEMU's `ich9-usb-ehci1` function (Intel 82801I).
const QEMU_EHCI_VENDOR: u16 = 0x8086;
const QEMU_EHCI_DEVICE: u16 = 0x293a;

/// The class code of an xHCI controller: serial bus (0x0c), Universal Serial Bus (0x03), xHCI
/// programming interface (0x30).
const XHCI_CLASS: u32 = 0x000c_0330;

/// The class code of an EHCI controller: serial bus (0x0c), Universal Serial Bus (0x03), EHCI
/// programming interface (0x20).
const EHCI_CLASS: u32 = 0x000c_0320;

/// Which controller family a found device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An Extensible Host Controller Interface (xHCI) controller.
    Xhci,
    /// An Enhanced Host Controller Interface (EHCI) controller.
    Ehci,
}

impl Kind {
    /// The controller's name for this family, as the run prints it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Xhci => "xHCI",
            Kind::Ehci => "EHCI",
        }
    }

    /// The class code a device of this family must carry.
    fn class(self) -> u32 {
        match self {
            Kind::Xhci => XHCI_CLASS,
            Kind::Ehci => EHCI_CLASS,
        }
    }

    /// The sysfs resource file its registers live behind: BAR 0 for xHCI, BAR 4 for EHCI.
    pub fn resource(self) -> &'static str {
        match self {
            Kind::Xhci => "resource0",
            Kind::Ehci => "resource0",
        }
    }
}

/// A controller the driver can use, with its registers mapped.
pub struct Controller {
    pub name: String,
    pub kind: Kind,
    pub registers: Registers,
}

/// Find a controller by `address`, or QEMU's controller of either family when `address` is `None`.
pub fn find(device_name: Option<&str>) -> Result<Controller, String> {
    let root = Path::new("/sys/bus/pci/devices");
    let entries = fs::read_dir(root).map_err(|error| format!("{}: {error}", root.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", root.display()))?;
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("a device directory without a name")?
            .to_string();
        let kind = if let Some(wanted) = device_name {
            if name != wanted {
                continue;
            }
            let class = read_class(&path)?;
            if class == XHCI_CLASS {
                Kind::Xhci
            } else if class == EHCI_CLASS {
                Kind::Ehci
            } else {
                return Err(format!(
                    "{name} has class {class:#08x}, not an xHCI class {XHCI_CLASS:#08x} or an EHCI class {EHCI_CLASS:#08x}"
                ));
            }
        } else if read_hex(&path.join("vendor"))? == QEMU_XHCI_VENDOR
            && read_hex(&path.join("device"))? == QEMU_XHCI_DEVICE
        {
            Kind::Xhci
        } else if read_hex(&path.join("vendor"))? == QEMU_EHCI_VENDOR
            && read_hex(&path.join("device"))? == QEMU_EHCI_DEVICE
        {
            Kind::Ehci
        } else {
            continue;
        };
        let class = read_class(&path)?;
        if class != kind.class() {
            return Err(format!(
                "{name} has class {class:#08x}, not the {} class {:#08x}",
                kind.name(),
                kind.class()
            ));
        }
        if path.join("driver").exists() {
            unbind(&path, &name)?;
        }
        enable(&path)?;
        let registers = Registers::map_resource(&path, kind.resource())?;
        return Ok(Controller {
            name,
            kind,
            registers,
        });
    }
    match device_name {
        Some(address) => Err(format!(
            "no peripheral component interconnect device at {address}"
        )),
        None => Err(
            "no QEMU xHCI or ich9 EHCI controller: is -device qemu-xhci or ich9-usb-ehci1 on the command line?"
                .into(),
        ),
    }
}

/// Take the controller from the kernel driver that bound it. The guest kernel binds the controller
/// before the first process runs when it has the driver built in, so the run unbinds it and starts
/// from a halt and a reset. A failure to unbind leaves the controller to that driver and the run
/// refuses it.
fn unbind(device: &Path, name: &str) -> Result<(), String> {
    let driver = fs::canonicalize(device.join("driver"))
        .map_err(|error| format!("{}: {error}", device.join("driver").display()))?;
    let unbind = driver.join("unbind");
    fs::write(&unbind, format!("{name}\n"))
        .map_err(|error| format!("{}: {error}", unbind.display()))?;
    for _ in 0..100 {
        if !device.join("driver").exists() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Err(format!("{name} stayed bound to a kernel driver"))
}

fn read_class(device: &Path) -> Result<u32, String> {
    let path = device.join("class");
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    u32::from_str_radix(text.trim().trim_start_matches("0x"), 16)
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn read_hex(path: &Path) -> Result<u16, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let text = text.trim();
    u16::from_str_radix(text.trim_start_matches("0x"), 16)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Set memory space and bus master in the command register, which a firmware may have left clear.
fn enable(device: &Path) -> Result<(), String> {
    let path = device.join("config");
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let mut command = [0u8; 2];
    file.seek(SeekFrom::Start(4))
        .and_then(|_| file.read_exact(&mut command))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let command = u16::from_le_bytes(command) | 0b110;
    file.seek(SeekFrom::Start(4))
        .and_then(|_| file.write_all(&command.to_le_bytes()))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(())
}
