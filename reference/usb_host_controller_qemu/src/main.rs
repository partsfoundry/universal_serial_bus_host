//! **A runnable reference integration with a real host controller**: QEMU's `qemu-xhci` or
//! `ich9-usb-ehci1`.
//!
//! The example drives one Extensible Host Controller Interface (xHCI) or Enhanced Host Controller
//! Interface (EHCI) controller through the host crate's enumeration plan, its hub port plan and
//! its boot-keyboard module. It runs either as a Linux guest's first process under QEMU, or on a
//! Linux host with a controller no kernel driver holds. Run it with
//! `scripts/reference-integration`, which builds the example as a static binary; the launcher
//! builds a one-file initial file system, starts QEMU and presses `a` when the keyboard window
//! opens. The launcher exits 0 only when the guest printed `usb-host: PASS`. The README says how
//! to run it on named hardware.
//!
//! The controller logic is `extensible_host_controller_interface`'s, and the Universal Serial Bus
//! (USB) side is `universal_serial_bus_host`'s; this example is the adapter between them.

mod controller;
mod device;
mod ehci;
mod host;
mod memory;
mod pci;
mod walk;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let initial_process = std::process::id() == 1;
    if !initial_process && arguments.iter().any(|argument| argument == "--qemu") {
        launch_qemu();
        return;
    }
    let code = run(device_argument(&arguments));
    if initial_process {
        memory::power_off();
    }
    std::process::exit(code);
}

/// The `--device` address, if one is given.
fn device_argument(arguments: &[String]) -> Option<&str> {
    for (index, argument) in arguments.iter().enumerate() {
        if let Some(device_name) = argument.strip_prefix("--device=") {
            return Some(device_name);
        }
        if argument == "--device" {
            return arguments.get(index + 1).map(String::as_str);
        }
    }
    None
}

/// Run against the controller this machine has.
fn run(device: Option<&str>) -> i32 {
    if std::process::id() == 1 {
        mount_kernel_file_systems();
    }
    println!("usb-host: start");
    // The launcher puts the number of hubs it attached on the kernel command line; a run on
    // named hardware has one hub with a keyboard behind it unless it says otherwise.
    let expected_hubs = match std::env::var("USB_HOST_EXPECTED_HUBS")
        .as_deref()
        .map(str::parse::<usize>)
    {
        Ok(Ok(hubs)) => hubs,
        Ok(Err(_)) => {
            println!("usb-host: FAIL: USB_HOST_EXPECTED_HUBS is not a number");
            return 1;
        }
        Err(_) => 1,
    };
    let controller = match pci::find(device) {
        Ok(controller) => controller,
        Err(reason) => {
            println!("usb-host: FAIL: {reason}");
            return 1;
        }
    };
    println!(
        "usb-host: controller {} ({}) registers at {}",
        controller.name,
        controller.kind.name(),
        controller.kind.resource()
    );
    println!("usb-host: expecting hubs {expected_hubs}");
    // One walk drives either family; the adapter supplies the controller-specific steps.
    let found = match controller.kind {
        pci::Kind::Xhci => match controller::Host::bring_up(controller.registers) {
            Ok(mut host) => walk::walk_controller(&mut host),
            Err(reason) => {
                println!("usb-host: FAIL: {reason}");
                return 1;
            }
        },
        pci::Kind::Ehci => match ehci::Host::bring_up(controller.registers) {
            Ok(mut host) => walk::walk_controller(&mut host),
            Err(reason) => {
                println!("usb-host: FAIL: {reason}");
                return 1;
            }
        },
    };
    let passed = found.hubs == expected_hubs && found.keyboards > 0 && found.reports > 0;
    println!(
        "usb-host: {} hubs {} keyboards {} reports {}",
        if passed { "PASS" } else { "FAIL" },
        found.hubs,
        found.keyboards,
        found.reports
    );
    i32::from(!passed)
}

