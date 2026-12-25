# The reference integration

`reference/usb_host_controller_qemu/` is worked code for the joins this crate leaves to its caller:
where an `Enumeration` step becomes a controller transfer, when a controller's own address step
replaces `SET_ADDRESS`, how a hub's port plan feeds a new `Enumeration`, and what a class module
needs before it reads a device.

The example drives two controller families through one walk. `host.rs` holds the
`ControllerHost` trait, the steps the crate's plans leave to a controller; `walk.rs` and
`device.rs` run the plans against it, and each family is one adapter behind it.

- `controller.rs` drives the Extensible Host Controller Interface (xHCI). Its arithmetic is the
  partsfoundry crate `extensible_host_controller_interface`: registers, transfer request blocks,
  rings, contexts and port status.
- `ehci.rs` drives the Enhanced Host Controller Interface (EHCI) 1.0. No crate holds its
  arithmetic, so the adapter writes the queue heads and queue element transfer descriptors (qTDs)
  itself, from the specification's layouts.

This crate holds the Universal Serial Bus (USB) side: descriptors, the enumeration plan, the hub
port plan and the boot keyboard. The example maps the controller's registers and its direct memory
access (DMA) pages, places the values the controller needs, and waits for the controller to finish.

## What it drives

On one controller the example:

1. Halts and resets the controller and lays out its schedules: the command ring, the event ring and
   the device context array on xHCI; the asynchronous schedule's head queue head and the periodic
   frame list on EHCI. Then it starts the controller.
2. Settles the root ports, resets each connected port, and takes the device on it.
3. Runs this crate's `Enumeration` from the first eight bytes of the device descriptor to the whole
   first configuration and its strings. An xHCI controller sends `SET_ADDRESS` inside its Address
   Device command, so the example issues that command at the plan's address step and reports the
   address with `Enumeration::note_bus_address_assigned`. EHCI leaves addressing to software, so
   at that step the EHCI adapter chooses the next free address, sends `SET_ADDRESS` to address 0,
   writes the address into the device's queue head, and reports it the same way.
4. Runs `find_hub` and `find_boot_keyboard` on the configuration. A hub then gets its descriptor,
   its slot context's hub fields on xHCI, and power on every port. A keyboard gets
   `SET_CONFIGURATION`, `set_boot_protocol`, `set_idle_forever`, and an interrupt `IN` endpoint.
5. Brings each hub port through `HighSpeedPortConnection`, from the connection change to a device
   at address 0, then enumerates the device behind it the same way.
6. Reads the boot keyboard's reports for ten seconds, parses each with `BootReport::parse`, and
   prints the press and release each `changes` yields.

On EHCI, control transfers run on the asynchronous schedule and the keyboard's interrupt endpoint on
the periodic schedule, polled every frame. A full- or low-speed device behind a high-speed hub
gets a split transaction: its queue heads name the nearest high-speed hub upstream and the port on
that hub the device's path leaves through, as the hub's transaction translator needs.

The QEMU xHCI run puts a `usb-hub` on a root port and a `usb-kbd` on its first port, so the run
drives the hub path and the keyboard class module together. The QEMU EHCI run puts a high-speed
`usb-kbd` on a root port and no hub, for the reason under "Its limits".

## The QEMU run

QEMU's controllers are `qemu-xhci` and `ich9-usb-ehci1`, and the example refuses any other
controller unless the run names one. The example is the guest's first process, so it has the
guest's root and the whole machine. It mounts `/proc`, `/sys` and `/dev`, takes the controller
from whichever guest kernel driver bound it, and powers the machine off at the end.

Build and run it with:

```sh
scripts/reference-integration         # QEMU's xHCI controller
scripts/reference-integration ehci    # QEMU's EHCI controller
```

