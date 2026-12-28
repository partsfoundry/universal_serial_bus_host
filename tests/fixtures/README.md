# Fixtures: what real devices sent

One directory for each device that a bench session on an Intel 200-series Platform Controller Hub
(PCH) Extensible Host Controller Interface (xHCI) controller met on 2026-12-09 (UTC), named for the
device's vendor and product in hexadecimal and never for the unit. The session ran
universal_serial_bus_host 0.1.0-pre.3, then booted a Linux live image on the same machine, in the
same ports, to read the same devices a second way. Three more directories hold the captures of
2026-12-11, described under [The QEMU and gadget captures](#the-qemu-and-gadget-captures).
`tests/real_devices.rs` walks every directory. `transcribed/` is apart, and none of it is a real
fixture (see the last section).

## Files

- `device.bin`, `configuration.bin`: the device descriptor and the first configuration. For the
  ten devices of 2026-12-09 these are what the crate's enumeration plan read; the three later
  directories came another way, which their section below names. A device with more than one
  configuration also has `configuration-1.bin` and so on, in the order the device sends them.
- `bos.bin`: the binary object store the device answered to `GET_DESCRIPTOR` of its BOS.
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
  and the CH343 below. `linux-usbmon-delay-use-0.txt` is the Ultra's capture with `delay_use` set
  to 0.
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
| `0bda-0411` | a SuperSpeed hub | `find_hub` accepts it; `SuperSpeedHubDescriptor::parse` reads its descriptor |
| `0bda-5411` | a USB 2.0 hub, five ports | `find_hub`; `HubDescriptor::parse`; the devices behind it enumerated through it |
| `1a86-55d3` | a CH343 serial adapter | `find_abstract_control_model`; the line coding read, set and read back unchanged, and the coding Linux set and libusb read back with cdc-acm unbound, checked against `stty` |
| `30fa-0400` | a low speed boot mouse | `find_boot_mouse`; `find_human_interface_device`; a 64-byte report descriptor |
| `8087-0a2b` | an Intel Bluetooth adapter | refused by every find function, which is itself a recorded answer |
| `c0f4-08f5` | a low speed boot keyboard with a second interface | `find_boot_keyboard`; `find_human_interface_device`; a 65-byte report descriptor |
| `46f4-0001` | QEMU's `usb-storage` at `SuperSpeed` | two endpoint companions read and paired; `BinaryObjectStoreDescriptor` and both typed capabilities |
| `0525-a4a2` | QEMU's `usb-net`, two configurations | every configuration read at its own index; the two configuration headers differ |
| `1d6b-0102` | the Linux Foundation webcam gadget | an interface association groups interfaces 0 and 1; a three-interface composite configuration |

## Audio fixtures

The microphone at `046d-0ab7` is a USB Audio Device Class version 1.0 function, and
`tests/audio.rs` reads its configuration as one. `audio/` holds a version 2.0 device read from a
published enumeration rather than this bench session; its README records the source. That
directory does not match the `vid-pid` name of a bench device, so `tests/real_devices.rs` leaves it
to `tests/audio.rs`.

## Where the probe and Linux differ

A difference stays here with its reason. None is erased.

- Device and configuration bytes: no difference for the ten devices Linux read. Each device's
  descriptors are byte for byte what sysfs holds.
- Report descriptors: no difference where both read one (the microphone, the mouse and the
  keyboard's first interface). Linux also read the keyboard's second interface, 115 bytes, which
  the probe did not: the crate's host reads one interface for each device, the first the find
  function accepts. The fixture keeps Linux's bytes as
  `c0f4-08f5/linux-report-descriptor-interface-1.bin`, and the test requires `items` and
  `main_items` to read them whole.
- Hub descriptors: no difference in any field. The USB 2.0 hub's ports, characteristics, power good
  time, current and think time equal what `lsusb -v` prints. The SuperSpeed hub's descriptor is
  read by `SuperSpeedHubDescriptor`, and the test compares its fields with `lsusb -v`: its
  `bHubContrCurrent` counts units of 4 milliamperes, its `bHubDecLat` tenths of a microsecond, and
  its `wHubDelay` nanoseconds.
- SanDisk Ultra (`0781-556c`): the probe sent `GET_MAX_LUN` straight after `SET_CONFIGURATION`, and
  the device never answered, in five boots. Linux sent the same eight setup bytes
  (`a1 fe 0000 0000 0001`) 1.027 seconds after `SET_CONFIGURATION`, and the device answered one
  byte, `00`, 119 microseconds later (`linux-usbmon.txt`). Linux waits because its `usb_storage`
  driver's `delay_use` is one second; no quirk applies to the device. The 2026-12-09 capture cannot
  say whether the device ignores a request that comes too soon after configuration or whether the
  host control transfer path fails on this device. A waited run answers the practical half: on
  2026-12-13 the probe waited 1000 ms after `SET_CONFIGURATION`, `GET_MAX_LUN` answered
  `Ok(LogicalUnit(0))`, and INQUIRY passed with the identity Linux read, so this drive answered
  after a one-second wait, in one boot. `exchanges.txt` keeps both records, the five timeouts under
  their run tags and the waited run under `w1`. With `delay_use` set to 0, Linux sent `GET_MAX_LUN`
  2348 microseconds after `SET_CONFIGURATION` completed and the device answered in 70 microseconds
  (`linux-usbmon-delay-use-0.txt`). The session's serial logs are in nifeos/nife under
  [`bench/xenon-2026-12-13/`](https://github.com/nifeos/nife/blob/main/bench/xenon-2026-12-13/README.md).
  A ladder of shorter waits followed on 2026-12-28 (UTC), on one unit of this drive and the same
  controller, one fresh boot for each run, three runs for each wait. The wait is a busy-wait on the
  probe's monotonic clock, asked for between `SET_CONFIGURATION` and `GET_MAX_LUN`; the gap on the
  bus was not measured.

  | requested wait | `GET_MAX_LUN` | INQUIRY | runs in `exchanges.txt` |
  |---|---|---|---|
  | 0 | timed out, 3 of 3 | not reached | `z1` to `z3` |
  | 100 microseconds | answered, 3 of 3 | passed, 3 of 3 | `a1` to `a3` |
  | 500 microseconds | answered, 3 of 3 | passed, 3 of 3 | `b1` to `b3` |

  So 100 microseconds is the shortest wait tried that passed, and nothing between 0 and 100 was
  tried. Waits of 1 and 2 ms and the same ladder under Linux were not run. A Kingston drive in the
  same boots answered at all three waits, 0 included, so the probe's control path does not lose
  every back-to-back request. That does not settle whether the fault is this drive's alone. The
  probe was nifeos/nife at `b231c0b31d`, crate 0.1.0, with one change not committed there: the line
  reporting the wait prints after INQUIRY. Printed before `GET_MAX_LUN`, as committed, the line
  itself delayed the request enough that three runs at 0 passed
  ([nifeos/nife#5481](https://github.com/nifeos/nife/issues/5481)). Those runs are not recorded here.
- CH343 (`1a86-55d3`): it was not attached when Linux booted on 2026-12-09, so that boot left no
  reading of it. A Linux session on 2026-12-13 (UTC) recorded `linux-descriptors.bin`, equal to
  `device.bin` followed by `configuration.bin`, and the three line coding files above, taken after
  `stty -F /dev/ttyACM0 115200 cs7 parenb parodd cstopb`. `linux-usbmon.txt` holds the session's
  class requests to the adapter: the `SET_LINE_CODING` whose data is `linux-set-line-coding.bin`,
  the `GET_LINE_CODING` that libusb sent with cdc-acm unbound, whose reply is
  `linux-get-line-coding.bin`, and the `SET_CONTROL_LINE_STATE` requests around them. Its last
  request sets 9600 8N1 again, when libusb gave the interface back to cdc-acm. The set and the
  reply are the same seven bytes, 115200 baud with two stop bits, odd parity and seven data bits,
  which the crate encodes identically. No difference remains to record.

## The QEMU and gadget captures

These three were captured on 2026-12-11 (UTC), after the 0.1.0 release, for the descriptors the
2026-12-09 session did not meet: either configuration beyond the first, an interface association,
a `SuperSpeed` endpoint companion and a BOS.

- `46f4-0001` is QEMU 10.2.1's `usb-storage` (`hw/usb/dev-storage.c` gives it vendor 0x46f4 and
  product 0x0001) on a `qemu-xhci` controller, as Linux read its `descriptors` and
  `bos_descriptors` sysfs files. It has two bulk endpoints and a companion after each, and its BOS
  holds a USB 2.0 extension and a `SuperSpeed` capability.
- `0525-a4a2` is QEMU 10.2.1's `usb-net`, whose device descriptor counts two configurations.
  Index 0 is RNDIS (configuration value 2) and index 1 is the Ethernet control model (value 1).
  How the files were read was not recorded, so they are checked against their source instead:
  each byte, string indexes included, is what the descriptor tables in QEMU v10.2.1's
  [`hw/usb/dev-network.c`](https://gitlab.com/qemu-project/qemu/-/blob/v10.2.1/hw/usb/dev-network.c)
  (`desc_device_net`, `desc_iface_rndis`, `desc_iface_cdc`) lay out. The test drives an
  enumeration plan for index 0 and reads index 1 from the device it ends in, and requires each
  header from its own bytes.
- `1d6b-0102` is a Linux webcam gadget (`f_uvc`), a UVC and HID composite device, transcribed by
  hand from a published Windows descriptor dump whose location was not kept. The dump cannot be
  checked, so the directory stands only for the shape it has: a 1518-byte configuration beginning
  with an interface association for interfaces 0 and 1. Its device descriptor agrees with Linux's
  sources: vendor 0x1d6b, product 0x0102 and class 0xef, subclass 2, protocol 1 are the values of
  the legacy webcam gadget
  ([`drivers/usb/gadget/legacy/webcam.c`](https://github.com/torvalds/linux/blob/v4.9/drivers/usb/gadget/legacy/webcam.c)),
  and `bcdDevice` 0x0409 is the default a configfs gadget takes on Linux 4.9
  (`get_default_bcdDevice` in
  [`include/linux/usb/composite.h`](https://github.com/torvalds/linux/blob/v4.9/include/linux/usb/composite.h)).
  That gadget has no HID function, so this one was a configfs composite that reused its identifiers.
  Issue #112 asks for a capture of a
  configfs gadget read through Linux's sysfs `descriptors` file to replace it. Windows read its HID
  interface's descriptors but its report descriptor answered `ERROR_GEN_FAILURE`, so this directory
  has no report descriptor and `results.txt` records that find answer without the report lines.

QEMU's descriptors are what the emulated device sent, as the QEMU hub fixtures in `src/hub/tests.rs`
are. None of the three has a `linux-descriptors.bin` comparison, so the probe-and-Linux test
counts only the ten directories that do.

## The vendor serial adapters

No Future Technology Devices International (FTDI), Silicon Labs CP210x or WinChipHead CH34x adapter
has been on the bench, so no directory captures one and the three matches have no real descriptor
or exchange to read. The CH343 is a CDC abstract control model device, not a CH34x vendor-class
part. `the_vendor_serial_matches_refuse_every_fixture` holds the ten devices above to a refusal by
each of the three matches, so no other class is mistaken for one of them. A session that attaches
an adapter of a family adds its directory: `device.bin`, `configuration.bin`, `results.txt`, the
Linux files the session can read, and the exchanges it captured.

## Transcribed descriptor sets: extra tests, not real fixtures

`transcribed/` holds descriptor sets that no host read from a device. Each `device.bin` and
`configuration.bin` was rebuilt field by field from an `lsusb -v` listing and checked against the
listing's total length, not compared byte for byte with anything a device sent. The listings came
from other Linux hosts, and their source is not on record. A transcription shows only that the crate
agrees with someone's reading of the listing, so `tests/real_devices.rs` keeps these apart: they
count toward no class module's real-device acceptance, and a separate test
(`each_transcribed_ethernet_function_gets_its_recorded_answer`) checks them. Their `results.txt` is
what the crate answered after the Ethernet module was added; there is no `linux-` file and no
second reading.

| directory | device | what it exercises |
|---|---|---|
| `transcribed/12d1-14dc` | a Huawei E3372 LTE modem in its ECM mode | `find_ethernet_device` (ECM); a data interface whose bulk pair shares alternate setting 0. The listing gives the data interface subclass 6, which the CDC data class does not define; only a capture can say whether the device reports it |
| `transcribed/18d1-4eeb` | a Google Pixel 6a sharing its connection over NCM | `find_ethernet_device` (NCM); an interface association, an NCM functional descriptor and a pair at alternate setting 1 |

The Ethernet module has no real fixture yet. A capture of a CDC-ECM and a CDC-NCM function from
Linux's sysfs `descriptors` file, as the bench devices above were read, would be one; issue #117
tracks it.
