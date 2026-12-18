//! Descriptors that real devices sent, run through every class module's find function.
//!
//! Each directory of `tests/fixtures` holds one device a bench session met, named for its vendor
//! and product (both in hexadecimal) and never for the unit. The files are described in
//! `tests/fixtures/README.md`. The bytes under `device.bin`, `configuration.bin`,
//! `hub-descriptor.bin`, `report-descriptor-interface-<n>.bin` and `line-coding.bin` are what the
//! device sent to a host built on this crate. `results.txt` is what the crate answered then. The
//! `linux-` files are what Linux read from the same device on the same machine.
//!
//! `tests/fixtures/transcribed` is apart: descriptor sets rebuilt by hand from `lsusb -v` listings,
//! which no host built on this crate read. They are extra tests, labeled as transcribed, and no
//! test here counts them as a real device.

use std::fs;
use std::path::{Path, PathBuf};

use universal_serial_bus_host::boot_keyboard::find_boot_keyboard;
use universal_serial_bus_host::boot_mouse::find_boot_mouse;
use universal_serial_bus_host::communications_device::{
    LineCoding, Parity, StopBits, find_abstract_control_model,
};
use universal_serial_bus_host::descriptor::{
    BinaryObjectStoreDescriptor, ConfigurationWalk, DeviceCapability, DeviceDescriptor,
    WalkedDescriptor, interfaces_in_association,
};
use universal_serial_bus_host::descriptor::{CONFIGURATION, DEVICE, Speed};
use universal_serial_bus_host::device_state::BusAddress;
use universal_serial_bus_host::enumeration::{EnumeratedDevice, Enumeration, EnumerationProgress};
use universal_serial_bus_host::ethernet_device::find_ethernet_device;
use universal_serial_bus_host::hub::{
    HubDescriptor, HubDescriptors, find_hub, parse_hub_descriptor,
};
use universal_serial_bus_host::human_interface_device::{
    find_human_interface_device, items, main_items,
};
use universal_serial_bus_host::mass_storage::find_mass_storage;
use universal_serial_bus_host::request::SET_BUS_ADDRESS;
use universal_serial_bus_host::vendor_serial::{ch34x, cp210x, ftdi};

/// The number of devices the fixtures hold: the ten the 2026-12-09 bench session met, and the
/// three the 2026-12-11 captures added. A directory removed from the fixtures fails the test
/// instead of passing it with one device fewer.
const DEVICES: usize = 13;

/// The directory of descriptor sets transcribed from `lsusb -v` listings, not read from a device.
const TRANSCRIBED: &str = "transcribed";

/// The number of transcribed directories: two Ethernet functions.
const TRANSCRIBED_DEVICES: usize = 2;

/// Whether a directory is named for a vendor and product in hexadecimal. The top-level fixtures
/// directory also holds `audio` (walked by `tests/audio.rs`) and `transcribed`, which are not
/// bench-session devices.
fn is_device_directory(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let (vendor, product) = name.split_once('-').unwrap_or_default();
    vendor.len() == 4
        && product.len() == 4
        && vendor.bytes().all(|byte| byte.is_ascii_hexdigit())
        && product.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Every directory in `tests/fixtures/<under>`, in name order. Under the top level it keeps only
/// device directories, which leaves out `audio` and `transcribed`.
fn directories_in(under: &str) -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(under);
    let mut found: Vec<PathBuf> = fs::read_dir(&root)
        .unwrap_or_else(|error| panic!("{}: {error}", root.display()))
        .map(|entry| entry.expect("a readable entry").path())
        .filter(|path| path.is_dir())
        .filter(|path| !under.is_empty() || is_device_directory(path))
        .collect();
    found.sort();
    found
}

/// Every directory of a device a host built on this crate read, in name order.
fn directories() -> Vec<PathBuf> {
    directories_in("")
}

/// Every directory of a transcribed descriptor set, in name order.
fn transcribed_directories() -> Vec<PathBuf> {
    directories_in(TRANSCRIBED)
}

fn bytes(directory: &Path, name: &str) -> Vec<u8> {
    fs::read(directory.join(name))
        .unwrap_or_else(|error| panic!("{}/{name}: {error}", directory.display()))
}

fn optional_bytes(directory: &Path, name: &str) -> Option<Vec<u8>> {
    directory
        .join(name)
        .exists()
        .then(|| bytes(directory, name))
}

fn text(directory: &Path, name: &str) -> String {
    fs::read_to_string(directory.join(name))
        .unwrap_or_else(|error| panic!("{}/{name}: {error}", directory.display()))
}

/// Every configuration of a device, in the order the device sends them: `configuration.bin`, then
/// `configuration-1.bin` and so on.
fn configuration_files(directory: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(directory)
        .expect("a readable directory")
        .map(|entry| entry.expect("a readable entry").path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("configuration") && name.ends_with(".bin"))
        })
        .collect();
    found.sort_by_key(|path| {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a name");
        let index = name
            .strip_prefix("configuration-")
            .and_then(|name| name.strip_suffix(".bin"))
            .and_then(|number| number.parse::<u8>().ok())
            .unwrap_or(0);
        (index != 0, index)
    });
    found
}

