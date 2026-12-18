//! The port plan: one hub port from a connection to a device the host can enumerate.
//!
//! The plan is one type per port status layout. [`HighSpeedPortConnection`] drives a USB 2.0 port
//! and reads its status with [`HighSpeedPort`], ending in [`HighSpeedPortProgress`];
//! [`SuperSpeedPortConnection`] drives a USB 3 port and reads its status with [`SuperSpeedPort`],
//! ending in [`SuperSpeedPortProgress`]. [`PortPlan`] holds the four steps both families perform,
//! each written once, and [`PortStatusLayout`] is the hook that says how one layout parses its
//! words and reads the bits only it defines. Neither type carries a value that says which family
//! it belongs to: the type is the family.

use super::port::{CONNECTION_CHANGE, RESET_CHANGE};
use super::*;

/// **How long a connection must hold still before the host resets the port**: 100 milliseconds,
/// the attach debounce interval `TATTDB` (USB 2.0 section 7.1.7.3). The interval starts when the
/// host learns of the connection and starts again after a disconnect.
///
/// A plan reads the port's status once at each end of the interval. Nothing between is missed:
/// the hub sets `C_PORT_CONNECTION` on any change of the connection (USB 2.0 section
/// 11.24.2.7.2.1) and keeps it set until the host clears it, so one read at the end shows any
/// disconnect within the interval.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const CONNECTION_DEBOUNCE_MILLISECONDS: u16 = 100;
/// **How long a plan waits for a connection to hold still** before it gives up: one second, ten
/// debounce intervals. The specification sets no limit, and neither OpenBSD nor FreeBSD bounds a
/// debounce, since each waits once and then resets. Ten tries is the bound OpenBSD's
/// `usbd_reset_port` (`sys/dev/usb/usb_subr.c`) gives a reset.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS: u16 = 1000;
/// **How often a plan reads a port's status while the hub resets it**: every 10 milliseconds, the
/// shortest reset a hub drives, which USB 2.0 section 7.1.7.5 names `TDRST`, so the first read
/// comes no earlier than a reset can end.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const RESET_POLL_MILLISECONDS: u16 = 10;
/// **How long a plan waits for a hub to end a port's reset** before it gives up: 500 milliseconds,
/// the ten reads of OpenBSD's `usbd_reset_port` (`sys/dev/usb/usb_subr.c`), each
/// `USB_PORT_RESET_DELAY` of 50 milliseconds (`sys/dev/usb/usb.h`) after the last; NetBSD's is the
/// same. A hub drives the reset for 10 to 20 milliseconds, the `TDRST` of USB 2.0 section 11.5.1.5
/// and Table 7-13, so this leaves room for a slow hub and a slow host.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const RESET_TIMEOUT_MILLISECONDS: u16 = 500;
/// **How long a plan waits for a hub to end a USB 3 port's warm reset** before it gives up: 1000
/// milliseconds, the bound FreeBSD's `usbd_req_warm_reset_port` (`sys/dev/usb/usb_request.c`)
/// gives its polls. The plan polls every [`RESET_POLL_MILLISECONDS`]; FreeBSD polls every 50
/// milliseconds by default.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const WARM_RESET_TIMEOUT_MILLISECONDS: u16 = 1000;
/// **How long a device may take to recover from a reset** before the host sends it a request:
/// 250 milliseconds, OpenBSD's `USB_PORT_RESET_RECOVERY` (`sys/dev/usb/usb.h`).
///
/// The specification asks for at least 10 milliseconds (`TRSTRCY`, USB 2.0 sections 7.1.7.5 and
/// 9.2.6.2). OpenBSD keeps that value under `#if 0` and uses 250 to allow for devices that do not
/// conform. That is the same branch of the header [`RESET_TIMEOUT_MILLISECONDS`] comes from.
/// NetBSD and FreeBSD wait 20 milliseconds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const RESET_RECOVERY_MILLISECONDS: u16 = 250;

/// **Power on every port of a hub**: `SetPortFeature(PORT_POWER)` for ports 1 to
/// [`HubDescriptor::ports`], in order (USB 2.0 section 11.11). After the last, the host waits
/// [`HubDescriptor::power_on_to_power_good_milliseconds`] before it reads a port's status. A hub
/// that switches no power, or switches all its ports together, accepts the request on each port
/// all the same (USB 2.0 section 11.24.2.13), so the host sends it to every hub.
///
/// A USB 3 hub's ports are powered by [`power_on_all_super_speed_ports`], which sends the same
/// request over the count [`SuperSpeedHubDescriptor::ports`] gives.
///
/// # Examples
///
/// QEMU's `usb-hub`, with eight ports:
///
/// ```
/// use universal_serial_bus_host::hub::{HubDescriptor, power_on_all_ports};
///
/// let hub = HubDescriptor::parse(&[10, 0x29, 8, 0x0a, 0, 1, 0, 0, 0, 0xff]).unwrap();
/// let requests: Vec<_> = power_on_all_ports(&hub).map(|p| p.to_le_bytes()).collect();
/// assert_eq!(requests.len(), 8);
/// assert_eq!(requests[7], [0x23, 3, 8, 0, 8, 0, 0, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "PORT_POWER")]
pub fn power_on_all_ports(descriptor: &HubDescriptor) -> impl Iterator<Item = SetupPacket> + use<> {
    power_on_ports(descriptor.ports())
}

