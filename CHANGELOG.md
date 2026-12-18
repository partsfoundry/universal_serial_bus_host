# Changelog

Dates are UTC. One line per release, what changed and why, so a reader of the diff has the
sentence beside it.

## Unreleased

- **Breaking**, for 0.2.0. The names round on #159 renames 62 public names and the
  `ethernet_device::transfer_block16` module. Byte counts and byte offsets carry `_bytes` with their
  quantity (`SetupPacket::length_bytes`, `Item::offset_bytes`, `Action::TransferData::length_bytes`,
  the `total_length_bytes` accessors). The accessor for `bConfigurationValue` is
  `configuration_value` on all twelve types that return it. The device descriptor's ids are
  `vendor_id` and `product_id`. The transfer block family spells its bit width
  (`TransferBlock16Bit`, `TRANSFER_HEADER_16_BIT_BYTES`, the `transfer_block_16_bit` module).
  Future Technology Devices International (FTDI)'s software handshake selector is
  `SOFTWARE_FLOW_CONTROL_HANDSHAKE`, and `ch34x`'s status accessor is `line_bits`.
- **Breaking**, for 0.2.0. `boot_keyboard::evdev_code` is removed, with its table mapping Human
  Interface Device (HID) usages to Linux's evdev key codes. The crate's keyboard vocabulary is
  HID usages, which `changes` returns; a consumer that speaks Linux's evdev interface owns the
  translation. `BootKeyboard::configuration` becomes `configuration_value` in the bullet above.
- **Breaking**, for 0.2.0. The port surface is one type per speed. `hub::PortStatus` is
  `hub::HighSpeedPort`, `hub::SuperSpeedPortStatus` is `hub::SuperSpeedPort`, and `hub::Port`
  carries the four questions both answer, so `is_connected`, `is_enabled`, `is_over_current`,
  `is_resetting` and `status_word` need it in scope; every inherent form of the five stays, and
  no accessor is removed. `hub::HubError::SuperSpeedHub` is gone: `hub::parse_hub_descriptor(speed,
  bytes)` reads a descriptor of either generation as `hub::HubDescriptors`, and a speed this
  release does not read is refused as `hub::HubError::UnknownSpeed`. The plan splits with them:
  `hub::PortConnection` is `hub::HighSpeedPortConnection` for a Universal Serial Bus (USB) 2.0 port
  and `hub::SuperSpeedPortConnection` for a USB 3 port. `PortConnection::new` and
  `PortConnection::after_status_change` are `HighSpeedPortConnection::new` and
  `HighSpeedPortConnection::after_status_change`; `PortConnection::new_super_speed` and
  `PortConnection::after_status_change_super_speed` are `SuperSpeedPortConnection::new` and
  `SuperSpeedPortConnection::after_status_change`. The split removes
  `PortConnection::is_super_speed` with no replacement: the type is the family, and a host with
  both writes one enum over the two plan types and one loop, which `hub::HighSpeedPortProgress`
  and `hub::SuperSpeedPortProgress` make exhaustive. `PortConnection::action` is no longer a
  `const fn`. `hub::PortProgress` is `hub::HighSpeedPortProgress`, and
  `hub::PortProgress::SuperSpeedOtherChange` is `hub::SuperSpeedPortProgress::OtherChange`, which
  carries a `SuperSpeedPort`. `hub::PortPlan` is the sealed trait that writes the four steps both
  families perform once, and `hub::PortStatusLayout` is the seam each port type implements for it.
- **Breaking**, for 0.2.0. The USB 3 hub descriptor's capabilities word reads through
  `hub::SuperSpeedPowerSwitching` instead of `hub::PowerSwitching`: `Ganged` for
  `wHubCharacteristics` bits 1:0 equal to `00`, `Individual` for `01`, and no variant for the
  reserved `1X`. `SuperSpeedHubDescriptor::power_switching` returns
  `Option<SuperSpeedPowerSwitching>`, answering `None` for `1X`, and the name
  `SuperSpeedPowerSwitching` is provisional until the names round ratifies it.
  `SuperSpeedHubDescriptor::characteristics` and `::header_decode_latency_code` keep the bytes the
  hub sent, including reserved bits 15:5 and a `bHubHdrDecLat` above `0x0A`.