/// One find function's answer as the probe printed it: `ok` and the value, or `refused` and the
/// error.
fn answer<T: core::fmt::Debug, E: core::fmt::Debug>(name: &str, found: Result<T, E>) -> String {
    match found {
        Ok(value) => format!("configuration 0 {name} ok {value:?}"),
        Err(error) => format!("configuration 0 {name} refused {error:?}"),
    }
}

/// Every answer the crate gives for a fixture, in the order the probe printed them: the six find
/// functions, then the hub descriptor of a hub, then the report descriptor of a human interface
/// device. Also the report descriptor's interface number, when there is one.
fn answers(directory: &Path) -> Vec<String> {
    let configuration = bytes(directory, "configuration.bin");
    let mut lines = vec![
        answer("find_boot_keyboard", find_boot_keyboard(&configuration)),
        answer("find_boot_mouse", find_boot_mouse(&configuration)),
        answer("find_mass_storage", find_mass_storage(&configuration)),
    ];
    let human_interface_device = find_human_interface_device(&configuration);
    lines.push(answer(
        "find_human_interface_device",
        human_interface_device,
    ));
    lines.push(answer(
        "find_abstract_control_model",
        find_abstract_control_model(&configuration),
    ));
    lines.push(answer(
        "find_ethernet_device",
        find_ethernet_device(&configuration),
    ));
    let hub = find_hub(&configuration);
    lines.push(answer("find_hub", hub));

    if let Some(descriptor) = optional_bytes(directory, "hub-descriptor.bin") {
        lines.push(match HubDescriptor::parse(&descriptor) {
            Ok(hub) => format!(
                "HubDescriptor ok ports {} power-good-milliseconds {} think-time-bit-times {}",
                hub.ports(),
                hub.power_on_to_power_good_milliseconds(),
                hub.transaction_translator_think_time_bit_times(),
            ),
            Err(error) => format!("HubDescriptor Err({error:?})"),
        });
    }

    if let Ok(device) = human_interface_device {
        // A fixture whose report descriptor was not captured records the match without the
        // report lines, as the webcam gadget's does: Windows read its HID interface's
        // descriptors but its report descriptor answered `ERROR_GEN_FAILURE`.
        if let Some(report) = optional_bytes(
            directory,
            &format!("report-descriptor-interface-{}.bin", device.interface()),
        ) {
            assert_eq!(
                report.len(),
                usize::from(device.report_descriptor_length_bytes()),
                "{}: the interface names the report descriptor's length",
                directory.display()
            );
            lines.push(format!(
                "items ok {}",
                items(&report)
                    .collect::<Result<Vec<_>, _>>()
                    .expect("items")
                    .len()
            ));
            for item in main_items(&report) {
                lines.push(format!("main_items ok {:?}", item.expect("a main item")));
            }
        }
    }
    lines
}

#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn every_fixture_gets_the_answer_the_probe_recorded() {
    let directories = directories();
    assert_eq!(directories.len(), DEVICES);
    for directory in &directories {
        let recorded: Vec<String> = text(directory, "results.txt")
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(answers(directory), recorded, "{}", directory.display());
    }
}

#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn a_directory_is_named_for_its_devices_vendor_and_product() {
    for directory in directories() {
        let name = directory
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a name");
        let device =
            DeviceDescriptor::parse(&bytes(&directory, "device.bin")).expect("a device descriptor");
        assert_eq!(
            name,
            format!("{:04x}-{:04x}", device.vendor_id(), device.product_id())
        );
        assert_eq!(
            usize::from(device.configurations()),
            configuration_files(&directory).len(),
            "{name}: the fixtures hold every configuration the device counts"
        );
    }
}

#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn every_configuration_walks_to_its_end() {
    for directory in directories() {
        let files = configuration_files(&directory);
        assert!(
            !files.is_empty(),
            "{}: a configuration",
            directory.display()
        );
        for file in files {
            let configuration =
                fs::read(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
            let walk = ConfigurationWalk::new(&configuration).expect("a configuration header");
            assert_eq!(
                usize::from(walk.header().total_length_bytes()),
                configuration.len(),
                "{}",
                file.display()
            );
            for descriptor in walk {
                descriptor.expect("a descriptor of the configuration");
            }
        }
    }
}

#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn each_class_module_accepted_a_real_device() {
    let mut accepted = [0_usize; 6];
    for directory in directories() {
        let configuration = bytes(&directory, "configuration.bin");
        accepted[0] += usize::from(find_boot_keyboard(&configuration).is_ok());
        accepted[1] += usize::from(find_boot_mouse(&configuration).is_ok());
        accepted[2] += usize::from(find_mass_storage(&configuration).is_ok());
        accepted[3] += usize::from(find_human_interface_device(&configuration).is_ok());
        accepted[4] += usize::from(find_abstract_control_model(&configuration).is_ok());
        accepted[5] += usize::from(find_hub(&configuration).is_ok());
    }
    for (count, class) in accepted.iter().zip([
        "boot keyboard",
        "boot mouse",
        "mass storage",
        "human interface device",
        "serial port",
        "hub",
    ]) {
        assert!(*count > 0, "no fixture is a {class}");
    }
}