/// **Power on every port of a USB 3 hub**: `SetPortFeature(PORT_POWER)` for ports 1 to
/// [`SuperSpeedHubDescriptor::ports`], in order (USB 3.2 section 10.16.2.10). After the last, the
/// host waits [`SuperSpeedHubDescriptor::power_on_to_power_good_milliseconds`] before it reads a
/// port's status. A hub that switches no power, or switches all its ports together, accepts the
/// request on each port all the same, as a USB 2.0 hub does.
///
/// # Examples
///
/// A four-port USB 3 hub:
///
/// ```
/// use universal_serial_bus_host::hub::{SuperSpeedHubDescriptor, power_on_all_super_speed_ports};
///
/// let hub = SuperSpeedHubDescriptor::parse(&[12, 0x2a, 4, 0x09, 0, 0, 0, 2, 0, 0, 0, 0]).unwrap();
/// let requests: Vec<_> =
///     power_on_all_super_speed_ports(&hub).map(|p| p.to_le_bytes()).collect();
/// assert_eq!(requests.len(), 4);
/// assert_eq!(requests[3], [0x23, 3, 8, 0, 4, 0, 0, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "PORT_POWER")]
pub fn power_on_all_super_speed_ports(
    descriptor: &SuperSpeedHubDescriptor,
) -> impl Iterator<Item = SetupPacket> + use<> {
    power_on_ports(descriptor.ports())
}

/// `SetPortFeature(PORT_POWER)` for ports 1 to `ports`, in order.
fn power_on_ports(ports: u8) -> impl Iterator<Item = SetupPacket> + use<> {
    (1..=ports).filter_map(NonZeroU8::new).map(set_port_power)
}

/// **What a plan's [`PortPlan::action`] asks the host to do.**
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortAction {
    /// Send this request to the hub's control endpoint, then hand the data stage's bytes to
    /// [`PortPlan::advance`]: the four bytes of a [`get_port_status`], or none for the requests
    /// that carry no data stage.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Request(SetupPacket),
    /// Wait this many milliseconds, then call [`PortPlan::advance`] with no bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Wait {
        /// How long to wait.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        milliseconds: u16,
    },
}

/// **What [`HighSpeedPortConnection::advance`] answers**: the plan with its next action, or how a
/// USB 2.0 port ended.
///
/// A later release may report how a port ended in a new way, such as a change read during a
/// debounce or a reset, so a `match` on it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "the plan continues only through the value `Continue` carries"]
#[non_exhaustive]
pub enum HighSpeedPortProgress {
    /// Carry out the returned plan's [`HighSpeedPortConnection::action`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Continue(HighSpeedPortConnection),
    /// The port is reset and enabled and the reset recovery time has passed: a device at `speed`
    /// answers at address 0, and the host enumerates it. A plan started with
    /// [`HighSpeedPortConnection::after_status_change`] ends here only after a connection change,
    /// so a device the host had on this port is gone and the host tears it down first.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Enabled {
        /// The device's speed, as the port's status reports it.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        speed: Speed,
    },
    /// Nothing is plugged into the port, or the device was unplugged before its port was enabled.
    /// Every change bit the port reported is cleared. A device the host had on this port is gone.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Empty,
    /// A status change that was not a connection change, such as the end of a suspend, an
    /// over-current or the hub disabling the port: the change bits are cleared, and the status is
    /// as the hub reported it before they were. The plan does not say whether the device is still
    /// usable, so the host reads the status. A port the hub disabled (`C_PORT_ENABLE` with the
    /// port no longer enabled, USB 2.0 section 11.24.2.7.2.2) has lost its device: the host tears
    /// it down, and may start a new plan with [`HighSpeedPortConnection::new`]. A port the hub no
    /// longer powers, as after an over-current, has lost its device too, and the host powers it
    /// again before it starts a new plan.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    OtherChange(HighSpeedPort),
}

