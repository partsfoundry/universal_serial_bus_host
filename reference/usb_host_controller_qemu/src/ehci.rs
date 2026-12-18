//! The Universal Serial Bus (USB) Enhanced Host Controller Interface (EHCI) adapter: a polled
//! driver written against the EHCI 1.0 specification's register and descriptor layouts.
//!
//! No partsfoundry crate holds EHCI's arithmetic the way `extensible_host_controller_interface`
//! holds the xHCI controller's, so this module keeps it, limited to what the shared walk needs.
//! Each device gets a queue head (QH) for its control endpoint on the asynchronous schedule, a
//! circular list whose first queue head carries the head-of-reclamation flag (section 4.8). A
//! boot keyboard's interrupt endpoint gets a queue head on the periodic schedule, which every
//! entry of the frame list names, so the controller polls it once a frame whatever the endpoint's
//! interval (section 4.6). Each transfer is a chain of queue element transfer descriptors (qTDs)
//! that the adapter builds, hands to the queue head through its overlay's next pointer (section
//! 4.10.2), and polls. A full- or low-speed device behind a high-speed hub gets split
//! transactions: its queue heads name the nearest high-speed hub above it and the port of that
//! hub its path leaves through, and an interrupt queue head also gets start- and complete-split
//! masks (section 4.12).
//!
//! Addressing is the adapter's job, as EHCI leaves it to host software: each device is taken at
//! address 0, and the address step takes the next address not yet used, sends `SET_ADDRESS` to
//! address 0, and only then rewrites the queue head's address field.
//!
//! The adapter turns a schedule on only while a transfer on it runs, and changes a list only
//! while the controller has that schedule off. It programs 32-bit pointers only, so it refuses a
//! direct memory access (DMA) page at or above 4 GiB.

use std::time::Duration;

use universal_serial_bus_host::descriptor::Speed;
use universal_serial_bus_host::request::SetupPacket;

use crate::device::Path;
use crate::host::{
    ControllerHost, DEVICES, DeviceLocation, Fail, deadline, is_past, sleep_milliseconds,
};
use crate::memory::{DirectMemoryAccess, PAGE_BYTES, Registers};

/// The async schedule head QH's page.
const HEAD_PAGE: u64 = 0;
/// The periodic frame list's page.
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

/// A QH or qTD slot's size in the DMA region. Both structures align to 32 bytes, and a queue
/// head is 68 bytes when the controller addresses 64 bits (host controller capability parameters
/// (HCCPARAMS), bit 0, which a real `ICH9` sets and QEMU's model does not: it reads `0x80`, appendix
/// B), so a 64-byte slot would run four bytes into the next one. A qTD's 52 bytes fit. One device
/// page then holds six 128-byte slots, 768 bytes.
const SLOT_BYTES: u64 = 128;
/// The linked-list terminate pattern: bit 0 set, everything else zero.
const TERMINATE: u32 = 1;
/// The horizontal-link type bits for a queue head.
const LINK_QH: u32 = 1 << 1;

/// USB command (USBCMD) bits: run/stop, host-controller reset, periodic enable, async enable.
const USBCMD_RUN: u32 = 1 << 0;
const USBCMD_RESET: u32 = 1 << 1;
const USBCMD_PERIODIC: u32 = 1 << 4;
const USBCMD_ASYNC: u32 = 1 << 5;
/// Bits 23:16 are the interrupt threshold, in microframes; zero is reserved (section 2.3.1), and
/// FreeBSD writes `EHCI_CMD_ITC_1 | EHCI_CMD_RS`.
const USBCMD_INTERRUPT_THRESHOLD_1: u32 = 1 << 16;
/// USB status (USBSTS) bits: the controller is halted, and the periodic and async schedules run.
const USBSTS_HALTED: u32 = 1 << 12;
const USBSTS_PERIODIC: u32 = 1 << 14;
const USBSTS_ASYNC: u32 = 1 << 15;
/// Bits of the port status and control register, `PORTSC`, that the adapter reads and writes.
const PORT_CONNECT: u32 = 1 << 0;
const PORT_ENABLED: u32 = 1 << 2;
const PORT_RESET: u32 = 1 << 8;
const PORT_LINE_STATUS: u32 = 3 << 10;
/// The line status, bits 11:10: 01b is the K state, which only a low-speed device shows (table 2-16).
const PORT_LINE_STATUS_K: u32 = 1 << 10;
const PORT_POWER: u32 = 1 << 12;
const PORT_OWNER: u32 = 1 << 13;
/// The `PORTSC` change bits, cleared by writing a one back.
const PORT_CHANGES: u32 = (1 << 1) | (1 << 3) | (1 << 5);