/// The Ethernet descriptor sets transcribed from `lsusb -v` listings. They are extra tests and not
/// real fixtures: no device was read, so they show only that the crate agrees with a reading of
/// the listing. Each still gets the answer recorded in its `results.txt`, walks to its end, is
/// named for the vendor and product it gives, and is an Ethernet function the match accepts.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn each_transcribed_ethernet_function_gets_its_recorded_answer() {
    let directories = transcribed_directories();
    assert_eq!(directories.len(), TRANSCRIBED_DEVICES);
    for directory in &directories {
        let recorded: Vec<String> = text(directory, "results.txt")
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(answers(directory), recorded, "{}", directory.display());
        let device =
            DeviceDescriptor::parse(&bytes(directory, "device.bin")).expect("a device descriptor");
        assert_eq!(
            directory.file_name().and_then(|name| name.to_str()),
            Some(format!("{:04x}-{:04x}", device.vendor_id(), device.product_id()).as_str())
        );
        let configuration = bytes(directory, "configuration.bin");
        let walk = ConfigurationWalk::new(&configuration).expect("a configuration header");
        assert_eq!(
            usize::from(walk.header().total_length_bytes()),
            configuration.len()
        );
        for descriptor in walk {
            descriptor.expect("a descriptor of the configuration");
        }
        assert!(
            find_ethernet_device(&configuration).is_ok(),
            "{}",
            directory.display()
        );
        assert!(
            optional_bytes(directory, "linux-descriptors.bin").is_none(),
            "{}: a transcription has no second reading",
            directory.display()
        );
    }
}

/// What Linux read from the same device is what the probe read, except where `README.md` records a
/// difference. Only the bench devices have two readings to compare.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn the_probe_and_linux_read_the_same_bytes() {
    let mut compared = 0;
    let with_linux = directories()
        .iter()
        .filter(|directory| directory.join("linux-descriptors.bin").exists())
        .count();
    for directory in directories() {
        let Some(linux) = optional_bytes(&directory, "linux-descriptors.bin") else {
            continue;
        };
        compared += 1;
        let mut probe = bytes(&directory, "device.bin");
        for file in configuration_files(&directory) {
            let configuration =
                fs::read(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
            probe.extend(configuration);
        }
        assert_eq!(
            probe,
            linux,
            "{}: device and every configuration",
            directory.display()
        );
    }
    // The three captures of 2026-12-11 are QEMU devices with no Linux reading of their own,
    // so only the ten bench devices are compared, the CH343 included.
    assert_eq!(compared, with_linux);
    assert_eq!(compared, DEVICES - 3);
}

#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn the_probe_and_linux_read_the_same_report_descriptors() {
    for directory in directories() {
        for number in 0..8 {
            let name = format!("report-descriptor-interface-{number}.bin");
            let Some(linux) = optional_bytes(&directory, &format!("linux-{name}")) else {
                continue;
            };
            match optional_bytes(&directory, &name) {
                Some(probe) => assert_eq!(probe, linux, "{}: {name}", directory.display()),
                // Linux read an interface the probe did not (README.md records which): the crate
                // must still read what Linux read, whole.
                None => {
                    assert!(
                        items(&linux).all(|item| item.is_ok()),
                        "{}: {name}",
                        directory.display()
                    );
                    assert!(
                        main_items(&linux).all(|item| item.is_ok()),
                        "{}: {name}",
                        directory.display()
                    );
                }
            }
        }
    }
}

/// The value after `name` on the line of `lsusb -v` that starts with it, in decimal or `0x` hexadecimal.
fn lsusb_number(description: &str, name: &str) -> u32 {
    let line = description
        .lines()
        .find(|line| line.trim_start().starts_with(name))
        .unwrap_or_else(|| panic!("no {name} line"));
    let value = line.trim_start()[name.len()..]
        .split_whitespace()
        .next()
        .expect("a value");
    match value.strip_prefix("0x") {
        Some(hexadecimal) => u32::from_str_radix(hexadecimal, 16).expect("hexadecimal"),
        None => value.parse().expect("decimal"),
    }
}

/// The value after `name` on the line of `lsusb -v` that starts with it, in tenths, for a value
/// that may carry one decimal place: `0.2` reads as 2.
fn lsusb_tenths(description: &str, name: &str) -> u32 {
    let line = description
        .lines()
        .find(|line| line.trim_start().starts_with(name))
        .unwrap_or_else(|| panic!("no {name} line"));
    let value = line.trim_start()[name.len()..]
        .split_whitespace()
        .next()
        .expect("a value");
    let (whole, fraction) = value.split_once('.').unwrap_or((value, "0"));
    whole.parse::<u32>().expect("a whole part") * 10
        + fraction.parse::<u32>().expect("a fractional part")
}

