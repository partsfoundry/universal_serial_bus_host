# What this crate does not do

The list is long enough that a reader walks it to find one entry, so it lives here and the
README links to it. Each entry names the module, the type or the plan it bounds.

- The reference integration has [limits](https://github.com/partsfoundry/universal_serial_bus_host/blob/main/docs/reference-integration.md#its-limits).
- Nine device classes: boot keyboard, boot mouse, hub, mass storage, human interface device,
  serial port, audio, vendor serial and Ethernet.
- Enumeration reads one configuration per plan (`with_configuration`, then
  `read_configuration`). It checks the configuration's length and header but does not walk beneath
  it. A `find_` function stops at its match, so walk the rest with `ConfigurationWalk`. It reads a
  string in the first language and decodes none of it; `StringDescriptor::decode_utf16` does. It
  never requests the binary object store (BOS); `BinaryObjectStoreDescriptor::parse` reads one
  the caller fetched.
- Descriptors without a class module: only the audio module chooses a function by its interface
  association, and no module programs a burst from a companion. The BOS reads the Universal
  Serial Bus (USB) 2.0 extension and the `SuperSpeed` capability; other capabilities arrive whole as
  `DeviceCapability::Other`, and `SuperSpeedPlus` has no typed reader.
- Device states without timing: `device_state` takes a request as an event only once the device
  has acknowledged it, and does not check a `SET_CONFIGURATION` value against the device's
  configuration descriptors. It does not wait out reset recovery or the settle time after
  `SET_ADDRESS`, and models no device detached from its port: a caller drops the state then.
- Hubs, little driven on hardware: `parse_hub_descriptor` reads the descriptor of either
  generation, and one USB 3 hub has had a port brought up, as far as the device descriptor of the
  drive behind it (README "Hardware evidence"). `find_super_speed_hub` checks the
  SuperSpeed claim in the device descriptor, accepting only class 9, subclass 0 and
  `bDeviceProtocol` 3 (`PROTOCOL_SUPER_SPEED_HUB`), and refuses any other with `HubError::NoHub`
  or `HubError::NotSuperSpeedHub { protocol }`. On a SuperSpeed function `Hub::protocol` returns
  0, the same value `PROTOCOL_FULL_SPEED_HUB` carries, so a caller must use
  `find_super_speed_hub`, not that accessor, to identify the function as `SuperSpeed`. The hub
  module builds the transaction translator's buffer clear, reset and debug-state
  requests, and `select_multiple_transaction_translators` chooses one translator per port, but it
  builds no `STOP_TT` and schedules no split transaction. It reads no `PortPwrCtrlMask`, builds
  neither the port test nor the port indicator request, and leaves power budgeting to the host.
  `HighSpeedPortConnection` clears every change bit it reads, but reports a change other than a
  connection change only when no connection change came with it, and only in
  `HighSpeedPortProgress`, or `SuperSpeedPortProgress` on a USB 3 port. It clears a
  change that comes during a debounce or reset, such as an over-current, unreported. It repowers,
  suspends and resumes no port. `set_port_link_state` builds only the seven link states
  `SetPortFeature(PORT_LINK_STATE)` can set and answers `None` for the other five; it does not
  check the port's state, so a caller checks the preconditions for `ComplianceMode` and
  `ReceiveDetect`. `power_on_all_super_speed_ports` builds the power-on requests for a USB 3 hub.
  The specification sets no limit on a debounce or reset, so the
  plan's limits are its own: ten debounce intervals, the 500 milliseconds OpenBSD's
  `usbd_reset_port` gives a reset, and 1000 for a warm reset. The plan resets a port without end
  when its connection changes during every reset. `HighSpeedPort::parse` refuses bit 5, the L1
  sleep state of the Link Power Management addendum. USB 3.2 reserves `1X` and bits 15:5 of a USB
  3 hub's `wHubCharacteristics`; `power_switching()` answers `None` for `1X`, and the descriptor
  carries those bits and a `bHubHdrDecLat` above `0x0A` as sent rather than refusing them.
- Boot protocol only: `find_boot_keyboard` finds a keyboard by its interface triple (class 3,
  subclass 1, protocol 1), parses no Human Interface Device (HID) report descriptor
  (`human_interface_device` reads one), and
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
  at alternate setting 0. A device that offers only the USB Attached SCSI (Small Computer System
  Interface) protocol, or the older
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
- Ethernet: one function, control at setting 0, no `SET_INTERFACE`, no split notification, no
  request sent, the packet filter request is the caller's to send, and the `iMACAddress` string is
  the caller's to fetch and send.

References: the USB 2.0 and 3.2 specifications for descriptors and requests, and the HID
1.11 specification and Usage Tables 1.5 for the boot keyboard, boot mouse and any human
interface device. The hub module follows chapter 11 of USB 2.0; its unit tests replay a session
captured from QEMU's `usb-hub`. Mass storage follows the Mass Storage Class Specification Overview
1.4 and Bulk-Only Transport 1.0. The serial port follows the communications device class (CDC) 1.2
and its subclass specification for
public switched telephone network (PSTN) devices 1.2. Audio follows USB Audio Device
Class 1.0 and 2.0. Vendor serial follows Future Technology Devices International (FTDI)
AN232B-05, Silicon Labs AN205 and the CH341 datasheet.
