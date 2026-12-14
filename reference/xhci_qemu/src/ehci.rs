//! The Enhanced Host Controller Interface (EHCI) adapter: a polled driver for the async
//! schedule, written against the EHCI specification's register and descriptor layouts.
//!
//! There is no standalone EHCI register crate in partsfoundry to depend on the way the xHCI
//! adapter depends on `extensible_host_controller_interface`: the EHCI driver in rcore-os/tgoskits
//! (crab-usb) is a full asynchronous host stack tied to that tree's DMA and future abstractions,
//! not register arithmetic, and it declines full-speed devices outright. So the arithmetic lives
//! here, kept to what the shared walk needs: one queue head (QH) per endpoint on the async
//! schedule, queue element transfer descriptors (qTDs) built per control transfer, completions
//! polled on the token active bit, and split transactions for a full- or low-speed device behind
//! a hubRequested through the QH's hub address and port fields, which the hardware schedules
//! through the hub's transaction translator. The periodic schedule is never enabled; a keyboard's
//! interrupt endpoint rides the async schedule as a QH the controller polls continuously, which
//! is all a ten-second report window needs.
//!
//! Addressing is the adapter's job, as EHCI leaves it to host software: each device is taken at
//! address 0, and the address step allocates the next free address, sends `SET_ADDRESS` at
//! address 0, and only then rewrites the QH's address field.

use std::time::Duration;

use universal_serial_bus_host::descriptor::Speed;
use universal_serial_bus_host::request::SetupPacket;

use crate::controller::{deadline, is_past, sleep_milliseconds};
use crate::device::Path;
use crate::host::{ControllerHost, DEVICES, DeviceLocation, Fail};
use crate::memory::{DirectMemoryAccess, PAGE_BYTES, Registers};

/// The async schedule head QH's page.
const HEAD_PAGE: u64 = 0;
/// The (never enabled) periodic frame list's page.
const FRAME_LIST_PAGE: u64 = 1;
/// The first device page; one page per device the walk holds.
const DEVICE_PAGE: u64 = 2;
/// The control setup packet's page, one packet at its base.
const SETUP_PAGE: u64 = DEVICE_PAGE + DEVICES as u64;
/// The control data stage's page buffer, page aligned so one qTD buffer pointer carries it all.
const DATA_PAGE: u64 = SETUP_PAGE + 1;
/// The interrupt report buffer's page, page aligned for the same reason.
const REPORT_PAGE: u64 = DATA_PAGE + 1;
/// How many pages of the DMA region the adapter uses.
const WORK_PAGES: u64 = REPORT_PAGE + 1;

/// A QH or qTD slot's size in the DMA region: both structures align to 32 bytes, and 64 leaves
/// room for a qTD's 64-bit-addressing extended buffer pointers, which stay zero below 4 GiB.
const SLOT_BYTES: u64 = 64;
/// The linked-list terminate pattern: bit 0 set, everything else zero.
const TERMINATE: u32 = 1;
/// The horizontal-link type bits for a queue head.
const LINK_QH: u32 = 1 << 1;

/// USBCMD bits: run/stop, host-controller reset, periodic enable, async enable.
const USBCMD_RUN: u32 = 1 << 0;
const USBCMD_RESET: u32 = 1 << 1;
const USBCMD_ASYNC: u32 = 1 << 5;
/// USBSTS bits: the controller is halted.
const USBSTS_HALTED: u32 = 1 << 12;
/// PORTSC bits the adapter reads and writes.
const PORT_CONNECT: u32 = 1 << 0;
const PORT_ENABLED: u32 = 1 << 2;
const PORT_RESET: u32 = 1 << 8;
const PORT_POWER: u32 = 1 << 12;
/// The PORTSC change bits, cleared by writing a one back.
const PORT_CHANGES: u32 = (1 << 1) | (1 << 3) | (1 << 5);

/// A queue transfer descriptor token's fields.
const TOKEN_ACTIVE: u32 = 1 << 7;
/// The token error bits: halted, data buffer error, babble, transaction error, missed split.
const TOKEN_ERRORS: u32 = (1 << 6) | (1 << 5) | (1 << 4) | (1 << 3) | (1 << 2);
/// The closed-form error-counter value: three retries, in bits 10-11.
const TOKEN_CERR: u32 = 3 << 10;