#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn the_hub_descriptors_read_as_linux_reads_them() {
    let high_speed = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/0bda-5411");
    let linux = text(&high_speed, "linux-hub.txt");
    let hub =
        HubDescriptor::parse(&bytes(&high_speed, "hub-descriptor.bin")).expect("a hub descriptor");
    assert_eq!(u32::from(hub.ports()), lsusb_number(&linux, "nNbrPorts"));
    assert_eq!(
        u32::from(hub.characteristics()),
        lsusb_number(&linux, "wHubCharacteristic")
    );
    assert_eq!(
        u32::from(hub.power_on_to_power_good_milliseconds()),
        2 * lsusb_number(&linux, "bPwrOn2PwrGood")
    );
    assert_eq!(
        u32::from(hub.controller_current_milliamperes()),
        lsusb_number(&linux, "bHubContrCurrent")
    );
    assert_eq!(
        u32::from(hub.transaction_translator_think_time_bit_times()),
        lsusb_number(&linux, "TT think time")
    );

    // The speed the hub reports picks the layout: the SuperSpeed hub answers the 0x2a descriptor.
    let super_speed = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/0bda-0411");
    let linux = text(&super_speed, "linux-hub.txt");
    let descriptor = bytes(&super_speed, "hub-descriptor.bin");
    let hub = match parse_hub_descriptor(Speed::Super, &descriptor) {
        Ok(HubDescriptors::SuperSpeed(hub)) => hub,
        other => panic!("a USB 3 hub descriptor: {other:?}"),
    };
    assert_eq!(u32::from(hub.ports()), lsusb_number(&linux, "nNbrPorts"));
    assert_eq!(
        u32::from(hub.characteristics()),
        lsusb_number(&linux, "wHubCharacteristic")
    );
    assert_eq!(
        u32::from(hub.power_on_to_power_good_milliseconds()),
        2 * lsusb_number(&linux, "bPwrOn2PwrGood")
    );
    // `bHubContrCurrent` counts units of 4 milliamperes in a SuperSpeed hub's descriptor.
    assert_eq!(
        u32::from(hub.controller_current_milliamperes()),
        lsusb_number(&linux, "bHubContrCurrent")
    );
    // `bHubDecLat` counts tenths of a microsecond, and `lsusb -v` prints it in microseconds.
    assert_eq!(
        hub.header_decode_latency_nanoseconds() / 100,
        lsusb_tenths(&linux, "bHubDecLat")
    );
    // `wHubDelay` is in nanoseconds.
    assert_eq!(
        u32::from(hub.hub_delay_nanoseconds()),
        lsusb_number(&linux, "wHubDelay")
    );
    for number in 1..=hub.ports() {
        assert_eq!(
            hub.is_device_removable(core::num::NonZeroU8::new(number).unwrap()),
            Some(true)
        );
    }
}

/// The vendor, product and revision of a storage device's `INQUIRY`, which the probe printed padded
/// with the `.` it shows for a space, against the SCSI identity Linux read.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn inquiry_answers_are_the_identity_linux_read() {
    let mut compared = 0;
    for directory in directories() {
        let Some(linux) = optional_bytes(&directory, "linux-scsi.txt") else {
            continue;
        };
        let linux = String::from_utf8(linux).expect("text");
        let linux: Vec<&str> = linux.trim_end().split('|').map(str::trim).collect();
        let exchanges = text(&directory, "exchanges.txt");
        let Some(line) = exchanges
            .lines()
            .find(|line| line.starts_with("mass_storage inquiry peripheral"))
        else {
            // The device never answered INQUIRY: it timed out on GET_MAX_LUN first.
            assert!(
                exchanges.contains("get_max_lun failed Timeout"),
                "{}",
                directory.display()
            );
            continue;
        };
        compared += 1;
        let quoted: Vec<&str> = line
            .split('"')
            .skip(1)
            .step_by(2)
            .map(|part| part.trim_end_matches(['.', ' ']))
            .collect();
        assert_eq!(quoted, linux, "{}", directory.display());
    }
    assert_eq!(compared, 3);
}

/// The bits per second `stty -a` printed, the word after `speed`.
fn stty_bits_per_second(description: &str) -> u32 {
    let words: Vec<&str> = description.split_whitespace().collect();
    let speed = words
        .iter()
        .position(|word| *word == "speed")
        .unwrap_or_else(|| panic!("no speed in {description:?}"));
    words[speed + 1].parse().expect("a decimal speed")
}

/// The data bits `stty -a` printed, one of `cs5`, `cs6`, `cs7` and `cs8`.
fn stty_data_bits(description: &str) -> u8 {
    for word in description.split_whitespace() {
        if let Some(bits) = word.strip_prefix("cs") {
            if let Ok(bits) = bits.parse() {
                return bits;
            }
        }
    }
    panic!("no data bits in {description:?}");
}

/// The parity `stty -a` printed. `stty` has no spelling for mark or space parity, which no serial
/// adapter here uses.
fn stty_parity(description: &str) -> Parity {
    let words: Vec<&str> = description.split_whitespace().collect();
    if words.contains(&"-parenb") {
        Parity::None
    } else if !words.contains(&"parenb") {
        panic!("no parity in {description:?}");
    } else if words.contains(&"parodd") {
        Parity::Odd
    } else {
        Parity::Even
    }
}

/// The stop bits `stty -a` printed.
fn stty_stop_bits(description: &str) -> StopBits {
    let words: Vec<&str> = description.split_whitespace().collect();
    if words.contains(&"-cstopb") {
        StopBits::One
    } else if words.contains(&"cstopb") {
        StopBits::Two
    } else {
        panic!("no stop bits in {description:?}");
    }
}