/// A queue transfer descriptor token's fields.
const TOKEN_ACTIVE: u32 = 1 << 7;
/// The halted bit, which a device stall or a failed transaction sets.
const TOKEN_HALTED: u32 = 1 << 6;
/// The error counter's starting value, 3, in bits 11:10: the controller retries a failed
/// transaction up to three times before it halts the qTD.
const TOKEN_CERR: u32 = 3 << 10;

/// How long to wait for a control transfer, the USB 2.0 bound the xHCI adapter waits by.
const CONTROL_TIMEOUT_MILLISECONDS: u64 = 5000;
/// How long a schedule's enable bit may take to show in its status bit.
const SCHEDULE_TIMEOUT_MILLISECONDS: u64 = 20;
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
    bus_address: u8,
    control_qh: u64,
    interrupt_qh: Option<u64>,
}

/// An open interrupt endpoint: its QH and the qTD it requeues per report.
pub struct EhciPipe {
    qh: u64,
    qtd: u64,
}

/// The EHCI controller and every device the walk holds.
pub struct Host {
    registers: Registers,
    operational_offset: u64,
    ports: u8,
    port_power: bool,
    direct_memory_access: DirectMemoryAccess,
    devices: [Option<DeviceState>; DEVICES],
    linked: Vec<u64>,
    periodic: Vec<u64>,
    next_bus_address: u8,
}