/// Mount the file systems the run reads: the page map, the peripheral component interconnect
/// devices, and the console.
fn mount_kernel_file_systems() {
    for (target, kind) in [
        (c"/proc", c"proc"),
        (c"/sys", c"sysfs"),
        (c"/dev", c"devtmpfs"),
    ] {
        let _ = std::fs::create_dir_all(target.to_str().unwrap_or("/"));
        // SAFETY: every pointer is a NUL-terminated literal that outlives the call, and a null
        // `data` is what these three file systems accept.
        unsafe {
            mount(
                kind.as_ptr(),
                target.as_ptr(),
                kind.as_ptr(),
                0,
                core::ptr::null(),
            );
        }
    }
}

unsafe extern "C" {
    fn mount(
        source: *const core::ffi::c_char,
        target: *const core::ffi::c_char,
        file_system_type: *const core::ffi::c_char,
        flags: core::ffi::c_ulong,
        data: *const core::ffi::c_void,
    ) -> core::ffi::c_int;
}

/// **Start QEMU with this example as the guest's first process**, press a key when the keyboard
/// window opens, and forward the guest's console.
fn launch_qemu() {
    let executable = match std::fs::read(std::env::current_exe().unwrap_or_default()) {
        Ok(executable) => executable,
        Err(error) => {
            eprintln!("usb_host_controller_qemu: cannot read this executable: {error}");
            std::process::exit(1);
        }
    };
    let directory =
        std::env::temp_dir().join(format!("usb-host-controller-qemu-{}", std::process::id()));
    if let Err(error) = std::fs::create_dir_all(&directory) {
        eprintln!("usb_host_controller_qemu: {}: {error}", directory.display());
        std::process::exit(1);
    }
    let initramfs = directory.join("initramfs.cpio");
    if let Err(error) = std::fs::write(&initramfs, initial_file_system(&executable)) {
        eprintln!("usb_host_controller_qemu: {}: {error}", initramfs.display());
        std::process::exit(1);
    }
    let kernel = match find_kernel() {
        Ok(kernel) => kernel,
        Err(reason) => {
            eprintln!("usb_host_controller_qemu: {reason}");
            std::process::exit(1);
        }
    };
    let socket = directory.join("qmp.sock");
    let qmp = format!("unix:{},server=on,wait=off", socket.display());
    // Which controller family the run drives, chosen by the caller: `scripts/reference-integration`
    // sets it for the EHCI run. The guest discovers its controller by sysfs presence, so only this
    // launcher needs the selection.
    let ehci = std::env::var("USB_HOST_QEMU_CONTROLLER").is_ok_and(|value| value == "ehci");
    let controller_devices: Vec<&str> = if ehci {
        // QEMU has no high-speed hub, so the EHCI run attaches the keyboard to a root port.
        vec![
            "ich9-usb-ehci1,id=ehci",
            "usb-kbd,bus=ehci.0,port=1,usb_version=2",
        ]
    } else {
        vec![
            "qemu-xhci,id=xhci",
            "usb-hub,bus=xhci.0,port=1",
            "usb-kbd,bus=xhci.0,port=1.1,usb_version=1",
        ]
    };
    // Linux hands a kernel parameter of the form NAME=value, with no dot in its name, to the
    // first process as an environment variable; the guest counts the hubs the launcher attached.
    let expected_hubs = if ehci { 0 } else { 1 };
    let append = format!("console=ttyS0 panic=-1 quiet USB_HOST_EXPECTED_HUBS={expected_hubs}");
    let mut arguments: Vec<String> = vec![
        "-machine".into(),
        "q35".into(),
        "-cpu".into(),
        "max".into(),
        "-m".into(),
        "512".into(),
        "-nographic".into(),
        "-no-reboot".into(),
        "-kernel".into(),
        kernel.to_str().unwrap_or("/boot/vmlinuz").into(),
        "-initrd".into(),
        initramfs.to_str().unwrap_or("initramfs.cpio").into(),
        "-append".into(),
        append,
        "-qmp".into(),
        qmp,
    ];
    for device in controller_devices {
        arguments.push("-device".into());
        arguments.push(device.into());
    }
    let mut child = match Command::new("qemu-system-x86_64")
        .args(&arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            eprintln!("usb_host_controller_qemu: qemu-system-x86_64: {error}");
            std::process::exit(1);
        }
    };
    let Some(stdout) = child.stdout.take() else {
        std::process::exit(1);
    };
    let mut passed = false;
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        println!("{line}");
        passed |= line.starts_with("usb-host: PASS");
        if line.contains("window open") {
            let _ = press_a(&socket);
        }
    }
    // QEMU exits 0 whatever the guest did, so the guest's verdict is its console line.
    let exited_cleanly = child.wait().is_ok_and(|status| status.success());
    std::process::exit(i32::from(!(passed && exited_cleanly)));
}