/// **What [`SuperSpeedPortConnection::advance`] answers**: the plan with its next action, or how a
/// USB 3 port ended.
///
/// A later release may report how a port ended in a new way, so a `match` on it ends in a wildcard
/// arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "the plan continues only through the value `Continue` carries"]
#[non_exhaustive]
pub enum SuperSpeedPortProgress {
    /// Carry out the returned plan's [`SuperSpeedPortConnection::action`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Continue(SuperSpeedPortConnection),
    /// The port is reset and enabled and the reset recovery time has passed: a device at `speed`
    /// answers at address 0, and the host enumerates it. A USB 3 port reports [`Speed::Super`]. A
    /// plan started with [`SuperSpeedPortConnection::after_status_change`] ends here only after a
    /// connection change, so a device the host had on this port is gone and the host tears it down
    /// first.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Enabled {
        /// The device's speed, as the port's status reports it.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        speed: Speed,
    },
    /// Nothing is plugged into the port, or the device was unplugged before its port was enabled.
    /// Every change bit the port reported is cleared. A device the host had on this port is gone.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Empty,
    /// A link-state change, such as U3, Recovery or the inactive state, an over-current or a
    /// configuration error: the change bits are cleared, and the status is as the hub reported it
    /// before they were. A USB 3 hub has no enable change, so a port it disabled shows as a
    /// link-state change to [`LinkState::Disabled`] or [`LinkState::Inactive`]. The plan does not
    /// say whether the device is still usable, so the host reads the status, and the link state in
    /// the returned status says what became of it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    OtherChange(SuperSpeedPort),
}

/// **Why a port could not be brought up.** A later release may add a refusal, so a `match` on
/// it ends in a wildcard arm.
///
/// The plan clears each change bit it reads before it decides. So after any refusal but a refused
/// status reply, the hub does not name the port again for the changes it reported.
///
/// After [`PortConnectionError::ResetTimedOut`] the port may be enabled, with a device answering
/// at address 0, or the hub may still be resetting it. After
/// [`PortConnectionError::ConnectionUnstable`] the port may be enabled too, when the connection
/// changed as a reset ended and the debounce that followed never held still. After
/// [`PortConnectionError::NotEnabled`] read while `PORT_RESET` still showed the port resetting,
/// the hub may yet enable it. After any of the four, before the host resets another port, it
/// disables this one: a USB 2.0 port with [`clear_port_enable`], and a USB 3 port, which has no
/// `PORT_ENABLE` the host may clear, with [`set_port_link_state`] to [`LinkState::Disabled`] (USB
/// 3.2 section 10.16.2.10). To try the port again, the host starts a new plan: for a USB 2.0 port
/// with [`HighSpeedPortConnection::new`], and for a USB 3 port with
/// [`SuperSpeedPortConnection::new`], after it moves a port it disabled back to
/// [`LinkState::ReceiveDetect`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PortConnectionError {
    /// A `GET_STATUS` reply was refused.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    StatusReply(StatusReplyError),
    /// The port has no power. Power it with [`power_on_all_ports`] for a USB 2.0 port or
    /// [`power_on_all_super_speed_ports`] for a USB 3 port first.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NotPowered,
    /// The connection did not hold still for [`CONNECTION_DEBOUNCE_MILLISECONDS`] within
    /// [`CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    ConnectionUnstable,
    /// The hub did not report the end of the reset (`C_PORT_RESET`) within
    /// [`RESET_TIMEOUT_MILLISECONDS`]. It may still be resetting the port, or it may have enabled
    /// the port without setting the bit.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    ResetTimedOut,
    /// The hub did not report the end of a USB 3 port's warm reset (`C_BH_PORT_RESET`) within
    /// [`WARM_RESET_TIMEOUT_MILLISECONDS`]. It may still be warming the port, or it may have
    /// retrained the link without setting the bit.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    WarmResetTimedOut,
    /// The hub ended the reset without enabling the port, which it does when the device does not
    /// answer the reset as a device of any speed should.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NotEnabled,
}

impl From<StatusReplyError> for PortConnectionError {
    /// The refused status reply, as [`PortConnectionError::StatusReply`].
    fn from(refusal: StatusReplyError) -> PortConnectionError {
        PortConnectionError::StatusReply(refusal)
    }
}

/// One line in lower case with no closing period. A refused reply prints as its
/// [`StatusReplyError`] does.
impl core::fmt::Display for PortConnectionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::StatusReply(refusal) => refusal.fmt(f),
            Self::NotPowered => f.write_str("the port has no power"),
            Self::ConnectionUnstable => write!(
                f,
                "the connection did not hold still for {CONNECTION_DEBOUNCE_MILLISECONDS} \
                 milliseconds in {CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS} milliseconds"
            ),
            Self::ResetTimedOut => f.write_str("the hub did not end the port's reset in time"),
            Self::WarmResetTimedOut => {
                f.write_str("the hub did not end the port's warm reset in time")
            }
            Self::NotEnabled => f.write_str("the reset ended with the port disabled"),
        }
    }
}