/// How long to wait for a control transfer, the USB 2.0 bound the xHCI adapter waits by.
const CONTROL_TIMEOUT_MILLISECONDS: u64 = 5000;
/// How long a root-port reset may take to fall silent.
const RESET_TIMEOUT_MILLISECONDS: u64 = 1000;
/// How long a hub port settles, in the walk's terms, is the walk's; a root port's reset is held
/// for the USB 2.0 minimum of 50 milliseconds before it is released.
const RESET_HOLD_MILLISECONDS: u64 = 50;
/// Reset recovery after a root port's reset ends (USB 2.0 section 7.1.7.5).
const RESET_RECOVERY_MILLISECONDS: u64 = 10;
/// How long the settle wait samples connections before calling them still.
const SETTLE_TIMEOUT_MILLISECONDS: u64 = 1000;

/// One device the adapter holds.
#[derive(Clone, Copy)]
struct DeviceState {
    location: DeviceLocation,
    address: u8,
    control_qh: u64,
    interrupt_qh: Option<u64>,
}

/// An open interrupt endpoint: its QH and the qTD it requeues per report.
pub struct EhciPipe {
    qh: u64,
    qtd: u64,
    toggle: bool,
}

/// The EHCI controller and every device the walk holds.
pub struct Host {
    registers: Registers,
    op: u64,
    ports: u8,
    port_power: bool,
    dma: DirectMemoryAccess,
    devices: [Option<DeviceState>; DEVICES],
    linked: Vec<u64>,
    next_address: u8,
}

