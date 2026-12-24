//! The controller: its rings, its commands and transfers, and its bring-up, polled.
//!
//! The register and ring arithmetic is `extensible_host_controller_interface`'s; this module places
//! the values in the mapped register file and the direct memory access (DMA) pages, and waits for the
//! controller to answer.

use std::time::{Duration, Instant};

use extensible_host_controller_interface::context::{
    self, EndpointType, SlotContext, TransactionTranslatorThinkTime,
};
use extensible_host_controller_interface::port;
use extensible_host_controller_interface::{
    COMMAND_COMPLETION_TIMEOUT_MILLISECONDS, CONTROLLER_RESET_TIMEOUT_MILLISECONDS, Capabilities,
    CompletionCode, DeviceContextIndex, Direction, Event, EventRing, HALT_TIMEOUT_MILLISECONDS,
    PortNumber, PortSpeed, ProducerRing, SlotId, TransferByteCount, TransferRequestBlock,
    TransferRequestBlockPlacement, TransferType, registers,
};
use memory_address_kinds::VirtualDeviceAddress;
use universal_serial_bus_host::descriptor::Speed;
use universal_serial_bus_host::request::SetupPacket;

use crate::device::Path;
use crate::host::{ControllerHost, DeviceLocation, Fail, deadline, is_past, sleep_milliseconds};
use crate::memory::{DirectMemoryAccess, PAGE_BYTES, Registers};

/// The device context base address array: one pointer per slot, entry 0 the scratchpad array.
pub const DEVICE_CONTEXT_ARRAY: u64 = 0;
/// The command ring.
pub const COMMAND_RING: u64 = 1;
/// The event ring's one segment.
pub const EVENT_RING: u64 = 2;
/// The event ring segment table (one entry).
pub const EVENT_SEGMENT_TABLE: u64 = 3;
/// The input context, rewritten for each command that takes one.
pub const INPUT_CONTEXT: u64 = 4;
/// A device's interrupt endpoint's transfer ring.
pub const INTERRUPT_RING: u64 = 5;
/// The control transfers' data buffer: descriptors land here.
pub const CONTROL_BUFFER: u64 = 6;
/// The interrupt transfers' buffers: one page-sized slot per queued report.
pub const REPORT_BUFFERS: u64 = 7;
/// The scratchpad buffer array: one pointer per scratchpad page.
pub const SCRATCHPAD_ARRAY: u64 = 8;
/// The first of the device pages, [`MAXIMUM_DEVICES`] of them.
pub const DEVICE_PAGES: u64 = 9;
/// How many devices the driver holds a slot for at once.
pub const MAXIMUM_DEVICES: u8 = 9;
/// Where a device page holds the device's output device context.
pub const DEVICE_CONTEXT_OFFSET_BYTES: u64 = 0;
/// Where a device page holds endpoint 0's transfer ring.
pub const CONTROL_RING_OFFSET_BYTES: u64 = 2048;
/// How many transfer request blocks endpoint 0's ring holds, its link included.
pub const CONTROL_RING_ENTRIES: u16 = 64;
/// How many transfer request blocks a ring page holds, the last being its link.
pub const RING_ENTRIES: u16 = 256;
/// How many pages of the DMA region the driver uses, before the controller's scratchpads.
pub const WORK_PAGES: u64 = DEVICE_PAGES + MAXIMUM_DEVICES as u64;

/// How long to wait for a control transfer: the Universal Serial Bus (USB) 2.0 bound for a
/// standard request (section 9.2.6.4).
const CONTROL_TRANSFER_TIMEOUT_MILLISECONDS: u64 = 5000;

/// The Stop Endpoint command's transfer request block type (xHCI 1.2 Table 6-91), which the crate
/// has no builder for.
const STOP_ENDPOINT: u32 = 15;

/// The bit of Address Device's fourth dword that assigns no address (xHCI 1.2 section 6.4.3.4).
const BLOCK_SET_ADDRESS_REQUEST: u32 = 1 << 9;

/// How long to wait for the controller to leave the halted state after setting
/// [`registers::COMMAND_RUN`].
const RUN_TIMEOUT_MILLISECONDS: u64 = HALT_TIMEOUT_MILLISECONDS;

/// Where a keyboard's reports land, past the device pages: the interrupt transfers' own page.
pub const REPORT_OFFSET: u64 = REPORT_BUFFERS * PAGE_BYTES;

/// USB 2.0 section 7.1.7.5's reset recovery time, for a root port.
const RESET_RECOVERY_MILLISECONDS: u64 = 10;

/// A device holding a slot, on device page `DEVICE_PAGES + index`.
#[derive(Clone, Copy)]
pub struct Device {
    pub slot: SlotId,
    control: ProducerRing,
    pub context: SlotContext,
    running: u32,
}

impl Device {
    pub fn path(&self) -> crate::device::Path {
        path_of(&self.context)
    }
}