/// A refused reply prints as its own refusal, so `source` is `None` and the message is not
/// printed twice.
impl core::error::Error for PortConnectionError {}

/// What the plan is doing between status reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    /// The first read after a status change bit: a connection change starts a debounce; any
    /// other change is cleared and reported.
    Changed,
    /// Waiting for the connection to hold still for one debounce interval. `connected` is the
    /// state the read at the start of the interval showed, `None` before the first read.
    Debounce {
        elapsed: u16,
        connected: Option<bool>,
    },
    /// The hub is resetting the port.
    Resetting { elapsed: u16 },
    /// The hub is warming a USB 3 port's link.
    Warming { elapsed: u16 },
}

/// Where the plan is, over the port status layout it reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage<S> {
    /// Read the port's status, then go on in `phase`.
    ReadStatus(Phase),
    /// Clear the lowest change bit in `pending`, then the rest, then decide on `status` in
    /// `phase`.
    Clear {
        pending: u16,
        status: S,
        phase: Phase,
    },
    /// Wait `milliseconds`, then read the status again in `phase`.
    Wait { milliseconds: u16, phase: Phase },
    /// Ask the hub to warm-reset a USB 3 port.
    WarmReset,
    /// Ask the hub to reset the port.
    Reset,
    /// Wait the reset recovery time, then report the port enabled at `speed`.
    Recover { speed: Speed },
}

/// What one step came to. Crate private: [`PortPlan::advance`] maps it to its own progress enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision<S> {
    /// The plan goes on in this stage.
    Continue(Stage<S>),
    /// The port is enabled and the device answers at this speed.
    Enabled { speed: Speed },
    /// Nothing is plugged into the port.
    Empty,
    /// A change that was not a connection change, with the status it was read from.
    OtherChange(S),
}

/// **The steps of bringing one hub port up, written once for both port status layouts.**
///
/// A host drives one plan with [`PortPlan::action`] and [`PortPlan::advance`]. The four steps both
/// families perform are provided here: `power`, `debounce`, `reset` and `recovery`. Each names no
/// bit, no mask and no request; it calls one hook of [`PortStatusLayout`], and the hook is where
/// USB 2.0 differs from USB 3. Power reads the power bit, at bit 8 against bit 9. Debounce reads
/// the connection bit, bit 0 in both. Reset reads the change word against the reset change bit,
/// bit 4 in both, though the two hubs take different selectors to clear it. Recovery reads the
/// enable bit and the speed, three fields in USB 2.0 against a constant in USB 3. So the sequence
/// is one body and the family enters only as `Self`.
///
/// The trait is sealed, and the two plan types are its only implementations. That makes the four
/// provided bodies total over a closed set: a plan this crate cannot name cannot be driven. It is
/// not object safe, being `Sized` with two associated types, and no `dyn PortPlan` exists.
///
/// It publishes no predicate that names the family. A caller that holds a plan of unknown speed
/// keeps that fact where it chose the constructor, in its own enum, and drives the two families
/// with one loop over that enum; [`HighSpeedPortProgress`] and [`SuperSpeedPortProgress`] make the
/// loop exhaustive for both.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub trait PortPlan: Sized + sealed_plan::Sealed {
    /// [`HighSpeedPort`] or [`SuperSpeedPort`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    type Status: PortStatusLayout;
    /// `<Self::Status as PortStatusLayout>::Progress`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    type Progress;

    /// The port this plan drives. The same field in both types.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn port(&self) -> NonZeroU8;

    /// What the host does next, from the one request table.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn action(&self) -> PortAction;

    /// Take the reply to [`PortPlan::action`]: one step of the plan.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn advance(self, reply: &[u8]) -> Result<Self::Progress, PortConnectionError>;

    /// **Power**: whether the port may be brought up at all.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn power(status: Self::Status) -> Result<(), PortConnectionError> {
        if status.is_powered() {
            Ok(())
        } else {
            Err(PortConnectionError::NotPowered)
        }
    }

    /// **Debounce** (debounce, the port plan's debounce step, USB 2.0 section 7.1.7.3): whether
    /// the connection held still for one interval.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "is_the_connection_steady")]
    fn debounce(status: Self::Status, previous: Option<bool>, connection_changed: bool) -> bool {
        previous == Some(status.is_connected()) && !connection_changed
    }

    /// **Reset** (reset, the port plan's reset step, USB 2.0 section 11.24.2.7.2.5): whether the
    /// hub reported the end of the reset.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "is_the_reset_ended")]
    fn reset(status: Self::Status) -> bool {
        status.change_bits() & RESET_CHANGE != 0
    }

    /// **Recovery**: the speed to report once the port is enabled.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn recovery(status: Self::Status) -> Option<Speed> {
        if status.is_enabled() {
            status.speed()
        } else {
            None
        }
    }
}

