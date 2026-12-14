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
  difference of two reports as an iterator of press and release events in HID usages. `evdev_code`
  maps a usage to an evdev key code, the `KEY_*` numbers of FreeBSD's
  `sys/dev/evdev/input-event-codes.h`.
- `boot_mouse`, a mouse that speaks the HID boot protocol. It finds the mouse's interrupt `IN`
  endpoint on the configuration walk (`find_boot_mouse`) and refuses with its own error,
  `BootMouseError`. It parses the boot report of at least three bytes: the buttons, then the moves
  along X and Y as signed bytes (`boot_mouse::BootReport`). A host configures it with the keyboard
  module's `set_boot_protocol` and `set_idle_forever`, which build the same requests for any boot
  interface.
- `hub`, a USB 2.0 or USB 3 hub. It parses both hub descriptors, `HubDescriptor` and
  `SuperSpeedHubDescriptor`: the port count, how the hub switches power and reports over-current,
  how long a port takes to power up, and which ports hold a device the user cannot remove. It
  builds the class requests as functions, including `get_hub_descriptor`, `get_super_speed_hub_descriptor`,
  `get_port_status`, `set_hub_depth`, `set_port_reset`, `set_port_link_state`,
  `set_port_warm_reset` and the change clears. It parses the hub's and a port's status and
  change bits (`HubStatus`, `PortStatus`, `SuperSpeedPortStatus` with its `LinkState`), and reads
  the status change bitmap the hub's interrupt endpoint sends. `find_hub` finds that endpoint.
  `PortConnection` brings one port from a connection to a device at address 0: it debounces,
  warm-resets a USB 3 link that needs it, resets, and waits for the device to recover. Its
  refusals are `HubError`, `StatusReplyError`, `StatusChangeBitmapError` and
  `PortConnectionError`.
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
  with NCM's transfer blocks.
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
    BootKeyboardError, BootReport, KeyAction, changes, evdev_code, find_boot_keyboard,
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
    assert_eq!((keyboard.configuration(), keyboard.interface(), keyboard.endpoint()), (1, 0, 0x81));

    // Shift and `h` arrive in one report: `changes` delivers the shift press first. A phantom
    // report parses to `None`, and a driver skips it.
    let before = BootReport::RELEASED;
    if let Some(after) = BootReport::parse(&[0x02, 0, 0x0b, 0, 0, 0, 0, 0]) {
        let seen: Vec<(u8, KeyAction)> = changes(&before, &after)
            .map(|change| (change.usage(), change.action()))
            .collect();
        assert_eq!(seen, [(0xe1, KeyAction::Press), (0x0b, KeyAction::Press)]);
        assert_eq!(evdev_code(0xe1), Some(42)); // KEY_LEFTSHIFT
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
    HubDescriptor, PortChange, PortStatus, StatusChange, clear_port_change, get_port_status,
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
    let status = PortStatus::parse(&[0x01, 0x01, 0x01, 0x00])?;
    assert!(status.is_connected() && status.has_changed(PortChange::Connection));

    // Acknowledge the change, then reset the port so the device answers at address 0.
    // `PortConnection::after_status_change(port)` carries out these steps, with the debounce and the waits.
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
`usb_storage` does. The crate keeps no time, so the host's own timer waits:

```rust
use universal_serial_bus_host::mass_storage::get_maximum_logical_unit;

fn main() {
    // `SET_CONFIGURATION` has completed, and the host's own timer has waited one second.
    let request = get_maximum_logical_unit(0);
    assert_eq!(request.to_le_bytes(), [0xa1, 0xfe, 0, 0, 0, 0, 1, 0]);
}
```

## What is proven

Eighty-two [Kani](https://github.com/model-checking/kani) harnesses. Each proof holds for every
input up to its bound. [docs/chapter-9-proofs.md](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/chapter-9-proofs.md) lists the fourteen about
chapter 9, and [docs/class-module-proofs.md](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/class-module-proofs.md) the other
sixty-eight.

What lies outside the proofs is in [docs/chapter-9-proofs.md](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/chapter-9-proofs.md#what-lies-outside-the-proofs).

The usage table of `evdev_code` takes its usages and names from the USB Implementers Forum's
HID Usage Tables 1.5 and its numbers from the `KEY_*` names of FreeBSD's `input-event-codes.h`. It
copies no driver text. A unit test cross-checks it against Linux's `hid_keyboard[]`: 140 of 144 rows
agree. `evdev_code` lists six things the sources leave open and how this crate chose them.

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

A passing `cargo test` prints `test result: ok` three times: for the unit tests, the real-device
tests in `tests/real_devices.rs` and documentation tests. Without `rustup target add`, the first
bare-metal build stops with `can't find crate for core`.

### Running the proofs

The proofs need [Kani](https://github.com/model-checking/kani) 0.68.0. From the crate's directory:

```sh
cargo install --locked kani-verifier --version 0.68.0
cargo kani setup
cargo kani --harness verification::the_header_parsers_are_total --exact   # one harness, seconds
patch -p1 --no-backup-if-mismatch < falsifications/verification.the_header_parsers_are_total.patch
cargo kani --harness verification::the_header_parsers_are_total --exact   # now fails
git checkout -- src
cargo kani                                                                # all eighty-two
```

All eighty-two take about 50 to 55 minutes on one core of a Linux `x86_64` host and peak near 4
gigabytes of memory, so cap them, as in `systemd-run --user --scope -p MemoryMax=8G cargo kani`.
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

`cargo +nightly fuzz list` names all four targets; run each the same way. The first run spends
about 20 seconds compiling, and each target starts from an empty corpus.

Without `-max_total_time` a target runs until it finds a crash or you stop it. Inputs go in
`fuzz/corpus/<target>/` and crashes in `fuzz/artifacts/<target>/`; git ignores both.

## Hardware evidence

Version 0.1.0-pre.3 ran on a machine with an Intel 200-series Platform Controller Hub (PCH)
Extensible Host Controller Interface (xHCI) controller, on 2026-12-09 (UTC). A host followed this
crate's enumeration plan for every device on a root port and behind a USB 2.0 hub. Each class
module's find function accepted a real device, and the exchanges that followed completed, except the
one under BUGS. `tests/fixtures` holds the descriptors with the Linux kernel's reading of the same
devices, and `tests/real_devices.rs` runs them. The captured configuration of the USB 2.0 hub
offers the multi-translator alternate setting, which `select_multiple_transaction_translators`
chooses. Not shown: a USB 3 hub in a live run, a device behind one, `set_hub_depth` to a real hub, a
split-transaction failure with its recovery, and real Ethernet.

**Emulated (QEMU).** The reference integration also runs under QEMU's controllers in continuous
integration: `qemu-xhci` with a hub and the keyboard behind it, and `ich9-usb-ehci1` with a
high-speed keyboard on the root port (2026-12-14, commit `14473c4` claiming the lane; the EHCI
run's evidence is in that lane's pull request). Stock QEMU has no high-speed hub, so the EHCI run
exercises the shared walk, enumeration and keyboard path on a second controller family but not the
hub or split-transaction path; see BUGS.

## The reference integration

`scripts/reference-integration` runs `reference/xhci_qemu/`, which drives QEMU's
Extensible Host Controller Interface (xHCI) or Enhanced Host Controller Interface (EHCI);
[details](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/reference-integration.md).

## BUGS

- The reference integration has [limits](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/reference-integration.md#its-limits).
  The EHCI run under QEMU attaches a high-speed keyboard directly to the root port: stock QEMU's
  `usb-hub` is full-speed only and cannot attach to an EHCI port, and upstream's high-speed hub
  patch was never merged, so the EHCI run does not exercise hub traversal or split transactions.
  The adapter programs both; proving them needs a high-speed hub QEMU does not ship.
- Nine device classes: boot keyboard, boot mouse, hub, mass storage, human interface device,
  serial port, audio, vendor serial and Ethernet.
- Enumeration reads one configuration per plan (`with_configuration`, then
  `read_configuration`). It checks the configuration's length and header but does not walk beneath
  it. A `find_` function stops at its match, so walk the rest with `ConfigurationWalk`. Strings are
  read in the first language and not decoded; `StringDescriptor::decode_utf16` does. The BOS is
  never requested; `BinaryObjectStoreDescriptor::parse` reads one the caller fetched.
- Descriptors without a class module: only the audio module chooses a function by its interface
  association, and no module programs a burst from a companion. The BOS reads the USB
  2.0 extension and `SuperSpeed` capability; other capabilities arrive whole as
  `DeviceCapability::Other`, and `SuperSpeedPlus` has no typed reader.
- Device states without timing: `device_state` takes a request as an event only once the device
  has acknowledged it, and does not check a `SET_CONFIGURATION` value against the device's
  configuration descriptors. It does not wait out reset recovery or the settle time after
  `SET_ADDRESS`, and models no device detached from its port: a caller drops the state then.
- Hubs, read but not driven on hardware: `HubDescriptor::parse` still refuses the USB 3
  descriptor, which `SuperSpeedHubDescriptor` reads, and no run has brought a USB 3 port up. No
  test has sent `set_hub_depth` to a real hub. The hub module builds the transaction translator's
  buffer clear, reset and debug-state requests, and `select_multiple_transaction_translators`
  chooses one translator per port, but it builds no `STOP_TT` and schedules no split transaction.
  It reads no `PortPwrCtrlMask`, builds neither the port test nor the port indicator request, and
  leaves power budgeting to the host. `PortConnection` clears every change bit it reads, but
  reports a change other than a connection change only when no connection change came with it,
  and only in `PortProgress`. It clears a change that comes during a debounce or reset, such as an
  over-current, unreported. It repowers, suspends and resumes no port. The specification sets no
  limit on a debounce or reset, so the plan's limits are its own: ten debounce intervals, the 500
  milliseconds OpenBSD's `usbd_reset_port` gives a reset, and 1000 for a warm reset. The plan
  resets a port without end when its connection changes during every reset. `PortStatus::parse`
  refuses bit 5, the L1 sleep state of the Link Power Management addendum.
- Boot protocol only: `find_boot_keyboard` finds a keyboard by its interface triple (class 3,
  subclass 1, protocol 1), parses no HID report descriptor (`human_interface_device` reads one), and
  refuses a device with no boot interface as `BootKeyboardError::NoBootKeyboard`.
- One keyboard: `find_boot_keyboard` answers the first endpoint, in the order the device sent
  them, that is interrupt `IN`, numbered above 0, at least eight bytes wide and beneath a boot
  keyboard interface at alternate setting 0. It passes over any that lacks one. A keyboard offered
  only at another alternate setting is not found (`BootKeyboardError::NoBootKeyboard`). It
  answers one keyboard, never a second; the proof of two interfaces covers only how the match
  moves from one interface to the next.
- No key repeat: a boot keyboard reports state, and repeat is the caller's.
- No lock state: the caller keeps it and sends `set_lights` over the control pipe, not an
  interrupt `OUT` endpoint. No `GET_REPORT` reads the lights back.

- Boot mouse only: `find_boot_mouse` finds a mouse by its interface triple (class 3, subclass 1,
  protocol 2) at alternate setting 0, as `find_boot_keyboard` finds a keyboard. A device with no
  boot mouse interface, a tablet among them, is refused as `BootMouseError::NoBootMouse`.
  `boot_mouse::BootReport` reads the three bytes the boot protocol promises. A wheel, and buttons
  past the third, are the device's own bytes and bits, which the caller reads from the buffer
  itself.
- `GET_MAX_LUN` straight after `SET_CONFIGURATION` timed out in 5 seconds on the Ultra flash
  drive (`0781:556c`) in five boots, and answered `Ok(LogicalUnit(0))`, then passed the inquiry,
  in one boot that waited one second first, as Linux's `usb_storage` does (`delay_use`). With
  `delay_use` at 0, Linux sent it 2.3 ms after `SET_CONFIGURATION` completed and the drive answered
  in 70 microseconds. Whether the failure is the device's or the host's, and what wait suffices, is
  not established
  ([extensible_host_controller_interface#57](https://github.com/partsfoundry/extensible_host_controller_interface/issues/57)).
- Bulk-only transport only: `find_mass_storage` finds an interface of class 8 and protocol 0x50
  at alternate setting 0. A device that offers only the USB Attached SCSI protocol, or the older
  control, bulk and interrupt transport, is refused as `MassStorageError::NoBulkOnlyInterface`.
- Report values, not their meaning: `report_field_locations` lays out one report at a time, and
  `values` reads up to 32 bits per value without checking the logical range. Usage, unit and
  physical range are the caller's. The parser refuses a `Delimiter`, a long item and a reserved
  type or tag (which OpenBSD's `hid.c` reads past). It bounds nesting at 16 collections and saved
  state at 4. A field takes any number of usages, each range on one page, minimum first, ending no
  lower than it starts.
- A serial port only: `find_abstract_control_model` takes class 2, subclass 2 and protocols 0 to
  6, with the header functional descriptor first and the data interface after the communications
  interface. It refuses network functions and vendor serial chips. Of the notifications, it reads
  only `SERIAL_STATE`, and refuses one that sets a reserved bit, where Linux reads the bits it
  knows.
- Audio descriptors, not audio: the module selects no alternate setting, reads no sample, and
  reads only Type I formats, pulse-code modulation (PCM).
  [docs/audio.md](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/audio.md)
  has the bounds.
- The transport, not the commands: the crate runs a command's transaction and reads no SCSI. A
  port reset after a failed recovery is the caller's.
- Vendor serial: published ids only; no FT8U232AM, `CH34x` break or 1.5 stop bits; no
  fixture yet ([#113](https://github.com/partsfoundry/universal_serial_bus_host/issues/113)).
- Ethernet: one function, control at alternate setting 0, one pointer per built block, no NCM
  command but `GET_NTB_PARAMETERS`, no `SET_INTERFACE`, no split notification.

References: the USB 2.0 and 3.2 specifications for descriptors and requests, and the HID
1.11 specification and Usage Tables 1.5 for the boot keyboard, boot mouse and any human
interface device. The hub module follows chapter 11 of USB 2.0; its unit tests replay a session
captured from QEMU's `usb-hub`. Mass storage follows the Mass Storage Class Specification Overview
1.4 and Bulk-Only Transport 1.0. The serial port follows CDC 1.2 and its subclass specification for
public switched telephone network (PSTN) devices 1.2. Audio follows USB Audio Device
Class 1.0 and 2.0. Vendor serial follows Future Technology Devices International (FTDI)
AN232B-05, Silicon Labs AN205 and the CH341 datasheet.

## How it differs from embassy-usb and crab-usb

Read on 2026-12-08, against the versions named here.

`embassy-usb` 0.7.0 ships host support by default. It covers enumeration, hubs, human interface
devices with value extraction, serial ports, mass storage, audio, musical instruments, smart card
readers, printers, Ethernet adapters, game controllers and the vendor serial chips. For an Embassy user, or anyone who wants a
whole asynchronous stack, it is the better choice. `crab-usb` 0.12.1 is the full stack for
programs with an allocator. It has drivers for the Extensible Host Controller Interface (xHCI), the Enhanced Host Controller Interface (EHCI) and a
common USB 2.0 core, and it needs `alloc`. It can also drive a device from user space through `libusb`.

This crate is for someone who writes their own controller driver and wants only the chapter 9
layer: `no_std`, no allocation, no `unsafe`, no input or output, and proofs. It does
less than either: its hub plan covers USB 2.0 ports and a USB 3 port's warm reset, with no live
run on a USB 3 hub. It decodes no strings during enumeration and reads a report's values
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