/// A bulk or interrupt endpoint of a device, and its ring.
pub struct Pipe {
    dci: DeviceContextIndex,
    ring: ProducerRing,
    base: u64,
}

/// What [`Host::open`] makes a [`Pipe`] for.
pub struct Endpoint {
    pub endpoint_number_and_direction: u8,
    pub kind: EndpointType,
    pub packet_size_bytes: u16,
    pub interval: u8,
}

/// The controller and every device holding a slot.
pub struct Host {
    pub capabilities: Capabilities,
    registers: Registers,
    direct_memory_access: DirectMemoryAccess,
    commands: ProducerRing,
    events: EventRing,
    pub devices: [Option<Device>; MAXIMUM_DEVICES as usize],
}

/// Every root port number of a controller with `maximum` ports, from 1.
pub fn ports(maximum: u8) -> impl Iterator<Item = PortNumber> {
    (1..=maximum).filter_map(PortNumber::new)
}

/// Where the device with slot context `at` is.
fn path_of(at: &SlotContext) -> Path {
    Path {
        root_port: at.root_hub_port.get(),
        route: at.route.get(),
    }
}

fn barrier() {
    // SAFETY: a barrier has no operands and cannot be unsound; it only constrains ordering.
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::asm!("mfence", options(nostack, preserves_flags));
    }
}

/// Where device `d`'s page starts, in bytes from the DMA region's base.
pub fn device_base(d: usize) -> u64 {
    (DEVICE_PAGES + d as u64) * PAGE_BYTES
}

impl Host {
    /// **Halt, reset, lay out, run.** The controller is the driver's from here; the firmware may
    /// have left it running.
    pub fn bring_up(registers: Registers) -> Result<Host, String> {
        let capabilities = Capabilities::decode(
            registers.read(registers::CAPABILITY_REGISTERS_LENGTH_BYTES_REGISTER),
            registers.read(registers::STRUCTURAL_PARAMETERS_1_REGISTER),
            registers.read(registers::STRUCTURAL_PARAMETERS_2_REGISTER),
            registers.read(registers::CAPABILITY_PARAMETERS_1_REGISTER),
            registers.read(registers::DOORBELL_OFFSET_REGISTER),
            registers.read(registers::RUNTIME_REGISTER_SPACE_OFFSET_REGISTER),
        );
        let pages = WORK_PAGES + u64::from(capabilities.scratchpads());
        let direct_memory_access = DirectMemoryAccess::new(pages)?;
        let host = Host {
            capabilities,
            registers,
            commands: ProducerRing::new(
                VirtualDeviceAddress::new(direct_memory_access.physical(COMMAND_RING * PAGE_BYTES)),
                RING_ENTRIES,
            ),
            events: EventRing::new(
                VirtualDeviceAddress::new(direct_memory_access.physical(EVENT_RING * PAGE_BYTES)),
                RING_ENTRIES,
            ),
            direct_memory_access,
            devices: [None; MAXIMUM_DEVICES as usize],
        };
        host.halt_and_reset(pages)?;
        host.lay_out();
        host.run()?;
        host.power_ports();
        Ok(host)
    }

    /// `length` bytes of the DMA region at `offset`, as the last transfer left them.
    pub fn buffer(&self, offset: u64, length: usize) -> &[u8] {
        self.direct_memory_access.slice(offset, length)
    }

    fn reg(&self, offset: u64) -> u32 {
        self.registers.read(offset)
    }

    fn set_reg(&self, offset: u64, value: u32) {
        self.registers.write(offset, value);
    }

    fn operation(&self, offset: u64) -> u64 {
        self.capabilities.operational() + offset
    }

    fn set_reg64(&self, offset: u64, value: u64) {
        self.registers.write_u64(offset, value);
    }

    /// Order ring writes before the doorbell.
    fn ring_doorbell(&self, doorbell: u8, target: u32) {
        barrier();
        if let Some(at) = self.capabilities.doorbell(doorbell) {
            self.set_reg(at, target);
        }
    }

    /// Write one transfer request block of the ring that starts `base` bytes into the DMA region, the
    /// cycle dword last.
    fn write_trb(
        direct_memory_access: &DirectMemoryAccess,
        base: u64,
        index: u16,
        trb: TransferRequestBlock,
    ) {
        let at = base + u64::from(index) * 16;
        let words = trb.double_words();
        direct_memory_access.write_u32(at, words[0]);
        direct_memory_access.write_u32(at + 4, words[1]);
        direct_memory_access.write_u32(at + 8, words[2]);
        barrier();
        direct_memory_access.write_u32(at + 12, words[3]);
    }

    fn read_trb(
        direct_memory_access: &DirectMemoryAccess,
        base: u64,
        index: u16,
    ) -> TransferRequestBlock {
        let at = base + u64::from(index) * 16;
        let d3 = direct_memory_access.read_u32(at + 12);
        barrier();
        TransferRequestBlock::from_double_words([
            direct_memory_access.read_u32(at),
            direct_memory_access.read_u32(at + 4),
            direct_memory_access.read_u32(at + 8),
            d3,
        ])
    }