/// The line coding bytes that crossed the bus under Linux, checked against `stty` and the crate.
/// Linux never reads the line coding from the device, so `stty -a` alone only shows Linux's own
/// settings. The session therefore sets a coding that is not the 9600 8N1 default, and records
/// three files: `linux-stty.txt` (the settings it asked for), `linux-set-line-coding.bin` (the
/// seven data bytes of the `SET_LINE_CODING` that `usbmon` captured) and
/// `linux-get-line-coding.bin` (the seven bytes `GET_LINE_CODING` returned after it, read with
/// libusb while cdc-acm was unbound). The `stty` values must parse from the captured bytes, the
/// crate must encode them to the same bytes, and the device must have kept them. The descriptors
/// are compared by `the_probe_and_linux_read_the_same_bytes` against `linux-descriptors.bin`.
/// The session that recorded these files set 115200 baud, seven data bits, odd parity and two
/// stop bits, not the 9600 8N1 default the probe fixture holds.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn the_serial_adapters_line_coding_bytes_are_the_ones_linux_sent_and_read() {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/1a86-55d3");
    let linux = text(&directory, "linux-stty.txt");
    let sent = bytes(&directory, "linux-set-line-coding.bin");
    let read_back = bytes(&directory, "linux-get-line-coding.bin");

    // A default coding would pass whatever the device and the crate do.
    let wanted = LineCoding::new(
        stty_bits_per_second(&linux),
        stty_stop_bits(&linux),
        stty_parity(&linux),
        stty_data_bits(&linux),
    )
    .expect("stty names a data bit count the specification defines");
    assert_ne!(
        wanted.to_le_bytes(),
        [0x80, 0x25, 0x00, 0x00, 0x00, 0x00, 0x08],
        "the session must set a coding other than 9600 8N1"
    );

    // The bytes Linux put on the bus parse to what stty says, and the crate encodes the same.
    let parsed = LineCoding::parse(&sent).expect("seven captured bytes");
    assert_eq!(parsed, wanted);
    assert_eq!(wanted.to_le_bytes().as_slice(), sent.as_slice());
    // The device kept what was set.
    assert_eq!(read_back, sent);
}

#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn the_serial_adapters_line_coding_reads_back_as_set() {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/1a86-55d3");
    let line_coding = bytes(&directory, "line-coding.bin");
    let coding = LineCoding::parse(&line_coding).expect("a line coding");
    assert_eq!(
        (
            coding.bits_per_second(),
            coding.stop_bits(),
            coding.parity(),
            coding.data_bits()
        ),
        (9600, StopBits::One, Parity::None, 8)
    );
    assert_eq!(coding.to_le_bytes().as_slice(), line_coding.as_slice());
}

/// No fixture is a vendor serial adapter. The bench session met a CH343, which is a CDC abstract
/// control model device, and nine devices of other classes; each of the three vendor matches
/// refuses every one by its vendor and product id, so none is mistaken for an FTDI, `CP210x` or `CH34x`
/// part. The families have no fixture of their own yet: none has been on the bench.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn the_vendor_serial_matches_refuse_every_fixture() {
    for directory in directories() {
        let device = DeviceDescriptor::parse(&bytes(&directory, "device.bin")).expect("a device");
        let configuration = bytes(&directory, "configuration.bin");
        let release = device.device_release_binary_coded_decimal();
        assert_eq!(
            ftdi::find(
                device.vendor_id(),
                device.product_id(),
                release,
                &configuration
            ),
            Err(ftdi::FtdiError::NotFtdi),
            "{}",
            directory.display()
        );
        assert_eq!(
            cp210x::find(device.vendor_id(), device.product_id(), &configuration),
            Err(cp210x::Cp210xError::NotCp210x),
            "{}",
            directory.display()
        );
        assert_eq!(
            ch34x::find(device.vendor_id(), device.product_id(), &configuration),
            Err(ch34x::Ch34xError::NotCh34x),
            "{}",
            directory.display()
        );
    }
}

/// One fixture of each vendor serial family matches. No FTDI, `CP210x` or `CH34x` adapter has been on
/// the bench yet, so no fixture holds one; the session that captures them is issue #113.
#[test]
#[ignore = "waits for the adapter captures of issue #113"]
fn the_vendor_serial_adapters_match_their_captures() {
    let mut matched = [false; 3];
    for directory in directories() {
        let device = DeviceDescriptor::parse(&bytes(&directory, "device.bin")).expect("a device");
        let configuration = bytes(&directory, "configuration.bin");
        let release = device.device_release_binary_coded_decimal();
        matched[0] |= ftdi::find(
            device.vendor_id(),
            device.product_id(),
            release,
            &configuration,
        )
        .is_ok();
        matched[1] |= cp210x::find(device.vendor_id(), device.product_id(), &configuration).is_ok();
        matched[2] |= ch34x::find(device.vendor_id(), device.product_id(), &configuration).is_ok();
    }
    assert_eq!(
        matched, [true; 3],
        "an FTDI, a CP210x and a CH34x capture each match"
    );
}

