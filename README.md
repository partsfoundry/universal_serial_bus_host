# universal_serial_bus_host

[![crates.io](https://img.shields.io/crates/v/universal_serial_bus_host.svg)](https://crates.io/crates/universal_serial_bus_host)
[![docs.rs](https://img.shields.io/docsrs/universal_serial_bus_host)](https://docs.rs/universal_serial_bus_host)
[![check](https://github.com/partsfoundry/universal_serial_bus_host/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/partsfoundry/universal_serial_bus_host/actions/workflows/ci.yml?query=branch%3Amain)
[![proofs](https://github.com/partsfoundry/universal_serial_bus_host/actions/workflows/proofs.yml/badge.svg?branch=main)](https://github.com/partsfoundry/universal_serial_bus_host/actions/workflows/proofs.yml?query=branch%3Amain)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/partsfoundry/universal_serial_bus_host#license)
[![minimum Rust version](https://img.shields.io/badge/rust-1.85%2B-blue.svg)](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/Cargo.toml)

The host side of Universal Serial Bus (USB) chapter 9, as pure computation. It covers what a
device says about itself, what a host asks it, and, one module per device class, what a class adds.
Every byte
this crate parses came from a device a stranger plugged in, so each parser bounds its walk, checks
every length before it reads through it, and answers a refusal that names what was wrong. The crate
touches no hardware, allocates nothing and contains no `unsafe` code. It is the half of a host
driver that is about USB and not about the host controller: it builds no device and drives no
controller.

## What it does

The crate root, `descriptor`, `request`, `device_state` and `enumeration` hold chapter 9 of the
USB 2.0 specification, which every device speaks:

- `descriptor` parses the device descriptor, configuration header, interface, endpoint, interface
  association and `SuperSpeed` endpoint companion descriptors. `Descriptors` walks a configuration
  one descriptor at a time; `ConfigurationWalk` walks typed ones, pairing each endpoint with its
  interface and each companion with its endpoint. `interfaces_in_association` groups an
  association's interfaces. `BinaryObjectStoreDescriptor` reads a binary object store (BOS).
  `control_packet_size_code` reads `bMaxPacketSize0`; `StringDescriptor` reads a string descriptor
  as UTF-16 code units.
- `request` builds most of chapter 9's setup packets and reads `GET_STATUS` replies
  (`DeviceStatus`, `EndpointStatus`). A class builds its own from a typed `bmRequestType`, and each
  packet turns into its eight wire bytes and back.
- `device_state` tracks where a device stands in the six states of chapter 9: attached, powered,
  default, address, configured and suspended. An event is power on or off, a reset, an
  acknowledged `SET_ADDRESS` or `SET_CONFIGURATION`, a suspend or a resume.
  `DeviceState::transition` takes the state and one `DeviceEvent` and answers the next state, or
  a `TransitionError` for an event chapter 9 forbids or leaves unspecified in that state.
- `enumeration` is the plan a host follows to enumerate any device, on a root port or behind a
  hub. It reads the first eight bytes of the device descriptor at address 0 for the control
  endpoint's packet size, then sends `SET_ADDRESS`, or takes the address a host controller that
  sends it itself reports (`note_bus_address_assigned`). At the new address it reads the whole
  device descriptor and the whole configuration the caller chose (`with_configuration`), and if
  asked the language list and three strings; the device it ends in reads any other configuration
  (`read_configuration`). `Enumeration` builds each control transfer (`transfer`), checks each
  reply (`advance`), and ends in an `EnumeratedDevice` or an `EnumerationError` naming the failed
  step. It performs no transfer and keeps no time; the host controller driver does both. An
  `EnumeratedDevice` keeps no configuration bytes and no strings, so the caller keeps each reply.
  `Speed::Super` is a handled device speed, with a 512-byte control packet.

Each device class is a module of its own:

- `boot_keyboard`, a keyboard that speaks the Human Interface Device (HID) boot protocol. It finds
  the keyboard's interrupt `IN` (device to host) endpoint on the configuration walk
  (`find_boot_keyboard`), and refuses with its own error, `BootKeyboardError`. It builds the class
  requests `SET_PROTOCOL` and `SET_IDLE`, and `SET_REPORT` for the lights (`set_lights`, `Lights`). It parses the eight-byte boot report and computes the
  difference of two reports as an iterator of press and release events in HID usages.
- `boot_mouse`, a mouse that speaks the HID boot protocol. It finds the mouse's interrupt `IN`
  endpoint on the configuration walk (`find_boot_mouse`) and refuses with its own error,
  `BootMouseError`. It parses the boot report of at least three bytes: the buttons, then the moves
  along X and Y as signed bytes (`boot_mouse::BootReport`). A host configures it with the keyboard
  module's `set_boot_protocol` and `set_idle_forever`, which build the same requests for any boot
  interface.
- `hub`, a USB 2.0 or USB 3 hub. One physical hub presents two functions, one at each speed, each
  with its own descriptor, port count, capabilities word and status change bitmap, and
  `parse_hub_descriptor` reads the descriptor of the function's own speed: `HubDescriptor` or
  `SuperSpeedHubDescriptor`. Both give the port count,
  how the hub switches power and reports over-current, how long a port takes to power up, and
  which ports hold a device the user cannot remove. A USB 3 hub's `power_switching()` returns
  `Option<SuperSpeedPowerSwitching>`, `None` for the reserved `1X` in `wHubCharacteristics` bits
  1:0, and `characteristics()` carries the word as sent. `power_on_all_ports` and
  `power_on_all_super_speed_ports` build the `SetPortFeature(PORT_POWER)` request for each port of
  a hub descriptor of either speed. It builds the class requests as functions, including
  `get_hub_descriptor`, `get_super_speed_hub_descriptor`, `get_port_status`, `set_hub_depth`,
  `set_port_reset`, `set_port_link_state`, `set_port_warm_reset` and the change clears.
  `set_port_link_state` answers `Some` only for the seven link states the request can set and
  `None` for the other five. It parses the hub's and a port's status and change bits (`HubStatus`,
  `HighSpeedPort`, `SuperSpeedPort` with its `LinkState`), and reads the status change bitmap the
  hub's interrupt endpoint sends. `find_hub` finds that endpoint. `find_super_speed_hub` takes the
  device descriptor too, refuses a function whose `bDeviceProtocol` is not 3
  (`PROTOCOL_SUPER_SPEED_HUB`) or is not class 9 subclass 0, and reads the same endpoint. On a
  `SuperSpeed` function `Hub::protocol` returns 0, the same value `PROTOCOL_FULL_SPEED_HUB`
  carries, so that accessor does not identify one.
  `HighSpeedPortConnection` brings one USB 2.0 port from a connection to a device at address 0: it
  debounces, resets, and waits for the device to recover. `SuperSpeedPortConnection` does the same
  for a USB 3 port, warm-resetting a link that needs it before the hot reset, and `PortPlan`
  writes the four steps both perform once. The plans refuse with `HubError`, `StatusReplyError`,
  `StatusChangeBitmapError` and `PortConnectionError`.
- `mass_storage`, a storage device on the bulk-only transport. It finds the interface's bulk `IN`
  and bulk `OUT` endpoints on the configuration walk (`find_mass_storage`), reports the command set
  the device names, and refuses with its own error, `MassStorageError`. It builds the transport's
  class requests: Bulk-Only Mass Storage Reset, and the request for the highest logical unit number
  (LUN), Get Max LUN. It builds the 31-byte command block wrapper that starts each command
  (`CommandBlockWrapper`), and checks the 13-byte status that ends it against that command
  (`check_status`). `BulkOnlyTransaction` runs one command from wrapper to status, with the
  transport's stall clears and reset recovery, and asks the caller for each transfer. The commands
  are the caller's: nearly always the Small Computer System Interface (SCSI) command set.
- `human_interface_device`, any HID, with or without the boot protocol: a tablet, a game
  controller, a keyboard's media keys. It finds the interface of class 3, the length of its report
  descriptor and its interrupt `IN` endpoint (`find_human_interface_device`), and refuses with its own error, `HumanInterfaceDeviceError`. It
  builds the request that fetches the report descriptor (`get_report_descriptor`) and reads the
  report descriptor one item at a time (`items`). `main_items` parses it into its main items: each
  field of a report with the global and local state in effect at it (`ReportField`), and the
  collections around them. `report_field_locations` gives each field of one report its bit
  offset, and `ReportFieldLocation::values` reads its values. A field's `usages` reads its usages
  in item order, expanding each range only as far as the caller reads. Refusals are
  `ReportDescriptorError` and `ReportValueError`.
- `communications_device`, a serial port on the communications device class (CDC) abstract
  control model (ACM), such as a microcontroller's console. `find_abstract_control_model` finds its
  communications and data interfaces and their three endpoints, and refuses with
  `AbstractControlModelError`. It builds the four class requests, reads and writes the line coding
  (`LineCoding`), and reads the `SERIAL_STATE` notification (`SerialState`), from smaller packets
  too (`SerialStateReassembler`).
- `vendor_serial`: the match, line requests and status bytes of `ftdi`, `cp210x` and `ch34x`
  adapters.
- `ethernet_device`, an Ethernet control model (ECM) or network control model (NCM) adapter,
  with NCM's transfer blocks, the station address its `iMACAddress` string names, the packet filter
  (`PacketFilter`, `PacketType`, `set_packet_filter`), and the link its two notifications report
  (`EthernetLink`).
- `audio`, a USB audio function (`find_audio_function`), its class-specific descriptors, and its
  sampling frequency, mute and volume requests. Refusals are `AudioFunctionError`;
  [docs/audio.md](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/audio.md).

## EXAMPLES

The repository has no `examples/` directory. The programs below are documentation tests, which
`cargo test` runs, and each prints nothing and exits 0 when its assertions hold.

### Using it

The crate has no dependencies. Add it to a project with Cargo:

```sh
cargo add universal_serial_bus_host
```

### A first program

Find a boot keyboard's endpoint in its configuration, then turn two of its reports into key
changes:

```rust
use universal_serial_bus_host::boot_keyboard::{
    BootKeyboardError, BootReport, KeyAction, changes, find_boot_keyboard,
};

fn main() -> Result<(), BootKeyboardError> {
    // A boot keyboard's configuration as QEMU's `usb-kbd` reports it, trimmed to what matters.
    let configuration = [
        9, 2, 34, 0, 1, 1, 0, 0xa0, 50, // configuration 1, 34 bytes, one interface
        9, 4, 0, 0, 1, 3, 1, 1, 0, // interface 0: HID, boot, keyboard, one endpoint
        9, 0x21, 0x11, 1, 0, 1, 0x22, 63, 0, // the HID descriptor, which the walk skips
        7, 5, 0x81, 3, 8, 0, 10, // endpoint 1 `IN`, interrupt, 8 bytes, every 10 frames
    ];
    let keyboard = find_boot_keyboard(&configuration)?;
    assert_eq!((keyboard.configuration_value(), keyboard.interface(), keyboard.endpoint()), (1, 0, 0x81));

    // Shift and `h` arrive in one report: `changes` delivers the shift press first. A phantom
    // report parses to `None`, and a driver skips it.
    let before = BootReport::RELEASED;
    if let Some(after) = BootReport::parse(&[0x02, 0, 0x0b, 0, 0, 0, 0, 0]) {
        let seen: Vec<(u8, KeyAction)> = changes(&before, &after)
            .map(|change| (change.usage(), change.action()))
            .collect();
        assert_eq!(seen, [(0xe1, KeyAction::Press), (0x0b, KeyAction::Press)]);
    }
    Ok(())
}
```

Track a device through enumeration, and refuse a request chapter 9 does not allow:

```rust
use universal_serial_bus_host::device_state::{DeviceEvent, DeviceState, TransitionError};

fn main() -> Result<(), TransitionError> {
    let mut state = DeviceState::Attached;
    for event in [
        DeviceEvent::PowerOn,
        DeviceEvent::Reset,
        DeviceEvent::SetBusAddress { bus_address: 5 },
        DeviceEvent::SetConfiguration { value: 1 },
    ] {
        state = state.transition(event)?;
    }
    assert_eq!(state.bus_address(), Some(5));

    // A configured device takes no new address until it is deconfigured.
    assert_eq!(
        state.transition(DeviceEvent::SetBusAddress { bus_address: 6 }),
        Err(TransitionError::BusAddressWhileConfigured)
    );
    let deconfigured = state.transition(DeviceEvent::SetConfiguration { value: 0 })?;
    assert!(matches!(deconfigured, DeviceState::Addressed { .. }));
    Ok(())
}
```

Read a hub's descriptor. Its status change bitmap says which port changed; then read that port's
status:

```rust
use core::num::NonZeroU8;
use universal_serial_bus_host::hub::{
    HighSpeedPort, HubDescriptor, PortChange, StatusChange, clear_port_change, get_port_status,
    set_port_reset,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // QEMU's eight-port `usb-hub`, as it answers `GetHubDescriptor`.
    let hub = HubDescriptor::parse(&[0x0a, 0x29, 8, 0x0a, 0, 1, 0, 0, 0, 0xff])?;
    assert_eq!(hub.ports(), 8);

    // A keyboard is plugged into port 3: the interrupt endpoint sends bit 3.
    let changed: Vec<StatusChange> = hub.status_changes(&[0x08, 0x00])?.collect();
    let port = NonZeroU8::new(3).unwrap();
    assert_eq!(changed, [StatusChange::Port(port)]);

    // The host sends `get_port_status(port)`, and the hub answers connected and powered.
    assert_eq!(get_port_status(port).to_le_bytes(), [0xa3, 0, 0, 0, 3, 0, 4, 0]);
    let status = HighSpeedPort::parse(&[0x01, 0x01, 0x01, 0x00])?;
    assert!(status.is_connected() && status.has_changed(PortChange::Connection));

    // Acknowledge the change, then reset the port so the device answers at address 0.
    // `HighSpeedPortConnection::after_status_change(port)` carries out these steps, with the debounce and the waits.
    let _acknowledge = clear_port_change(port, PortChange::Connection);
    let _reset = set_port_reset(port);
    Ok(())
}
```

Read the field values in a report:

```rust
use universal_serial_bus_host::human_interface_device::{FieldKind, report_field_locations};

fn main() -> Result<(), Box<dyn core::error::Error>> {
    // X and Y, two 16-bit absolute positions, then a signed wheel, in report 3.
    let report_descriptor = [
        0x05, 0x01, 0x85, 0x03, // Generic Desktop, report 3
        0x09, 0x30, 0x09, 0x31, // X and Y
        0x15, 0x00, 0x26, 0xff, 0xff, // 0 to 65535
        0x75, 0x10, 0x95, 0x02, 0x81, 0x02, // two 16-bit values
        0x09, 0x38, // the wheel
        0x15, 0x81, 0x25, 0x7f, // -127 to 127
        0x75, 0x08, 0x95, 0x01, 0x81, 0x06, // one 8-bit relative value
    ];
    // The report a device sent: report ID 3, X 0x1234, Y 0x5678, wheel -1.
    let report = [0x03, 0x34, 0x12, 0x78, 0x56, 0xff];
    let locations: Vec<_> = report_field_locations(&report_descriptor, FieldKind::Input, Some(3))
        .collect::<Result<_, _>>()?;
    assert_eq!((locations[0].offset_bits(), locations[1].offset_bits()), (0, 32));

    let position: Vec<i64> = locations[0].values(&report)?.collect();
    assert_eq!(position, [0x1234, 0x5678]);
    let wheel: Vec<i64> = locations[1].values(&report)?.collect();
    assert_eq!(wheel, [-1]);
    Ok(())
}
```

```rust
use universal_serial_bus_host::descriptor::{BinaryObjectStoreDescriptor, DeviceCapability};
use universal_serial_bus_host::enumeration::Enumeration;
use universal_serial_bus_host::BinaryObjectStoreError;

fn main() -> Result<(), BinaryObjectStoreError> {
    // The plan reads the second configuration first.
    let _second = Enumeration::new(
        universal_serial_bus_host::descriptor::Speed::High,
        universal_serial_bus_host::device_state::BusAddress::new(5).unwrap(),
    )
    .with_configuration(1);

    // A BOS with a USB 2.0 extension (LPM) and a SuperSpeed capability.
    let bos = BinaryObjectStoreDescriptor::parse(&[
        5, 0x0f, 22, 0, 2,
        7, 0x10, 2, 2, 0, 0, 0,
        10, 0x10, 3, 0, 0x0e, 0, 1, 10, 32, 0,
    ])?;
    let mut capabilities = bos.capabilities();
    let Some(Ok(DeviceCapability::Usb20Extension(extension))) = capabilities.next() else {
        panic!("a USB 2.0 extension");
    };
    assert!(extension.supports_link_power_management());
    Ok(())
}
```

### A storage device's first class request

Wait one second after `SET_CONFIGURATION` before the first class request, as Linux's
`usb_storage` does. One drive on one host needed far less, but one drive is not enough
evidence to lower the advice for others
([the fixtures](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/tests/fixtures/README.md#where-the-probe-and-linux-differ)).
The crate keeps no time, so the host's own timer waits:

```rust
use universal_serial_bus_host::mass_storage::get_maximum_logical_unit;

fn main() {
    // `SET_CONFIGURATION` has completed, and the host's own timer has waited one second.
    let request = get_maximum_logical_unit(0);
    assert_eq!(request.to_le_bytes(), [0xa1, 0xfe, 0, 0, 0, 0, 1, 0]);
}
```

## What is proven

Ninety-two [Kani](https://github.com/model-checking/kani) harnesses. Each proof holds for every
input up to its bound. [docs/chapter-9-proofs.md](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/chapter-9-proofs.md) lists the fourteen about
chapter 9, and [docs/class-module-proofs.md](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/class-module-proofs.md) the other
seventy-eight.

What lies outside the proofs is in [docs/chapter-9-proofs.md](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/chapter-9-proofs.md#what-lies-outside-the-proofs).

## Building and testing

You need a Rust toolchain with `rustup` and a C linker (`cc`). Fuzzing also needs a C++ compiler, and
replaying a falsification patch needs `patch`.

```sh
cargo build
cargo test
cargo doc --no-deps --open   # builds the API documentation; it prints no warnings
rustup target add x86_64-unknown-none aarch64-unknown-none-softfloat riscv64imac-unknown-none-elf
cargo build --lib --target x86_64-unknown-none   # also aarch64-unknown-none-softfloat, riscv64imac-unknown-none-elf
```

A passing `cargo test` prints `test result: ok` four times: for the unit tests, the integration
tests in `tests/audio.rs` and `tests/real_devices.rs`, and the documentation tests. One test in
`tests/real_devices.rs` is ignored and waits for the adapter captures of issue #113. Without
`rustup target add`, the first bare-metal build stops with `can't find crate for core`.

### Running the proofs

The proofs need [Kani](https://github.com/model-checking/kani) 0.68.0. From the crate's directory:

```sh
cargo install --locked kani-verifier --version 0.68.0
cargo kani setup
cargo kani --harness verification::the_header_parsers_are_total --exact   # one harness, seconds
patch -p1 --no-backup-if-mismatch < falsifications/verification.the_header_parsers_are_total.patch
cargo kani --harness verification::the_header_parsers_are_total --exact   # now fails
git checkout -- src
cargo kani                                                                # all ninety-two
```

All ninety-two take about 50 to 55 minutes on one core of an idle Linux `x86_64` host; a run that
shared the host with another Kani job took 87 minutes. Cap them, as in
`systemd-run --user --scope -p MemoryMax=8G cargo kani`: the cgroup's peak, page cache included,
reached 7,051,931,648 bytes (6.6 GiB) in that run, so a smaller cap can fail on accounting alone.
[docs/running-the-proofs.md](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/running-the-proofs.md) says how to read a passing run's warnings.

### Fuzzing

Five cargo-fuzz targets in `fuzz/`, which the published package leaves out, reach what the proofs
bound. [fuzz/README.md](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/fuzz/README.md)
says what each target holds. They need cargo-fuzz and a nightly toolchain. From the repository root:

```sh
rustup toolchain install nightly --profile minimal
cargo install --locked cargo-fuzz
cargo +nightly fuzz run universal_serial_bus_host_configuration -- -max_total_time=60
```

`cargo +nightly fuzz list` names all five targets; run each the same way. The first run spends
about 20 seconds compiling, and each target starts from an empty corpus.

Without `-max_total_time` a target runs until it finds a crash or you stop it. Inputs go in
`fuzz/corpus/<target>/` and crashes in `fuzz/artifacts/<target>/`; git ignores both.

## Hardware evidence

Version 0.1.0-pre.3 ran on an Intel 200-series Platform Controller Hub (PCH)
Extensible Host Controller Interface (xHCI) controller, on 2026-12-09 (UTC). A host followed this
crate's enumeration plan for every device on a root port and behind a USB 2.0 hub. Each class
module's find function accepted a real device, and the exchanges that followed completed, except the
one under BUGS. `tests/fixtures` holds the descriptors with the Linux kernel's reading of the same
devices, and `tests/real_devices.rs` runs them. The captured configuration of the USB 2.0 hub
offers the multi-translator alternate setting, which `select_multiple_transaction_translators`
chooses.

Version 0.2.0 ran on an Intel 200-series PCH xHCI controller with a Realtek USB 3 hub
(`0bda:0411`), on 2026-12-28 (UTC). A host driver sent `set_hub_depth` to its `SuperSpeed`
function, brought up a port and read the device descriptor of a `SuperSpeed` flash drive
(`05dc:a838`) behind it, at boot and after each of two replugs. The log does not print
`SET_HUB_DEPTH`. The driver gives up on a hub whose request fails, so reaching the drive is the
evidence that the hub accepted it. Not shown: any exchange with a device behind a USB 3 hub past
its device descriptor, a warm reset or a `U3` suspend on a real port, a split-transaction failure
with its recovery, and real Ethernet.

Continuous integration runs the reference integration on QEMU's Enhanced Host Controller
Interface (EHCI) model, with no
[hub](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/reference-integration.md#its-limits).

## The reference integration

`scripts/reference-integration` runs `reference/usb_host_controller_qemu/`, which drives
QEMU's xHCI or, given `ehci`, its EHCI model; [details](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/reference-integration.md).

## BUGS

The list of what this crate leaves out is long, and a reader walks it to find one entry, so it
has a page of its own:
[docs/known-limits.md](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/known-limits.md).
That page also names the specifications each module follows.

## How it differs from embassy-usb and crab-usb

Read on 2026-12-08, against the versions named here.

`embassy-usb` 0.7.0 ships host support by default. It covers enumeration, hubs, human interface
devices with value extraction, serial ports, mass storage, audio, musical instruments, smart card
readers, printers, Ethernet adapters, game controllers and the vendor serial chips. For an Embassy user, or anyone who wants a
whole asynchronous stack, it is the better choice. `crab-usb` 0.12.1 is the full stack for
programs with an allocator. It has xHCI and EHCI drivers and a
common USB 2.0 core, and it needs `alloc`. It can also drive a device from user space through `libusb`.

This crate is for someone who writes their own controller driver and wants only the chapter 9
layer: `no_std`, no allocation, no `unsafe`, no input or output, and proofs. It does
less than either: its hub plan covers USB 2.0 ports and a USB 3 port's warm reset, and no real
USB 3 port has needed that reset in a recorded run. It decodes no strings during enumeration and reads a report's values
(`report_field_locations`, up to 32 bits each) but not their meaning. BUGS has
the rest, and
[docs/compared-crates.toml](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/compared-crates.toml) dates each version read.

## Minimum Rust version

1.85, the first release with edition 2024. Rust 1.84 and older stop before compiling anything,
at the manifest, with ``feature `edition2024` is required``. To check the minimum version, install
that toolchain and its bare-metal target, then test and build with it:

```sh
rustup toolchain install 1.85 --profile minimal --target x86_64-unknown-none
cargo +1.85 test
cargo +1.85 build --lib --target x86_64-unknown-none
```

## License

Licensed under either of the MIT license ([LICENSE-MIT](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/LICENSE-MIT)) or the Apache License,
Version 2.0 ([LICENSE-APACHE](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/LICENSE-APACHE)), at your option.