/// The seal on [`PortPlan`]: a trait other crates cannot implement, so the four provided steps are
/// total over the two plan types this crate drives.
mod sealed_plan {
    /// Implemented by any type that may be a [`super::PortPlan`].
    pub trait Sealed {}
}

/// **One USB 2.0 port of a hub, from a connection to a device the host can enumerate** (USB 2.0
/// sections 7.1.7.3, 7.1.7.5 and 11.24.2). The plan reads the port's status and clears every
/// change bit it reports. It waits for the connection to hold still for
/// [`CONNECTION_DEBOUNCE_MILLISECONDS`], resets the port and waits for the hub to end the reset.
/// Then it checks that the port is enabled and waits the reset recovery time. It ends in
/// [`HighSpeedPortProgress::Enabled`] with the device's speed, and the host then enumerates the
/// device at address 0 at that speed, routed to this port.
///
/// It reads the USB 2.0 status layout, with power at bit 8, so a port of a USB 3 hub takes
/// [`SuperSpeedPortConnection`] instead.
///
/// It is pure computation: it builds each request and reads each reply, and the host carries the
/// requests and keeps the time. [`PortPlan::advance`] takes the plan by value, so a plan that has
/// ended cannot be driven further. Every request it builds goes to its own port.
///
/// Start one with [`HighSpeedPortConnection::new`] for each USB 2.0 port after the hub is powered
/// on, and with [`HighSpeedPortConnection::after_status_change`] for each one the status change
/// endpoint names ([`HubDescriptor::status_changes`]). Only one device may answer at address 0 at
/// a time, so a host brings up one port and enumerates its device to the end of `SET_ADDRESS`
/// before it resets the next. [`HighSpeedPortConnection::action`] shows the host's loop.
///
/// The plan sets no limit on how many times it resets a port. A connection change read during a
/// reset starts the debounce again, so a hub that reports a new connection during every reset
/// keeps the plan running; each debounce and each reset is bounded, and the host may give up on
/// its own clock.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighSpeedPortConnection {
    pub(crate) port: NonZeroU8,
    pub(crate) stage: Stage<HighSpeedPort>,
}

impl HighSpeedPortConnection {
    /// The plan for `port` of a USB 2.0 hub just powered on: debounce whatever the port shows,
    /// then reset it if a device holds still on it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn new(port: NonZeroU8) -> HighSpeedPortConnection {
        HighSpeedPortConnection {
            port,
            stage: Stage::ReadStatus(Phase::Debounce {
                elapsed: 0,
                connected: None,
            }),
        }
    }

    /// The plan for a USB 2.0 `port` after the status change endpoint named it: read and clear
    /// its changes, then bring it up if the connection changed, or report
    /// [`HighSpeedPortProgress::OtherChange`] if not.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn after_status_change(port: NonZeroU8) -> HighSpeedPortConnection {
        HighSpeedPortConnection {
            port,
            stage: Stage::ReadStatus(Phase::Changed),
        }
    }

    /// The port this plan drives.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn port(&self) -> NonZeroU8 {
        self.port
    }

    /// **What the host does next.**
    ///
    /// # Examples
    ///
    /// The host's loop, with the hub played by a stand-in that answers as QEMU's `usb-hub` does
    /// with a full-speed keyboard on port 1:
    ///
    /// ```
    /// use core::num::NonZeroU8;
    /// use universal_serial_bus_host::descriptor::Speed;
    /// use universal_serial_bus_host::hub::{
    ///     HighSpeedPortConnection, HighSpeedPortProgress, PortAction, PortConnectionError,
    /// };
    ///
    /// # fn main() -> Result<(), PortConnectionError> {
    /// let mut status = [0x01, 0x01, 0x01, 0x00]; // connected and powered, connection changed
    /// let mut port = HighSpeedPortConnection::new(NonZeroU8::new(1).unwrap());
    /// let speed = loop {
    ///     let reply: &[u8] = match port.action() {
    ///         PortAction::Request(packet) => match (packet.request, packet.value) {
    ///             (0, _) => &status,                    // GET_STATUS
    ///             (1, 16) => { status[2] &= !1; &[] }   // clear C_PORT_CONNECTION
    ///             (3, 4) => { status = [0x03, 0x01, 0x10, 0x00]; &[] } // reset: enabled, C_PORT_RESET
    ///             (1, 20) => { status[2] &= !0x10; &[] } // clear C_PORT_RESET
    ///             _ => &[],
    ///         },
    ///         PortAction::Wait { milliseconds: _ } => &[], // the host sleeps here
    ///     };
    ///     match port.advance(reply)? {
    ///         HighSpeedPortProgress::Continue(next) => port = next,
    ///         HighSpeedPortProgress::Enabled { speed } => break speed,
    ///         other => panic!("{other:?}"),
    ///     }
    /// };
    /// assert_eq!(speed, Speed::Full);
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn action(&self) -> PortAction {
        <HighSpeedPortConnection as PortPlan>::action(self)
    }

    /// **Take the reply to [`HighSpeedPortConnection::action`]**: the bytes of a `GET_STATUS`
    /// reply, or none after a request with no data stage or a wait.
    ///
    /// # Errors
    ///
    /// [`PortConnectionError::StatusReply`] when a status reply is refused. The other variants
    /// mean the port cannot be brought up: no power, a connection that does not hold still, a
    /// reset that does not end, or one that ends with the port disabled.
    /// [`PortConnectionError`] says what state each leaves the port in.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn advance(self, reply: &[u8]) -> Result<HighSpeedPortProgress, PortConnectionError> {
        <HighSpeedPortConnection as PortPlan>::advance(self, reply)
    }
}