/// Press `a` through the QEMU monitor protocol, so the guest keyboard has a report to read.
fn press_a(socket: &Path) -> Result<(), String> {
    let mut stream = std::os::unix::net::UnixStream::connect(socket)
        .map_err(|error| format!("{}: {error}", socket.display()))?;
    let mut reader = BufReader::new(
        stream
            .try_clone()
            .map_err(|error| format!("{}: {error}", socket.display()))?,
    );
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|error| format!("{}: {error}", socket.display()))?;
    stream
        .write_all(b"{\"execute\":\"qmp_capabilities\"}\n")
        .and_then(|_| {
            line.clear();
            reader.read_line(&mut line)
        })
        .map_err(|error| format!("{}: {error}", socket.display()))?;
    stream
        .write_all(
            b"{\"execute\":\"send-key\",\"arguments\":{\"keys\":[{\"type\":\"qcode\",\"data\":\"a\"}]}}\n",
        )
        .and_then(|()| {
            line.clear();
            reader.read_line(&mut line)
        })
        .map_err(|error| format!("{}: {error}", socket.display()))?;
    // The reply says QEMU took the command; closing the socket first can drop it.
    if line.contains("\"error\"") {
        return Err(format!("send-key: {}", line.trim()));
    }
    Ok(())
}

/// A one-file initial file system whose `/init` is this executable.
fn initial_file_system(first_process: &[u8]) -> Vec<u8> {
    let mut archive = Vec::new();
    cpio_entry(&mut archive, "init", first_process, 0o100755);
    cpio_entry(&mut archive, "TRAILER!!!", &[], 0);
    archive
}

fn cpio_entry(archive: &mut Vec<u8>, name: &str, data: &[u8], mode: u32) {
    let header = format!(
        "070701{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}",
        1,
        mode,
        0,
        0,
        1,
        0,
        data.len(),
        0,
        0,
        0,
        0,
        name.len() + 1,
        0
    );
    archive.extend_from_slice(header.as_bytes());
    archive.extend_from_slice(name.as_bytes());
    archive.push(0);
    while archive.len() % 4 != 0 {
        archive.push(0);
    }
    archive.extend_from_slice(data);
    while archive.len() % 4 != 0 {
        archive.push(0);
    }
}

/// The kernel image a guest boots: `USB_HOST_CONTROLLER_QEMU_KERNEL`, `/boot/vmlinuz`, or the first
/// `/boot/vmlinuz-*`.
fn find_kernel() -> Result<PathBuf, String> {
    if let Ok(kernel) = std::env::var("USB_HOST_CONTROLLER_QEMU_KERNEL") {
        return Ok(PathBuf::from(kernel));
    }
    let default = PathBuf::from("/boot/vmlinuz");
    if std::fs::File::open(&default).is_ok() {
        return Ok(default);
    }
    let entries = std::fs::read_dir("/boot").map_err(|error| {
        format!("no kernel: USB_HOST_CONTROLLER_QEMU_KERNEL is unset and /boot: {error}")
    })?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let path = entry.path();
        if name.to_string_lossy().starts_with("vmlinuz") && std::fs::File::open(&path).is_ok() {
            return Ok(path);
        }
    }
    Err("no kernel: set USB_HOST_CONTROLLER_QEMU_KERNEL to a Linux kernel image".into())
}
