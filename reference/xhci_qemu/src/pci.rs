//! Find the QEMU Extensible Host Controller Interface (xHCI) controller and map its registers.
//!
//! A peripheral component interconnect (PCI) device a kernel driver holds is refused, so the run
//! cannot take a controller another driver serves. A run against named hardware passes the device's
//! address, and any controller with the xHCI class code is accepted.

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::memory::Registers;

/// The vendor and device identifiers of QEMU's `qemu-xhci` controller.
const QEMU_VENDOR: u16 = 0x1b36;
const QEMU_DEVICE: u16 = 0x000d;

/// A controller the driver can use, with its registers mapped.
pub struct Controller {
    pub name: String,
    pub registers: Registers,
}

/// Find a controller by `address`, or QEMU's controller when `address` is `None`.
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
        if let Some(wanted) = device_name {
            if name != wanted {
                continue;
            }
        } else if read_hex(&path.join("vendor"))? != QEMU_VENDOR
            || read_hex(&path.join("device"))? != QEMU_DEVICE
        {
            continue;
        }
        if path.join("driver").exists() {
            unbind(&path, &name)?;
        }
        enable(&path)?;
        let registers = Registers::map(&path)?;
        return Ok(Controller { name, registers });
    }
    match device_name {
        Some(address) => Err(format!(
            "no peripheral component interconnect device at {address}"
        )),
        None => Err("no QEMU xHCI controller: is -device qemu-xhci on the command line?".into()),
    }
}

/// Take the controller from the kernel driver that bound it. The guest kernel's `xhci_hcd` binds
/// the controller before the first process runs, so the run unbinds it and starts from a halt and a
/// reset. A failure to unbind leaves the controller to that driver and the run refuses it.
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