- **Addition**, for 0.2.0. `ethernet_device::StationMacAddress` reads a function's six-byte
  station address from its `iMACAddress` string, and `EthernetDevice::station_mac_address` answers
  it for a device the match found. `StationMacAddressError` refuses a string of another length, a
  code unit that is not a hexadecimal digit, and a device that names no string. The names are
  provisional until the names round ratifies them.
- **Addition**, for 0.2.0. `ethernet_device::EthernetLink` folds the Ethernet control model (ECM)
  and network control model (NCM) notifications into the connected flag and the two rates.
  `NETWORK_CONNECTION` sets the connection and clears the rates on a disconnect.
  `CONNECTION_SPEED_CHANGE` sets both rates without changing the connection. The type is local to
  this crate, which keeps its empty dependency list, and the names are provisional until the names
  round ratifies them.
- **Addition**, for 0.2.0. `ethernet_device::PacketFilter` is the accepted-frame bitmap of ECM 1.2
  section 6.2.4, with `PacketType`, six typed methods and `PacketFilterError` refusing reserved
  bits; `set_packet_filter` builds the same request as `set_ethernet_packet_filter`, which stays.
  The names are provisional until the names round ratifies them.
- **Addition**, for 0.2.0. `hub::find_super_speed_hub` matches a `SuperSpeed` hub's status change
  endpoint from a device descriptor and a configuration. It answers `hub::HubError::NoHub` for a
  device that is not class 9 subclass 0, and `hub::HubError::NotSuperSpeedHub { protocol }` for a
  hub whose `bDeviceProtocol` is not 3. `hub::PROTOCOL_SUPER_SPEED_HUB` names that `bDeviceProtocol`
  value. `hub::Hub::protocol` reads the interface protocol, which is 0 on a `SuperSpeed` function,
  the same value `hub::PROTOCOL_FULL_SPEED_HUB` carries, so it names nothing there and
  `find_super_speed_hub` is how a caller knows. The names `PROTOCOL_SUPER_SPEED_HUB`,
  `find_super_speed_hub` and `HubError::NotSuperSpeedHub` are provisional until the names round on
  #95 ratifies them.
- **Breaking**, for 0.2.0. `hub::set_port_link_state` returns `Option<SetupPacket>`: `Some` for
  the link state values 0, 1, 2, 3, 4, 5 and 10 that `SetPortFeature(PORT_LINK_STATE)` can set,
  and `None` for `LinkState::Inactive`, `Polling`, `Recovery`, `HotReset` and `Loopback`, which
  the request cannot set (USB 3.2 section 10.16.2.10).
- **Addition**, for 0.2.0. `hub::power_on_all_super_speed_ports` builds the
  `SetPortFeature(PORT_POWER)` request for each port of a USB 3 hub descriptor, as
  `hub::power_on_all_ports` does for a USB 2.0 hub. The name `power_on_all_super_speed_ports` is
  provisional until the names round on #95 ratifies it.

## 0.1.1 (2026-12-15)

- The `mass_storage` documentation and the README tell a host to wait one second after
  `SET_CONFIGURATION` before the first class request, as Linux's `usb_storage` does, and note
  that OpenBSD sends at once. Prose only: the crate exports no delay.
- `human_interface_device::report_field_locations` gives each field of one report its bit
  offset, per report kind and `Report ID`, from `main_items`, and `ReportFieldLocation::values`
  reads the field's values from a report, signed or unsigned by its logical minimum. It refuses a
  field wider than 32 bits, a report too short for the field, and a numbered report whose first
  byte is another ID, as `ReportValueError`. The BSD and Linux names `hid_locate`,
  `hid_location`, `hid_get_data` and `hid_field_extract` are documentation aliases.
- `reference/usb_host_controller_qemu/`: a runnable reference integration with a real host
  controller. It drives QEMU's Extensible Host Controller Interface (xHCI) controller through the
  enumeration plan, the hub port plan and the boot keyboard module, and
  `scripts/reference-integration` runs it in continuous integration. The adapter crate keeps the
  controller dependency; the published package keeps none.
