//! The seam between the shared walk and a host controller adapter.
//!
//! `walk.rs` and `device.rs` run this crate's enumeration and hub plans against this trait. An
//! adapter supplies the controller-specific steps the plans leave open: how a root port is reset
//! and its speed learned, how a device at address 0 is taken, who chooses its bus address, how a
//! control transfer is queued and waited for, and how a hub behind which a device sits is told to
//! the controller. The Extensible Host Controller Interface (xHCI) adapter is `controller.rs`;
//! the Enhanced Host Controller Interface (EHCI) adapter is `ehci.rs`. Neither plan nor walk is
//! duplicated for the second controller.

use std::time::{Duration, Instant};

use universal_serial_bus_host::descriptor::Speed;
use universal_serial_bus_host::request::SetupPacket;

use crate::device::Path;

pub fn deadline(milliseconds: u64) -> Instant {
    Instant::now() + Duration::from_millis(milliseconds)
}

pub fn is_past(deadline: Instant) -> bool {
    Instant::now() > deadline
}

pub fn sleep_milliseconds(milliseconds: u64) {
    std::thread::sleep(Duration::from_millis(milliseconds));
}

/// How many devices the walk holds at once, hub ancestors included.
pub const DEVICES: usize = 9;

/// Why a command or transfer did not finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    /// No completion in time.
    Timeout,
    /// The controller's completion code, or the raw status bits cast to a byte.
    Code(u8),
    /// The device was given back earlier.
    Gone,
    /// The request cannot be queued as asked.
    NoRoom,
    /// The request sends a data stage to the device, which this adapter does not carry.
    HostToDeviceData,
    /// The port came through its reset not enabled, so no device can be taken on it.
    NotEnabled,
}

/// Where a device sits: its root port, the hub ports on the way down, and the speed its reset
/// settled at. A controller that assigns addresses itself (xHCI) needs nothing more to find the
/// device again; a controller that leaves addressing to software (EHCI) keeps the address in its
/// own device record, keyed by the walk's depth.
#[derive(Debug, Clone, Copy)]
pub struct DeviceLocation {
    /// The root port first, then each hub port on the way down.
    pub path: Path,
    /// The speed the device's port reset settled at.
    pub speed: Speed,
    /// The hub port the device hangs off, or 0 on a root port.
    pub hub_port: u8,
}

/// One controller family, as the shared walk uses it.
pub trait ControllerHost {
    /// An open interrupt endpoint.
    type Pipe;

    /// The number of root ports.
    fn maximum_ports(&self) -> u8;
    /// Wait until every root port's connection has held still.
    fn settle_ports(&self) -> bool;
    /// Whether a device is connected to root port `port` (from 1).
    fn is_port_connected(&self, port: u8) -> bool;
    /// Reset root port `port`, recover, and learn the speed it settled at.
    fn reset_root_port(&self, port: u8) -> Result<Speed, Fail>;
    /// Take the device on root port `port` off the bus.
    fn disable_root_port(&self, port: u8);
    /// The location of a device just reset on root port `port`.
    fn root_location(&self, port: u8, speed: Speed) -> DeviceLocation;
    /// The location of a device enabled on port `hub_port` of the hub held at `parent_depth`.
    fn child_location(
        &self,
        parent_depth: usize,
        hub_port: u8,
        speed: Speed,
    ) -> Option<DeviceLocation>;
    /// Take the device at `location`, still at address 0, into slot `depth` of the walk's table.
    /// The returned note is what the walk prints: a slot number, or an address.
    fn take_device(
        &mut self,
        depth: usize,
        location: &DeviceLocation,
        maximum_packet_size_bytes: u16,
    ) -> Result<u8, Fail>;
    /// The plan's address step, completed by the controller's own means. The address returned is
    /// the one the device answers at from then on: the address the controller chose (xHCI), or
    /// the address this adapter allocated and sent with `SET_ADDRESS` (EHCI).
    fn assign_bus_address(
        &mut self,
        depth: usize,
        maximum_packet_size_bytes: u16,
    ) -> Result<u8, Fail>;
    /// One control transfer on endpoint 0 of the device held at `depth`: how many bytes the data
    /// stage moved, into [`ControllerHost::control_buffer`].
    fn transfer(&mut self, depth: usize, setup: SetupPacket) -> Result<usize, Fail>;
    /// `length` bytes of the last control transfer's data stage.
    fn control_buffer(&self, length: usize) -> &[u8];
    /// `length` bytes of the last interrupt report read.
    fn report_buffer(&self, length: usize) -> &[u8];
    /// Tell the controller the device at `depth` is a hub with `ports` ports. A hub whose
    /// transaction translator think time the controller programs takes that too, in bit times.
    fn note_hub(&mut self, depth: usize, ports: u8, think_time_bit_times: u8) -> Result<(), Fail>;
    /// Open the interrupt `IN` endpoint `endpoint` of the device at `depth`.
    fn open_interrupt_in(
        &mut self,
        depth: usize,
        endpoint: u8,
        maximum_packet_size_bytes: u16,
        interval: u8,
    ) -> Result<Self::Pipe, Fail>;
    /// Read up to `length` bytes from `pipe`, waiting at most `milliseconds`.
    fn receive(
        &mut self,
        depth: usize,
        pipe: &mut Self::Pipe,
        length: usize,
        milliseconds: u64,
    ) -> Result<usize, Fail>;
    /// The location of the device held at `depth`, if one is held.
    fn device_location(&self, depth: usize) -> Option<DeviceLocation>;
    /// Give the device held at `depth` back.
    fn release(&mut self, depth: usize);
    /// Stop the controller, so nothing it was given runs after the program exits.
    fn halt(&mut self);
}