/// A fixture directory by name.
fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// **The `SuperSpeed` endpoint companion descriptors a real device sent are paired with their
/// endpoints.** QEMU's `usb-storage` configuration has a companion after each of its two bulk
/// endpoints, and the Lexar flash drive's has one after each of its two, each reading the burst it
/// was sent with.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn a_superspeed_companion_is_paired_with_the_endpoint_before_it() {
    for (name, burst) in [("46f4-0001", 0x0f), ("05dc-a838", 8)] {
        let directory = fixture(name);
        let configuration = bytes(&directory, "configuration.bin");
        let mut pairs = Vec::new();
        for descriptor in ConfigurationWalk::new(&configuration).expect("a configuration header") {
            if let WalkedDescriptor::EndpointCompanion {
                endpoint_descriptor,
                companion_descriptor,
                ..
            } = descriptor.expect("a descriptor")
            {
                pairs.push((
                    endpoint_descriptor.number(),
                    companion_descriptor.maximum_burst_code(),
                ));
            }
        }
        assert_eq!(pairs, [(1, burst), (2, burst)], "{name}");
    }
}

/// **A real interface association groups the interfaces it covers.** The Linux Foundation webcam
/// gadget's configuration begins with an IAD for interfaces 0 and 1, and the grouping function
/// yields exactly those two, each with its own video class.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn an_interface_association_groups_the_interfaces_it_covers() {
    let configuration = bytes(&fixture("1d6b-0102"), "configuration.bin");
    let mut association = None;
    for descriptor in ConfigurationWalk::new(&configuration).expect("a configuration header") {
        if let WalkedDescriptor::InterfaceAssociation(found) = descriptor.expect("a descriptor") {
            association = Some(found);
            break;
        }
    }
    let association = association.expect("the webcam's IAD");
    assert_eq!(
        (
            association.first_interface(),
            association.interfaces(),
            association.class(),
        ),
        (0, 2, 0x0e),
    );
    let grouped: Vec<_> = interfaces_in_association(&configuration, &association)
        .expect("a configuration header")
        .map(|interface| interface.expect("an interface").number())
        .collect();
    // Interface 1 has a second alternate setting, which the grouping yields too.
    assert_eq!(grouped, [0, 1, 1]);
    // Interface 2 is the gadget's HID, outside the association.
    assert!(
        interfaces_in_association(&configuration, &association)
            .expect("a configuration header")
            .all(|interface| interface.expect("an interface").number() != 2)
    );
}

/// **The BOS a real `SuperSpeed` device sent reads as its capability descriptors.** QEMU's
/// `usb-storage` device reports a USB 2.0 extension that supports link power management (QEMU
/// sets bit 1) and a `SuperSpeed` capability: full, high and `SuperSpeed` supported, all
/// functions available from full speed (`bFunctionalitySupport` 1), and a 32-microsecond U2 exit
/// latency.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn the_bos_reads_its_capability_descriptors() {
    let bos_bytes = bytes(&fixture("46f4-0001"), "bos.bin");
    let bos = BinaryObjectStoreDescriptor::parse(&bos_bytes).expect("a BOS");
    assert_eq!(
        (bos.total_length_bytes(), bos.device_capabilities()),
        (22, 2)
    );
    let capabilities: Vec<_> = bos
        .capabilities()
        .map(|capability| capability.expect("a capability"))
        .collect();
    let [
        DeviceCapability::Usb20Extension(extension),
        DeviceCapability::SuperSpeed(superspeed),
    ] = capabilities.as_slice()
    else {
        panic!("a USB 2.0 extension, then a SuperSpeed capability");
    };
    assert_eq!(extension.attributes(), 2);
    assert!(extension.supports_link_power_management());
    assert_eq!(superspeed.attributes(), 0);
    assert_eq!(
        (
            superspeed.speeds_supported(),
            superspeed.lowest_fully_functional_speed()
        ),
        (0x0e, Some(Speed::Full)),
    );
    assert!(superspeed.supports_speed(Speed::Full));
    assert!(superspeed.supports_speed(Speed::High));
    assert!(superspeed.supports_speed(Speed::Super));
    assert!(!superspeed.supports_speed(Speed::Low));
    assert_eq!(
        (
            superspeed.u1_exit_latency_microseconds(),
            superspeed.u2_exit_latency_microseconds(),
        ),
        (10, 32),
    );
}