    fn put(
        direct_memory_access: &DirectMemoryAccess,
        base: u64,
        placement: TransferRequestBlockPlacement,
    ) {
        Host::write_trb(
            direct_memory_access,
            base,
            placement.index,
            placement.transfer_request_block,
        );
        if let Some((at, link)) = placement.link {
            Host::write_trb(direct_memory_access, base, at, link);
        }
    }

    /// Take the next event off the ring, if the controller wrote one, and tell it so.
    fn poll_event(&mut self) -> Option<Event> {
        let trb = Host::read_trb(
            &self.direct_memory_access,
            EVENT_RING * PAGE_BYTES,
            self.events.index(),
        );
        if !self.events.is_ready(&trb) {
            return None;
        }
        self.events.advance();
        self.set_reg64(
            self.capabilities
                .interrupter(registers::EVENT_RING_DEQUEUE_POINTER_REGISTER),
            self.events.dequeue_pointer().get() | registers::EVENT_RING_DEQUEUE_POINTER_BUSY,
        );
        let event = Event::decode(trb);
        if let Event::Command {
            transfer_request_block,
            ..
        } = event
        {
            let _ = self.commands.complete(transfer_request_block);
        }
        Some(event)
    }

    /// Poll for an event `wanted` accepts until `end`, dropping the rest.
    fn wait_for(&mut self, end: Instant, wanted: &dyn Fn(&Event) -> bool) -> Option<Event> {
        loop {
            match self.poll_event() {
                Some(event) if wanted(&event) => return Some(event),
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(1)),
            }
            if is_past(end) {
                return None;
            }
        }
    }

    fn place(
        ring: &mut ProducerRing,
        base: u64,
        direct_memory_access: &DirectMemoryAccess,
        trb: TransferRequestBlock,
    ) -> Option<TransferRequestBlockPlacement> {
        let placement = ring.try_enqueue(trb)?;
        Host::put(direct_memory_access, base, placement);
        Some(placement)
    }

    /// One command, to its completion: the slot the completion names.
    pub fn command(&mut self, trb: TransferRequestBlock) -> Result<Option<SlotId>, Fail> {
        let Some(placement) = Host::place(
            &mut self.commands,
            COMMAND_RING * PAGE_BYTES,
            &self.direct_memory_access,
            trb,
        ) else {
            return Err(Fail::NoRoom);
        };
        let at = self
            .commands
            .entry_direct_memory_access_bus_address(placement.index);
        self.ring_doorbell(0, 0);
        match self.wait_for(
            deadline(COMMAND_COMPLETION_TIMEOUT_MILLISECONDS),
            &|event| matches!(event, Event::Command { transfer_request_block, .. } if *transfer_request_block == at),
        ) {
            Some(Event::Command { code, slot, .. }) if code == CompletionCode::SUCCESS => Ok(slot),
            Some(Event::Command { code, .. }) => Err(Fail::Code(code.get())),
            _ => Err(Fail::Timeout),
        }
    }

    /// **One control transfer on endpoint 0 of device `d`**: how many bytes the data stage moved,
    /// into the control buffer. A device that does not answer in time is given back, so the
    /// controller cannot run the transfer later into the buffer every device shares.
    pub fn transfer(
        &mut self,
        d: usize,
        setup: universal_serial_bus_host::request::SetupPacket,
    ) -> Result<usize, Fail> {
        let Some(device) = self.devices.get(d).copied().flatten() else {
            return Err(Fail::Gone);
        };
        let mut ring = device.control;
        let moved = self.transfer_on(d, &mut ring, device.slot, setup);
        if let Some(device) = self.devices[d].as_mut() {
            device.control = ring;
        }
        if moved == Err(Fail::Timeout) {
            self.release(d);
        }
        moved
    }

    fn transfer_on(
        &mut self,
        d: usize,
        ring: &mut ProducerRing,
        slot: SlotId,
        setup: universal_serial_bus_host::request::SetupPacket,
    ) -> Result<usize, Fail> {
        let base = device_base(d) + CONTROL_RING_OFFSET_BYTES;
        let length = setup.length_bytes.min(PAGE_BYTES as u16);
        if length > 0 && !setup.is_device_to_host() {
            return Err(Fail::HostToDeviceData);
        }
        let (transfer_type, data_direction, status_direction) = if length == 0 {
            (TransferType::NoDataStage, Direction::In, Direction::In)
        } else {
            (TransferType::DeviceToHost, Direction::In, Direction::Out)
        };
        let count = TransferByteCount::new(u32::from(length)).ok_or(Fail::NoRoom)?;
        let setup_trb = TransferRequestBlock::setup(setup.to_u64(), transfer_type);
        let data_trb = if length > 0 {
            Some(TransferRequestBlock::data(
                VirtualDeviceAddress::new(
                    self.direct_memory_access
                        .physical(CONTROL_BUFFER * PAGE_BYTES),
                ),
                count,
                data_direction,
            ))
        } else {
            None
        };
        let status_trb = TransferRequestBlock::status(status_direction);

        let mut trial = *ring;
        for block in [Some(setup_trb), data_trb, Some(status_trb)]
            .into_iter()
            .flatten()
        {
            let _ = trial.try_enqueue(block).ok_or(Fail::NoRoom)?;
        }
        let _ =
            Host::place(ring, base, &self.direct_memory_access, setup_trb).ok_or(Fail::NoRoom)?;
        let data_at = match data_trb {
            Some(block) => {
                let placement = Host::place(ring, base, &self.direct_memory_access, block)
                    .ok_or(Fail::NoRoom)?;
                Some(ring.entry_direct_memory_access_bus_address(placement.index))
            }
            None => None,
        };
        let status_placement =
            Host::place(ring, base, &self.direct_memory_access, status_trb).ok_or(Fail::NoRoom)?;
        let status_at = ring.entry_direct_memory_access_bus_address(status_placement.index);

        self.ring_doorbell(slot.get(), 1);

        let mut moved = usize::from(length);
        let end = deadline(CONTROL_TRANSFER_TIMEOUT_MILLISECONDS);
        let control = context::endpoint_index(0);
        loop {
            let (trb, residual, code) = self.completion(slot, control, end).ok_or(Fail::Timeout)?;
            let _ = ring.complete(trb);
            match code {
                CompletionCode::SUCCESS | CompletionCode::SHORT_PACKET => {
                    if trb == status_at {
                        barrier();
                        return Ok(moved);
                    }
                    if Some(trb) == data_at {
                        moved = usize::from(length).saturating_sub(residual as usize);
                    }
                }
                code => {
                    let pointer = ring.dequeue_pointer();
                    self.command(TransferRequestBlock::reset_endpoint(slot, control))?;
                    self.command(TransferRequestBlock::set_dequeue(pointer, slot, control))?;
                    return Err(Fail::Code(code.get()));
                }
            }
        }
    }

    fn completion(
        &mut self,
        slot: SlotId,
        dci: DeviceContextIndex,
        end: Instant,
    ) -> Option<(VirtualDeviceAddress, u32, CompletionCode)> {
        match self.wait_for(end, &|event| {
            matches!(event, Event::Transfer { slot: s, endpoint, .. }
                if *s == Some(slot) && *endpoint == Some(dci))
        }) {
            Some(Event::Transfer {
                transfer_request_block,
                residual_bytes,
                code,
                ..
            }) => Some((transfer_request_block, residual_bytes, code)),
            _ => None,
        }
    }

    /// **Give device `d` a slot**, at `at`, and leave it at address 0 with endpoint 0 running.
    pub fn take_slot(&mut self, d: usize, at: SlotContext, packet: u16) -> Result<SlotId, Fail> {
        let slot = self
            .command(TransferRequestBlock::enable_slot())?
            .ok_or(Fail::Gone)?;
        self.direct_memory_access.zero_page(DEVICE_PAGES + d as u64);
        self.devices[d] = Some(Device {
            slot,
            control: ProducerRing::new(
                VirtualDeviceAddress::new(
                    self.direct_memory_access
                        .physical(device_base(d) + CONTROL_RING_OFFSET_BYTES),
                ),
                CONTROL_RING_ENTRIES,
            ),
            context: at,
            running: 0,
        });
        self.set_device_context(
            slot,
            self.direct_memory_access
                .physical(device_base(d) + DEVICE_CONTEXT_OFFSET_BYTES),
        );
        self.address_device(d, packet, BLOCK_SET_ADDRESS_REQUEST)?;
        Ok(slot)
    }

    /// **Have the controller send device `d` its address**: the address it chose.
    pub fn assign_bus_address(&mut self, d: usize, packet: u16) -> Result<u8, Fail> {
        self.address_device(d, packet, 0)?;
        Ok(self
            .direct_memory_access
            .read_u32(device_base(d) + DEVICE_CONTEXT_OFFSET_BYTES + 12) as u8)
    }

    /// (`address_device`, xHCI 1.2 section 6.4.3.4) Send the Address Device command for device `d`,
    /// with `flags` in the fourth dword.
    #[doc(alias = "Address Device")]
    fn address_device(&mut self, d: usize, packet: u16, flags: u32) -> Result<(), Fail> {
        let device = self.devices[d].ok_or(Fail::Gone)?;
        self.direct_memory_access.zero_page(INPUT_CONTEXT);
        self.input_context(0, context::input_control(0b11, 0));
        self.input_context(1, device.context.double_words());
        self.input_context(
            2,
            context::control_endpoint(packet, device.control.dequeue_pointer()),
        );
        let mut words = TransferRequestBlock::address_device(
            VirtualDeviceAddress::new(
                self.direct_memory_access
                    .physical(INPUT_CONTEXT * PAGE_BYTES),
            ),
            device.slot,
        )
        .double_words();
        words[3] |= flags;
        self.command(TransferRequestBlock::from_double_words(words))?;
        Ok(())
    }

    /// **Tell the controller device `d` is a hub**: its slot context's hub fields, and no
    /// endpoint changed.
    pub fn set_hub(&mut self, d: usize, hub: context::Hub) -> Result<(), Fail> {
        let device = self.devices[d].as_mut().ok_or(Fail::Gone)?;
        device.context.hub = Some(hub);
        let (slot, mut at) = (device.slot, device.context);
        if let Some(last) = DeviceContextIndex::new((device.running | 0b10).ilog2() as u8) {
            at.context_entries = last;
        }
        self.direct_memory_access.zero_page(INPUT_CONTEXT);
        self.input_context(0, context::input_control(1, 0));
        self.input_context(1, at.double_words());
        self.configure(slot)
    }

    fn configure(&mut self, slot: SlotId) -> Result<(), Fail> {
        self.command(TransferRequestBlock::configure_endpoint(
            VirtualDeviceAddress::new(
                self.direct_memory_access
                    .physical(INPUT_CONTEXT * PAGE_BYTES),
            ),
            slot,
        ))?;
        Ok(())
    }

    /// Stop every device's configured endpoints.
    fn stop_pipes(&mut self) -> Result<(), Fail> {
        for at in 0..MAXIMUM_DEVICES as usize {
            let Some(device) = self.devices[at] else {
                continue;
            };
            for dci in 2..32u32 {
                if device.running & 1 << dci == 0 {
                    continue;
                }
                let words = [
                    0,
                    0,
                    0,
                    STOP_ENDPOINT << 10 | dci << 16 | u32::from(device.slot.get()) << 24,
                ];
                match self.command(TransferRequestBlock::from_double_words(words)) {
                    Ok(_) | Err(Fail::Code(_)) => {}
                    Err(f) => return Err(f),
                }
            }
        }
        Ok(())
    }

    /// **Open one endpoint of device `d`**, in place of the one it had open. A ring fills a whole
    /// page ([`RING_ENTRIES`] blocks of 16 bytes), and the region's pages are not physically
    /// contiguous, so a second endpoint would need a page of its own.
    pub fn open<const N: usize>(
        &mut self,
        d: usize,
        endpoints: [Endpoint; N],
    ) -> Result<[Pipe; N], Fail> {
        const { assert!(N <= 1) };
        let device = self.devices[d].ok_or(Fail::Gone)?;
        self.stop_pipes()?;
        self.direct_memory_access.zero_page(INTERRUPT_RING);
        self.direct_memory_access.zero_page(INPUT_CONTEXT);
        let mut add = 0;
        let mut slot_context = device.context;
        let pipes = endpoints.map(|endpoint| {
            let pipe = Pipe {
                dci: context::endpoint_index(endpoint.endpoint_number_and_direction),
                ring: ProducerRing::new(
                    VirtualDeviceAddress::new(
                        self.direct_memory_access
                            .physical(INTERRUPT_RING * PAGE_BYTES),
                    ),
                    RING_ENTRIES,
                ),
                base: INTERRUPT_RING * PAGE_BYTES,
            };
            add |= 1 << pipe.dci.get();
            if pipe.dci.get() > slot_context.context_entries.get() {
                slot_context.context_entries = pipe.dci;
            }
            let interval = if matches!(endpoint.kind, EndpointType::InterruptIn) {
                extensible_host_controller_interface::interrupt_interval(
                    device.context.speed,
                    endpoint.interval,
                )
            } else {
                0
            };
            self.input_context(
                pipe.dci.get() + 1,
                context::endpoint(
                    endpoint.kind,
                    endpoint.packet_size_bytes,
                    interval,
                    pipe.ring.dequeue_pointer(),
                    endpoint.packet_size_bytes,
                ),
            );
            pipe
        });
        self.input_context(0, context::input_control(1 | add, device.running));
        self.input_context(1, slot_context.double_words());
        self.configure(device.slot)?;
        if let Some(device) = self.devices[d].as_mut() {
            device.running = add;
        }
        Ok(pipes)
    }

    /// **Read up to `length` bytes from `pipe` of device `d`** into the DMA region at `offset`.
    pub fn receive(
        &mut self,
        d: usize,
        pipe: &mut Pipe,
        offset: u64,
        length: usize,
        milliseconds: u64,
    ) -> Result<usize, Fail> {
        if pipe.dci.get() & 1 == 0 {
            return Err(Fail::NoRoom);
        }
        self.move_bytes(d, pipe, offset, length, milliseconds)
    }

    fn move_bytes(
        &mut self,
        d: usize,
        pipe: &mut Pipe,
        offset: u64,
        length: usize,
        milliseconds: u64,
    ) -> Result<usize, Fail> {
        let device = self.devices[d].ok_or(Fail::Gone)?;
        let count = TransferByteCount::new(length as u32).ok_or(Fail::NoRoom)?;
        let trb = TransferRequestBlock::normal(
            VirtualDeviceAddress::new(self.direct_memory_access.physical(offset)),
            count,
        );
        let _ = Host::place(&mut pipe.ring, pipe.base, &self.direct_memory_access, trb)
            .ok_or(Fail::NoRoom)?;
        self.ring_doorbell(device.slot.get(), u32::from(pipe.dci.get()));
        let (trb, residual, code) = self
            .completion(device.slot, pipe.dci, deadline(milliseconds))
            .ok_or(Fail::Timeout)?;
        let _ = pipe.ring.complete(trb);
        barrier();
        match code {
            CompletionCode::SUCCESS | CompletionCode::SHORT_PACKET => {
                Ok(length.saturating_sub(residual as usize))
            }
            code => Err(Fail::Code(code.get())),
        }
    }

    /// Give device `d`'s slot back.
    pub fn release(&mut self, d: usize) {
        if let Some(device) = self.devices[d].take() {
            let _ = self.command(TransferRequestBlock::disable_slot(device.slot));
            self.set_device_context(device.slot, 0);
        }
    }

    fn input_context(&self, index: u8, words: [u32; 8]) {
        let at = INPUT_CONTEXT * PAGE_BYTES
            + context::input_offset(index, self.capabilities.context_size_bytes());
        for (i, word) in words.iter().enumerate() {
            self.direct_memory_access
                .write_u32(at + 4 * i as u64, *word);
        }
    }

    fn set_device_context(&self, slot: SlotId, physical_address: u64) {
        self.direct_memory_access.write_u64(
            DEVICE_CONTEXT_ARRAY * PAGE_BYTES + 8 * u64::from(slot.get()),
            physical_address,
        );
    }

    fn halt_and_reset(&self, pages: u64) -> Result<(), String> {
        let usbcmd = self.operation(registers::USB_COMMAND_REGISTER);
        let usbsts = self.operation(registers::USB_STATUS_REGISTER);

        self.set_reg(usbcmd, self.reg(usbcmd) & !registers::COMMAND_RUN);
        let end = deadline(HALT_TIMEOUT_MILLISECONDS);
        while self.reg(usbsts) & registers::STATUS_HALTED == 0 {
            if is_past(end) {
                return Err(format!("halt timed out, USBSTS {:#x}", self.reg(usbsts)));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.set_reg(usbcmd, registers::COMMAND_RESET);
        let end = deadline(CONTROLLER_RESET_TIMEOUT_MILLISECONDS);
        while self.reg(usbcmd) & registers::COMMAND_RESET != 0
            || self.reg(usbsts) & registers::STATUS_NOT_READY != 0
        {
            if is_past(end) {
                return Err(format!("reset timed out, USBSTS {:#x}", self.reg(usbsts)));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        if self.reg(self.operation(registers::SUPPORTED_PAGE_SIZE_ORDER_REGISTER)) & 1 == 0 {
            return Err("the controller takes no 4 KiB pages".into());
        }
        if pages < WORK_PAGES {
            return Err("the DMA region is too small".into());
        }
        Ok(())
    }

    fn lay_out(&self) {
        let slots = self.capabilities.maximum_slots().min(MAXIMUM_DEVICES);
        let configuration = self.operation(registers::CONFIGURATION_REGISTER);
        self.set_reg(
            configuration,
            (self.reg(configuration) & !0xff) | u32::from(slots),
        );

        if self.capabilities.scratchpads() > 0 {
            for i in 0..u64::from(self.capabilities.scratchpads()) {
                self.direct_memory_access.write_u64(
                    SCRATCHPAD_ARRAY * PAGE_BYTES + 8 * i,
                    self.direct_memory_access
                        .physical((WORK_PAGES + i) * PAGE_BYTES),
                );
            }
            self.direct_memory_access.write_u64(
                DEVICE_CONTEXT_ARRAY * PAGE_BYTES,
                self.direct_memory_access
                    .physical(SCRATCHPAD_ARRAY * PAGE_BYTES),
            );
        }
        barrier();
        self.set_reg64(
            self.operation(registers::DEVICE_CONTEXT_BASE_ADDRESS_ARRAY_POINTER_REGISTER),
            self.direct_memory_access
                .physical(DEVICE_CONTEXT_ARRAY * PAGE_BYTES),
        );
        self.set_reg64(
            self.operation(registers::COMMAND_RING_CONTROL_REGISTER),
            self.commands.dequeue_pointer(),
        );

        let entry = self.events.segment_table_entry();
        for (i, word) in entry.iter().enumerate() {
            self.direct_memory_access
                .write_u32(EVENT_SEGMENT_TABLE * PAGE_BYTES + 4 * i as u64, *word);
        }
        barrier();
        self.set_reg(
            self.capabilities
                .interrupter(registers::EVENT_RING_SEGMENT_TABLE_SIZE_ENTRIES_REGISTER),
            1,
        );
        self.set_reg64(
            self.capabilities
                .interrupter(registers::EVENT_RING_DEQUEUE_POINTER_REGISTER),
            self.events.dequeue_pointer().get(),
        );
        self.set_reg64(
            self.capabilities
                .interrupter(registers::EVENT_RING_SEGMENT_TABLE_BASE_ADDRESS_REGISTER),
            self.direct_memory_access
                .physical(EVENT_SEGMENT_TABLE * PAGE_BYTES),
        );
        self.set_reg(
            self.capabilities
                .interrupter(registers::INTERRUPTER_MANAGEMENT_REGISTER),
            registers::INTERRUPTER_MANAGEMENT_ENABLE | registers::INTERRUPTER_MANAGEMENT_PENDING,
        );
    }

    fn run(&self) -> Result<(), String> {
        let usbcmd = self.operation(registers::USB_COMMAND_REGISTER);
        let usbsts = self.operation(registers::USB_STATUS_REGISTER);
        self.set_reg(usbcmd, registers::COMMAND_RUN);
        let end = deadline(RUN_TIMEOUT_MILLISECONDS);
        while self.reg(usbsts) & registers::STATUS_HALTED != 0 {
            if is_past(end) {
                return Err(format!("run timed out, USBSTS {:#x}", self.reg(usbsts)));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    fn power_ports(&self) {
        let mut powered = false;
        for port in ports(self.capabilities.maximum_ports()) {
            let Some(at) = self.capabilities.port_status_and_control(port) else {
                continue;
            };
            let status = self.reg(at);
            if status & port::POWER == 0 {
                self.set_reg(at, port::write_value(status, port::POWER));
                powered = true;
            }
        }
        if powered {
            sleep_milliseconds(port::POWER_ON_WAIT_MILLISECONDS);
        }
    }

    /// **Wait until every root port's connection has held still**; `false` when they were still
    /// changing at the timeout.
    pub fn settle_ports(&self) -> bool {
        let now = || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64
        };
        let mut settle = port::PortDebounce::new(now(), self.connections());
        loop {
            sleep_milliseconds(port::DEBOUNCE_STEP_MILLISECONDS);
            match settle.sample(now(), self.connections()) {
                port::DebounceVerdict::Pending => {}
                port::DebounceVerdict::Settled => return true,
                _ => return false,
            }
        }
    }

    pub fn port_status(&self, port: PortNumber) -> u32 {
        self.capabilities
            .port_status_and_control(port)
            .map_or(0, |at| self.reg(at))
    }

    pub fn set_port(&self, port: PortNumber, bits: u32) {
        if let Some(at) = self.capabilities.port_status_and_control(port) {
            self.set_reg(at, port::write_value(self.reg(at), bits));
        }
    }

    fn connections(&self) -> port::Connections {
        let mut bits = [0u32; 8];
        for port in ports(self.capabilities.maximum_ports()) {
            if self.port_status(port) & port::CONNECTED != 0 {
                bits[usize::from(port.get() / 32)] |= 1 << (port.get() % 32);
            }
        }
        bits
    }

    /// Stop the controller, so nothing it was given is run after the program exits.
    pub fn halt(&self) {
        let usbcmd = self.operation(registers::USB_COMMAND_REGISTER);
        self.set_reg(usbcmd, self.reg(usbcmd) & !registers::COMMAND_RUN);
        let end = deadline(HALT_TIMEOUT_MILLISECONDS);
        while self.reg(self.operation(registers::USB_STATUS_REGISTER)) & registers::STATUS_HALTED
            == 0
            && !is_past(end)
        {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// The host crate's name for a port speed this controller reports.
fn bus_speed(speed: PortSpeed) -> Speed {
    match speed {
        PortSpeed::LOW => Speed::Low,
        PortSpeed::FULL => Speed::Full,
        PortSpeed::HIGH => Speed::High,
        _ => Speed::Super,
    }
}

/// The controller's name for a speed the host crate settled on, where it has one.
fn port_speed(speed: Speed) -> Option<PortSpeed> {
    match speed {
        Speed::Low => Some(PortSpeed::LOW),
        Speed::Full => Some(PortSpeed::FULL),
        Speed::High => Some(PortSpeed::HIGH),
        _ => None,
    }
}

/// The hub port in a route: its last tier, which is where the device hangs off.
fn hub_port_of(route: u32) -> u8 {
    let mut last = 0;
    let mut rest = route;
    for _ in 0..5 {
        let tier = (rest & 0xf) as u8;
        if tier != 0 {
            last = tier;
        }
        rest >>= 4;
    }
    last
}

impl ControllerHost for Host {
    type Pipe = Pipe;

    fn maximum_ports(&self) -> u8 {
        self.capabilities.maximum_ports()
    }

    fn settle_ports(&self) -> bool {
        Host::settle_ports(self)
    }

    fn is_port_connected(&self, port: u8) -> bool {
        PortNumber::new(port).is_some_and(|number| self.port_status(number) & port::CONNECTED != 0)
    }

    fn reset_root_port(&self, port: u8) -> Result<Speed, Fail> {
        let number = PortNumber::new(port).ok_or(Fail::NoRoom)?;
        self.set_port(number, self.port_status(number) & port::CHANGES);
        if self.port_status(number) & port::ENABLED == 0 {
            self.set_port(number, port::RESET);
            let end = deadline(port::RESET_TIMEOUT_MILLISECONDS);
            while self.port_status(number) & port::RESET_CHANGE == 0 {
                if is_past(end) {
                    return Err(Fail::Timeout);
                }
                core::hint::spin_loop();
            }
            self.set_port(number, port::RESET_CHANGE);
            sleep_milliseconds(RESET_RECOVERY_MILLISECONDS);
        }
        let status = self.port_status(number);
        if status & port::ENABLED == 0 {
            return Err(Fail::NotEnabled);
        }
        let speed = port::speed_of(status).ok_or(Fail::NotEnabled)?;
        Ok(bus_speed(speed))
    }

    fn disable_root_port(&self, port: u8) {
        // The controller may give a later device this one's address, so a USB 2 device stops
        // listening. A SuperSpeed device's port is left enabled, as the walk has always left it.
        let Some(number) = PortNumber::new(port) else {
            return;
        };
        let status = self.port_status(number);
        if !port::speed_of(status).is_some_and(context::is_superspeed) {
            self.set_port(number, port::ENABLED);
        }
    }

    fn root_location(&self, port: u8, speed: Speed) -> DeviceLocation {
        DeviceLocation {
            path: crate::device::Path {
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
        let at = parent.context.behind_hub(
            parent.slot,
            hub_port,
            port_speed(speed)?,
            context::endpoint_index(0),
        )?;
        Some(DeviceLocation {
            path: path_of(&at),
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
        let at = if depth == 0 {
            SlotContext::on_root_port(
                port_speed(location.speed).ok_or(Fail::NoRoom)?,
                PortNumber::new(location.path.root_port).ok_or(Fail::NoRoom)?,
                context::endpoint_index(0),
            )
        } else {
            let parent = self
                .devices
                .get(depth - 1)
                .copied()
                .flatten()
                .ok_or(Fail::Gone)?;
            parent
                .context
                .behind_hub(
                    parent.slot,
                    location.hub_port,
                    port_speed(location.speed).ok_or(Fail::NoRoom)?,
                    context::endpoint_index(0),
                )
                .ok_or(Fail::NoRoom)?
        };
        Ok(self.take_slot(depth, at, maximum_packet_size_bytes)?.get())
    }

    fn assign_bus_address(
        &mut self,
        depth: usize,
        maximum_packet_size_bytes: u16,
    ) -> Result<u8, Fail> {
        self.assign_bus_address(depth, maximum_packet_size_bytes)
    }

    fn transfer(&mut self, depth: usize, setup: SetupPacket) -> Result<usize, Fail> {
        self.transfer(depth, setup)
    }

    fn control_buffer(&self, length: usize) -> &[u8] {
        self.buffer(CONTROL_BUFFER * PAGE_BYTES, length)
    }

    fn report_buffer(&self, length: usize) -> &[u8] {
        self.buffer(REPORT_OFFSET, length)
    }

    fn note_hub(&mut self, depth: usize, ports: u8, think_time_bit_times: u8) -> Result<(), Fail> {
        self.set_hub(
            depth,
            context::Hub {
                port_count: ports,
                multiple_transaction_translators: false,
                think_time: TransactionTranslatorThinkTime::from_bit_times(think_time_bit_times)
                    .unwrap_or(TransactionTranslatorThinkTime::ThirtyTwoBitTimes),
            },
        )
    }

    fn open_interrupt_in(
        &mut self,
        depth: usize,
        endpoint: u8,
        maximum_packet_size_bytes: u16,
        interval: u8,
    ) -> Result<Pipe, Fail> {
        let [pipe] = self.open(
            depth,
            [Endpoint {
                endpoint_number_and_direction: endpoint,
                kind: EndpointType::InterruptIn,
                packet_size_bytes: maximum_packet_size_bytes,
                interval,
            }],
        )?;
        Ok(pipe)
    }

    fn receive(
        &mut self,
        depth: usize,
        pipe: &mut Pipe,
        length: usize,
        milliseconds: u64,
    ) -> Result<usize, Fail> {
        self.receive(depth, pipe, REPORT_OFFSET, length, milliseconds)
    }

    fn device_location(&self, depth: usize) -> Option<DeviceLocation> {
        let device = self.devices.get(depth).copied().flatten()?;
        Some(DeviceLocation {
            path: device.path(),
            speed: bus_speed(device.context.speed),
            hub_port: hub_port_of(device.context.route.get()),
        })
    }

    fn release(&mut self, depth: usize) {
        Host::release(self, depth);
    }

    fn halt(&mut self) {
        Host::halt(self);
    }
}