The script needs `qemu-system-x86_64`, a Linux kernel image the current user can read, and a static
build of the example. The example's `--qemu` mode builds a one-file initial file system whose
`/init` is the example itself, starts QEMU with the controller and its devices, and presses `a`
through the QEMU monitor protocol when the keyboard window opens. QEMU exits 0 whatever the guest
did, so the launcher reads the guest's console and exits 1 unless it sees `usb-host: PASS`. The
guest passes when it found at least one keyboard, read at least one report, and found as many hubs
as the launcher put on the bus: one on xHCI and none on EHCI. The launcher tells the guest that
count in `USB_HOST_EXPECTED_HUBS` on the kernel command line, which Linux hands to the first
process as an environment variable; without it the guest expects one hub. The guest runs under
`-cpu max`, because a static binary built for a newer processor uses instructions QEMU's default
model lacks. Pass the kernel in `USB_HOST_CONTROLLER_QEMU_KERNEL`:

```sh
USB_HOST_CONTROLLER_QEMU_KERNEL=/boot/vmlinuz scripts/reference-integration
```

The guest kernel needs the Peripheral Component Interconnect (PCI) bus, the 8250 serial console,
`devtmpfs`, `sysfs` and `proc`. Any Ubuntu `linux-image` package has them. The guest needs no USB
driver: the example drives the controller from the machine's userspace. If the kernel bound a USB
driver to the controller anyway, the example unbinds it first.

## Named hardware

On a Linux host with an xHCI or EHCI controller and a hub whose first port holds a boot keyboard,
run the example as root with the controller's PCI address:

```sh
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo run --release --manifest-path reference/usb_host_controller_qemu/Cargo.toml \
  --target x86_64-unknown-linux-gnu -- --device 0000:00:14.0
```

The example reads the device's PCI class and refuses anything but an xHCI or an EHCI controller. It
maps the controller's `resource0`, the file behind Base Address Register (BAR) 0, where both
families put their registers. It unbinds the kernel driver that holds the controller, and drives it. The run needs a controller whose direct
memory access reaches this process's pages: a host without an input-output memory management unit
(IOMMU) in the path, or one that maps the pages. The QEMU runs are the ones continuous integration
takes; the repository has not run the hardware path.

## Dependencies and the package

The adapter crate's `Cargo.toml` holds two ordinary dependencies, each pinned by commit, and marks
itself `publish = false`. They are `extensible_host_controller_interface` and
`memory_address_kinds`, which defines the `VirtualDeviceAddress` that the controller crate takes for
an address. The adapter must name the same commit of `memory_address_kinds` as the controller
crate's own `Cargo.toml` does, because two commits give two types. The published crate's manifest
holds no dependency at all, and its package's `include` list carries no `reference/` entry, so the
archive keeps neither the adapter nor its dependencies. The `reference integration (QEMU xHCI)` and
`reference integration (QEMU EHCI)` jobs in `ci.yml` build the adapter crate and run it on each
controller.

## Its limits

The example reads the first configuration only, as the plan and the class modules do. It drives one
keyboard and one chain of USB 2.0 hubs, and it stops at a SuperSpeed hub as the crate does. It uses
4 KiB pages and a controller with 64-bit addressing or memory below 4 GiB; the EHCI adapter
programs 32-bit pointers only and refuses a DMA page at or above 4 GiB. The QEMU xHCI run uses QEMU's
full-speed `usb-kbd`; a high-speed or low-speed keyboard changes the endpoint's interval encoding,
which the controller crate and this example both carry.
The example opens one interrupt endpoint at a time, because a ring fills a page and the region's
pages are not physically contiguous. It refuses a control request whose data stage goes to the
device (`Fail::HostToDeviceData`); every request it sends reads from the device or has no data
stage. Its DMA pages are anonymous memory that `mlock` keeps from swap but not from migration:
Linux's `vm.compact_unevictable_allowed` defaults to 1, so compaction may move a page under a
running controller. The short QEMU run is very unlikely to meet that. A long run on hardware
should take its pages from hugetlbfs or a driver that pins them, as the Data Plane Development Kit (DPDK) and Virtual Function I/O (VFIO) do.

QEMU's `usb-hub` is a full-speed hub and QEMU has no high-speed one, so on QEMU a hub can sit
only on a companion controller, never on the EHCI controller itself, and the EHCI run has no hub.
That run covers enumeration, addressing and the interrupt endpoint on a high-speed root port. No
run has shown the hub path or a split transaction on EHCI. A full- or low-speed device on an EHCI root port
belongs to a companion controller, which the adapter hands the port to and does not drive.