impl sealed_plan::Sealed for HighSpeedPortConnection {}

/// The plan of a USB 2.0 port: a status read and the change bits it clears stay with
/// [`HighSpeedPort`], and the steps are [`PortPlan`]'s one body each.
impl PortPlan for HighSpeedPortConnection {
    type Status = HighSpeedPort;
    type Progress = <Self::Status as PortStatusLayout>::Progress;

    fn port(&self) -> NonZeroU8 {
        HighSpeedPortConnection::port(self)
    }

    fn action(&self) -> PortAction {
        action_of(self.port, &self.stage)
    }

    fn advance(self, reply: &[u8]) -> Result<Self::Progress, PortConnectionError> {
        let port = self.port;
        Ok(match step::<Self>(self.stage, reply)? {
            Decision::Continue(stage) => {
                HighSpeedPortProgress::Continue(HighSpeedPortConnection { port, stage })
            }
            Decision::Enabled { speed } => HighSpeedPortProgress::Enabled { speed },
            Decision::Empty => HighSpeedPortProgress::Empty,
            Decision::OtherChange(status) => HighSpeedPortProgress::OtherChange(status),
        })
    }
}

/// **One USB 3 port of a hub, from a connection to a device the host can enumerate** (USB 3.2
/// sections 10.15 and 10.16). It reads the USB 3 status layout, with the link state at bits 8:5
/// and power at bit 9, and it warms a link that needs it before the hot reset: U3, the inactive
/// state, Compliance Mode and Loopback each need a warm reset first. It ends in
/// [`SuperSpeedPortProgress::Enabled`] with [`Speed::Super`], and the host then enumerates the
/// device at address 0.
///
/// The stages, the requests and the waits are [`PortPlan`]'s, written once for both layouts; this
/// type supplies only the USB 3 layout and its own progress enum. Every request it builds goes to
/// its own port.
///
/// Start one with [`SuperSpeedPortConnection::new`] for each port of a USB 3 hub after the hub is
/// powered on, and with [`SuperSpeedPortConnection::after_status_change`] for each one the status
/// change endpoint names.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuperSpeedPortConnection {
    pub(crate) port: NonZeroU8,
    pub(crate) stage: Stage<SuperSpeedPort>,
}

impl SuperSpeedPortConnection {
    /// The plan for `port` of a USB 3 hub just powered on: debounce whatever the port shows,
    /// warm-reset a link state that needs one, then hot-reset it if a device holds still on it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn new(port: NonZeroU8) -> SuperSpeedPortConnection {
        SuperSpeedPortConnection {
            port,
            stage: Stage::ReadStatus(Phase::Debounce {
                elapsed: 0,
                connected: None,
            }),
        }
    }

    /// The plan for a USB 3 `port` after the status change endpoint named it: read and clear its
    /// changes, then bring it up if the connection changed, or report
    /// [`SuperSpeedPortProgress::OtherChange`] if not.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn after_status_change(port: NonZeroU8) -> SuperSpeedPortConnection {
        SuperSpeedPortConnection {
            port,
            stage: Stage::ReadStatus(Phase::Changed),
        }
    }

    /// The port this plan drives.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn port(&self) -> NonZeroU8 {
        self.port
    }

    /// **What the host does next.**
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn action(&self) -> PortAction {
        <SuperSpeedPortConnection as PortPlan>::action(self)
    }

    /// **Take the reply to [`SuperSpeedPortConnection::action`]**: the bytes of a `GET_STATUS`
    /// reply, or none after a request with no data stage or a wait.
    ///
    /// # Errors
    ///
    /// The same refusals as a USB 2.0 plan, and [`PortConnectionError::WarmResetTimedOut`] when
    /// the hub does not end a warm reset within [`WARM_RESET_TIMEOUT_MILLISECONDS`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn advance(self, reply: &[u8]) -> Result<SuperSpeedPortProgress, PortConnectionError> {
        <SuperSpeedPortConnection as PortPlan>::advance(self, reply)
    }
}

