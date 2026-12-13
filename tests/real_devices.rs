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
use universal_serial_bus_host::descriptor::{ConfigurationWalk, DeviceDescriptor};
use universal_serial_bus_host::ethernet_device::find_ethernet_device;
use universal_serial_bus_host::hub::{HubDescriptor, HubError, SuperSpeedHubDescriptor, find_hub};
use universal_serial_bus_host::human_interface_device::{
    find_human_interface_device, items, main_items,
};
use universal_serial_bus_host::mass_storage::find_mass_storage;

/// The number of fixture directories: the ten devices the 2026-12-09 bench session met. A
/// directory removed from the fixtures fails the test instead of passing it with one device fewer.
const DEVICES: usize = 10;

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
        let report = bytes(
            directory,
            &format!("report-descriptor-interface-{}.bin", device.interface()),
        );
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
            format!("{:04x}-{:04x}", device.vendor(), device.product())
        );
        assert_eq!(
            device.configurations(),
            1,
            "{name}: the fixtures hold the first configuration only"
        );
    }
}

#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn every_configuration_walks_to_its_end() {
    for directory in directories() {
        let configuration = bytes(&directory, "configuration.bin");
        let walk = ConfigurationWalk::new(&configuration).expect("a configuration header");
        assert_eq!(
            usize::from(walk.header().total_length()),
            configuration.len(),
            "{}",
            directory.display()
        );
        for descriptor in walk {
            descriptor.expect("a descriptor of the configuration");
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
            Some(format!("{:04x}-{:04x}", device.vendor(), device.product()).as_str())
        );
        let configuration = bytes(directory, "configuration.bin");
        let walk = ConfigurationWalk::new(&configuration).expect("a configuration header");
        assert_eq!(
            usize::from(walk.header().total_length()),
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
    let mut unread = Vec::new();
    for directory in directories() {
        let Some(linux) = optional_bytes(&directory, "linux-descriptors.bin") else {
            unread.extend(
                directory
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(String::from),
            );
            continue;
        };
        let mut probe = bytes(&directory, "device.bin");
        probe.extend(bytes(&directory, "configuration.bin"));
        assert_eq!(
            probe,
            linux,
            "{}: device and configuration",
            directory.display()
        );
    }
    // The CH343 serial adapter was not attached during the Linux boot.
    assert_eq!(unread, ["1a86-55d3"]);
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

    // The USB 3 hub descriptor has its own parser, and `HubDescriptor::parse` still refuses it.
    let super_speed = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/0bda-0411");
    let linux = text(&super_speed, "linux-hub.txt");
    let descriptor = bytes(&super_speed, "hub-descriptor.bin");
    assert_eq!(
        HubDescriptor::parse(&descriptor),
        Err(HubError::SuperSpeedHub)
    );
    let hub = SuperSpeedHubDescriptor::parse(&descriptor).expect("a USB 3 hub descriptor");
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
            // The device never answered INQUIRY: the Ultra, which timed out on GET_MAX_LUN first.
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
    assert_eq!(compared, 2);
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
        let descriptor = bytes(
            &directory,
            &format!("report-descriptor-interface-{}.bin", device.interface()),
        );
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