impl Host {
    /// **Halt, reset, lay out the empty async schedule, run.** The controller is the driver's
    /// from here; firmware may have left it running with ports routed to a companion.
    pub fn bring_up(registers: Registers) -> Result<Host, String> {
        let cap_length = u64::from(registers.read(0) as u8);
        if cap_length == 0 {
            return Err("EHCI capability length is zero".into());
        }
        let params = registers.read(4);
        let ports = (params & 0x0f).max(1) as u8;
        let port_power = params & (1 << 4) != 0;
        let dma = DirectMemoryAccess::new(WORK_PAGES)?;
        let mut host = Host {
            registers,
            op: cap_length,
            ports,
            port_power,
            dma,
            devices: [None; DEVICES],
            linked: Vec::new(),
            next_address: 1,
        };
        host.stop()?;
        host.reset()?;
        host.lay_out();
        host.power_ports();
        host.write_op(0x00, USBCMD_RUN);
        let end = deadline(RESET_TIMEOUT_MILLISECONDS);
        while host.read_op(0x04) & USBSTS_HALTED != 0 {
            if is_past(end) {
                return Err("EHCI controller did not leave the halted state".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(host)
    }

    fn read_op(&self, offset: u64) -> u32 {
        self.registers.read(self.op + offset)
    }

    fn write_op(&self, offset: u64, value: u32) {
        self.registers.write(self.op + offset, value);
    }

    fn stop(&self) -> Result<(), String> {
        self.write_op(
            0x00,
            self.read_op(0x00) & !(USBCMD_RUN | USBCMD_ASYNC | (1 << 4)),
        );
        let end = deadline(RESET_TIMEOUT_MILLISECONDS);
        while self.read_op(0x04) & USBSTS_HALTED == 0 {
            if is_past(end) {
                return Err("EHCI controller did not halt".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    fn reset(&self) -> Result<(), String> {
        self.write_op(0x00, self.read_op(0x00) | USBCMD_RESET);
        let end = deadline(RESET_TIMEOUT_MILLISECONDS);
        while self.read_op(0x00) & USBCMD_RESET != 0 {
            if is_past(end) {
                return Err("EHCI controller reset did not finish".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    fn lay_out(&mut self) {
        // The frame list is never enabled; its entries still terminate, so a stray periodic
        // enable finds an empty schedule rather than pointers at page zero.
        for entry in 0..1024 {
            self.dma
                .write_u32(FRAME_LIST_PAGE * PAGE_BYTES + entry * 4, TERMINATE);
        }
        self.zero_slot(HEAD_PAGE * PAGE_BYTES);
        self.write32(HEAD_PAGE * PAGE_BYTES, TERMINATE);
        self.write32(HEAD_PAGE * PAGE_BYTES + 4, (1 << 15) | (64 << 16));
        self.write32(HEAD_PAGE * PAGE_BYTES + 8, 1 << 30);
        self.write32(HEAD_PAGE * PAGE_BYTES + 12, TERMINATE);
        self.write32(HEAD_PAGE * PAGE_BYTES + 16, TERMINATE);
        self.write32(HEAD_PAGE * PAGE_BYTES + 20, TERMINATE);
        self.write_op(0x10, 0);
        self.write_op(0x14, self.physical(FRAME_LIST_PAGE * PAGE_BYTES) as u32);
        self.write_op(0x18, self.physical(HEAD_PAGE * PAGE_BYTES) as u32);
        // Route the ports to this controller rather than to a companion.
        self.write_op(0x40, 1);
        self.write_op(0x08, 0);
        self.write_op(0x04, 0x3f);
    }

    fn power_ports(&self) {
        if !self.port_power {
            return;
        }
        for port in 1..=self.ports {
            let at = self.portsc(port);
            let status = self.registers.read(at);
            self.registers
                .write(at, status | PORT_POWER | (status & PORT_CHANGES));
        }
        sleep_milliseconds(100);
    }

    fn portsc(&self, port: u8) -> u64 {
        self.op + 0x44 + u64::from(port - 1) * 4
    }

    fn physical(&self, offset: u64) -> u64 {
        self.dma.physical(offset)
    }

    fn write32(&self, offset: u64, value: u32) {
        self.dma.write_u32(offset, value);
    }

    fn read32(&self, offset: u64) -> u32 {
        self.dma.read_u32(offset)
    }

    fn zero_slot(&self, offset: u64) {
        for index in 0..SLOT_BYTES / 8 {
            self.dma.write_u64(offset + index * 8, 0);
        }
    }

    fn device_page(depth: usize) -> u64 {
        (DEVICE_PAGE + depth as u64) * PAGE_BYTES
    }

    fn control_qh_offset(depth: usize) -> u64 {
        Self::device_page(depth)
    }

    fn interrupt_qh_offset(depth: usize) -> u64 {
        Self::device_page(depth) + SLOT_BYTES
    }

    fn qtd_offset(depth: usize, index: u64) -> u64 {
        Self::device_page(depth) + 2 * SLOT_BYTES + index * SLOT_BYTES
    }

    fn qh_link(&self, offset: u64) -> u32 {
        (self.physical(offset) as u32 & !0x1f) | LINK_QH
    }

    /// Rewrite the horizontal links from the table of linked queue heads, head first. Called
    /// only with the async schedule off, so the controller cannot fetch a half-rewritten list.
    fn relink(&self) {
        let head = HEAD_PAGE * PAGE_BYTES;
        let first = self
            .linked
            .first()
            .map_or(TERMINATE, |qh| self.qh_link(*qh));
        self.write32(head, first);
        for (index, qh) in self.linked.iter().enumerate() {
            let next = self
                .linked
                .get(index + 1)
                .map_or(TERMINATE, |next| self.qh_link(*next));
            self.write32(*qh, next);
        }
    }

    fn link_qh(&mut self, offset: u64) {
        self.linked.push(offset);
        self.relink();
    }

    fn unlink_qh(&mut self, offset: u64) {
        self.linked.retain(|qh| *qh != offset);
        self.relink();
    }

    fn async_on(&self) {
        self.write_op(0x00, self.read_op(0x00) | USBCMD_ASYNC);
    }

    fn async_off(&self) {
        self.write_op(0x00, self.read_op(0x00) & !USBCMD_ASYNC);
        std::thread::sleep(Duration::from_millis(1));
    }

    /// Endpoint characteristics for one endpoint. `control` adds the control-endpoint flag for
    /// a full- or low-speed endpoint (a high-speed one takes its toggle from the qTD instead)
    /// and software toggle control either way, as Linux's EHCI driver programs it.
    fn chars(address: u8, endpoint: u8, speed: Speed, packet: u16, control: bool) -> u32 {
        let eps = match speed {
            Speed::Full => 0 << 12,
            Speed::Low => 1 << 12,
            Speed::High => 2 << 12,
            _ => 0 << 12,
        };
        let mut chars = u32::from(address & 0x7f)
            | (u32::from(endpoint & 0x0f) << 8)
            | eps
            | ((u32::from(packet) & 0x7ff) << 16)
            | (0x0f << 28);
        if control {
            if speed != Speed::High {
                chars |= 1 << 27;
            }
            chars |= 1 << 14;
        }
        chars
    }

    /// Endpoint capabilities: a high-bandwidth multiplier of one, and the hub address and port
    /// a split transaction goes through, for a device behind a hub.
    fn caps(hub_address: u8, hub_port: u8) -> u32 {
        (1 << 30) | (u32::from(hub_address & 0x7f) << 16) | (u32::from(hub_port & 0x7f) << 23)
    }

    /// Write one queue head, idle: linked nowhere yet, its overlay terminated and inactive.
    fn make_qh(&self, offset: u64, chars: u32, caps: u32) {
        self.zero_slot(offset);
        self.write32(offset, TERMINATE);
        self.write32(offset + 4, chars);
        self.write32(offset + 8, caps);
        self.write32(offset + 12, TERMINATE);
        self.write32(offset + 16, TERMINATE);
        self.write32(offset + 20, TERMINATE);
    }

    /// Write one qTD. The token goes last, after the buffer pointers, so the controller never
    /// sees an active token naming a half-built descriptor.
    fn make_qtd(&self, offset: u64, token: u32, buffer: u64, next: Option<u64>) {
        self.zero_slot(offset);
        self.write32(
            offset,
            next.map_or(TERMINATE, |at| self.physical(at) as u32 & !0x1f),
        );
        self.write32(offset + 4, TERMINATE);
        self.write32(offset + 12, buffer as u32);
        self.write32(offset + 8, token);
    }

    fn token(pid: u32, total_bytes: u16, toggle: bool) -> u32 {
        TOKEN_ACTIVE
            | TOKEN_CERR
            | (pid << 8)
            | (u32::from(total_bytes) << 16)
            | u32::from(toggle) << 31
    }

    /// Point a QH's overlay at the qTD at `qtd` and make it active, the controller being off
    /// the async schedule while this runs.
    fn arm(&self, qh: u64, qtd: u64, token: u32) {
        self.write32(qh + 16, self.physical(qtd) as u32 & !0x1f);
        self.write32(qh + 20, TERMINATE);
        self.write32(qh + 12, self.physical(qtd) as u32 & !0x1f);
        self.write32(qh + 24, token);
    }

    fn idle(&self, qh: u64) {
        self.write32(qh + 24, 0);
        self.write32(qh + 16, TERMINATE);
        self.write32(qh + 12, TERMINATE);
    }

    fn port_status(&self, port: u8) -> u32 {
        self.registers.read(self.portsc(port))
    }

    /// One control transfer against the QH of the device at `depth`, at the address its record
    /// holds (0 until the address step rewrites it).
    fn control_transfer(&mut self, depth: usize, setup: SetupPacket) -> Result<usize, Fail> {
        let device = self
            .devices
            .get(depth)
            .copied()
            .flatten()
            .ok_or(Fail::Gone)?;
        let length = usize::from(setup.length).min(PAGE_BYTES as usize);
        if length > 0 && !setup.is_device_to_host() {
            return Err(Fail::HostToDeviceData);
        }
        self.async_off();
        let bytes = setup.to_le_bytes();
        self.write32(
            SETUP_PAGE * PAGE_BYTES,
            u32::from_le_bytes(bytes[0..4].try_into().expect("four bytes")),
        );
        self.write32(
            SETUP_PAGE * PAGE_BYTES + 4,
            u32::from_le_bytes(bytes[4..8].try_into().expect("four bytes")),
        );
        let setup_qtd = Self::qtd_offset(depth, 0);
        let data_qtd = Self::qtd_offset(depth, 1);
        let status_qtd = Self::qtd_offset(depth, 2);
        let (data_token, status_pid, status_at) = if length > 0 {
            (Self::token(1, length as u16, true), 0, status_qtd)
        } else {
            (0, 1, data_qtd)
        };
        let setup_token = Self::token(2, 8, false);
        if length > 0 {
            let status_token = Self::token(status_pid, 0, true);
            self.make_qtd(status_qtd, status_token, 0, None);
            self.make_qtd(
                data_qtd,
                data_token,
                self.physical(DATA_PAGE * PAGE_BYTES),
                Some(status_qtd),
            );
            self.make_qtd(
                setup_qtd,
                setup_token,
                self.physical(SETUP_PAGE * PAGE_BYTES),
                Some(data_qtd),
            );
        } else {
            let status_token = Self::token(status_pid, 0, true);
            self.make_qtd(status_qtd, status_token, 0, None);
            self.make_qtd(
                setup_qtd,
                setup_token,
                self.physical(SETUP_PAGE * PAGE_BYTES),
                Some(status_qtd),
            );
        }
        self.arm(device.control_qh, setup_qtd, setup_token);
        self.async_on();
        let end = deadline(CONTROL_TIMEOUT_MILLISECONDS);
        let outcome = loop {
            let overlay = self.read32(device.control_qh + 24);
            if overlay & TOKEN_ACTIVE == 0 {
                break Ok(());
            }
            if is_past(end) {
                break Err(Fail::Timeout);
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        self.async_off();
        if outcome.is_err() {
            self.idle(device.control_qh);
            return outcome.map(|()| 0);
        }
        let final_token = if length > 0 {
            self.read32(data_qtd + 8)
        } else {
            self.read32(status_at + 8)
        };
        let status_token = self.read32(status_qtd + 8);
        self.idle(device.control_qh);
        let errors = (final_token | status_token) & TOKEN_ERRORS;
        // A short data stage ends the transfer successfully: the status stage still ran, and
        // the residual in the data token says how much arrived.
        let halted = final_token & (1 << 6) != 0 && length == 0;
        if errors != 0 && halted {
            return Err(Fail::Code((final_token & 0xff) as u8));
        }
        if length > 0 {
            let residual = ((final_token >> 16) & 0x7fff) as usize;
            Ok(length.saturating_sub(residual))
        } else {
            Ok(0)
        }
    }
}

impl ControllerHost for Host {
    type Pipe = EhciPipe;

    fn maximum_ports(&self) -> u8 {
        self.ports
    }

    fn settle_ports(&self) -> bool {
        let sample = |host: &Host| {
            (1..=host.ports).fold(0u32, |bits, port| {
                if host.port_status(port) & PORT_CONNECT != 0 {
                    bits | (1 << port)
                } else {
                    bits
                }
            })
        };
        let end = deadline(SETTLE_TIMEOUT_MILLISECONDS);
        let mut previous = sample(self);
        let mut still = 0;
        while !is_past(end) {
            sleep_milliseconds(10);
            let now = sample(self);
            if now == previous {
                still += 1;
                if still >= 5 {
                    return true;
                }
            } else {
                still = 0;
                previous = now;
            }
        }
        false
    }

    fn port_connected(&self, port: u8) -> bool {
        port >= 1 && port <= self.ports && self.port_status(port) & PORT_CONNECT != 0
    }

    fn reset_root_port(&self, port: u8) -> Result<Speed, Fail> {
        if port == 0 || port > self.ports {
            return Err(Fail::NoRoom);
        }
        let at = self.portsc(port);
        let status = self.registers.read(at);
        if status & PORT_CONNECT == 0 {
            return Err(Fail::Gone);
        }
        let mut value = status | (status & PORT_CHANGES);
        if self.port_power {
            value |= PORT_POWER;
        }
        value = (value | PORT_RESET) & !PORT_ENABLED;
        self.registers.write(at, value);
        sleep_milliseconds(RESET_HOLD_MILLISECONDS);
        let status = self.registers.read(at);
        self.registers
            .write(at, (status | (status & PORT_CHANGES)) & !PORT_RESET);
        let end = deadline(RESET_TIMEOUT_MILLISECONDS);
        while self.registers.read(at) & PORT_RESET != 0 {
            if is_past(end) {
                return Err(Fail::Timeout);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        sleep_milliseconds(RESET_RECOVERY_MILLISECONDS);
        let status = self.registers.read(at);
        // The hardware sets the enable bit only when the reset determined a high-speed device;
        // a full- or low-speed device on an EHCI root port belongs to a companion controller.
        if status & PORT_ENABLED != 0 {
            Ok(Speed::High)
        } else {
            Err(Fail::NotEnabled)
        }
    }

    fn disable_root_port(&self, port: u8) {
        if port == 0 || port > self.ports {
            return;
        }
        let at = self.portsc(port);
        let status = self.registers.read(at);
        self.registers
            .write(at, (status | (status & PORT_CHANGES)) & !PORT_ENABLED);
    }

    fn root_location(&self, port: u8, speed: Speed) -> DeviceLocation {
        DeviceLocation {
            path: Path {
                root_port: port,
                route: 0,
            },
            speed,
            hub_port: 0,
        }
    }

    fn child_location(
        &self,
        parent_depth: usize,
        hub_port: u8,
        speed: Speed,
    ) -> Option<DeviceLocation> {
        let parent = self.devices.get(parent_depth).copied().flatten()?;
        let mut route = parent.location.path.route;
        let mut shift = 0u32;
        let mut rest = route;
        while rest & 0xf != 0 {
            shift += 4;
            rest >>= 4;
        }
        if shift >= 20 {
            return None;
        }
        route |= u32::from(hub_port) << shift;
        Some(DeviceLocation {
            path: Path {
                root_port: parent.location.path.root_port,
                route,
            },
            speed,
            hub_port,
        })
    }

    fn take_device(
        &mut self,
        depth: usize,
        location: &DeviceLocation,
        maximum_packet_size_bytes: u16,
    ) -> Result<u8, Fail> {
        if depth >= DEVICES || location.speed == Speed::Super {
            return Err(Fail::NoRoom);
        }
        let hub_address = if location.hub_port > 0 {
            self.devices
                .get(depth.wrapping_sub(1))
                .copied()
                .flatten()
                .ok_or(Fail::Gone)?
                .address
        } else {
            0
        };
        self.async_off();
        let qh = Self::control_qh_offset(depth);
        self.make_qh(
            qh,
            Self::chars(0, 0, location.speed, maximum_packet_size_bytes, true),
            Self::caps(hub_address, location.hub_port),
        );
        self.link_qh(qh);
        self.devices[depth] = Some(DeviceState {
            location: *location,
            address: 0,
            control_qh: qh,
            interrupt_qh: None,
        });
        Ok(0)
    }

    fn assign_bus_address(
        &mut self,
        depth: usize,
        maximum_packet_size_bytes: u16,
    ) -> Result<u8, Fail> {
        let device = self
            .devices
            .get(depth)
            .copied()
            .flatten()
            .ok_or(Fail::Gone)?;
        let address = self.next_address;
        if address >= 128 {
            return Err(Fail::NoRoom);
        }
        self.next_address += 1;
        // The device's control packet size is known now, before it moves to its address.
        let chars = self.read32(device.control_qh + 4);
        let chars = (chars & !(0x7ff << 16)) | (u32::from(maximum_packet_size_bytes) << 16);
        self.write32(device.control_qh + 4, chars);
        let moved = self.control_transfer(depth, SetupPacket::set_bus_address(address));
        moved?;
        let chars = self.read32(device.control_qh + 4);
        self.write32(device.control_qh + 4, (chars & !0x7f) | u32::from(address));
        if let Some(device) = self.devices[depth].as_mut() {
            device.address = address;
        }
        Ok(address)
    }

    fn transfer(&mut self, depth: usize, setup: SetupPacket) -> Result<usize, Fail> {
        match self.control_transfer(depth, setup) {
            Err(Fail::Timeout) => {
                self.release(depth);
                Err(Fail::Timeout)
            }
            other => other,
        }
    }

    fn control_buffer(&self, length: usize) -> &[u8] {
        self.dma.slice(DATA_PAGE * PAGE_BYTES, length)
    }

    fn report_buffer(&self, length: usize) -> &[u8] {
        self.dma.slice(REPORT_PAGE * PAGE_BYTES, length)
    }

    fn note_hub(
        &mut self,
        depth: usize,
        _ports: u8,
        _think_time_bit_times: u8,
    ) -> Result<(), Fail> {
        // The transaction translator is scheduled by the hardware from each child QH's hub
        // fields; the hub descriptor's own numbers change nothing the controller is told.
        if self.devices.get(depth).is_some_and(Option::is_some) {
            Ok(())
        } else {
            Err(Fail::Gone)
        }
    }

    fn open_interrupt_in(
        &mut self,
        depth: usize,
        endpoint: u8,
        maximum_packet_size_bytes: u16,
        _interval: u8,
    ) -> Result<EhciPipe, Fail> {
        let device = self
            .devices
            .get(depth)
            .copied()
            .flatten()
            .ok_or(Fail::Gone)?;
        let hub_address = if device.location.hub_port > 0 {
            self.devices
                .get(depth.wrapping_sub(1))
                .copied()
                .flatten()
                .ok_or(Fail::Gone)?
                .address
        } else {
            0
        };
        self.async_off();
        let qh = Self::interrupt_qh_offset(depth);
        self.make_qh(
            qh,
            Self::chars(
                device.address,
                endpoint,
                device.location.speed,
                maximum_packet_size_bytes,
                false,
            ),
            Self::caps(hub_address, device.location.hub_port),
        );
        self.link_qh(qh);
        if let Some(device) = self.devices[depth].as_mut() {
            device.interrupt_qh = Some(qh);
        }
        Ok(EhciPipe {
            qh,
            qtd: Self::qtd_offset(depth, 3),
            toggle: false,
        })
    }

    fn receive(
        &mut self,
        depth: usize,
        pipe: &mut EhciPipe,
        length: usize,
        milliseconds: u64,
    ) -> Result<usize, Fail> {
        if self.devices.get(depth).copied().flatten().is_none() {
            return Err(Fail::Gone);
        }
        self.async_off();
        let token = Self::token(1, length as u16, pipe.toggle);
        self.make_qtd(
            pipe.qtd,
            token,
            self.physical(REPORT_PAGE * PAGE_BYTES),
            None,
        );
        self.arm(pipe.qh, pipe.qtd, token);
        self.async_on();
        let end = deadline(milliseconds);
        let mut outcome = Err(Fail::Timeout);
        while !is_past(end) {
            if self.read32(pipe.qtd + 8) & TOKEN_ACTIVE == 0 {
                outcome = Ok(());
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let toggle = self.read32(pipe.qh + 24) >> 31 != 0;
        self.async_off();
        outcome?;
        let token = self.read32(pipe.qtd + 8);
        self.idle(pipe.qh);
        if token & TOKEN_ERRORS != 0 {
            return Err(Fail::Code((token & 0xff) as u8));
        }
        pipe.toggle = toggle;
        let residual = ((token >> 16) & 0x7fff) as usize;
        Ok(length.saturating_sub(residual))
    }

    fn device_location(&self, depth: usize) -> Option<DeviceLocation> {
        self.devices
            .get(depth)
            .copied()
            .flatten()
            .map(|device| device.location)
    }

    fn release(&mut self, depth: usize) {
        let Some(device) = self.devices.get(depth).copied().flatten() else {
            return;
        };
        self.async_off();
        self.unlink_qh(device.control_qh);
        if let Some(qh) = device.interrupt_qh {
            self.unlink_qh(qh);
        }
        self.zero_slot(device.control_qh);
        if let Some(qh) = device.interrupt_qh {
            self.zero_slot(qh);
        }
        if let Some(slot) = self.devices.get_mut(depth) {
            *slot = None;
        }
    }

    fn halt(&mut self) {
        self.write_op(0x00, self.read_op(0x00) & !USBCMD_RUN);
        let end = deadline(RESET_TIMEOUT_MILLISECONDS);
        while self.read_op(0x04) & USBSTS_HALTED == 0 && !is_past(end) {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