impl sealed_plan::Sealed for SuperSpeedPortConnection {}

/// The plan of a USB 3 port: a status read, a link-state read and the change bits it clears stay
/// with [`SuperSpeedPort`], and the steps are [`PortPlan`]'s one body each.
impl PortPlan for SuperSpeedPortConnection {
    type Status = SuperSpeedPort;
    type Progress = <Self::Status as PortStatusLayout>::Progress;

    fn port(&self) -> NonZeroU8 {
        SuperSpeedPortConnection::port(self)
    }

    fn action(&self) -> PortAction {
        action_of(self.port, &self.stage)
    }

    fn advance(self, reply: &[u8]) -> Result<Self::Progress, PortConnectionError> {
        let port = self.port;
        Ok(match step::<Self>(self.stage, reply)? {
            Decision::Continue(stage) => {
                SuperSpeedPortProgress::Continue(SuperSpeedPortConnection { port, stage })
            }
            Decision::Enabled { speed } => SuperSpeedPortProgress::Enabled { speed },
            Decision::Empty => SuperSpeedPortProgress::Empty,
            Decision::OtherChange(status) => SuperSpeedPortProgress::OtherChange(status),
        })
    }
}

/// The one request table, written once, over the layout the stage holds a status of.
fn action_of<S: PortStatusLayout>(port: NonZeroU8, stage: &Stage<S>) -> PortAction {
    match stage {
        Stage::ReadStatus(_) => PortAction::Request(get_port_status(port)),
        Stage::Clear { pending, .. } => PortAction::Request(S::clear_request(port, *pending)),
        Stage::Wait { milliseconds, .. } => PortAction::Wait {
            milliseconds: *milliseconds,
        },
        Stage::WarmReset => PortAction::Request(set_port_warm_reset(port)),
        Stage::Reset => PortAction::Request(set_port_reset(port)),
        Stage::Recover { .. } => PortAction::Wait {
            milliseconds: RESET_RECOVERY_MILLISECONDS,
        },
    }
}

/// The one state machine, written once, over the plan.
fn step<P: PortPlan>(
    stage: Stage<P::Status>,
    reply: &[u8],
) -> Result<Decision<P::Status>, PortConnectionError> {
    match stage {
        Stage::ReadStatus(phase) => {
            let status = P::Status::parse(reply)?;
            let pending = status.change_bits();
            if pending != 0 {
                Ok(Decision::Continue(Stage::Clear {
                    pending,
                    status,
                    phase,
                }))
            } else {
                decide::<P>(status, phase)
            }
        }
        Stage::Clear {
            pending,
            status,
            phase,
        } => {
            let next = pending & (pending - 1);
            // `next` is `pending` with its lowest set bit dropped, so the set is one change bit
            // smaller and the walk ends. A clear that left the set the same size would ask for
            // the same change again forever, and every test that drives such a plan would hang
            // until the runner's timeout instead of failing: assert the shrink here, in the
            // debug builds the tests run in, and let it cost nothing in a release build.
            debug_assert!(
                next < pending,
                "the clear walk must shed the bit it cleared: {pending:#06x} left {next:#06x}"
            );
            if next != 0 {
                Ok(Decision::Continue(Stage::Clear {
                    pending: next,
                    status,
                    phase,
                }))
            } else {
                decide::<P>(status, phase)
            }
        }
        Stage::Wait { phase, .. } => Ok(Decision::Continue(Stage::ReadStatus(phase))),
        Stage::WarmReset => Ok(Decision::Continue(Stage::Wait {
            milliseconds: RESET_POLL_MILLISECONDS,
            phase: Phase::Warming {
                elapsed: RESET_POLL_MILLISECONDS,
            },
        })),
        Stage::Reset => Ok(Decision::Continue(Stage::Wait {
            milliseconds: RESET_POLL_MILLISECONDS,
            phase: Phase::Resetting {
                elapsed: RESET_POLL_MILLISECONDS,
            },
        })),
        Stage::Recover { speed } => Ok(Decision::Enabled { speed }),
    }
}