- `hub` builds the transaction translator's requests. `clear_transaction_translator_buffer`
  clears the buffer of one bulk or control endpoint after a split transaction failed, with
  Universal Serial Bus (USB) 2.0 Table 11-18's fields. `reset_transaction_translator` returns a
  translator to its configured state, and `get_transaction_translator_state` asks for its debug
  state after `STOP_TT`. `select_multiple_transaction_translators` returns the `SET_INTERFACE` that
  selects one translator per port when the hub offers it. Each doc comment says when a host sends
  the request, and a test checks the request sequence a host sends after a failed split control
  transfer.
- Two Kani harnesses prove the three builders place every field at its specified bits, each with a
  falsification patch.
- A Kani harness proves the value `ReportFieldLocation::values` reads for a one-value field equals
  the value read one bit at a time, at every shift and every width up to 32 bits, with or without a
  report ID byte. It carries a falsification patch.
- A Kani harness proves, for a field of up to eight values in nine bytes of report data, that every
  value equals the value read one bit at a time at `offset_bits + i * report_size_bits`. Each step
  leaves the reader as if started at the next index, so the result holds by induction. A
  falsification patch steps by whole bytes.
- `hub` reads the USB 3 hub descriptor as `SuperSpeedHubDescriptor` and a USB 3 port's status and
  changes as `SuperSpeedPortStatus`, with its `LinkState`. It builds `SET_PORT_LINK_STATE` and the
  warm reset, and `PortConnection` brings a USB 3 port up after the warm reset a broken link needs.
  It reads the bits by the USB 3.2 tables, so a USB 3 port has no enable or suspend change. A
  reply that sets `wPortChange` bit 1 or 2, `wPortStatus` bit 2, a nonzero `PORT_SPEED` or a
  reserved link state (12 to 15) is refused.
  The captured USB 3 hub descriptor is now read by its parser. No live run has used the plan. Two
  Kani harnesses, each with a falsification patch, prove the USB 3 parsers total and the USB 3 port
  step in bounds.
