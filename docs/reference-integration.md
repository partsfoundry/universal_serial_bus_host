# The reference integration

`reference/xhci_qemu/` is worked code for the joins this crate leaves to its caller: where an
`Enumeration` step becomes a controller transfer, when a controller's own address step replaces
`SET_ADDRESS`, how a hub's port plan feeds a new `Enumeration`, and what a class module needs
before it reads a device.

The example is an adapter between two partsfoundry crates. `extensible_host_controller_interface`
holds the Extensible Host Controller Interface (xHCI) arithmetic: registers, transfer request
blocks, rings, contexts and port status. This crate holds the Universal Serial Bus (USB) side:
descriptors, the enumeration plan, the hub port plan and the boot keyboard. The example maps the
controller's registers and its direct memory access (DMA) pages, places the values the controller
crate computes, and waits for the controller's events.

## What it drives

One walk drives either controller family; the adapter supplies the controller-specific steps behind
a single trait. On one controller the example:

1. Halts and resets the controller, lays out the command ring, the event ring and the device context
   array (xHCI), or the async schedule's queue heads and transfer descriptors (EHCI), and starts it.
2. Settles the root ports, resets each connected port, and takes the device on it.
3. Runs this crate's `Enumeration` from the first eight bytes of the device descriptor to the whole
   first configuration and its strings. An xHCI controller sends `SET_ADDRESS` inside its Address
   Device command, so the example issues that command at the plan's address step and reports the
   address with `Enumeration::note_bus_address_assigned`. An EHCI controller takes the address from
   the queue head's device address field, which the adapter programs before the control phase.
4. Runs `find_hub` and `find_boot_keyboard` on the configuration. A hub then gets its descriptor,
   its slot context's hub fields (or the queue head's hub address and port fields), and power on
   every port. A keyboard gets `SET_CONFIGURATION`, `set_boot_protocol`, `set_idle_forever`, and an
   interrupt `IN` endpoint.
5. Brings each hub port through `PortConnection`, from the connection change to a device at address
   0, then enumerates the device behind it the same way.
6. Reads the boot keyboard's reports for ten seconds, parses each with `BootReport::parse`, and
   prints the press and release each `changes` yields.

The QEMU xHCI run puts a `usb-hub` on a root port and a `usb-kbd` on its first port, so the run
drives the hub path and the keyboard class module together. The QEMU EHCI run puts a high-speed
`usb-kbd` directly on the EHCI root port: stock QEMU has no high-speed hub device, so the
split-transaction path through a hub is not exercised by the EHCI run (see *Its limits*).

## The QEMU run

QEMU's controllers are `qemu-xhci` and `ich9-usb-ehci1`, and the example refuses any other controller
unless the run names one. The example is the guest's first process, so it has the guest's root and
the whole machine. It mounts `/proc`, `/sys` and `/dev`, takes the controller from the guest
kernel's driver (`xhci_hcd` or `ehci_hcd`) if that driver bound it, and powers the machine off at
the end.

Build and run either family with:

```sh
scripts/reference-integration        # xHCI (default)
scripts/reference-integration ehci   # EHCI
```

The script needs `qemu-system-x86_64`, a Linux kernel image the current user can read, and a static
build of the example. The example's `--qemu` mode builds a one-file initial file system whose
`/init` is the example itself, starts QEMU with the controller and its devices, and presses `a`
through the QEMU monitor protocol when the keyboard window opens. QEMU exits 0 whatever the guest
did, so the launcher reads the guest's console and exits 1 unless it sees `usb-host: PASS`. The
guest runs under `-cpu max`, because a static binary built for a newer processor uses instructions
QEMU's default model lacks. Pass the kernel in `XHCI_QEMU_KERNEL`:

On EHCI the guest prints `usb-host: FAIL hubs 0 keyboards 1 reports 2` and the script exits 1:
stock QEMU ships no high-speed hub to attach (see *Its limits*), so the EHCI run cannot meet the
shared pass line's hub count. The `reference integration (QEMU EHCI)` job runs the same script and
asserts that exact line instead; a run that enumerates and reports on EHCI is the evidence that
job keeps.

