# Changelog

Dates are UTC. One line per release, what changed and why, so a reader of the diff has the
sentence beside it.

## Unreleased

- `ethernet_device` reads an Ethernet control model (ECM) or network control model (NCM) function.
  `find_ethernet_device` matches its interfaces and the alternate setting that holds the bulk pair,
  `set_ethernet_packet_filter` builds the class request, `NetworkConnection` and
  `ConnectionSpeedChange` read the notifications, and `ethernet_device::ntb16` reads and builds
  NCM's 16-bit transfer blocks. The reader takes a frame wherever the device placed it, before
  its datagram pointer as Linux's gadget sends or after it, and refuses one in the header or over a
  pointer. `build_ntb16` places the pointer and each frame where a `BlockLayout`, the device's
  `GET_NTB_PARAMETERS` divisor, remainder and alignment, asks. Two captures, a Huawei E3372 in ECM mode and a Google Pixel 6a in
  NCM mode, join `tests/fixtures`.
- `hub` builds the transaction translator's requests. `clear_transaction_translator_buffer` clears the buffer of one
  bulk or control endpoint after a split transaction failed, with Universal Serial Bus (USB) 2.0
  Table 11-18's fields.
  `reset_transaction_translator` returns a translator to its configured state, and `get_transaction_translator_state` asks for its debug
  state after `STOP_TT`. `select_multiple_transaction_translators` returns the `SET_INTERFACE` that
  selects one translator per port when the hub offers it. Each doc comment says when a host sends
  the request, and a test checks the request sequence a host sends after a failed split control transfer.
- Two Kani harnesses prove the three builders place every field at its specified bits, each with a
  falsification patch. The crate has thirty-eight harnesses.

## 0.1.0 (2026-12-10)

- First release. The host side of Universal Serial Bus (USB) chapter 9 as pure computation, with
  `no_std`, no allocator, no `unsafe` code and no dependencies. It touches no hardware: the caller
  performs every transfer and keeps every timer.
- `descriptor` parses the device descriptor, the configuration header, and the interface,
  endpoint and string descriptors. `Descriptors` walks a configuration one descriptor at a time
  and `ConfigurationWalk` one typed descriptor at a time, pairing each endpoint with its
  interface. The walk reads exactly `wTotalLength` bytes and refuses a short or cut configuration
  as a `DescriptorError`, which implements `Display` and `core::error::Error`.
  `control_packet_size_code` reads the control packet size from the first eight bytes.
- `request` builds chapter 9's setup packets from a typed `RequestType`, turns each into its eight
  wire bytes and back, and reads the `GET_STATUS` replies as `DeviceStatus` and `EndpointStatus`.
- `device_state` models the six device states of chapter 9 from the host side, and
  `DeviceState::transition` refuses every event chapter 9 forbids or leaves unspecified.
- `enumeration` is the plan a host follows to enumerate any device, on a root port or behind a
  hub. `Enumeration` builds each control transfer, checks each reply, and ends in an
  `EnumeratedDevice` or an `EnumerationError` that names the step. A host controller that sends
  `SET_ADDRESS` itself reports the address it chose with `note_bus_address_assigned`.
- Six class modules, one per device class.
  - `boot_keyboard`: the boot report, its key changes, the lights and an evdev key code table.
  - `boot_mouse`: the boot report's buttons and moves.
  - `hub`: the USB 2.0 hub descriptor, port status, the status change bitmap and `set_hub_depth`
    for a USB 3 hub. `PortConnection` brings a port from a connection to a device at address 0 on
    chapter 11's timing.
  - `mass_storage`: the bulk-only transport. `BulkOnlyTransaction` runs one command from wrapper
    to status, with the stall clears and reset recovery.
  - `human_interface_device`: any human interface device and its report descriptor, with each
    field's usages read in item order.
  - `communications_device`: a serial port on the abstract control model.
- Every count of bytes names its quantity before `_bytes` (`maximum_packet_size_bytes`,
  `received_length_bytes`). A struct read from a device keeps its fields private behind `const fn`
  accessors, and the structs a caller builds to send keep public fields. The errors and the types
  a later release may extend are non-exhaustive.
- Thirty-six Kani harnesses prove the parsers, the walk, the enumeration plan, the device states and
  each class module's match and readers total, each with a falsification patch. Three cargo-fuzz
  targets run weekly. The tests read QEMU's devices, captured from a Linux guest, and the
  descriptors ten real devices sent, beside the Linux kernel's reading of each.

## BUGS

- The template's lag check guards the CI pin, not this file; a change that matters to a user of
  the crate belongs in a release line here.