- `vendor_serial` adds a module for each of the three vendor families most serial adapters use:
  `ftdi`, `cp210x` and `ch34x`. Each `find` matches a class `0xff` interface with a bulk pair by
  vendor and product id. The `ftdi` requests name the port and place the divisor's high bits by
  part, as FreeBSD and Linux do, and refuse a rate below 184 bits per second. Each builds its
  family's requests for the baud rate, data bits, parity, stop bits and flow control, and reads the
  status bytes its chip reports the modem lines in. `Family::of` names a family, and `LineSettings`
  holds the line all three take. Names spell out what the vendors abbreviate, with the vendor's
  name as an alias: `FlowControl::RequestToSendClearToSend`, `cp210x::INTERFACE_ENABLE`,
  `reached_bits_per_second` and `xon_limit_characters`. Fourteen Kani harnesses prove the
  arithmetic, the encodings, the matches and the readers total. No
  adapter of these families has been on the bench, so no fixture captures one yet (#113).
- `ethernet_device` reads an Ethernet control model (ECM) or network control model (NCM) function.
  `find_ethernet_device` matches its interfaces and the alternate setting that holds the bulk pair,
  and `set_ethernet_packet_filter` builds the class request. `NetworkConnection` and
  `ConnectionSpeedChange` read the notifications, and `notifications` reads each of several in one
  transfer. `get_transfer_block_parameters` and `TransferBlockParameters` ask for and read NCM's
  block sizes and layouts, and `ethernet_device::transfer_block16` reads and builds NCM's 16-bit
  transfer blocks. The reader takes a frame wherever the device placed it,
  before its datagram pointer as Linux's gadget sends or after it, and refuses one in the header or
  over a pointer. `build_transfer_block16` places the pointer and each frame where a `BlockLayout`,
  the device's `GET_NTB_PARAMETERS` divisor, remainder and alignment, asks. Two descriptor sets
  transcribed from `lsusb -v` listings, a Huawei E3372 in ECM mode and a Google Pixel 6a in NCM
  mode, join `tests/fixtures/transcribed` as extra tests labeled as transcribed. Neither came
  from a device, and neither counts as a real fixture.
- `ethernet_device` reads every field of the Ethernet networking and NCM functional descriptors as
  `EthernetNetworkingDescriptor` and `NetworkControlModelDescriptor`. The fields are the media
  access control (MAC) address string index, the statistics bitmap, `wMaxSegmentSize`, the
  multicast filter count and hashing bit, the power management filter count, and the NCM release
  and capabilities. A descriptor shorter than its declared length is refused. The module names
  every class request of ECM 1.2 table 6 and NCM 1.0 table 7-2, and the 29 statistic selectors of
  ECM 1.2 table 9. It builds the requests whose value fits the setup packet. They are
  `GET_ETHERNET_STATISTIC` and the NCM network address, transfer block format, input size,
  maximum datagram size and cyclic redundancy check (CRC) mode requests. No device has answered
  any of them.
- Twelve Kani harnesses, each with a falsification patch, prove the Ethernet match, both
  notification parsers, and the walk over a transfer's notifications. They also prove the transfer
  block parameters reader, both functional descriptor readers, the named requests' layout, the
  transfer header, the block reader, the overlap walk and the builder.
- `audio`: a Universal Serial Bus (USB) audio function, from the USB Audio Device Class version 1.0 and 2.0. `find_audio_function`
  matches the control interface and the streaming interfaces its header collects, or the function's
  interface association, and returns its terminals, units and streaming alternate settings with
  their formats and isochronous endpoints. Each class-specific descriptor has a parser, from the
  control header to the clock selector. It builds the requests that set the sampling frequency
  (three bytes to an endpoint in version 1.0, four to a clock source in version 2.0) and read and
  set mute and volume. A unit or clock request is addressed to an `Entity`: its ID and its control
  interface, in the high and low bytes of `wIndex`. Version 2.0 reads with `CUR` (0x01).
- Twelve Kani harnesses prove the audio descriptor parsers and requests total, each with a
  falsification patch, and a fuzz target covers the class-specific descriptors. The fixtures
  hold a version 1.0 microphone read from the device and a version 2.0 digital-to-analog converter
  transcribed from a published enumeration.
- `descriptor` reads an interface association and groups the interfaces it covers
  (`InterfaceAssociationDescriptor`, `interfaces_in_association`), and reads a `SuperSpeed`
  endpoint companion (`SuperSpeedEndpointCompanionDescriptor`), with its bulk stream count and its
  isochronous `Mult`. `ConfigurationWalk` yields both, pairing a companion only with the endpoint
  descriptor immediately before it.
- Changed for a 0.1.0 caller: `ConfigurationWalk` yields an interface association and a paired
  companion as `WalkedDescriptor::InterfaceAssociation` and `WalkedDescriptor::EndpointCompanion`,
  not as `WalkedDescriptor::Other`, so a caller that looked for them in `Other` finds them in the
  new variants. A companion that does not immediately follow an endpoint still comes as `Other`.
- Changed for a 0.1.0 caller: `Descriptors` and `ConfigurationWalk` refuse an interface
  association shorter than 8 bytes and a companion shorter than 6 as `DescriptorError::Malformed`,
  where 0.1.0 yielded them; a walk ends at the refusal.
- `descriptor` reads a binary object store (BOS) and its device capability descriptors
  (`BinaryObjectStoreDescriptor`, `DeviceCapabilities`). Typed readers cover the Universal Serial
  Bus (USB) 2.0 extension's link power management (bit 1) and the `SuperSpeed` capability's
  latency tolerance messaging, speeds (bits 0 to 3 of `wSpeedsSupported`), lowest fully functional
  speed and exit latencies. A BOS refusal is a `BinaryObjectStoreError`.
- `enumeration` reads the configuration the caller chooses first
  (`Enumeration::with_configuration`), refuses an index the device descriptor does not count, and
  reads each further configuration at the device's address with a two-transfer plan
  (`EnumeratedDevice::read_configuration`).
- Three Kani harnesses prove the interface association parser, the companion parser and the BOS
  parser with its capability walk total, each with a falsification patch, and the crate has
  eighty-two harnesses.
- `SetupPacket::get_descriptor`, `SetupPacket::get_string_descriptor`,
  `human_interface_device::get_report_descriptor` and `hub::get_hub_descriptor` call their
  `wLength` parameter `length_bytes`, as `hub::get_transaction_translator_state` does. A
  parameter's name is not part of a Rust function's interface, so no caller changes.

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