/// What a status read means in `phase`, once its change bits are cleared.
fn decide<P: PortPlan>(
    status: P::Status,
    phase: Phase,
) -> Result<Decision<P::Status>, PortConnectionError> {
    let connection_changed = status.change_bits() & CONNECTION_CHANGE != 0;
    let debounce = || {
        decide::<P>(
            status,
            Phase::Debounce {
                elapsed: 0,
                connected: None,
            },
        )
    };
    match phase {
        Phase::Changed if !connection_changed => Ok(Decision::OtherChange(status)),
        Phase::Changed => debounce(),
        Phase::Debounce { elapsed, connected } => {
            P::power(status)?;
            let now = status.is_connected();
            // The connection held still for the whole interval when this read shows what the
            // last one did and the hub saw no change between them.
            if P::debounce(status, connected, connection_changed) {
                if now {
                    if status.requires_warm_reset() {
                        Ok(Decision::Continue(Stage::WarmReset))
                    } else {
                        Ok(Decision::Continue(Stage::Reset))
                    }
                } else {
                    Ok(Decision::Empty)
                }
            } else if elapsed >= CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS {
                Err(PortConnectionError::ConnectionUnstable)
            } else {
                Ok(Decision::Continue(Stage::Wait {
                    milliseconds: CONNECTION_DEBOUNCE_MILLISECONDS,
                    phase: Phase::Debounce {
                        elapsed: elapsed + CONNECTION_DEBOUNCE_MILLISECONDS,
                        connected: Some(now),
                    },
                }))
            }
        }
        Phase::Warming { elapsed } => {
            P::power(status)?;
            if !status.is_connected() {
                Ok(Decision::Empty)
            } else if connection_changed {
                debounce()
            } else if status.has_warm_reset_change() {
                // FreeBSD's usbd_req_warm_reset_port clears C_BH_PORT_RESET and then performs the
                // hot reset, so the plan goes on to it.
                Ok(Decision::Continue(Stage::Reset))
            } else if elapsed >= WARM_RESET_TIMEOUT_MILLISECONDS {
                Err(PortConnectionError::WarmResetTimedOut)
            } else {
                Ok(Decision::Continue(Stage::Wait {
                    milliseconds: RESET_POLL_MILLISECONDS,
                    phase: Phase::Warming {
                        elapsed: elapsed + RESET_POLL_MILLISECONDS,
                    },
                }))
            }
        }
        Phase::Resetting { elapsed } => {
            if !status.is_connected() {
                Ok(Decision::Empty)
            } else if connection_changed {
                // A device was replugged during the reset: debounce the new connection, and reset
                // the port again if it holds still.
                debounce()
            } else if P::reset(status) {
                // The hub sets C_PORT_RESET when the port leaves the Resetting state for Enabled
                // (USB 2.0 section 11.24.2.7.2.5), so the plan waits for that bit alone, as
                // OpenBSD's usbd_reset_port does; the bit is cleared once read, so the plan
                // decides on this read. A hub that sets it with the port disabled has failed the
                // reset.
                match P::recovery(status) {
                    Some(speed) => Ok(Decision::Continue(Stage::Recover { speed })),
                    None => Err(PortConnectionError::NotEnabled),
                }
            } else if elapsed >= RESET_TIMEOUT_MILLISECONDS {
                Err(PortConnectionError::ResetTimedOut)
            } else {
                Ok(Decision::Continue(Stage::Wait {
                    milliseconds: RESET_POLL_MILLISECONDS,
                    phase: Phase::Resetting {
                        elapsed: elapsed + RESET_POLL_MILLISECONDS,
                    },
                }))
            }
        }
    }
}

/// The lowest change bit set in `pending`, which is a nonzero `wPortChange` with only the defined
/// bits 0 to 4 set.
pub(crate) const fn lowest_change(pending: u16) -> PortChange {
    match pending.trailing_zeros() {
        0 => PortChange::Connection,
        1 => PortChange::Enable,
        2 => PortChange::Suspend,
        3 => PortChange::OverCurrent,
        _ => PortChange::Reset,
    }
}

/// The lowest change bit set in `pending`, which is a nonzero `wPortChange` with only the defined
/// bits 0, 3, 4, 5, 6 and 7 set.
pub(crate) const fn lowest_super_speed_change(pending: u16) -> SuperSpeedPortChange {
    match pending.trailing_zeros() {
        0 => SuperSpeedPortChange::Connection,
        3 => SuperSpeedPortChange::OverCurrent,
        4 => SuperSpeedPortChange::Reset,
        5 => SuperSpeedPortChange::WarmReset,
        6 => SuperSpeedPortChange::LinkState,
        _ => SuperSpeedPortChange::ConfigurationError,
    }
}
