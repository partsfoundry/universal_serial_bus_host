# Fixtures: what real devices sent

One directory for each device that a bench session on an Intel 200-series Platform Controller Hub
(PCH) Extensible Host Controller Interface (xHCI) controller met on 2026-12-09 (UTC), named for the
device's vendor and product in hexadecimal and never for the unit. The session ran
universal_serial_bus_host 0.1.0-pre.3, then booted a Linux live image on the same machine, in the
same ports, to read the same devices a second way. `tests/real_devices.rs` walks every directory.

## Files

- `device.bin`, `configuration.bin`: the device descriptor and the first configuration, as the
  crate's enumeration plan read them. Every device here has one configuration.
- `hub-descriptor.bin`: the class descriptor a hub returned.
- `report-descriptor-interface-<n>.bin`: the report descriptor of human interface `<n>`, as
  `get_report_descriptor` fetched it. The crate reads one interface per device.
- `line-coding.bin`: a serial adapter's line coding, as the host read it back after setting it.
- `results.txt`: what each class module's find function answered on the bytes, then what the hub
  descriptor parser, `items` and `main_items` answered, one line each, in the order they ran. The
  test repeats each answer and compares text.
- `exchanges.txt`: what the live exchanges with the device answered. Nothing tests it except the
  inquiry strings against `linux-scsi.txt`; it is the record of what the device did on the bus.
- `linux-descriptors.bin`: the device descriptor and every configuration, from the Linux kernel's
  sysfs `descriptors` file. The test requires it to equal `device.bin` followed by
  `configuration.bin`.
- `linux-report-descriptor-interface-<n>.bin`: the report descriptor from the Linux kernel's HID
  sysfs file for interface `<n>`.
- `linux-hub.txt`: the hub section of `lsusb -v` and the hub's port status.
- `linux-scsi.txt`: the vendor, model and revision Linux read from a storage device.
- `linux-usbmon.txt`: Linux's `usbmon` capture of the requests described under the SanDisk Ultra
  below.
- `linux-stty.txt`, `linux-set-line-coding.bin`, `linux-get-line-coding.bin`: the line coding of a
  serial adapter, from a session that set a coding other than 9600 8N1. `stty -a` after the set,
  the seven data bytes of the `SET_LINE_CODING` that `usbmon` captured, and the seven bytes
  `GET_LINE_CODING` returned afterwards, read with libusb while cdc-acm was unbound. Linux never
  reads the line coding from a device, so `stty` alone could not differ from the crate.

Serial numbers are withheld. The probe printed none, and the one place where a Linux capture held
one (a serial number string descriptor on the bus) reads `<serial string descriptor withheld>`.

## The devices

| directory | device | what it exercised |
|---|---|---|
| `046d-0ab7` | a USB microphone | `find_human_interface_device` on a non-boot interface; a 50-byte report descriptor read through `items` and `main_items` |
| `05dc-a838` | a SuperSpeed flash drive (on a root port when the probe ran, behind a SuperSpeed hub when Linux did) | `find_mass_storage`; `GET_MAX_LUN` and INQUIRY |
| `0781-5530` | SanDisk Cruzer, a flash drive | `find_mass_storage`; `GET_MAX_LUN` and INQUIRY |
| `0781-556c` | SanDisk Ultra, a flash drive | `find_mass_storage`; see the difference below |
| `0bda-0411` | a SuperSpeed hub | `find_hub` accepts it; `HubDescriptor::parse` refuses its descriptor as `SuperSpeedHub` |
| `0bda-5411` | a USB 2.0 hub, five ports | `find_hub`; `HubDescriptor::parse`; the devices behind it enumerated through it |
| `1a86-55d3` | a CH343 serial adapter | `find_abstract_control_model`; the line coding read, set and read back unchanged; the Linux reading of both waits on the next session |
| `30fa-0400` | a low speed boot mouse | `find_boot_mouse`; `find_human_interface_device`; a 64-byte report descriptor |
| `8087-0a2b` | an Intel Bluetooth adapter | refused by every find function, which is itself a recorded answer |
| `c0f4-08f5` | a low speed boot keyboard with a second interface | `find_boot_keyboard`; `find_human_interface_device`; a 65-byte report descriptor |

## Audio fixtures

The microphone at `046d-0ab7` is a USB Audio Device Class version 1.0 function, and
`tests/audio.rs` reads its configuration as one. `audio/` holds a version 2.0 device read from a
published enumeration rather than this bench session; its README records the source. That
directory does not match the `vid-pid` name of a bench device, so `tests/real_devices.rs` leaves it
to `tests/audio.rs`.

## Where the probe and Linux differ

A difference stays here with its reason. None is erased.

- Device and configuration bytes: no difference for the nine devices Linux read. Each device's
  descriptors are byte for byte what sysfs holds.
- Report descriptors: no difference where both read one (the microphone, the mouse and the
  keyboard's first interface). Linux also read the keyboard's second interface, 115 bytes, which
  the probe did not: the crate's host reads one interface for each device, the first the find
  function accepts. The fixture keeps Linux's bytes as
  `c0f4-08f5/linux-report-descriptor-interface-1.bin`, and the test requires `items` and
  `main_items` to read them whole.
- Hub descriptors: no difference in any field. The USB 2.0 hub's ports, characteristics, power good
  time, current and think time equal what `lsusb -v` prints. The SuperSpeed hub's descriptor is
  refused by the crate, so the test reads its fields by position, where `bHubContrCurrent` counts
  units of 4 milliamperes and `lsusb -v` prints milliamperes.
- SanDisk Ultra (`0781-556c`): the probe sent `GET_MAX_LUN` straight after `SET_CONFIGURATION`, and
  the device never answered, in five boots. Linux sent the same eight setup bytes
  (`a1 fe 0000 0000 0001`) 1.027 seconds after `SET_CONFIGURATION`, and the device answered one
  byte, `00`, 119 microseconds later (`linux-usbmon.txt`). Linux waits because its `usb_storage`
  driver's `delay_use` is one second; no quirk applies to the device. The capture cannot say whether
  the device ignores a request that comes too soon after configuration or whether the host's control
  transfer path fails on this device. A run with a one-second wait would. The device passed no
  INQUIRY in any boot because the transport never started, so only Linux read its identity.
- CH343 (`1a86-55d3`): it was not attached when Linux booted, so no Linux reading is recorded yet.
  The next session records `linux-descriptors.bin`, which `the_probe_and_linux_read_the_same_bytes`
  then compares with `device.bin` followed by `configuration.bin`. It also records the three
  line coding files above, taken after `stty -F /dev/ttyACM0 115200 cs7 parenb parodd cstopb` (or
  another coding that is not the default). The test
  `the_serial_adapters_line_coding_bytes_are_the_ones_linux_sent_and_read` in
  `tests/real_devices.rs` stays ignored until they are here.