```sh
XHCI_QEMU_KERNEL=/boot/vmlinuz scripts/reference-integration
```

The guest kernel needs the Peripheral Component Interconnect (PCI) bus, the 8250 serial console,
`devtmpfs`, `sysfs` and `proc`. Any Ubuntu `linux-image` package has them. The guest needs no USB
driver: the example drives the controller from the machine's userspace. If the kernel bound a
driver anyway, the example unbinds it first.

## Named hardware

On a Linux host with an xHCI or EHCI controller and a device or hub whose port holds a boot
keyboard, run the example as root with the controller's PCI address:

```sh
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo run --release --manifest-path reference/xhci_qemu/Cargo.toml \
  --target x86_64-unknown-linux-gnu -- --device 0000:00:14.0
```

The example reads the device's PCI class and refuses anything but an xHCI or an EHCI controller. It
maps the controller's `resource0`, unbinds the kernel driver that holds it, and drives it. The run
needs a controller whose direct memory access reaches this process's pages: a host without an
input-output memory management unit (IOMMU) in the path, or one that maps the pages. The QEMU run
is the one continuous integration takes; the repository has not run the hardware path.

## Dependencies and the package

The adapter crate's `Cargo.toml` holds `extensible_host_controller_interface` as an ordinary
dependency, pinned by commit, and marks itself `publish = false`. The published crate's manifest
holds no dependency at all, and its package's `include` list carries no `reference/` entry, so the
archive keeps neither the adapter nor its dependency. The `reference integration (QEMU xHCI)` and
`reference integration (QEMU EHCI)` jobs in `ci.yml` build the adapter crate and run each family.

No standalone EHCI register-level crate in partsfoundry fits this dependency pattern (only
`extensible_host_controller_interface` exists for xHCI); the EHCI adapter therefore programs the
Enhanced Host Controller Interface (EHCI) registers, queue heads and transfer descriptors directly
in the adapter module, including the split-transaction hub-address and port fields a device behind
a hub needs.

## Its limits

The example reads the first configuration only, as the plan and the class modules do. It drives one
keyboard and one chain of USB 2.0 hubs, and it stops at a SuperSpeed hub as the crate does. It uses
4 KiB pages and a controller with 64-bit addressing or memory below 4 GiB. The QEMU xHCI run uses
QEMU's full-speed `usb-kbd`; a high-speed or low-speed keyboard changes the endpoint's interval
encoding, which the controller crate and this example both carry.
The example opens one interrupt endpoint at a time, because a ring fills a page and the region's
pages are not physically contiguous. It refuses a control request whose data stage goes to the
device (`Fail::HostToDeviceData`); every request it sends reads from the device or has no data
stage. Its DMA pages are anonymous memory that `mlock` keeps from swap but not from migration:
Linux's `vm.compact_unevictable_allowed` defaults to 1, so compaction may move a page under a
running controller. The short QEMU run is very unlikely to meet that. A long run on hardware
should take its pages from hugetlbfs or a driver that pins them, as the Data Plane Development Kit (DPDK) and Virtual Function I/O (VFIO) do.

**EHCI under QEMU.** Stock QEMU's `usb-hub` is a full-speed device only; it has no `usb_version`
property and registers only low- and full-speed ports, so it cannot attach to an EHCI (high-speed)
root port: QEMU refuses the speed mismatch at device realize. Upstream's high-speed hub patch
(Guenter Roeck, 2024) was never merged. The EHCI run therefore attaches a high-speed `usb-kbd`
directly to the root port. The adapter carries the hub and split-transaction programming (queue-head
hub address, port index and multiplier), but the EHCI run does not exercise it, and a full- or
low-speed device directly on an EHCI root port belongs to a companion controller the adapter does
not drive. The EHCI run's `hubs` count is 0 by construction; the shared walk, enumeration and
keyboard path run unchanged.