impl Host {
    /// **Halt, reset, lay out the empty schedules, run.** The controller is the driver's
    /// from here; firmware may have left it running with ports routed to a companion.
    pub fn bring_up(registers: Registers) -> Result<Host, String> {
        let capability_length = u64::from(registers.read(0) as u8);
        if capability_length == 0 {
            return Err("EHCI capability length is zero".into());
        }
        let params = registers.read(4);
        let ports = (params & 0x0f).max(1) as u8;
        let port_power = params & (1 << 4) != 0;
        let direct_memory_access = DirectMemoryAccess::new(WORK_PAGES)?;
        // The controller takes a 32-bit pointer, so a page it cannot name would become a silent
        // wrong address; refuse the controller instead (sections 4.1 and 3.3.1).
        for p in 0..WORK_PAGES {
            if direct_memory_access.physical(p * PAGE_BYTES) + PAGE_BYTES > 1 << 32 {
                return Err(format!(
                    "EHCI direct memory access (DMA) page {p} is at or above 4 GiB, and this adapter programs 32-bit pointers only"
                ));
            }
        }
        let mut host = Host {
            registers,
            operational_offset: capability_length,
            ports,
            port_power,
            direct_memory_access,
            devices: [None; DEVICES],
            linked: Vec::new(),
            periodic: Vec::new(),
            next_bus_address: 1,
        };
        host.stop()?;
        host.reset()?;
        host.lay_out();
        host.write_operational(0x00, USBCMD_INTERRUPT_THRESHOLD_1 | USBCMD_RUN);
        let end = deadline(RESET_TIMEOUT_MILLISECONDS);
        while host.read_operational(0x04) & USBSTS_HALTED != 0 {
            if is_past(end) {
                return Err("EHCI controller did not leave the halted state".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        // The configure flag register, `CONFIGFLAG`, routes every port to this controller rather
        // than to a companion; software writes it only after the controller runs (section 4.1).
        host.write_operational(0x40, 1);
        sleep_milliseconds(5);
        host.power_ports();
        Ok(host)
    }

    fn read_operational(&self, offset: u64) -> u32 {
        self.registers.read(self.operational_offset + offset)
    }

    fn write_operational(&self, offset: u64, value: u32) {
        self.registers
            .write(self.operational_offset + offset, value);
    }

    fn stop(&self) -> Result<(), String> {
        self.write_operational(
            0x00,
            self.read_operational(0x00) & !(USBCMD_RUN | USBCMD_ASYNC | USBCMD_PERIODIC),
        );
        let end = deadline(RESET_TIMEOUT_MILLISECONDS);
        while self.read_operational(0x04) & USBSTS_HALTED == 0 {
            if is_past(end) {
                return Err("EHCI controller did not halt".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    fn reset(&self) -> Result<(), String> {
        self.write_operational(0x00, self.read_operational(0x00) | USBCMD_RESET);
        let end = deadline(RESET_TIMEOUT_MILLISECONDS);
        while self.read_operational(0x00) & USBCMD_RESET != 0 {
            if is_past(end) {
                return Err("EHCI controller reset did not finish".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    fn lay_out(&mut self) {
        // Every frame list entry terminates until an interrupt endpoint arrives, so a stray
        // periodic enable finds an empty schedule rather than pointers at page zero.
        self.relink_periodic();
        self.zero_slot(HEAD_PAGE * PAGE_BYTES);
        let head = HEAD_PAGE * PAGE_BYTES;
        // The head queue head: high speed with a 64-byte packet and the head-of-reclamation flag
        // (section 4.8), its overlay token halted so the controller never runs it on its own
        // (section 4.10.1), and a horizontal link to itself until a device queue head joins.
        self.write_u32(head, self.qh_link(head));
        self.write_u32(head + 4, (1 << 15) | (2 << 12) | (64 << 16));
        self.write_u32(head + 8, 1 << 30);
        self.write_u32(head + 16, TERMINATE);
        self.write_u32(head + 20, TERMINATE);
        self.write_u32(head + 24, TOKEN_HALTED);
        self.write_operational(0x10, 0);
        self.write_operational(0x14, self.physical(FRAME_LIST_PAGE * PAGE_BYTES) as u32);
        self.write_operational(0x18, self.physical(head) as u32);
        self.write_operational(0x08, 0);
        self.write_operational(0x04, 0x3f);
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
        self.operational_offset + 0x44 + u64::from(port - 1) * 4
    }

    fn physical(&self, offset: u64) -> u64 {
        self.direct_memory_access.physical(offset)
    }

    fn write_u32(&self, offset: u64, value: u32) {
        self.direct_memory_access.write_u32(offset, value);
    }

    fn read_u32(&self, offset: u64) -> u32 {
        self.direct_memory_access.read_u32(offset)
    }

    fn zero_slot(&self, offset: u64) {
        for index in 0..SLOT_BYTES / 8 {
            self.direct_memory_access.write_u64(offset + index * 8, 0);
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

    /// Rewrite the horizontal links of the asynchronous list from the table of linked queue
    /// heads: the head, then each queue head in turn, back to the head (section 4.8). Called only
    /// with the async schedule off, so the controller cannot fetch a half-rewritten list.
    fn relink(&self) {
        let head = HEAD_PAGE * PAGE_BYTES;
        let first = self.linked.first().map_or(head, |qh| *qh);
        self.write_u32(head, self.qh_link(first));
        for (index, qh) in self.linked.iter().enumerate() {
            let next = self.linked.get(index + 1).map_or(head, |next| *next);
            self.write_u32(*qh, self.qh_link(next));
        }
    }

    /// Rewrite the periodic schedule: every frame list entry names the first periodic queue head,
    /// the heads chain in turn, and the last link terminates. Called only with the periodic
    /// schedule off.
    fn relink_periodic(&self) {
        let first = self
            .periodic
            .first()
            .map_or(TERMINATE, |qh| self.qh_link(*qh));
        for entry in 0..1024 {
            self.write_u32(FRAME_LIST_PAGE * PAGE_BYTES + entry * 4, first);
        }
        for (index, qh) in self.periodic.iter().enumerate() {
            let next = self
                .periodic
                .get(index + 1)
                .map_or(TERMINATE, |next| self.qh_link(*next));
            self.write_u32(*qh, next);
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

    /// Turn a schedule on or off and wait until the controller agrees. Software changes a
    /// schedule's enable bit only while its status bit matches it (EHCI 1.0 sections 4.6 and 4.8).
    fn schedule(&self, enable: u32, status: u32, on: bool) -> Result<(), Fail> {
        // The first wait is for the enable bit and its status bit to agree, whatever `on` asks:
        // a schedule whose bit is set but whose status has not followed would otherwise read as
        // off, and the write below would be lost.
        let end = deadline(SCHEDULE_TIMEOUT_MILLISECONDS);
        loop {
            let requested = self.read_operational(0x00) & enable != 0;
            let shown = self.read_operational(0x04) & status != 0;
            if requested == shown {
                break;
            }
            if is_past(end) {
                return Err(Fail::Timeout);
            }
            sleep_milliseconds(1);
        }
        if (self.read_operational(0x00) & enable != 0) == on {
            return Ok(());
        }
        let command = self.read_operational(0x00);
        let command = if on {
            command | enable
        } else {
            command & !enable
        };
        self.write_operational(0x00, command);
        let end = deadline(SCHEDULE_TIMEOUT_MILLISECONDS);
        loop {
            if (self.read_operational(0x04) & status != 0) == on {
                return Ok(());
            }
            if is_past(end) {
                return Err(Fail::Timeout);
            }
            sleep_milliseconds(1);
        }
    }

    /// Endpoint characteristics for one endpoint. `control` adds the control-endpoint flag for
    /// a full- or low-speed endpoint (a high-speed one takes its toggle from the qTD instead)
    /// and software toggle control either way, as Linux's EHCI driver programs it.
    fn chars(bus_address: u8, endpoint: u8, speed: Speed, packet: u16, control: bool) -> u32 {
        let eps = match speed {
            Speed::Full => 0 << 12,
            Speed::Low => 1 << 12,
            Speed::High => 2 << 12,
            _ => 0 << 12,
        };
        let mut chars = u32::from(bus_address & 0x7f)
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

    /// Endpoint capabilities (section 3.6): a high-bandwidth multiplier of one, the start- and
    /// complete-split masks a periodic endpoint needs, and the hub bus address and port a split
    /// transaction goes through (section 4.12).
    fn endpoint_capabilities(
        hub_bus_address: u8,
        hub_port: u8,
        start_mask: u8,
        complete_mask: u8,
    ) -> u32 {
        (1 << 30)
            | (u32::from(hub_port & 0x7f) << 23)
            | (u32::from(hub_bus_address & 0x7f) << 16)
            | (u32::from(complete_mask) << 8)
            | u32::from(start_mask)
    }

    /// Write one queue head, idle: linked nowhere yet, its overlay terminated and inactive.
    fn make_qh(&self, offset: u64, chars: u32, capabilities: u32) {
        self.zero_slot(offset);
        self.write_u32(offset, TERMINATE);
        self.write_u32(offset + 4, chars);
        self.write_u32(offset + 8, capabilities);
        self.write_u32(offset + 12, TERMINATE);
        self.write_u32(offset + 16, TERMINATE);
        self.write_u32(offset + 20, TERMINATE);
    }

    /// Write one qTD. The token goes last, after the buffer pointers, so the controller never
    /// sees an active token naming a half-built descriptor.
    fn make_qtd(&self, offset: u64, token: u32, buffer: u64, next: Option<u64>) {
        self.zero_slot(offset);
        self.write_u32(
            offset,
            next.map_or(TERMINATE, |at| self.physical(at) as u32 & !0x1f),
        );
        self.write_u32(offset + 4, TERMINATE);
        self.write_u32(offset + 12, buffer as u32);
        self.write_u32(offset + 8, token);
    }

    fn token(pid: u32, total_bytes: u16, toggle: bool) -> u32 {
        TOKEN_ACTIVE
            | TOKEN_CERR
            | (pid << 8)
            | (u32::from(total_bytes) << 16)
            | u32::from(toggle) << 31
    }

    /// Hand the qTD at `qtd` to the queue head at `qh` through its overlay, in the order section
    /// 4.10.2 gives: the next pointer, the alternate next, the token. The token keeps the data
    /// toggle and the ping state and clears active and halted, and the current qTD pointer is
    /// left alone.
    fn arm(&self, qh: u64, qtd: u64) {
        self.write_u32(qh + 16, self.physical(qtd) as u32 & !0x1f);
        self.write_u32(qh + 20, TERMINATE);
        let token = self.read_u32(qh + 24) & ((1 << 31) | 1);
        self.write_u32(qh + 24, token);
    }

    /// Take the queue head at `qh` out of the schedule: terminate its overlay pointers and clear
    /// active and halted from its token, in the same order.
    fn idle(&self, qh: u64) {
        self.write_u32(qh + 16, TERMINATE);
        self.write_u32(qh + 20, TERMINATE);
        let token = self.read_u32(qh + 24) & ((1 << 31) | 1);
        self.write_u32(qh + 24, token);
    }

    fn port_status(&self, port: u8) -> u32 {
        self.registers.read(self.portsc(port))
    }

    /// How a chain of qTDs stands now: `Some(Err(Fail::Code(..)))` when one has halted,
    /// `Some(Ok(()))` when the last is no longer active, `None` while it runs.
    fn chain_outcome(&self, qtds: &[u64]) -> Option<Result<(), Fail>> {
        for qtd in qtds {
            let token = self.read_u32(qtd + 8);
            if token & TOKEN_ACTIVE != 0 {
                return None;
            }
            if token & TOKEN_HALTED != 0 {
                return Some(Err(Fail::Code((token & 0xff) as u8)));
            }
        }
        qtds.last().map(|_| Ok(()))
    }

    /// Poll a chain of qTDs every millisecond until it ends or `milliseconds` pass, when it
    /// gives `Err(Fail::Timeout)`.
    fn wait_for_chain(&self, qtds: &[u64], milliseconds: u64) -> Result<(), Fail> {
        let end = deadline(milliseconds);
        loop {
            if let Some(outcome) = self.chain_outcome(qtds) {
                return outcome;
            }
            if is_past(end) {
                return Err(Fail::Timeout);
            }
            sleep_milliseconds(1);
        }
    }

    /// The hub bus address and port number a full- or low-speed device's split transactions go
    /// through: the nearest high-speed hub above it, and the port of that hub its path leaves
    /// through (EHCI 1.0 section 4.12). A high-speed device has none, `(0, 0)`.
    fn transaction_translator(
        &self,
        depth: usize,
        location: &DeviceLocation,
    ) -> Result<(u8, u8), Fail> {
        if location.speed == Speed::High {
            return Ok((0, 0));
        }
        let mut port = location.hub_port;
        for ancestor in (0..depth).rev() {
            let device = self
                .devices
                .get(ancestor)
                .copied()
                .flatten()
                .ok_or(Fail::Gone)?;
            if device.location.speed == Speed::High {
                return Ok((device.bus_address, port));
            }
            port = device.location.hub_port;
        }
        Err(Fail::NotEnabled)
    }

    /// Give the port to its companion controller (EHCI 1.0 section 4.2.2), which then owns the
    /// full- or low-speed device on it.
    fn hand_to_companion(&self, port: u8) {
        let at = self.portsc(port);
        let status = self.registers.read(at);
        self.registers.write(
            at,
            (status & !PORT_CHANGES & !PORT_ENABLED & !PORT_RESET) | PORT_OWNER,
        );
    }

    /// One control transfer against the QH of the device at `depth`, at the bus address its
    /// record holds (0 until the address step rewrites it).
    fn control_transfer(&mut self, depth: usize, setup: SetupPacket) -> Result<usize, Fail> {
        let device = self
            .devices
            .get(depth)
            .copied()
            .flatten()
            .ok_or(Fail::Gone)?;
        let length = usize::from(setup.length_bytes).min(PAGE_BYTES as usize);
        if length > 0 && !setup.is_device_to_host() {
            return Err(Fail::HostToDeviceData);
        }
        self.schedule(USBCMD_ASYNC, USBSTS_ASYNC, false)?;
        let bytes = setup.to_le_bytes();
        self.write_u32(
            SETUP_PAGE * PAGE_BYTES,
            u32::from_le_bytes(bytes[0..4].try_into().expect("four bytes")),
        );
        self.write_u32(
            SETUP_PAGE * PAGE_BYTES + 4,
            u32::from_le_bytes(bytes[4..8].try_into().expect("four bytes")),
        );
        let setup_qtd = Self::qtd_offset(depth, 0);
        let data_qtd = Self::qtd_offset(depth, 1);
        let status_qtd = Self::qtd_offset(depth, 2);
        let setup_token = Self::token(2, 8, false);
        let setup_buffer = self.physical(SETUP_PAGE * PAGE_BYTES);
        let mut qtds = vec![setup_qtd];
        if length > 0 {
            self.make_qtd(status_qtd, Self::token(0, 0, true), 0, None);
            self.make_qtd(
                data_qtd,
                Self::token(1, length as u16, true),
                self.physical(DATA_PAGE * PAGE_BYTES),
                Some(status_qtd),
            );
            self.make_qtd(setup_qtd, setup_token, setup_buffer, Some(data_qtd));
            qtds.push(data_qtd);
        } else {
            self.make_qtd(status_qtd, Self::token(1, 0, true), 0, None);
            self.make_qtd(setup_qtd, setup_token, setup_buffer, Some(status_qtd));
        }
        qtds.push(status_qtd);
        self.arm(device.control_qh, setup_qtd);
        let waited = self
            .schedule(USBCMD_ASYNC, USBSTS_ASYNC, true)
            .and_then(|()| self.wait_for_chain(&qtds, CONTROL_TIMEOUT_MILLISECONDS));
        if self.schedule(USBCMD_ASYNC, USBSTS_ASYNC, false).is_err() {
            return Err(Fail::Timeout);
        }
        // A completion may land while the schedule stops, and its toggle matters; read the tokens
        // once more now that the controller has stopped before calling the transfer a timeout
        // (Linux and FreeBSD both do).
        let outcome = match waited {
            Err(Fail::Timeout) => self.chain_outcome(&qtds).unwrap_or(Err(Fail::Timeout)),
            other => other,
        };
        for qtd in &qtds {
            let token = self.read_u32(qtd + 8);
            self.write_u32(qtd + 8, token & !TOKEN_ACTIVE);
        }
        self.idle(device.control_qh);
        outcome?;
        if length > 0 {
            // A short data stage is a success: the residual in the data token says how much is
            // missing, and the status stage still ran.
            let residual = ((self.read_u32(data_qtd + 8) >> 16) & 0x7fff) as usize;
            Ok(length - residual)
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

    fn is_port_connected(&self, port: u8) -> bool {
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
        // A low-speed device shows the K state before a reset, and belongs to the companion
        // controller, so the port is handed over without one (section 4.2.2).
        if status & PORT_LINE_STATUS == PORT_LINE_STATUS_K {
            self.hand_to_companion(port);
            return Err(Fail::NotEnabled);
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
        // A port comes out of a reset enabled only for a high-speed device; a full-speed device
        // on an EHCI root port belongs to a companion controller (section 4.2.2).
        if status & PORT_ENABLED != 0 {
            Ok(Speed::High)
        } else {
            self.hand_to_companion(port);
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
        Some(DeviceLocation {
            path: parent.location.path.behind_hub(hub_port)?,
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
        let (hub_bus_address, hub_port) = self.transaction_translator(depth, location)?;
        self.schedule(USBCMD_ASYNC, USBSTS_ASYNC, false)?;
        let qh = Self::control_qh_offset(depth);
        self.make_qh(
            qh,
            Self::chars(0, 0, location.speed, maximum_packet_size_bytes, true),
            Self::endpoint_capabilities(hub_bus_address, hub_port, 0, 0),
        );
        self.link_qh(qh);
        self.devices[depth] = Some(DeviceState {
            location: *location,
            bus_address: 0,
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
        let bus_address = self.next_bus_address;
        if bus_address >= 128 {
            return Err(Fail::NoRoom);
        }
        self.next_bus_address += 1;
        // The device's control packet size is known now, before it moves to its bus address.
        let chars = self.read_u32(device.control_qh + 4);
        let chars = (chars & !(0x7ff << 16)) | (u32::from(maximum_packet_size_bytes) << 16);
        self.write_u32(device.control_qh + 4, chars);
        let moved = self.control_transfer(depth, SetupPacket::set_bus_address(bus_address));
        moved?;
        let chars = self.read_u32(device.control_qh + 4);
        self.write_u32(
            device.control_qh + 4,
            (chars & !0x7f) | u32::from(bus_address),
        );
        if let Some(device) = self.devices[depth].as_mut() {
            device.bus_address = bus_address;
        }
        Ok(bus_address)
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
        self.direct_memory_access
            .slice(DATA_PAGE * PAGE_BYTES, length)
    }

    fn report_buffer(&self, length: usize) -> &[u8] {
        self.direct_memory_access
            .slice(REPORT_PAGE * PAGE_BYTES, length)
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
        let (hub_bus_address, hub_port) = self.transaction_translator(depth, &device.location)?;
        self.schedule(USBCMD_PERIODIC, USBSTS_PERIODIC, false)?;
        let qh = Self::interrupt_qh_offset(depth);
        // A periodic queue head has a reload of zero (section 3.6; Linux's `qh_make`).
        let chars = Self::chars(
            device.bus_address,
            endpoint,
            device.location.speed,
            maximum_packet_size_bytes,
            false,
        ) & !(0x0f << 28);
        // A split interrupt endpoint completes in microframes 2 to 4, and a high-speed one needs
        // no split at all, whatever its path (section 4.12.2; Linux's `qh_make`).
        let complete_mask = match device.location.speed {
            Speed::Full | Speed::Low => 0x1c,
            _ => 0x00,
        };
        self.make_qh(
            qh,
            chars,
            Self::endpoint_capabilities(hub_bus_address, hub_port, 0x01, complete_mask),
        );
        self.periodic.push(qh);
        self.relink_periodic();
        if let Some(device) = self.devices[depth].as_mut() {
            device.interrupt_qh = Some(qh);
        }
        Ok(EhciPipe {
            qh,
            qtd: Self::qtd_offset(depth, 3),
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
        self.schedule(USBCMD_PERIODIC, USBSTS_PERIODIC, false)?;
        // The queue head keeps the data toggle, since its data toggle control bit is 0, so the
        // qTD's own toggle value is not what the controller uses.
        let token = Self::token(1, length as u16, false);
        self.make_qtd(
            pipe.qtd,
            token,
            self.physical(REPORT_PAGE * PAGE_BYTES),
            None,
        );
        self.arm(pipe.qh, pipe.qtd);
        let waited = self
            .schedule(USBCMD_PERIODIC, USBSTS_PERIODIC, true)
            .and_then(|()| self.wait_for_chain(&[pipe.qtd], milliseconds));
        if self
            .schedule(USBCMD_PERIODIC, USBSTS_PERIODIC, false)
            .is_err()
        {
            return Err(Fail::Timeout);
        }
        let outcome = match waited {
            Err(Fail::Timeout) => self
                .chain_outcome(&[pipe.qtd])
                .unwrap_or(Err(Fail::Timeout)),
            other => other,
        };
        let token = self.read_u32(pipe.qtd + 8);
        self.write_u32(pipe.qtd + 8, token & !TOKEN_ACTIVE);
        self.idle(pipe.qh);
        outcome?;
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
        let _ = self.schedule(USBCMD_ASYNC, USBSTS_ASYNC, false);
        self.unlink_qh(device.control_qh);
        self.zero_slot(device.control_qh);
        if let Some(qh) = device.interrupt_qh {
            let _ = self.schedule(USBCMD_PERIODIC, USBSTS_PERIODIC, false);
            self.periodic.retain(|held| *held != qh);
            self.relink_periodic();
            self.zero_slot(qh);
        }
        if let Some(slot) = self.devices.get_mut(depth) {
            *slot = None;
        }
    }

    fn halt(&mut self) {
        let _ = self.schedule(USBCMD_ASYNC, USBSTS_ASYNC, false);
        let _ = self.schedule(USBCMD_PERIODIC, USBSTS_PERIODIC, false);
        self.write_operational(0x00, self.read_operational(0x00) & !USBCMD_RUN);
        let end = deadline(RESET_TIMEOUT_MILLISECONDS);
        while self.read_operational(0x04) & USBSTS_HALTED == 0 && !is_past(end) {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