/// **Every configuration the device descriptor counts is read, and the caller chooses one.** The
/// QEMU network device counts two; the plan reads index 0, the RNDIS function, and the device it
/// ends in reads index 1, the Ethernet control model, at its assigned address without addressing
/// the device again. Each header matches its own bytes, and index 2 is refused by both.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn every_configuration_the_device_counts_is_read_at_its_index() {
    let directory = fixture("0525-a4a2");
    let device = bytes(&directory, "device.bin");
    let configurations: Vec<Vec<u8>> = configuration_files(&directory)
        .iter()
        .map(|file| fs::read(file).expect("a configuration"))
        .collect();
    assert_eq!(configurations.len(), 2);
    let run = |mut enumeration: Enumeration, addressed: bool| {
        let mut addressed = addressed;
        loop {
            let transfer = enumeration.transfer();
            // An addressed device answers only at its address, as on a real bus.
            if addressed {
                assert_eq!(transfer.bus_address, 7, "an addressed device is not at 0");
            }
            if transfer.setup_packet.request == SET_BUS_ADDRESS {
                addressed = true;
            }
            let reply: &[u8] = match (transfer.setup_packet.value >> 8) as u8 {
                DEVICE => &device,
                CONFIGURATION => {
                    let index = usize::from(transfer.setup_packet.value & 0xff);
                    configurations.get(index).map_or(&[][..], Vec::as_slice)
                }
                _ => &[],
            };
            let reply = &reply[..reply
                .len()
                .min(usize::from(transfer.setup_packet.length_bytes))];
            match enumeration.advance(reply).expect("the plan's replies") {
                EnumerationProgress::Continue(next) => enumeration = next,
                EnumerationProgress::Enumerated(enumerated) => return enumerated,
            }
        }
    };
    let first: EnumeratedDevice = run(
        Enumeration::new(Speed::Full, BusAddress::new(7).unwrap()),
        false,
    );
    let mut values = Vec::new();
    for index in 0..2 {
        let enumerated: EnumeratedDevice = if index == 0 {
            first
        } else {
            run(
                first.read_configuration(index).expect("a counted index"),
                true,
            )
        };
        assert_eq!(enumerated.configuration_index(), index);
        let header = enumerated.configuration_header();
        values.push(header.configuration_value());
        let configuration = &configurations[usize::from(index)];
        assert_eq!(
            usize::from(header.total_length_bytes()),
            configuration.len(),
        );
        assert_eq!(
            u16::from_le_bytes([configuration[2], configuration[3]]),
            header.total_length_bytes(),
        );
    }
    assert_eq!(values, [2, 1]);
    assert_eq!(first.read_configuration(2), None);
    assert_eq!(first.read_configuration(u8::MAX), None);
    let reread = run(first.read_configuration(1).unwrap(), true);
    assert_eq!(
        (
            reread.bus_address(),
            reread.device_descriptor(),
            reread.language()
        ),
        (first.bus_address(), first.device_descriptor(), None)
    );
    let refusal = {
        let enumeration =
            Enumeration::new(Speed::Full, BusAddress::new(7).unwrap()).with_configuration(2);
        let EnumerationProgress::Continue(enumeration) = enumeration
            .advance(&device[..8])
            .expect("the first eight bytes")
        else {
            panic!("the plan continues");
        };
        let EnumerationProgress::Continue(enumeration) =
            enumeration.advance(&[]).expect("SET_ADDRESS")
        else {
            panic!("the plan continues");
        };
        enumeration
            .advance(&device)
            .expect_err("no configuration 2")
    };
    assert!(matches!(
        refusal.kind,
        universal_serial_bus_host::enumeration::EnumerationErrorKind::NoSuchConfiguration {
            configuration_index: 2,
            configurations: 2,
            ..
        }
    ));
}

/// Every report a fixture's report descriptor lays out packs from bit 0, and a report of that
/// layout's own size reads every field's values. The fixtures hold the report descriptors the
/// devices sent, not the reports themselves, so the bytes here are a pattern of the size the
/// layout needs. Which fields a device sends, and where, is the real part.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn every_fixture_report_layout_packs_and_reads_a_report_of_its_shape() {
    use universal_serial_bus_host::human_interface_device::{
        FieldKind, MainItem, report_field_locations,
    };

    let mut reports = 0;
    for directory in directories() {
        let configuration = bytes(&directory, "configuration.bin");
        let Ok(device) = find_human_interface_device(&configuration) else {
            continue;
        };
        // The webcam gadget's report descriptor was not captured.
        let Some(descriptor) = optional_bytes(
            &directory,
            &format!("report-descriptor-interface-{}.bin", device.interface()),
        ) else {
            continue;
        };
        let mut seen: Vec<(FieldKind, Option<u8>)> = Vec::new();
        for item in main_items(&descriptor) {
            if let Ok(MainItem::Field(field)) = item {
                let report = (field.kind(), field.report_id());
                if !seen.contains(&report) {
                    seen.push(report);
                }
            }
        }
        for (kind, report_id) in seen {
            reports += 1;
            let mut next = 0_u64;
            let mut locations = Vec::new();
            for location in report_field_locations(&descriptor, kind, report_id) {
                let location = location.expect("the descriptor parses");
                assert_eq!(location.offset_bits(), next, "{}", directory.display());
                assert_eq!(location.field().kind(), kind);
                assert_eq!(location.field().report_id(), report_id);
                next += u64::from(location.field().report_size_bits())
                    * u64::from(location.field().report_count());
                locations.push(location);
            }
            assert!(!locations.is_empty(), "{}", directory.display());

            // A report of the size the layout needs, its ID byte first when it has one.
            let payload_bytes = usize::try_from(next.div_ceil(8)).expect("a report size");
            let mut report = Vec::new();
            if let Some(id) = report_id {
                report.push(id);
            }
            report.extend((0..payload_bytes).map(|index| (index as u8).wrapping_mul(37) ^ 0xa5));
            for location in locations {
                let mut values = location
                    .values(&report)
                    .expect("the report is exactly the layout's size");
                let count = usize::try_from(location.field().report_count()).expect("a count");
                assert_eq!(values.len(), count);
                for _ in 0..count {
                    assert!(values.next().is_some());
                }
                assert!(values.next().is_none());
            }
        }
    }
    // Two input reports of the microphone, the boot mouse's input report, and the boot
    // keyboard's input and output reports.
    assert_eq!(reports, 5);
}

/// The locations of every field of one report, as `(first bit, bits per value, count)`.
fn layout(
    descriptor: &[u8],
    kind: universal_serial_bus_host::human_interface_device::FieldKind,
    report_id: Option<u8>,
) -> Vec<(u64, u32, u32)> {
    universal_serial_bus_host::human_interface_device::report_field_locations(
        descriptor, kind, report_id,
    )
    .map(|location| {
        let location = location.expect("the descriptor parses");
        (
            location.offset_bits(),
            location.field().report_size_bits(),
            location.field().report_count(),
        )
    })
    .collect()
}

/// The boot mouse's layout is the one its `results.txt` records (five button bits, three of
/// padding, two 12-bit signed values, an 8-bit wheel), written here as literals and not computed
/// the way the implementation computes them. The motion's two 12-bit values cross byte
/// boundaries, at bits 8 and 20, and a hand-built report with known X, Y and wheel reads back.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn the_boot_mouse_layout_and_values_match_the_recorded_descriptor() {
    use universal_serial_bus_host::human_interface_device::{FieldKind, report_field_locations};

    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/30fa-0400");
    let descriptor = bytes(&directory, "report-descriptor-interface-0.bin");
    assert_eq!(
        layout(&descriptor, FieldKind::Input, None),
        [(0, 1, 5), (5, 3, 1), (8, 12, 2), (32, 8, 1)]
    );
    let locations: Vec<_> = report_field_locations(&descriptor, FieldKind::Input, None)
        .map(|location| location.expect("the descriptor parses"))
        .collect();
    // X = -2 and Y = 3 in twelve bits each, packed least significant bit first: 0xffe, 0x003.
    let report = [0b0000_0101, 0xfe, 0x3f, 0x00, 0xff];
    let read = |index: usize| -> Vec<i64> {
        locations[index]
            .values(&report)
            .expect("the report holds the layout")
            .collect()
    };
    assert_eq!(read(0), [1, 0, 1, 0, 0]);
    assert_eq!(read(2), [-2, 3]);
    assert_eq!(read(3), [-1]);
}

/// The boot keyboard's layout is fixed by HID 1.11 appendix B: the input report is eight modifier
/// bits at bit 0, a reserved byte at 8 and six key bytes at 16; the output report is five lamp
/// bits at 0 and three bits of padding at 5.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn the_boot_keyboard_layout_is_the_one_the_specification_fixes() {
    use universal_serial_bus_host::human_interface_device::FieldKind;

    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/c0f4-08f5");
    let descriptor = bytes(&directory, "report-descriptor-interface-0.bin");
    assert_eq!(
        layout(&descriptor, FieldKind::Input, None),
        [(0, 1, 8), (8, 8, 1), (16, 8, 6)]
    );
    assert_eq!(
        layout(&descriptor, FieldKind::Output, None),
        [(0, 1, 5), (5, 3, 1)]
    );
}

/// The same device's second interface numbers its reports: a 16-bit consumer usage (1), a
/// 3-plus-5-bit system control report (2) and a keyboard report of 8, 104 and 8 bits (3), each
/// counted from its own first bit after its ID byte.
#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn a_real_numbered_report_descriptor_lays_out_and_reads_each_report() {
    use universal_serial_bus_host::human_interface_device::{FieldKind, report_field_locations};

    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/c0f4-08f5");
    let descriptor = bytes(&directory, "linux-report-descriptor-interface-1.bin");
    assert_eq!(layout(&descriptor, FieldKind::Input, Some(1)), [(0, 16, 1)]);
    assert_eq!(
        layout(&descriptor, FieldKind::Input, Some(2)),
        [(0, 1, 3), (3, 1, 5)]
    );
    assert_eq!(
        layout(&descriptor, FieldKind::Input, Some(3)),
        [(0, 1, 8), (8, 1, 104), (112, 1, 8)]
    );
    assert!(layout(&descriptor, FieldKind::Input, None).is_empty());

    let consumer = report_field_locations(&descriptor, FieldKind::Input, Some(1))
        .next()
        .expect("one field")
        .expect("the descriptor parses");
    let values: Vec<i64> = consumer
        .values(&[1, 0x34, 0x02])
        .expect("a report")
        .collect();
    assert_eq!(values, [0x0234]);
    // Another report's ID byte is refused.
    assert!(consumer.values(&[2, 0x34, 0x02]).is_err());
    let system = report_field_locations(&descriptor, FieldKind::Input, Some(2))
        .next()
        .expect("one field")
        .expect("the descriptor parses");
    let values: Vec<i64> = system.values(&[2, 0b101]).expect("a report").collect();
    assert_eq!(values, [1, 0, 1]);
}
